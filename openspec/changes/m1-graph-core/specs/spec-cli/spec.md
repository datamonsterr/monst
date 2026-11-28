## ADDED Requirements

### Requirement: Spec CLI and M1 evidence
M1 SHALL satisfy the canonical command and milestone criteria in `specs/E1-spec-graph-core/TS3-spec-commands.md` (`01M8HGQKDHE2DBC54EZJMPFWRV`).

#### Scenario: Exercise the CLI
- **WHEN** spec creation, listing, detail, and search are exercised
- **THEN** the results satisfy E1.TS3.T1.AC1 through E1.TS3.T1.AC3

#### Scenario: Pass the M1 milestone gate
- **WHEN** the parser fuzz run and real-checkout exercise are recorded
- **THEN** the evidence satisfies E1.TS3.T2.AC1 through E1.TS3.T2.AC2 and E1.TS3.T3.AC1 through E1.TS3.T3.AC2
