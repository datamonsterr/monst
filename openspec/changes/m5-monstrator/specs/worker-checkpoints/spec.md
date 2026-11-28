## ADDED Requirements

### Requirement: Checkpoint recovery and account pools
M5 SHALL satisfy the E5.TS2 acceptance criteria in `specs/E5-monstrator/TS2-worker-checkpoints.md` (`01M8HJAB27MFYC2QHPHJ3CGT87`).

#### Scenario: Persist checkpoint and decision context
- **WHEN** the E5.TS2.T1 acceptance cases are exercised
- **THEN** the results satisfy `E5.TS2.T1.AC1`, `E5.TS2.T1.AC2`

#### Scenario: Route and recover workers
- **WHEN** the E5.TS2.T2 acceptance cases are exercised
- **THEN** the results satisfy `E5.TS2.T2.AC1`, `E5.TS2.T2.AC2`
