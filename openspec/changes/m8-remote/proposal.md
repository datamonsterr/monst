## Why

People need to follow and control local sessions from a trusted phone or laptop away from the daemon host. M8 delivers the paired clients and service that make this possible.

## What Changes

- Service lifecycle, durable state, and encrypted direct or relay connections.
- Trusted enrollment, device access, and local unlock.
- Shared UI, remote controls, and the M8 gate.

## Capabilities

### New Capabilities

- `remote-daemon` covers service lifecycle, durable state, and encrypted direct or relay connections.
- `trusted-devices` covers trusted enrollment, device access, and local unlock.
- `remote-clients` covers shared UI, remote controls, and the M8 gate.

### Modified Capabilities

## Impact

Adds daemon service configuration, `monst-net` pairing and transport, `apps/tauri` desktop and handset shells, session controls and push notifications. The [E8 source epic](../../../specs/E8-remote/spec.md) (`01M8HJAB27W0D3G77V0AK4X31V`) owns the acceptance criteria. Begin after the M7 gate passes.
