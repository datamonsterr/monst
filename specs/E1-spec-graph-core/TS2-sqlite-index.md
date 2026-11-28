---
id: "01M8HGQKDHF7XCKEDECY882JY0"
handle: E1.TS2
kind: tech
parent_id: "01M8HGQKDHVPDDMDDBX224BJ9Q"
status: draft
---

# E1.TS2 SQLite graph index

## E1.TS2.T1 Persist and rebuild the graph

**ID** `01M8HGQKDH0J7WFN36PQDJESXK`

### E1.TS2.T1.AC1 Initialize a local database

**ID** `01M8HGQKDHPDHD588EGD48RA5M`

An empty local database migrates successfully via `sqlx`. An integration test observes WAL mode, enabled foreign keys, a graph table containing each imported node, and an FTS5 index for handles, titles, and bodies. Closing and reopening the database preserves graph queries.

### E1.TS2.T1.AC2 Reconcile source changes

**ID** `01M8HGQKDHDAJKGKT1GWSNS5RR`

Importing the same valid tree twice yields the same IDs, edges, and search results. After editing a title or deleting a node in the source, a successful refresh updates or removes the corresponding graph and FTS entries. Rebuilding an empty database from the same tree produces the same graph and search results.

### E1.TS2.T1.AC3 Publish the graph and search index together

**ID** `01M8HGQKDHW2YV228CMJAGR30N`

Given a previously indexed tree, importing an invalid change fails and leaves its previously committed graph and FTS results readable. Readers observe a complete committed graph and matching search index during a refresh.

## E1.TS2.T2 Search indexed text

**ID** `01M8HGQKDH7P8C75NYA8YV3FX5`

### E1.TS2.T2.AC1 Find handles, titles, and criterion text

**ID** `01M8HGQKDH8CBZQTQ9XCYGA332`

Fixture terms occurring only in a handle, title, or criterion body each yield the corresponding node. A hit exposes at least its ULID, handle, title, kind, and source path. Repeated identical queries against the same snapshot yield the same result order.

### E1.TS2.T2.AC2 Handle empty, unmatched, and invalid queries

**ID** `01M8HGQKDH3RE0Q2FYCZBW8GYS`

An unmatched search returns an empty result. Empty or invalid query input follows a documented error contract and identifies what the caller can correct. Queries containing punctuation, quotes, and Unicode follow that same contract without corrupting the index.
