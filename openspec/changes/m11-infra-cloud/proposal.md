## Why

Organizations need to share approved product knowledge across projects and connect infrastructure outcomes to the same requirements and audit trail.

## What Changes

- OpenTofu topology and k6 results linked to non-functional requirements.
- Approval-bound execution, live authorization, and recovery.
- Tenant boundaries, memberships, scoped sharing, and audit.
- Offline-capable document edits, authoritative review, and the M11 gate.

## Capabilities

### New Capabilities

- `monstinfra-topology` covers openTofu topology and k6 results linked to non-functional requirements.
- `monstinfra-apply` covers approval-bound execution, live authorization, and recovery.
- `monst-cloud-access` covers tenant boundaries, memberships, scoped sharing, and audit.
- `monst-cloud-sync` covers offline-capable document edits, authoritative review, and the M11 gate.

### Modified Capabilities

## Impact

Introduces MonstInfra topology, OpenTofu and k6 flows, and Monst Cloud collaboration backed by Postgres and Loro. The [E11 source epic](../../../specs/E11-infra-cloud/spec.md) (`01M8HJAB2715V15QM45WBAC3Z8`) owns the acceptance criteria. Begin after the M10 gate passes.
