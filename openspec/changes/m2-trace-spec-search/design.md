## Context

M2 builds on the M1 graph and shared spec operations. It layers in static Git and symbol evidence, a local MCP interface, and a browser viewer for Monst’s own delivery workflow. See the [M2 epic](../../../specs/E2-trace-spec-search/spec.md).

## Goals and scope

Trace Monst work by spec, give Claude Code predictable task context, and let a reviewer navigate the same graph in a browser. M3 adds authoring and approvals in the UI. M4 adds coverage evidence and drift detection.

## Decisions

- Use the same spec trailer validator from the project’s `commit-msg` hook and the delivery-range check. Index actual Git trailer blocks and resolve handles into stable ULIDs. Record the enforcement boundary so the gate can be rerun.
- Use tree-sitter for Rust declarations and associated comments, with a language adapter boundary for later grammars. Normalize repository-relative paths at the edge, retain static provenance, and reconcile changed symbols and tags atomically.
- Put the four MCP tools over the project spec and trace operations. Sort context by static source strength and path, including both provenances when a path has multiple sources. Drive the required call from the Claude Code task startup workflow and log its outcome per task.
- Serve a Dioxus read-only viewer from `monstd` with typed data from `monst-proto`. Identify viewer routes by ULID so a handle edit preserves selection. Reuse the current graph and trace store for the tree, detail, and timeline.

## Risks and trade-offs

- Local Git hooks can be bypassed. Verify every commit in the governed range using the same validator and keep the exact range with the release evidence.
- Static attribution can be incomplete. Keep unresolved inputs and empty trace results visible and label the source of each displayed link.
- MCP availability affects startup. Report a typed error and stop the task at the startup boundary so a retry can recover.
- UI review and browser automation provide distinct evidence. Record a reviewer’s run against Monst’s real delivery history alongside the reproducible Playwright check.

## Migration plan

Apply the trace schema after M1, record the Git activation boundary, and document hook installation, MCP activation and daemon startup. Rebuild static trace records from Git and repository source after an interrupted index operation.
