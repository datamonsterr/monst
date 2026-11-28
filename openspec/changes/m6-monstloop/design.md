## Context

Monst needs independent verification of approved behavior and a way to resolve disputes without giving workers the hidden tests. This design follows the [architecture roadmap](../../../docs/architecture.md#roadmap-and-gates) and [UI design](../../../docs/ui-design.md#screen-catalog).

## Goals and scope

M6 delivers monstLoop v1. The canonical technical specs [E6.TS1](../../../specs/E6-monstloop/TS1-sealed-verification.md), [E6.TS2](../../../specs/E6-monstloop/TS2-loop-arbitration.md), [E6.TS3](../../../specs/E6-monstloop/TS3-loop-economics.md) define the behavior and acceptance criteria.

## Decisions

- Bind the author and worker to the same approved criterion revision and content hash. Separate sealed storage and runner access from worktree access using different OS identities and sandbox profiles.
- Use a typed loop state machine for authoring, implementing, evaluating and arbitration. Store redacted verdict projections separately from runner-only test material and guard every read.
- Use deterministic v1 overseer rules and preserve labeled human decisions with their provenance. Associate budgets with criteria and persist dispositions before enabling a new attempt.
- Use the same revision-scoped evidence for affected criteria and merge queue reevaluation. Quarantine flaky visual checks and preserve their consecutive outcomes.

## Risks and trade-offs

A correct patch can fail an overreaching test or an ambiguous criterion. Route these cases to the author or a human and retain both the approved language and redacted observed behavior.

## Migration plan

Enable MonstLoop for approved work on a measured cohort. Inspect isolation and redaction before making hidden verdicts a merge gate.
