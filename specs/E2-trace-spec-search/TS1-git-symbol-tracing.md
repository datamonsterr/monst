---
id: "01M8HGQKDH06HPQ0MS1ZJQ571D"
handle: E2.TS1
kind: tech
parent_id: "01M8HGQKDHYZSGWCNH4J3DNVW5"
status: draft
---

# E2.TS1 Git and symbol tracing

## E2.TS1.T1 Enforce spec commit trailers

**ID** `01M8HGQKDHV18Z6J0ERZYAVK7J`

### E2.TS1.T1.AC1 Validate the trailer block

**ID** `01M8HGQKDH28YGF4S25PHX9E9B`

After the documented project hook installation, Git accepts a commit with a valid `Spec: E2.TS1.T1` trailer in its terminal trailer block. Multiple `Spec` trailers are supported and each value resolves to a graph node. Missing, malformed, or unknown trailers reject the commit with a nonzero exit and a diagnostic. Text that resembles a trailer in the commit body has no trailer effect.

### E2.TS1.T1.AC2 Verify the delivery range

**ID** `01M8HGQKDHFDXY76GW6JCX0P02`

The checkout records the activation boundary for enforcement. The same validator checks every reachable delivery commit after that boundary, including commits that bypassed the local hook, and reports all offending commit IDs. At the M2 gate, the exact checked range contains at least one real Monst delivery commit and every checked commit has valid trailers.

## E2.TS1.T2 Index source symbols and tags

**ID** `01M8HGQKDHRHXB1NXH05G28TP0`

### E2.TS1.T2.AC1 Read current Rust symbols

**ID** `01M8HGQKDHQ6ZQQ30058J02HZF`

A tree-sitter index of Rust fixture code lists supported named declarations with file, name, kind, line range, and content hash. Re-indexing edited or deleted files removes stale symbols and tag links. Unsupported files are skipped and supported files without tags still contribute symbols.

### E2.TS1.T2.AC2 Associate tags with declarations

**ID** `01M8HGQKDH992JA469Z5MH2Z1C`

An `@spec E2.TS1.T2` tag in a supported comment attached to a declaration links that declaration and file to the resolved node. Tests cover multiple tags, an unknown handle, and a tag-like string literal. The unknown handle produces a diagnostic and the literal creates no link.

## E2.TS1.T3 Store and query static links

**ID** `01M8HGQKDHFZD9SK6NADF33ZW8`

### E2.TS1.T3.AC1 Preserve attribution

**ID** `01M8HGQKDHFHQJEQ3JT8CDGTC2`

Given a tagged declaration and a commit with a valid trailer, querying the spec returns linked symbols, files, and commits. Each link carries a stable spec ULID, source type, repository-relative path or commit ID, and originating revision where available. Trailer and tag are distinct static sources. Re-ingesting the same data creates no duplicate link, and trailered links to historical files remain queryable after a current file changes.

### E2.TS1.T3.AC2 Keep incomplete static evidence visible

**ID** `01M8HGQKDHJK12DY7WTGAGB9VT`

A node with no attributable artifacts remains queryable and returns an empty link set. Unresolved tags and historical trailers are presented as diagnostics when applicable. All M2 links identify their static provenance and carry no runtime coverage proof.
