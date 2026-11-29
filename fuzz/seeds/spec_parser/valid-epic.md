---
id: "01M8HGQKDHVPDDMDDBX224BJ9Q"
handle: E1
kind: epic
status: draft
---

# E1 Spec graph core

**Milestone** M1 · Foundation

Monst can read, create, and query its own specs as a graph. The authored Markdown and the searchable index share the same stable node identities.

| Technical spec | Scope |
| --- | --- |
| [E1.TS1 Markdown and graph model](TS1-markdown-graph.md) | Stable IDs, human handles, parsing, and hierarchy validation |
| [E1.TS2 SQLite graph index](TS2-sqlite-index.md) | Repeatable import, persistence, and FTS5 search |
| [E1.TS3 Spec commands and gate](TS3-spec-commands.md) | The CLI, live Monst specs, and parser fuzzing |

M1 begins after the [M0 bootstrap gate](../../openspec/specs/bootstrap/spec.md). The gate evidence is defined in [E1.TS3](TS3-spec-commands.md). [M2](../E2-trace-spec-search/spec.md) consumes this graph.

These files own M1 requirements. The [OpenSpec change](../../openspec/changes/m1-graph-core/proposal.md) carries the delivery plan and references these criteria by handle.
