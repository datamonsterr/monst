---
id: "01M8HGQKDHE2DBC54EZJMPFWRV"
handle: E1.TS3
kind: tech
parent_id: "01M8HGQKDHVPDDMDDBX224BJ9Q"
status: draft
---

# E1.TS3 Spec commands and gate

## E1.TS3.T1 Create and inspect specs

**ID** `01M8HGQKDH7ZDJHTF3XARW5TVH`

### E1.TS3.T1.AC1 Create a canonical Markdown node

**ID** `01M8HGQKDHS0NVPBEPJSATB48D`

In a writable project, `monst spec new` creates a valid draft node with a new ULID, a unique hierarchical handle, and the correct source location. Epic, tech, task, and criterion creation each round-trip through the production parser. A duplicate handle, existing target file, or invalid parent fails with a nonzero status and preserves existing source. The new node is visible on the next CLI query.

### E1.TS3.T1.AC2 List the graph and show one node

**ID** `01M8HGQKDHJB79TY04ESAS7C75`

`monst spec list` on a checkout shows its epic hierarchy in deterministic order with handles and kinds. `monst spec show` returns the selected node using either its ULID or handle and shows its authored content, source path, and graph relationships. An unknown identity produces a nonzero exit status and a useful error.

### E1.TS3.T1.AC3 Search from the command line

**ID** `01M8HGQKDHG9MPD963NWRKA5AM`

`monst spec search` uses the project’s FTS5 index and prints each result’s handle, title, and path. A valid search with no results succeeds with an empty result. Invalid input produces a nonzero status and a useful diagnostic.

## E1.TS3.T2 Fuzz the production parser

**ID** `01M8HGQKDH0Z34SXFGSW4K0DVS`

### E1.TS3.T2.AC1 Exercise valid and malformed input

**ID** `01M8HGQKDHARP0R00RQWC19N2X`

A `cargo-fuzz` target calls the production parser with arbitrary byte input at its decoding boundary and a seed corpus containing real spec structures, malformed metadata, and hierarchy errors. Valid results satisfy the graph invariants and invalid input returns a diagnostic or decoding error.

### E1.TS3.T2.AC2 Record a bounded fuzz run

**ID** `01M8HGQKDH5Y1MRNT4JMVG9WTQ`

The documented fuzz invocation provides at least 60 seconds of mutation time on a supported nightly toolchain. A recorded run reaches the configured budget without a crash or panic, with the command and outcome in the M1 gate evidence.

## E1.TS3.T3 Demonstrate the M1 gate

**ID** `01M8HGQKDHKZNWXE1TF70B2F3Q`

### E1.TS3.T3.AC1 Index Monst’s real source

**ID** `01M8HGQKDHFQJ5KR1960Y4Z9RV`

From a clean local index, `monst spec list` shows the committed Monst epics and their descendants, including M1 and M2. `monst spec show` resolves a canonical criterion by both identifiers, and `monst spec search` finds a term from a canonical criterion body. Record the exact commands and results against the checkout revision.

### E1.TS3.T3.AC2 Capture repeatable verification

**ID** `01M8HGQKDHM1QDGVS3ZAMVH8XT`

The M1 gate record identifies the checkout revision and contains successful workspace gate output, the real-source import and query evidence, and the parser fuzz result.
