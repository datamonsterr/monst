## ADDED Requirements

### Requirement: Static spec trace
M2 SHALL satisfy the canonical tracing criteria in `specs/E2-trace-spec-search/TS1-git-symbol-tracing.md` (`01M8HGQKDH06HPQ0MS1ZJQ571D`).

#### Scenario: Check Git delivery trailers
- **WHEN** the hook and delivery range are tested
- **THEN** the results satisfy E2.TS1.T1.AC1 through E2.TS1.T1.AC2

#### Scenario: Query indexed symbols and attributed links
- **WHEN** symbol and link ingestion are exercised
- **THEN** the results satisfy E2.TS1.T2.AC1 through E2.TS1.T2.AC2 and E2.TS1.T3.AC1 through E2.TS1.T3.AC2
