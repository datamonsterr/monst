---
id: "01M8HJAB27WHBSVAW8GX8R6W6V"
handle: E11.TS2
kind: tech
parent_id: "01M8HJAB2715V15QM45WBAC3Z8"
status: draft
---

# E11.TS2 Infrastructure plan review and apply

## E11.TS2.T1 Review the exact infrastructure plan

**ID** `01M8HJAB27FPGW35E43GB823YK`

### E11.TS2.T1.AC1 Show target, baseline and full change set

**ID** `01M8HJAB27TJG7J1NM2Q9ZQ1MP`

The plan view shows environment, plan identity, source revision, generation time and full additions, changes and removals with linked NFRs. Authorized reviewers see environment and removals before the handset decision.

### E11.TS2.T1.AC2 Revalidate signed-in approval before applying

**ID** `01M8HJAB27857XTWJ04S8VYG76`

An authorized approval binds the exact plan and target. Apply revalidates current scope, baseline and plan identity at the owning daemon. A changed plan requires a fresh approval. A disconnected client reconciles the original request before retry.

## E11.TS2.T2 Record the apply outcome and recovery

**ID** `01M8HJAB27Y0BWAMZP7T5PDX9Z`

### E11.TS2.T2.AC1 Link operation status and audit evidence

**ID** `01M8HJAB274YM4YVYMPKCGS67W`

A running job exposes authorized progress and an audit link. A failed or partial apply shows the last known completed step, latest environment state when available and the next authorized action.

### E11.TS2.T2.AC2 Preserve the review trail

**ID** `01M8HJAB27ENE1TFZ9PF2SQS03`

Changes requested, approvals and apply outcomes retain actor, plan and target. A stale plan stays available as historical evidence, and an unauthorized apply does not change the target.
