---
id: "01M8HJAB2758NMFNP9CTQ53VA0"
handle: E6.TS2
kind: tech
parent_id: "01M8HJAB27RXCJ41M2ZWBMGP65"
status: draft
---

# E6.TS2 Overseer, retries, and human decisions

## E6.TS2.T1 Classify disputed outcomes and enforce limits

**ID** `01M8HJAB275XB0JPCXQ2XQG9YR`

### E6.TS2.T1.AC1 Route retry from a redacted observation

**ID** `01M8HJAB2797CGWGW15FDP8K2S`

The rule-based overseer can route a code miss to the worker, an overreaching test to the author, or ambiguity to a human. The worker retry carries the criterion and observed behavior through the redacted projection.

### E6.TS2.T1.AC2 Stop at a configured budget

**ID** `01M8HJAB27NF2Y8V9X1GT65ETH`

Each criterion starts with a default cap of six iterations and a configurable token budget informed by prior runs. Crossing a cap parks the run with the reason, current revision and an authorized decision path.

## E6.TS2.T2 Review an escalation against its revision

**ID** `01M8HJAB27BRX3VCJZVSNR2016`

### E6.TS2.T2.AC1 Record a reasoned disposition

**ID** `01M8HJAB27R06GFQFZY3QBFGM9`

An authorized reviewer sees the approved language, alternative readings, redacted observations, prior decisions and caps before deciding retry, regeneration, clarification, or stop. A stale or already decided review returns current state and preserves a drafted reason.

### E6.TS2.T2.AC2 Keep decisions, verification, and training labels attributable

**ID** `01M8HJAB27MVR6AH9PVY9W7WSR`

The decision stores actor, reason, criterion revision and run. Overrides retain the original automated disposition and generate a labeled record. Retrying or overriding leaves verification pending until the applicable checks pass.
