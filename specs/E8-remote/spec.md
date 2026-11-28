---
id: "01M8HJAB27W0D3G77V0AK4X31V"
handle: E8
kind: epic
status: draft
---

# E8 Remote sessions

**Milestone** M8 · Reach

People need to follow and control local sessions from a trusted phone or laptop away from the daemon host. M8 delivers the paired clients and service that make this possible.

| Technical spec | Scope |
| --- | --- |
| [E8.TS1 Daemon service and remote transport](TS1-remote-daemon.md) | Service lifecycle, durable state, and encrypted direct or relay connections |
| [E8.TS2 Pairing, device access, and revocation](TS2-trusted-devices.md) | Trusted enrollment, device access, and local unlock |
| [E8.TS3 Desktop, handset, and notifications](TS3-remote-clients.md) | Shared UI, remote controls, and the M8 gate |

M8 follows [M7](../E7-cheap-workers/spec.md). The [E8.TS3 gate](TS3-remote-clients.md) defines the delivery evidence. [M9](../E9-self-optimizing/spec.md) follows this milestone.

The [OpenSpec change](../../openspec/changes/m8-remote/proposal.md) carries the delivery plan. [Architecture roadmap](../../docs/architecture.md#roadmap-and-gates) · [UI design](../../docs/ui-design.md#screen-catalog)
