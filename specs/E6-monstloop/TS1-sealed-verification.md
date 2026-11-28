---
id: "01M8HJAB272F9AH9YBR59MYR6H"
handle: E6.TS1
kind: tech
parent_id: "01M8HJAB27RXCJ41M2ZWBMGP65"
status: draft
---

# E6.TS1 Independent author, worker, and runner

## E6.TS1.T1 Separate author and worker context

**ID** `01M8HJAB27CK7XZFYWCB9QB7ME`

### E6.TS1.T1.AC1 Share the approved criterion

**ID** `01M8HJAB27PQRG5WSYH26SK94T`

A strong-model test author and blind worker work from the same approved criterion and content hash. The worker receives ranked files, ADRs, the shared-module index and decisions ledger. The author seals tests with the criterion revision.

### E6.TS1.T1.AC2 Enforce the runner boundary

**ID** `01M8HJAB27JEPZEQ5XZYM7CNP3`

A worker runs under a separate OS identity and sandbox and cannot read or modify the runner's sealed mount. The runner receives the submitted worktree and sealed test for that revision. Worker context, logs and client projections omit hidden source, paths, assertions and expected values.

### E6.TS1.T1.AC3 Verify sandbox configuration on supported hosts

**ID** `01M8HJAB2780Z193XNRBGZMQGN`

The Linux runner and worker use distinct sandbox access with bubblewrap. Deployment verification checks the worker egress allowlist and runner-only mounted test data. Where a planned macOS sandbox adapter is enabled, it must satisfy the same isolation checks.

## E6.TS1.T2 Evaluate changes and preserve trustworthy evidence

**ID** `01M8HJAB27PZ5R4M4HCK4MBVB7`

### E6.TS1.T2.AC1 Check affected revisions before merging

**ID** `01M8HJAB275FD5S7VTKVDHN3S1`

A patch runs linked hidden checks for affected criteria. The merge queue reevaluates applicable checks after rebase. A changed criterion hash marks prior tests and verdicts stale and queues regeneration. Passing evidence records the evaluated revision and coverage provenance.

### E6.TS1.T2.AC2 Handle visual checks and flake

**ID** `01M8HJAB27F57QYW9MN2YKH1QM`

A Playwright visual check requires two consecutive passes against the linked design reference when available. Alternating or quarantined results remain visible with the reason and do not verify the criterion.

### E6.TS1.T2.AC3 Record post-merge improvement signals

**ID** `01M8HJAB27VKCEF71E9FR23CQ6`

After merge, report observed duplication and new-helper counts against the merged spec. Preserve commit, scope and source so comparisons across 50 or more merged specs can be reproduced.
