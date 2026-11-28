## Context

People need to follow and control local sessions from a trusted phone or laptop away from the daemon host. M8 delivers the paired clients and service that make this possible. This design follows the [architecture roadmap](../../../docs/architecture.md#roadmap-and-gates) and [UI design](../../../docs/ui-design.md#screen-catalog).

## Goals and scope

M8 delivers remote sessions. The canonical technical specs [E8.TS1](../../../specs/E8-remote/TS1-remote-daemon.md), [E8.TS2](../../../specs/E8-remote/TS2-trusted-devices.md), [E8.TS3](../../../specs/E8-remote/TS3-remote-clients.md) define the behavior and acceptance criteria.

## Decisions

- Run one daemon as a system service with a local data directory and documented restart behavior. The daemon remains authoritative for project, worktree and run state.
- Use an expiring single-use pairing invitation and Ed25519 device identity. Establish encrypted iroh direct or relay connections and check permission independently from device authentication.
- Package the shared Dioxus UI in Tauri 2. Keep native QR, deep links, notifications and optional OS keychain or biometric capabilities behind the native bridge, with an appropriate capability path in browser clients.
- Use daemon snapshot and request identities to recover remote state. Treat pushes as navigation to an authorized detail, and keep protected content out of lock-screen copy.

## Risks and trade-offs

A stolen device or disconnected submission can create an access or duplicate-action risk. Check current revocation and scope, clear protected caches when revoked, and reconcile any pending request on reconnect.

## Migration plan

Enroll test devices in the service, exercise direct and relay transport with revocation, then run the remote-work gate for a full week.
