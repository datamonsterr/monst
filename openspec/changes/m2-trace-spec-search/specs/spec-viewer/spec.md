## ADDED Requirements

### Requirement: Read-only spec viewer and M2 evidence
M2 SHALL satisfy the canonical viewer and milestone criteria in `specs/E2-trace-spec-search/TS3-spec-viewer.md` (`01M8HGQKDHTB2KDSNJVQ1ZNCMR`).

#### Scenario: Browse a spec and its trace timeline
- **WHEN** the browser viewer is exercised against an indexed project
- **THEN** the results satisfy E2.TS3.T1.AC1 through E2.TS3.T1.AC2 and E2.TS3.T2.AC1 through E2.TS3.T2.AC2

#### Scenario: Pass the M2 milestone gate
- **WHEN** Monst’s real delivery run and browser review are recorded
- **THEN** the evidence satisfies E2.TS3.T3.AC1 through E2.TS3.T3.AC2
