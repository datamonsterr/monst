---
id: "01M8HGQKDHYZSGWCNH4J3DNVW5"
handle: E2
kind: epic
status: draft
---

# E2 Trace and spec search

**Milestone** M2 · Foundation

A spec reviewer can inspect Monst’s specs and delivery history in the browser. A Claude Code task receives ranked static context from the same graph before implementation begins.

| Technical spec | Scope |
| --- | --- |
| [E2.TS1 Git and symbol tracing](TS1-git-symbol-tracing.md) | Required trailers, tree-sitter, and attributed static links |
| [E2.TS2 Spec MCP and task startup](TS2-spec-mcp.md) | Search, context, status, creation, and Claude Code integration |
| [E2.TS3 Spec viewer and gate](TS3-spec-viewer.md) | Spec tree, detail, timeline, and reviewer evidence |

M2 depends on the [M1 graph](../E1-spec-graph-core/spec.md). The gate evidence is defined in [E2.TS3](TS3-spec-viewer.md). Coverage evidence is scheduled for M4.

These files own M2 requirements. The [OpenSpec change](../../openspec/changes/m2-trace-spec-search/proposal.md) carries the delivery plan and references these criteria by handle.
