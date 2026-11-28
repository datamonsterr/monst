---
id: "01M8HJAB27SAXTTJ3MVWE5CZ98"
handle: E8.TS1
kind: tech
parent_id: "01M8HJAB27W0D3G77V0AK4X31V"
status: draft
---

# E8.TS1 Daemon service and remote transport

## E8.TS1.T1 Operate the local daemon as a service

**ID** `01M8HJAB27XQ6S6RPP2S94Q9CB`

### E8.TS1.T1.AC1 Preserve project state across restart

**ID** `01M8HJAB27CSYQR4V2F12E881T`

The supported system service starts the configured daemon with one local data directory for index, runtime data, vault or sealed store when available, and logs. Restart leaves durable session snapshots and worktree ownership available.

### E8.TS1.T1.AC2 Connect directly and through the relay

**ID** `01M8HJAB27E2FNX73ATCCKXARB`

An authorized device reaches a daemon over iroh direct transport and relay fallback. A relay forwards end-to-end encrypted traffic. The client identifies connection or daemon availability separately and links permitted recovery.
