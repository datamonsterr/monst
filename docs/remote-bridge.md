# Connect the remote listener to the session runtime

`monstd-remote` is an entry point in the `monst-daemon` package. Its iroh listener authenticates the Ed25519 peer and checks the current paired-device registry before every read or intent. It validates project registration, the action, and the target before constructing a bridge request. The E5 runtime continues to own the durable session index, Git worktree ownership, approval state, checkpoints, and command receipts.

## Register the bridge

1. Run the session runtime with `monstd --project /path/to/checkout --sessions /path/to/sessions.json --data-dir /var/lib/monst --listen 127.0.0.1:47109`. Set `MONST_REMOTE_BRIDGE_TOKEN_FILE` to enable its built-in loopback handler at `/internal/v1/remote-sessions`.
2. Run both processes as the configured service account and provide the same private token file. Generate an unpredictable token, keep the file owner-readable, and keep it out of command lines and logs. Set `MONST_REMOTE_BRIDGE_URL=http://127.0.0.1:47109/internal/v1/remote-sessions` and `MONST_REMOTE_BRIDGE_TOKEN_FILE=/path/to/bridge.token` for the remote listener. Both service units read `/etc/monst/remote.env`.
3. Register a matching project slug with `monstd-remote`. The listener verifies the device key and grant before calling the bridge. The runtime authenticates the loopback bearer and binds the resulting operation to the selected project. Start, pause and resume use locally approved task and run identities. Request receipts are scoped to the authenticated device and project.

## Map E5 operations

| E8 bridge operation | E5 behavior |
| --- | --- |
| `snapshot` | Obtain a current authorized `SessionSnapshot` for the project. Map approved eligible tasks, runs, and visible edges. Include accessible reviews where a review adapter is registered. Set `confirmed_at` in Unix seconds. |
| `detail` | Resolve the exact task, run, session or review in the same authorized project. Return that same typed target and public projection. |
| `intent` | Map `start` with a task to `SessionCommand::Start`, `pause` and `resume` with a run or session to the corresponding command. Apply review decisions through the authorized review service. A bound target and live permission are required. |
| `outcome` | Resolve the durable command by authorized project, actor and original request ID. Return pending, applied, rejected, or unknown. |

E5’s browser/API session routes can keep their own authentication. In-process registration can call the same typed runtime methods as `GET /api/projects/{project}/sessions`, `POST /api/projects/{project}/sessions/commands`, and `GET /api/projects/{project}/sessions/commands/{request_id}`. Client-provided paths, checkout roots, actor fields and permissions never enter the command.

Persist the request’s binding to the actor, project, action and target with the authoritative runtime command or receipt. A repeated identical request returns its current outcome. Reusing the same identity with different scope or intent must be rejected. Scope command receipts to the original actor and project, including when the bridge adapts a runtime with project-only keys. On the client, a timeout leads to an outcome lookup with the original ID, then a retry of the same intent only when permitted after reconciliation.

The transport returns the same target or request ID it received from the authorized client. A mismatched bridge response fails closed. It checks current device access again before returning data from a bridge call.

### Wire shapes

The operation is nested in the typed local bridge frame:

```json
{
  "version": 1,
  "actor": {"device_id": "<synthetic-device>", "role": "operator"},
  "project_id": "sample",
  "operation": {
    "kind": "intent",
    "intent": {
      "request_id": "example-request",
      "action": "start",
      "target": {"kind": "task", "id": "E5.TS1.T1"},
      "reason": null
    }
  }
}
```

```json
{
  "version": 1,
  "reply": {
    "kind": "outcome",
    "data": {"request_id": "example-request", "state": "pending", "message": null}
  }
}
```

`forbidden`, `not_found`, and `invalid_request` are also typed reply kinds. The token, invitation capability, and daemon signing key never cross the bridge body.

## Local verification

To reproduce a local loopback bridge run without modifying your main checkout:

1. Create an isolated fixture checkout and session manifest with `python3 scripts/fixtures/monstrator.py prepare` (prints `$DEMO_ROOT`).
2. Generate a private 32+ character bearer token file readable only by your account (`umask 077`, e.g. `openssl rand -hex 32 > "$DEMO_ROOT/bridge.token"`).
3. Start `monstd` against `$DEMO_ROOT/project`, `$DEMO_ROOT/sessions.json`, and `$DEMO_ROOT/data`:
   `MONST_REMOTE_BRIDGE_TOKEN_FILE="$DEMO_ROOT/bridge.token" monstd --project "$DEMO_ROOT/project" --sessions "$DEMO_ROOT/sessions.json" --data-dir "$DEMO_ROOT/data" --listen 127.0.0.1:47109`
4. Start `monstd-remote serve --data-dir "$DEMO_ROOT/data"` with `MONST_REMOTE_BRIDGE_URL=http://127.0.0.1:47109/internal/v1/remote-sessions` and `MONST_REMOTE_BRIDGE_TOKEN_FILE="$DEMO_ROOT/bridge.token"`.
5. Register the matching project slug and create a bootstrap invitation:
   `monstd-remote register --data-dir "$DEMO_ROOT/data" local "Local project"`
   `monstd-remote invite --data-dir "$DEMO_ROOT/data" 300`

The automated end-to-end integration test (`cargo test --locked -p monst-daemon --test remote_bridge`) exercises `monstd`, `monstd-remote`, iroh pairing, viewer vs. operator permissions, start/pause/resume, and receipt/session durability across restarts of both daemons.
