---
id: "01M8HJAB27ZF6YJDCNFE6THAXS"
handle: E7
kind: epic
status: draft
---

# E7 Cheap workers

**Milestone** M7 · Proof

A wider worker pool and a measured local overseer can lower the cost of verified work while preserving the author, worker and runner boundaries.

| Technical spec | Scope |
| --- | --- |
| [E7.TS1 Codex, DeepSeek, and OpenCode workers](TS1-worker-adapters.md) | Worker integration and consistent lifecycle and evidence |
| [E7.TS2 Role-based routing and cost](TS2-role-routing.md) | Versioned route policy, selection diagnostics, and budget-aware execution |
| [E7.TS3 ONNX overseer and human overrides](TS3-local-overseer.md) | Local classification, feedback, and M7 proof |

M7 follows [M6](../E6-monstloop/spec.md). The [E7.TS3 gate](TS3-local-overseer.md) defines the delivery evidence. [M8](../E8-remote/spec.md) follows this milestone.

The [OpenSpec change](../../openspec/changes/m7-cheap-workers/proposal.md) carries the delivery plan. [Architecture roadmap](../../docs/architecture.md#roadmap-and-gates) · [UI design](../../docs/ui-design.md#screen-catalog)
