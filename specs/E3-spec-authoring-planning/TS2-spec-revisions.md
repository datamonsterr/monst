---
id: "01M8HJAB27YP9S1ESH38K41PTQ"
handle: E3.TS2
kind: tech
parent_id: "01M8HJAB2788FAQYPZHM6TD3YE"
status: draft
---

# E3.TS2 Spec editing, approval, and lineage

## E3.TS2.T1 Edit and review a revision

**ID** `01M8HJAB279C0FGXMV759A1PFK`

### E3.TS2.T1.AC1 Edit against a known base

**ID** `01M8HJAB27YE46T6F3BQR9J0JR`

An authorized editor can edit Markdown and preview the resulting structure, inspect affected criterion references, and submit a draft bound to its base revision. Stale or invalid submissions preserve edits and show a current comparison or recovery.

### E3.TS2.T1.AC2 Approve a specific revision

**ID** `01M8HJAB27MKB6YNPQQJ9VGEJ4`

An authorized reviewer sees the goal, behavior, state grid, error paths and changed criteria before approving or requesting changes. The daemon verifies current revision, required completeness and permission, then records reviewer, time and body hash. When hidden tests exist, changed criteria become stale.

## E3.TS2.T2 Track revisions and lineage

**ID** `01M8HJAB278E52HVKGFZMKFNH3`

### E3.TS2.T2.AC1 Keep rename, split, and merge history

**ID** `01M8HJAB27ZCXZXJT46KH6FNEQ`

Renames preserve the existing ULID. Split and merge record predecessor and successor IDs and originating commits. A saved stable link still opens authorized history. An ambiguous old handle lists authorized successors.

### E3.TS2.T2.AC2 Compare and link evidence or decisions

**ID** `01M8HJAB275KXBSBANSKDQ89TS`

The reader presents revision and lineage events with attributable links and revision filters. A related ADR retains its spec ULID references even if a handle or path changes.

### E3.TS2.T2.AC3 Apply shared review interaction rules

**ID** `01M8HJAB271RHP8F67Z4AGQQS6`

Review and editor screens expose authorized actions, readable loading and error states, visible focus and keyboard navigation. Closing detail restores focus and scope. A deep link resolves the permanent spec ID and revision, and a disconnected decision waits for live authority.
