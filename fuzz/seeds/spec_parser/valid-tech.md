---
id: "01M8HGQKDHAFF4W7TEC2R1SDW1"
handle: E1.TS1
kind: tech
parent_id: "01M8HGQKDHVPDDMDDBX224BJ9Q"
status: draft
---

# E1.TS1 Markdown and graph model

## E1.TS1.T1 Read stable identities and hierarchy

**ID** `01M8HGQKDHWYYG9SEJAV8JCQBB`

### E1.TS1.T1.AC1 Read the repository format

**ID** `01M8HGQKDHX8GKSM0EJ9ECAYWN`

Given an epic at `specs/E1-slug/spec.md` and a sibling `TS1-slug.md`, importing them reads the YAML frontmatter fields `id`, `handle`, `kind`, `status`, and the tech file’s `parent_id`. Within the tech file, level-two headings starting with a task handle define tasks and level-three headings starting with a criterion handle define criteria. Every task and criterion starts with an `**ID**` line containing its ULID in inline code. The result preserves the title, criterion text, source path, parent, and status. Tasks and criteria inherit the tech spec’s authored status.

### E1.TS1.T1.AC2 Preserve identity across source edits

**ID** `01M8HGQKDH32K48NXYWCS85SJ2`

Given a valid document, changing a title, handle, or file path while retaining its ULID preserves the node ID after reimport. Lookup by the new handle and by the original ULID returns the same node and its current path. The stored parent references use ULIDs at every level.

### E1.TS1.T1.AC3 Enforce typed crate boundaries

**ID** `01M8HGQKDHDGN7QJQBRRKVX8MQ`

The workspace builds with a shared `monst-proto` for node kinds and typed identifiers, `monst-domain` for pure hierarchy validation, and `monst-store` for repository and persistence adapters. Cargo metadata shows that `monst-domain` has only `monst-proto` as a normal dependency. The production Markdown reader at the repository adapter edge converts input into typed graph data before storage.

## E1.TS1.T2 Report invalid source

**ID** `01M8HGQKDHM8272KD2N53EHCAP`

### E1.TS1.T2.AC1 Reject malformed and conflicting nodes

**ID** `01M8HGQKDHQYRP0TNFYC30SWE4`

Fixtures with missing metadata, invalid ULIDs, duplicate ULIDs, duplicate handles, missing parents, or a handle whose hierarchy disagrees with its parent fail import. Diagnostics identify the source path, offending field or handle, and conflicting paths where applicable.

### E1.TS1.T2.AC2 Read headings in Markdown context

**ID** `01M8HGQKDHHZGXSD8FD561BNE3`

Fixtures with fenced examples and ordinary Markdown prose containing spec-like headings yield the same graph as equivalent fixtures without those examples. A real task or criterion heading with malformed metadata produces a diagnostic.
