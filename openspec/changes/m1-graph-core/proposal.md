## Why

Monst needs stable spec identities and a searchable graph before it can attach code, evidence, or agent work. Indexing Monst’s own hand-written specs provides the first end-to-end test of that foundation.

## What Changes

- Define typed graph nodes and parse repository Markdown into their hierarchy.
- Persist a rebuildable SQLite graph and FTS5 index.
- Provide `monst spec new`, `list`, `show`, and `search` and exercise them on the Monst checkout.
- Fuzz the production parser with valid and malformed spec documents.

## Capabilities

### New Capabilities

- `spec-graph-core` covers the Markdown source, typed graph and rebuildable index.
- `spec-cli` covers the authoring and query commands and the M1 gate.

### Modified Capabilities

## Impact

This change introduces product logic in `monst-proto`, `monst-domain`, `monst-store`, and `monst-cli`. The [M1 epic](../../../specs/E1-spec-graph-core/spec.md) (`01M8HGQKDHVPDDMDDBX224BJ9Q`) owns its acceptance criteria. M2 consumes this graph and the shared spec operations.
