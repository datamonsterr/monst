## ADDED Requirements

### Requirement: Local spec MCP operations
M2 SHALL satisfy the canonical MCP contracts in `specs/E2-trace-spec-search/TS2-spec-mcp.md` (`01M8HGQKDH53KAMJ9H44JBY6VM`).

#### Scenario: Call spec tools and inspect task context
- **WHEN** a local MCP client discovers and exercises the spec tools
- **THEN** the results satisfy E2.TS2.T1.AC1 through E2.TS2.T1.AC3 and E2.TS2.T2.AC1 through E2.TS2.T2.AC2

### Requirement: Claude Code task startup
M2 SHALL bind task startup to the canonical workflow in `specs/E2-trace-spec-search/TS2-spec-mcp.md` (`01M8HGQKDH53KAMJ9H44JBY6VM`).

#### Scenario: Start and record multiple tasks
- **WHEN** the Claude Code delivery workflow runs its dogfood tasks
- **THEN** the results satisfy E2.TS2.T3.AC1 through E2.TS2.T3.AC2
