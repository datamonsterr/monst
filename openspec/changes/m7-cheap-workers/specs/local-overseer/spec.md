## ADDED Requirements

### Requirement: ONNX overseer and human overrides
M7 SHALL satisfy the E7.TS3 acceptance criteria in `specs/E7-cheap-workers/TS3-local-overseer.md` (`01M8HJAB273R22G9BWAPFE1DQD`).

#### Scenario: Evaluate a local classifier with labeled disputes
- **WHEN** the E7.TS3.T1 acceptance cases are exercised
- **THEN** the results satisfy `E7.TS3.T1.AC1`, `E7.TS3.T1.AC2`

#### Scenario: Reduce worker cost and keep override rate below 10%
- **WHEN** the E7.TS3.T2 acceptance cases are exercised
- **THEN** the results satisfy `E7.TS3.T2.AC1`
