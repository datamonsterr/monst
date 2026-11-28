## Why

Monst needs to execute approved work against its spec graph. Monstrator takes over the local harness and account orchestration used during bootstrap.

## What Changes

- Claude integration, dependencies, conflicts, and a reliable merge queue.
- Durable snapshots, project eligibility, and rate-limit recovery.
- Graph and list projections, run records, and the M5 gate.
- Typed sessions and extension registration.

## Capabilities

### New Capabilities

- `monstrator-scheduling` covers claude integration, dependencies, conflicts, and a reliable merge queue.
- `worker-checkpoints` covers durable snapshots, project eligibility, and rate-limit recovery.
- `live-orchestration` covers graph and list projections, run records, and the M5 gate.
- `daemon-plugin-boundary` covers typed sessions and extension registration.

### Modified Capabilities

## Impact

Adds `monst-orchestrator` and Claude support in `monst-harness`, plus daemon run APIs, ledger operations, account pools, the live-work UI and the shared plugin boundary. The [E5 source epic](../../../specs/E5-monstrator/spec.md) (`01M8HJAB27RHVGJ3G9YAXZ3VTT`) owns the acceptance criteria. Begin after the M4 gate passes.
