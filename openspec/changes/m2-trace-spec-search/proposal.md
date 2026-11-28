## Why

Workers and reviewers need to see the code and history that belong to a spec. M2 makes Monst’s own delivery work the first consumer of its trace index, MCP interface, and browser viewer.

## What Changes

- Enforce `Spec` commit trailers in Monst’s delivery workflow and resolve trailers and symbol tags into trace links.
- Index source symbols with tree-sitter and expose spec operations and ranked context through MCP.
- Serve a read-only spec tree, detail, and timeline from `monstd`.
- Start each Claude Code task with `spec.context` and capture a viewer-based review of a Monst spec.

## Capabilities

### New Capabilities

- `spec-tracing` covers commit trailers, symbol indexing, and static links.
- `spec-mcp` covers shared spec operations and Claude Code task startup.
- `spec-viewer` covers read-only browser review and the M2 gate.

### Modified Capabilities

## Impact

This change depends on the M1 graph and extends the daemon, trace adapter, MCP server, web UI, Git workflow, and Claude Code task startup. The [M2 epic](../../../specs/E2-trace-spec-search/spec.md) (`01M8HGQKDHYZSGWCNH4J3DNVW5`) owns its acceptance criteria.
