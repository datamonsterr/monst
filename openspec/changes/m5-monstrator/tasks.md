Start this change after the M4 gate passes. Check each item as its canonical acceptance criteria pass. [E5 source epic](../../../specs/E5-monstrator/spec.md)

## 1. Worktree scheduling and Claude execution

- [x] 1.1 E5.TS1.T1 Schedule approved work into worktrees. `01M8HJAB278ACJV6XMX2ZMZZXC`
- [x] 1.2 E5.TS1.T2 Queue completed work for integration. `01M8HJAB27W7EJZSHEGWP4F2KH`

## 2. Checkpoint recovery and account pools

- [x] 2.1 E5.TS2.T1 Persist checkpoint and decision context. `01M8HJAB27B0J2TMZXA138CM4H`
- [x] 2.2 E5.TS2.T2 Route and recover workers. `01M8HJAB27PBDXFKK149Q48BG7`

## 3. Live work and session oversight

- [x] 3.1 E5.TS3.T1 Show live runs and evidence. `01M8HJAB271CD8JB01VPE11VRC`

## 4. Daemon events and plugin boundary

- [x] 4.1 E5.TS4.T1 Serve consistent session events. `01M8HJAB277M02RCZ7CGRZQSXE`
- [x] 4.2 E5.TS4.T2 Define the extension host boundary. `01M8HJAB27S9FMYAWQND8TE8ZS`

## 5. M5 gate

- [ ] 5.1 E5.TS3.T2 Build Monst with Monstrator and prove failover. `01M8HJAB27ZVCJ70366K4VV1M8`

The [scheduler tests](../../../crates/monst-orchestrator/tests/scheduler.rs), [Claude
adapter tests](../../../crates/monst-harness/tests/claude.rs), [daemon
tests](../../../crates/monst-daemon/tests/sessions.rs), and [CLI
tests](../../../crates/monst-cli/tests/session.rs) cover approved work, durability, and
typed session controls. The [extension transport
tests](../../../crates/monst-plugin-host/tests/transports.rs) and [WASI component
tests](../../../crates/monst-plugin-host/tests/component.rs) cover the host boundary.
The [Live work browser gate](../../../tests/e5/check.py) covers the desktop and handset
shell, command controls, and reconnect behavior. The [E5 browser evidence](../../../docs/ui-evidence/e5.md)
shows the deterministic worker's checkpoint and account handoff, the handset
bottom bar, and the project-grouped session drawer.

The live Claude self-build and account-failover gate remains open.
