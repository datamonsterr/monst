---
id: "01M8HJAB27G0TSRJH589ZAA7XF"
handle: E4.TS2
kind: tech
parent_id: "01M8HJAB27ZWDF6AJCA0QT3XCD"
status: draft
---

# E4.TS2 Drift and orphan findings

## E4.TS2.T1 Reconcile the observable graph

**ID** `01M8HJAB27PHX17VC04MVM2862`

### E4.TS2.T1.AC1 Detect disagreements with provenance

**ID** `01M8HJAB27F067W7S567J4DD01`

On comparable inputs, contradictory or missing trace links produce a finding with the affected spec or symbol, source rows and last observed commit. A refresh that resolves the disagreement updates the finding without losing prior observations.

### E4.TS2.T1.AC2 Report unlinked symbols

**ID** `01M8HJAB273TNK78JMP648NSQX`

An indexed symbol without a spec link appears as an orphan with file, symbol and commit. An unavailable index or coverage import is distinguishable from an empty findings set.

## E4.TS2.T2 Inspect actionable findings

**ID** `01M8HJAB276VX40KZG8HXG86E8`

### E4.TS2.T2.AC1 Show both sides and gate context

**ID** `01M8HJAB27G8YAC8TTRM1KEHG8`

An authorized reviewer can filter drift and orphans, compare the relevant rows, open their file or run, and see whether a reported finding blocks the configured gate.

### E4.TS2.T2.AC2 Keep refresh and resolution attributable

**ID** `01M8HJAB27RFEGQDP3XCWR4MZS`

A permitted refresh or supported disposition records who or what changed the finding and preserves the previous evidence if the refresh fails.
