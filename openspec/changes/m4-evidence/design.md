## Context

Static trailers and tags can misstate what a criterion exercises. Runtime evidence gives reviewers a measured way to inspect provenance, drift, and gaps. This design follows the [architecture roadmap](../../../docs/architecture.md#roadmap-and-gates) and [UI design](../../../docs/ui-design.md#screen-catalog).

## Goals and scope

M4 delivers coverage and evidence. The canonical technical specs [E4.TS1](../../../specs/E4-evidence/TS1-runtime-coverage.md), [E4.TS2](../../../specs/E4-evidence/TS2-trace-drift.md), [E4.TS3](../../../specs/E4-evidence/TS3-spec-health.md) define the behavior and acceptance criteria.

## Decisions

- Normalize Rust coverage to LCOV with a run identity, commit and tested criterion. Keep ingestion and Git or file reads off the async executor and publish a complete evidence snapshot after validation.
- Resolve covered paths and ranges against the recorded commit and symbol index. Keep static links and coverage observations as separate attributed records so drift can explain both sides.
- Compute recall over distinct coverage-proven files within the same subject and commit as the static set. Return the numerator, denominator, and scope alongside the value so reviewers can reproduce the gate.
- Read evidence through typed, permission-checked queries. Render metrics, findings, links, and historical snapshots through the same revision and commit filters.

## Risks and trade-offs

Comparing mismatched commits or interpreting missing runs as zero can distort results. Reject mismatched inputs or report the metric as unavailable and retain the last validated snapshot.

## Migration plan

Add evidence records beside the M2 static index, then replay a known Rust run against Monst before enabling any gate using the evidence.
