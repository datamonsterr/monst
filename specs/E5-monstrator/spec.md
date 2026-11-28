---
id: "01M8HJAB27RHVGJ3G9YAXZ3VTT"
handle: E5
kind: epic
status: draft
---

# E5 Monstrator

**Milestone** M5 · Proof

Monst needs to execute approved work against its spec graph. Monstrator takes over the local harness and account orchestration used during bootstrap.

| Technical spec | Scope |
| --- | --- |
| [E5.TS1 Worktree scheduling and Claude execution](TS1-monstrator-scheduling.md) | Claude integration, dependencies, conflicts, and a reliable merge queue |
| [E5.TS2 Checkpoint recovery and account pools](TS2-worker-checkpoints.md) | Durable snapshots, project eligibility, and rate-limit recovery |
| [E5.TS3 Live work and session oversight](TS3-live-orchestration.md) | Graph and list projections, run records, and the M5 gate |
| [E5.TS4 Daemon events and plugin boundary](TS4-daemon-plugin-boundary.md) | Typed sessions and extension registration |

M5 follows [M4](../E4-evidence/spec.md). The [E5.TS3 gate](TS3-live-orchestration.md) defines the delivery evidence. [M6](../E6-monstloop/spec.md) follows this milestone.

The [OpenSpec change](../../openspec/changes/m5-monstrator/proposal.md) carries the delivery plan. [Architecture roadmap](../../docs/architecture.md#roadmap-and-gates) · [UI design](../../docs/ui-design.md#screen-catalog)
