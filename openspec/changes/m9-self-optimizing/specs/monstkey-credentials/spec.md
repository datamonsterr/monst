## ADDED Requirements

### Requirement: MonstKey credentials, permissions, and audit
M9 SHALL satisfy the E9.TS3 acceptance criteria in `specs/E9-self-optimizing/TS3-monstkey-credentials.md` (`01M8HJAB279VH2K06Z8Y2H6C94`).

#### Scenario: Broker scoped worker credentials
- **WHEN** the E9.TS3.T1 acceptance cases are exercised
- **THEN** the results satisfy `E9.TS3.T1.AC1`, `E9.TS3.T1.AC2`

#### Scenario: Enforce permission profiles and audit decisions
- **WHEN** the E9.TS3.T2 acceptance cases are exercised
- **THEN** the results satisfy `E9.TS3.T2.AC1`, `E9.TS3.T2.AC2`
