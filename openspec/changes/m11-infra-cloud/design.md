## Context

Organizations need to share approved product knowledge across projects and connect infrastructure outcomes to the same requirements and audit trail. This design follows the [architecture roadmap](../../../docs/architecture.md#roadmap-and-gates) and [UI design](../../../docs/ui-design.md#screen-catalog).

## Goals and scope

M11 delivers infrastructure and cloud. The canonical technical specs [E11.TS1](../../../specs/E11-infra-cloud/TS1-monstinfra-topology.md), [E11.TS2](../../../specs/E11-infra-cloud/TS2-monstinfra-apply.md), [E11.TS3](../../../specs/E11-infra-cloud/TS3-monst-cloud-access.md), [E11.TS4](../../../specs/E11-infra-cloud/TS4-monst-cloud-sync.md) define the behavior and acceptance criteria.

## Decisions

- Compile typed infrastructure configuration to OpenTofu and retain an immutable plan identity bound to environment and baseline. Execute approved plans through the owning daemon and attach observed state and audit records.
- Map topology and k6 results to the same resource IDs and NFR links. Keep scope, thresholds, units, sample volume and run provenance available independently from the canvas.
- Use Postgres row-level security and resource membership for tenant access. Authenticate organization members via the deployed OIDC or SAML path and apply policy to artifact categories and audit export.
- Use Loro for syncable edits and presence. Keep approval as an explicit revision-bound service action. Reauthorize queued edits on reconnect and present unresolved approval conflicts to the reviewer.

## Risks and trade-offs

A refreshed infrastructure plan or changed membership can invalidate an earlier intent. Require current authority and the exact reviewed revision or plan, and surface the current state after rejection or partial execution.

## Migration plan

Connect a permitted infrastructure environment and evaluate plan and stress records. Pilot hosted graph sharing across authorized projects, then record cross-project access and offline reconciliation at the M11 gate.

## Open questions

- Confirm the authored `specs/nfr/` format and project-specific thresholds before enabling infrastructure checks. The architecture reserves the path and describes linked NFRs without a source schema or default values.
- Confirm the initial hosted deployment's SSO provider and which artifact categories its organization opts into.
