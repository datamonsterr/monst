---
id: "01M8HJAB27MRKA3P2GJX9A6245"
handle: E5.TS1
kind: tech
parent_id: "01M8HJAB27RHVGJ3G9YAXZ3VTT"
status: draft
---

# E5.TS1 Worktree scheduling and Claude execution

## E5.TS1.T1 Schedule approved work into worktrees

**ID** `01M8HJAB278ACJV6XMX2ZMZZXC`

### E5.TS1.T1.AC1 Respect dependencies and conflicts

**ID** `01M8HJAB279H8706CGVS0QMHCK`

The scheduler starts eligible approved tasks only after required dependencies. Independent tasks can run in distinct worktrees. Traced-file overlaps serialize or share an eligible worker, with the conflict visible as a different reason from dependency waiting.

### E5.TS1.T1.AC2 Pass traced context into Claude sessions

**ID** `01M8HJAB27NQJ1ZQE59Z0T8X59`

The Claude adapter starts against the assigned worktree and approved revision with ranked spec context, linked ADRs, and applicable permissions. Start failures preserve entity IDs and present the actual reason to authorized operators.

## E5.TS1.T2 Queue completed work for integration

**ID** `01M8HJAB27W7EJZSHEGWP4F2KH`

### E5.TS1.T2.AC1 Revalidate at integration time

**ID** `01M8HJAB27Y47QHX8Q6RMF9DCK`

A completed worktree enters a merge queue and rebases against the target. A conflict or failed applicable check parks the item with a reason. Once M6 verification is available, rerun linked hidden tests before merge.

### E5.TS1.T2.AC2 Reconcile session controls

**ID** `01M8HJAB27510ES03M2BDWW4KC`

An authorized operator can start, pause and resume a session. Retried requests reconcile by identity and state across a connection loss. A pending pause is visible until confirmed.
