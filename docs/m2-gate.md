# M2 trace and spec search gate

Verification ran on November 29, 2026 (Asia/Ho_Chi_Minh) against the Monst
implementation at `5a6cabc775771fabde5139545202911aa385bc4d`. The M2 gate
remains open pending live Claude Code task-start evidence.

## Workspace checks and integration

`./scripts/ci.sh` exited successfully. All 23 workspace tests passed. The four
domain tests covered 216 of 216 instrumented lines. Dependency boundaries,
advisories, licenses, dependency versions, unused dependencies, the two
frozen M0 semver baselines, and SQLx query metadata passed.

The [E2 integration check](../tests/e2/check.py) passed in Chromium against a
temporary repository using the built `monst` and `monstd` binaries. It
installed the project Git hook and exercised accepted and rejected commits,
negotiated MCP stdio and all four tools, compared search and status against
the CLI, verified deterministic trace ranking, and checked that invalid
draft operations preserved Markdown.

The Chromium run covered tree, graph and list navigation, stable detail
URLs, direct reload, authored text, trace attribution, timeline anchors and
timestamps, empty and unknown states, and keyboard search. It verified that the
desktop stays dark with a system light preference and that the 390 × 844 handset
uses the bottom navigation. The project sheet exposed the selected tree branch.
Close and Escape restored focus to Menu. Markdown hashes and Git status matched
before and after the browser run.

## Delivery range

`monstd trace verify-range` passed for all four reachable delivery commits:

```text
471e347feb365375b87a707fc3c8bb25dfd9ef53..5a6cabc775771fabde5139545202911aa385bc4d
```

The Rust integration test also checked a temporary history with a side
branch and a merge and confirmed that the same validator identified both
invalid commits created outside the hook. The production trailer validator's
AddressSanitizer fuzz target completed 500 runs without a crash or sanitizer
finding. It used valid, malformed and body-only Git trailer seeds.

## Browser review

The coordinating agent reviewed the browser UI on November 29, 2026,
at `550b515f55f84af6927e5e01cda4efa7ce558fba`, opening `E2.TS1.T2` and
its populated timeline on desktop and handset. Based on that review, the
implementation now follows E1's numeric handle order and presents a single
heading for the Specs dashboard.

The implementation revision above was then checked in Chromium at 1440 ×
900 and 390 × 844. The reviewer opened Monst, followed the tree through
`E2` and `E2.TS1` to the `E2.TS1.T2` overview, inspected
`crates/monst-trace/src/index.rs` with its **Commit trailer** attribution,
and opened the timeline. The latest entry displayed attributed commit
`3c398bcbed8c0d0d2e2b2b32b0a0924bcbb58e80` with its committer timestamp. The route
was `/projects/local/specs/01M8HGQKDHRHXB1NXH05G28TP0/timeline`. Browsing
left spec Markdown and its Git status unchanged.

## Claude Code task startup

The integration check replayed two task starts in a single Claude session
through the project's hook. It verified that repository tools stayed blocked
after an unsuccessful context call or a context response for a different
task. A successful matching response unlocked repository tools and recorded
that task's context call.

The live Claude Code launch for `E2.TS2.T3` returned a weekly usage-limit
error before the MCP call. The hook registered the task as pending. No
live successful `spec.context` event or second resumed task is recorded
for that run. The live two-task dogfood criterion and the aggregate M2 gate
therefore remain open. [Claude task launch and audit instructions](spec-viewer.md)
