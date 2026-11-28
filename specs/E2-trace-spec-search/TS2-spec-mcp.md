---
id: "01M8HGQKDH53KAMJ9H44JBY6VM"
handle: E2.TS2
kind: tech
parent_id: "01M8HGQKDHYZSGWCNH4J3DNVW5"
status: draft
---

# E2.TS2 Spec MCP and task startup

## E2.TS2.T1 Publish spec tools

**ID** `01M8HGQKDHC0V3B9K5T7DVBCSE`

### E2.TS2.T1.AC1 Expose the four MCP contracts

**ID** `01M8HGQKDHMZD9PQY15E6WHHP8`

A local MCP client can initialize the server and discover `spec.search`, `spec.context`, `spec.status`, and `spec.create`. Each tool has a documented typed input and output. Invalid input and unresolved IDs yield actionable errors. An empty search or link set is a successful empty result.

### E2.TS2.T1.AC2 Share spec queries with the CLI

**ID** `01M8HGQKDH55CTJF9NCCMMV5XK`

`spec.search` returns FTS results from the M1 project index, with node identities and source locations. `spec.status` resolves a node by ULID or handle and returns its current status and child statuses. On the same checkout and query, shared identities and statuses agree with the CLI.

### E2.TS2.T1.AC3 Create through the Markdown authoring operation

**ID** `01M8HGQKDHHSBBBQ2J00CYC7A4`

`spec.create` creates a draft in the active project through the M1 Markdown writer and returns the ULID, handle, and path. The result round-trips through CLI and MCP queries. Duplicate handles, invalid parents, and paths outside the active project fail while preserving existing source.

## E2.TS2.T2 Return ranked context

**ID** `01M8HGQKDHAY34MVZQM1676PGC`

### E2.TS2.T2.AC1 Return task text and attributed files

**ID** `01M8HGQKDH8JP18849WSPDQN9X`

For a valid task handle or ULID, `spec.context` returns its criterion text and linked repository-relative files with provenance. For fixtures with both sources, trailer-linked files rank ahead of tag-only files, and equal-ranked paths have deterministic ordering. A file with multiple sources appears once with all sources listed.

### E2.TS2.T2.AC2 Handle a task with no trace

**ID** `01M8HGQKDHAH1Q852M4BGWYAVK`

For a task without links, `spec.context` returns the task identity and criteria, an empty file list, and an indicator that static links are absent. A request for an invalid task reports an error, and the tool confines file references to the active repository.

## E2.TS2.T3 Start Claude Code tasks from context

**ID** `01M8HGQKDHNVH2VV7WCBD9NYHB`

### E2.TS2.T3.AC1 Bind each task launch to its spec

**ID** `01M8HGQKDHKBWKE8W2VDDESQ8P`

The documented Monst delivery workflow supplies the task handle to Claude Code and causes its first repo-context action for each task to be a successful `spec.context` call for that task, including tasks resumed in an existing session. If MCP or task resolution fails, startup stops with a diagnostic and can be retried.

### E2.TS2.T3.AC2 Collect task-start evidence

**ID** `01M8HGQKDHBX8QC9WWNDS8RR3X`

The M2 gate record lists the Claude Code tasks in its dogfood run and, for each, shows the task handle and corresponding successful `spec.context` call before implementation. Include separate tasks started in one session to exercise the per-task rule.
