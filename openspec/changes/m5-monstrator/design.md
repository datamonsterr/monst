## Context

Monst needs to execute approved work against its spec graph. Monstrator takes over the local harness and account orchestration used during bootstrap. This design follows the [architecture roadmap](../../../docs/architecture.md#roadmap-and-gates) and [UI design](../../../docs/ui-design.md#screen-catalog).

## Goals and scope

M5 delivers monstrator. The canonical technical specs [E5.TS1](../../../specs/E5-monstrator/TS1-monstrator-scheduling.md), [E5.TS2](../../../specs/E5-monstrator/TS2-worker-checkpoints.md), [E5.TS3](../../../specs/E5-monstrator/TS3-live-orchestration.md), [E5.TS4](../../../specs/E5-monstrator/TS4-daemon-plugin-boundary.md) define the behavior and acceptance criteria.

## Decisions

- Port the relevant superorchestrator routing, worktree and usage behavior behind a harness adapter. Keep Claude-specific start, pause and output mapping outside the scheduler.
- Read MonstRA dependencies and MonsTrace file conflicts before assigning a worktree. Recheck eligibility on resume. Persist queue state and snapshot commits before issuing a recovery or merge action.
- Use append-only run and decision events for progress. Expose typed HTTP intents and WebSocket updates, reconciling event gaps against the daemon snapshot.
- Expose scoped account aliases and usage through permission-checked views. Keep raw provider credentials out of run output and the decisions ledger.
- Keep module registration and event subscriptions behind `monst-plugin-host`. Use Wasmtime/WASI components and JSON-RPC subprocess adapters through the same versioned contract, with startup and cancellation owned by the daemon.

## Risks and trade-offs

An account limit can interrupt a task after work was saved but before the UI observed it. Use the latest durable checkpoint and retain both route events for review.

## Migration plan

Use Monstrator on a scoped Monst delivery once M4 passes, then capture the self-build and account-failover proof before the bootstrap runner handoff.
