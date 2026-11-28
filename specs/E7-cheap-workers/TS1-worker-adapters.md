---
id: "01M8HJAB27HV1BJ237XV7KN9YG"
handle: E7.TS1
kind: tech
parent_id: "01M8HJAB27ZF6YJDCNFE6THAXS"
status: draft
---

# E7.TS1 Codex, DeepSeek, and OpenCode workers

## E7.TS1.T1 Run with multiple worker adapters

**ID** `01M8HJAB27ZQV6QFJKJE0322ZP`

### E7.TS1.T1.AC1 Execute a common approved task

**ID** `01M8HJAB27RVS3RZ8Q0K9YRW35`

Codex, DeepSeek and OpenCode worker routes each demonstrate approved context, scoped worktree execution, output and usage reporting, and a recorded session outcome under the same worker contract.

### E7.TS1.T1.AC2 Handle unavailable capabilities

**ID** `01M8HJAB27Q21RPY2A3DEWAQFS`

A denied, unsupported or rate-limited route reports the affected capability and recovery, and preserves its run state. Where a route supports recovery, it uses the durable checkpoint and project eligibility rules.
