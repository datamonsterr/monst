## Why

Reviewers need a way to turn an idea into an approved revision whose scope and dependencies can be tracked. M3 puts the existing spec graph to work in MonstIn and MonstRA.

## What Changes

- Structured interviews, collaborative critique, and testable state and error paths.
- Revision-bound reviews and stable history across structural edits.
- Milestone gates, validated planning edges, and reviewed changes to scope.

## Capabilities

### New Capabilities

- `monstin-intake` covers structured interviews, collaborative critique, and testable state and error paths.
- `spec-revisions` covers revision-bound reviews and stable history across structural edits.
- `monstra-planning` covers milestone gates, validated planning edges, and reviewed changes to scope.

### Modified Capabilities

## Impact

Extends `monst-proto`, `monst-domain`, `monst-store`, `monst-daemon`, `monst-ui`, and `monst-ui-graph`, and introduces the MonstRA planning integration. The [E3 source epic](../../../specs/E3-spec-authoring-planning/spec.md) (`01M8HJAB2788FAQYPZHM6TD3YE`) owns the acceptance criteria. Begin after the M2 gate passes.
