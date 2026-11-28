---
id: "01M8HJAB27MFYC2QHPHJ3CGT87"
handle: E5.TS2
kind: tech
parent_id: "01M8HJAB27RHVGJ3G9YAXZ3VTT"
status: draft
---

# E5.TS2 Checkpoint recovery and account pools

## E5.TS2.T1 Persist checkpoint and decision context

**ID** `01M8HJAB27B0J2TMZXA138CM4H`

### E5.TS2.T1.AC1 Capture a usable checkpoint snapshot

**ID** `01M8HJAB27AD5F66RTR5W5WKRW`

An emitted plan step records criterion IDs, its claimed result and the snapshot commit. Missing links or absent plan data remain explicit and a partially persisted update cannot become the durable resume point.

### E5.TS2.T1.AC2 Share decisions across workers

**ID** `01M8HJAB27S0C9Q3AJYB0VXNVZ`

A worker can record a shared interface or utility decision through `decision.record`. The ledger links authorized readers to scope, task and applicable ADR, and resumed workers receive the relevant prior context.

## E5.TS2.T2 Route and recover workers

**ID** `01M8HJAB27PBDXFKK149Q48BG7`

### E5.TS2.T2.AC1 Track account eligibility safely

**ID** `01M8HJAB27STANQR5Q544KNAG8`

An authorized manager can configure account availability and project eligibility. Eligible views expose a sanitized account alias, rate-limit state and usage without exposing authentication material.

### E5.TS2.T2.AC2 Resume from an eligible account

**ID** `01M8HJAB2740ZZ8320B8ZZ0FS7`

When a worker is rate-limited, an eligible replacement resumes from the last successful snapshot with its approved context. A missing checkpoint, policy change or exhausted routes returns a concrete recovery state and preserves the evidence.
