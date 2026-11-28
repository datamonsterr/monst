## ADDED Requirements

### Requirement: Canonical Markdown graph
M1 SHALL satisfy the canonical Markdown and graph criteria in `specs/E1-spec-graph-core/TS1-markdown-graph.md` (`01M8HGQKDHAFF4W7TEC2R1SDW1`).

#### Scenario: Import and validate authored nodes
- **WHEN** the repository source and graph validation cases are run
- **THEN** the results satisfy E1.TS1.T1.AC1 through E1.TS1.T1.AC3 and E1.TS1.T2.AC1 through E1.TS1.T2.AC2

### Requirement: Rebuildable SQLite index
M1 SHALL satisfy the canonical persistence and search criteria in `specs/E1-spec-graph-core/TS2-sqlite-index.md` (`01M8HGQKDHF7XCKEDECY882JY0`).

#### Scenario: Refresh and search a project graph
- **WHEN** the persistence, refresh, and search cases are run
- **THEN** the results satisfy E1.TS2.T1.AC1 through E1.TS2.T1.AC3 and E1.TS2.T2.AC1 through E1.TS2.T2.AC2
