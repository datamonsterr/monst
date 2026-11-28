## Context

Reviewers need a way to turn an idea into an approved revision whose scope and dependencies can be tracked. M3 puts the existing spec graph to work in MonstIn and MonstRA. This design follows the [architecture roadmap](../../../docs/architecture.md#roadmap-and-gates) and [UI design](../../../docs/ui-design.md#screen-catalog).

## Goals and scope

M3 delivers spec authoring and planning. The canonical technical specs [E3.TS1](../../../specs/E3-spec-authoring-planning/TS1-monstin-intake.md), [E3.TS2](../../../specs/E3-spec-authoring-planning/TS2-spec-revisions.md), [E3.TS3](../../../specs/E3-spec-authoring-planning/TS3-monstra-planning.md) define the behavior and acceptance criteria.

## Decisions

- Persist interview answers, critic findings, and deferrals against a draft identifier. Store state/event outcomes with criterion IDs. Keeping those outcomes structured lets the daemon evaluate completeness consistently across editor and review views.
- Keep authored Markdown in Git. Store revision hashes and review decisions in SQLite and record lineage edges between stable IDs with their originating commit. Review writes revalidate the base revision and required outcomes inside the update.
- Keep MonstRA task dependencies separate from lineage. Store milestone assignments, typed dependency edges, and deferral proposals. Apply accepted membership changes with their decision history in one transaction.
- Use the shared Dioxus API types and accessible list fallback for dependency views. Persist drafts where policy permits and reconcile a pending decision by request identity on reconnect.

## Risks and trade-offs

A concurrent edit or scope change can invalidate a review. Preserve the draft and return the current revision or membership for comparison before a fresh decision.

## Migration plan

Index existing Markdown before creating review metadata. Keep historical decisions and Git revisions readable and verify M4 in the authored planning flow.
