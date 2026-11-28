## Why

Monst needs independent verification of approved behavior and a way to resolve disputes without giving workers the hidden tests.

## What Changes

- Revision-bound inputs, isolated test execution, and redacted results.
- Rule-based disposition, capped attempts, and actionable escalations.
- Redacted run history and measured cost per verified criterion.

## Capabilities

### New Capabilities

- `sealed-verification` covers revision-bound inputs, isolated test execution, and redacted results.
- `loop-arbitration` covers rule-based disposition, capped attempts, and actionable escalations.
- `loop-economics` covers redacted run history and measured cost per verified criterion.

### Modified Capabilities

## Impact

Adds the author, worker and runner flow in `monst-loop`, daemon review and evidence APIs, and Monstrator merge-queue integration. The [E6 source epic](../../../specs/E6-monstloop/spec.md) (`01M8HJAB27RXCJ41M2ZWBMGP65`) owns the acceptance criteria. Begin after the M5 gate passes.
