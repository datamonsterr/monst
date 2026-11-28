## Context

A wider worker pool and a measured local overseer can lower the cost of verified work while preserving the author, worker and runner boundaries. This design follows the [architecture roadmap](../../../docs/architecture.md#roadmap-and-gates) and [UI design](../../../docs/ui-design.md#screen-catalog).

## Goals and scope

M7 delivers cheap workers. The canonical technical specs [E7.TS1](../../../specs/E7-cheap-workers/TS1-worker-adapters.md), [E7.TS2](../../../specs/E7-cheap-workers/TS2-role-routing.md), [E7.TS3](../../../specs/E7-cheap-workers/TS3-local-overseer.md) define the behavior and acceptance criteria.

## Decisions

- Use the same worker contract for Codex, DeepSeek and OpenCode routes and keep provider-specific launch and error handling behind adapters.
- Version ordered role routes and evaluate project policy, account eligibility and budgets at selection time. Store the applied policy reference with each run.
- Use ONNX through `ort` for local inference over allowed observations. Preserve the training set lineage, model version and human correction labels. Send uncertain cases to existing arbitration.
- Compare successive worker cohorts and overseer answers at consistent revision and policy scope. Keep sample size and denominators visible to avoid treating small or pending cohorts as success.

## Risks and trade-offs

A cheaper route or confident classifier can mask regressions. Preserve prior routes and human arbitration, and identify route and classifier versions in cohort evidence.

## Migration plan

Add routes and classifier under project policy, compare on verified work with the M6 cohort or a documented comparable cohort, and capture the M7 gate before expanding defaults.
