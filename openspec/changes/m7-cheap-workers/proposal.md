## Why

A wider worker pool and a measured local overseer can lower the cost of verified work while preserving the author, worker and runner boundaries.

## What Changes

- Worker integration and consistent lifecycle and evidence.
- Versioned route policy, selection diagnostics, and budget-aware execution.
- Local classification, feedback, and M7 proof.

## Capabilities

### New Capabilities

- `worker-adapters` covers worker integration and consistent lifecycle and evidence.
- `role-routing` covers versioned route policy, selection diagnostics, and budget-aware execution.
- `local-overseer` covers local classification, feedback, and M7 proof.

### Modified Capabilities

## Impact

Extends `monst-harness`, `monst-orchestrator`, `monst-loop` and routing and metrics views with Codex, DeepSeek and OpenCode worker support and local ONNX classification. The [E7 source epic](../../../specs/E7-cheap-workers/spec.md) (`01M8HJAB27ZF6YJDCNFE6THAXS`) owns the acceptance criteria. Begin after the M6 gate passes.
