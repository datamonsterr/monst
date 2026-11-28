---
id: "01M8HGQKDHTB2KDSNJVQ1ZNCMR"
handle: E2.TS3
kind: tech
parent_id: "01M8HGQKDHYZSGWCNH4J3DNVW5"
status: draft
---

# E2.TS3 Spec viewer and gate

## E2.TS3.T1 Serve browseable spec views

**ID** `01M8HGQKDHBM064EVM43T6TYH0`

### E2.TS3.T1.AC1 Serve and navigate the spec tree

**ID** `01M8HGQKDH9P5SV6TFKAXMK881`

A browser opens the viewer served by a local `monstd` instance against the same indexed checkout as the CLI and MCP. The tree exposes epics, tech specs, tasks, and criteria with handles, titles, and status. Selecting a node opens its detail at a shareable URL and a browser reload preserves the selection.

### E2.TS3.T1.AC2 Show the authored detail and static links

**ID** `01M8HGQKDH3MF83WWTPNNKHREY`

The detail view shows the selected spec’s title, identity, hierarchy, and authored content. Linked files and commits are visible and labeled with their static source. A valid spec with no links shows an empty state, and an unknown node has a visible error state.

## E2.TS3.T2 Show a read-only delivery timeline

**ID** `01M8HGQKDH70FKTEVCT8KWFEJG`

### E2.TS3.T2.AC1 View attributed commit history

**ID** `01M8HGQKDHYRVDQAB22YM3W141`

For a known node with linked commits, the timeline shows the commit ID, summary, timestamp, and attribution in a documented stable order. For a node with no timeline events it renders an empty state.

### E2.TS3.T2.AC2 Verify read-only browser behavior

**ID** `01M8HGQKDH6RFHKGWZCCNPP9SQ`

The viewer exposes browse and detail actions, and browsing with Playwright leaves the spec Markdown and its Git status unchanged. A browser test verifies tree navigation, direct detail links, static link display, the timeline, and error or empty states.

## E2.TS3.T3 Demonstrate the M2 gate on Monst

**ID** `01M8HGQKDHFDYPXD8BJYAEKZ8J`

### E2.TS3.T3.AC1 Review a real Monst spec in the viewer

**ID** `01M8HGQKDHC6RDPPPV0FM9G5W6`

A reviewer opens a real Monst spec in the local viewer, navigates from its tree entry to its detail, and inspects at least one linked file, one linked commit, and its timeline. Record the date, checkout revision, spec handle, viewer route, and reviewer confirmation that the review used the browser UI.

### E2.TS3.T3.AC2 Record the three gate results together

**ID** `01M8HGQKDHR1FV48XJ48BR65XS`

The M2 gate record contains the passing workspace checks, the verified real commit range from E2.TS1.T1.AC2, the Claude Code evidence from E2.TS2.T3.AC2, and the completed browser review from E2.TS3.T3.AC1. It identifies the checkout revision and states the passing outcome for each gate condition.
