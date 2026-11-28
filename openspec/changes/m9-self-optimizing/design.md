## Context

Sessions generate evidence about context waste, tool failures and skill use. Monst can use that evidence to improve its own routing and scope worker credentials to the work. This design follows the [architecture roadmap](../../../docs/architecture.md#roadmap-and-gates) and [UI design](../../../docs/ui-design.md#screen-catalog).

## Goals and scope

M9 delivers self-optimizing. The canonical technical specs [E9.TS1](../../../specs/E9-self-optimizing/TS1-monstimum-analysis.md), [E9.TS2](../../../specs/E9-self-optimizing/TS2-monstill-skills.md), [E9.TS3](../../../specs/E9-self-optimizing/TS3-monstkey-credentials.md) define the behavior and acceptance criteria.

## Decisions

- Port tokenimum analysis and OtherSkill selection behind Monst interfaces. Keep analysis inputs and outputs scoped to run, project and policy version.
- Store selection reasons and versioned skill bundle references with runs. Feed measured usage back into later proposals and keep the original policy for comparison.
- Keep long-lived secrets in an encrypted vault or supported external secret manager. Use `age` and the OS keychain for local storage and access. Deliver eligible short-lived leases separately from model context.
- Scope destructive-command review to the operation, run and permission profile. Record secret reads, policy and approval decisions in an append-only audit log with redacted projections.

## Risks and trade-offs

Automatic changes can make a historical comparison misleading or broaden access. Version the applied policy, gate automatic changes by scope, and give authorized maintainers an applicable revert.

## Migration plan

Record a pre-change cohort, offer scoped skill or session improvements under policy, then compare applied outcomes. Transfer eligible workers to scoped leases and confirm rotation, revocation and audit paths.
