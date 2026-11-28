## Why

Static trailers and tags can misstate what a criterion exercises. Runtime evidence gives reviewers a measured way to inspect provenance, drift, and gaps.

## What Changes

- LCOV normalization, reproducible runs, and provenance.
- Compare static and runtime evidence with explainable findings.
- Evidence dashboard, metric provenance, and the M4 gate.

## Capabilities

### New Capabilities

- `runtime-coverage` covers lCOV normalization, reproducible runs, and provenance.
- `trace-drift` covers compare static and runtime evidence with explainable findings.
- `spec-health` covers evidence dashboard, metric provenance, and the M4 gate.

### Modified Capabilities

## Impact

Extends `monst-trace`, `monst-store`, `monst-proto`, `monst-daemon` and `monst-ui` with Rust coverage ingestion, source reconciliation and evidence views. The [E4 source epic](../../../specs/E4-evidence/spec.md) (`01M8HJAB27ZWDF6AJCA0QT3XCD`) owns the acceptance criteria. Begin after the M3 gate passes.
