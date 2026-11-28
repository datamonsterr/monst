## Context

M0 provides the Rust scaffold and the first canonical Monst specs. M1 turns those files into a typed, searchable graph that later adapters can share. See the [M1 epic](../../../specs/E1-spec-graph-core/spec.md).

## Goals and scope

Import valid source, preserve node identities, report malformed input, and provide an end-to-end CLI against the indexed checkout. M2 adds trace links, agent tools, and a browser viewer. Rich revisions and lineage follow in M3.

## Decisions

- Keep the data contract in `monst-proto` and graph validation in `monst-domain`. Parse Markdown and YAML at the repository adapter in `monst-store`, where parser dependencies can live alongside the separate SQLite adapter. This keeps the domain dependency graph small and lets future clients share the production parsing and creation paths.
- Parse the source hierarchy into typed nodes before opening the write transaction. Apply node and FTS changes in one transaction. Keep IDs from the source across upserts and reconcile deleted nodes in the same refresh.
- Expose one project spec service for create, list, show, and search. Make the CLI an adapter for that service so M2 can reuse it. Refresh from authoritative Markdown before queries that need current source. Create writes validated Markdown to its canonical destination and preserves content on conflict.
- Use `sqlx` migrations with local SQLite WAL and FTS5. Keep repository querying behind a port so hosted Postgres can be added later.

## Risks and trade-offs

- Markdown examples can resemble metadata. Use structural Markdown parsing and fixtures that exercise headings inside fenced examples.
- Several local callers may read while the index refreshes. Validate before writing and publish graph and FTS state together.
- Spec creation and index refresh use different stores. Treat the Markdown write as the authored change and rebuild the index from it after an interrupted refresh.
- Keep the fuzz target at the production input boundary so corpus failures are directly reproducible.

## Migration plan

Initialize a fresh local index from the repository’s `specs/` documents. A failed import keeps the previous committed index readable. A local M1 index can be removed and rebuilt from the current source.
