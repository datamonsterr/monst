---
id: "01M8HJAB27QCARVBNRN21WBDXJ"
handle: E4.TS1
kind: tech
parent_id: "01M8HJAB27ZWDF6AJCA0QT3XCD"
status: draft
---

# E4.TS1 Rust coverage ingestion

## E4.TS1.T1 Import Rust coverage evidence

**ID** `01M8HJAB27N1RAHTQ3S9Y9MDZ5`

### E4.TS1.T1.AC1 Bind evidence to a revision and commit

**ID** `01M8HJAB27AVM39BDG5273N24Y`

A Rust coverage report normalized to LCOV produces coverage links to exercised files and resolvable symbols under the evaluated criterion and revision. Records retain run, commit, path, range and Proven provenance for review.

### E4.TS1.T1.AC2 Keep snapshots consistent across retries

**ID** `01M8HJAB279HGJ131KMQ7NRVQM`

Reingesting the same run produces stable evidence without duplicate observations. A malformed, partial or mismatched report yields a useful diagnostic and preserves the prior valid snapshot.

### E4.TS1.T1.AC3 Exercise the LCOV boundary

**ID** `01M8HJAB27P6J0VMYWJA4F3RZ2`

A bounded fuzz run and fixtures cover malformed LCOV input, unknown paths and valid attributed reports. Failed imports leave the last validated evidence available and identify the affected inputs.

## E4.TS1.T2 Serve attributed evidence

**ID** `01M8HJAB274B02DM1FDMCWDZNX`

### E4.TS1.T2.AC1 Keep origin and history queryable

**ID** `01M8HJAB270989XB31PN3V9KP2`

Coverage links can be filtered by criterion revision, run and observed commit. Static trailer, tag and worker-claim rows each retain their own source and trust, including when they disagree.

### E4.TS1.T2.AC2 Propagate trace identity when available

**ID** `01M8HJAB27MZVCA1AE36P7EH9T`

A run carrying a correlated trace ID exposes it on authorized evidence so a client can relate frontend and daemon observations without inferring a link from time alone.
