# Working on Monst

## Bootstrap and specs

- M0 establishes the workspace and verification. M1 starts the spec graph, parser, SQLite index and spec CLI.
- Keep Monst's product specs in `specs/`, with stable IDs on specs and acceptance criteria. Keep M0–M2 milestones in Markdown. Use OpenSpec to explore, propose and apply a change, then archive it after verification. Carry the product spec IDs through the OpenSpec artifacts. From M2, write and trace each feature through Monst and call its `spec.context` MCP tool for every task once available.
- During bootstrap, delegate implementation through superorchestrator to Claude Code. Give each worker the relevant spec IDs, acceptance criteria and gate. Review the returned diff and verification output. Superorchestrator drives the work until Monstrator replaces it in M5. The separate MonstLoop test-author and worker flow starts in M6.

## Rust standards

- Use Edition 2024 and Rust 1.100.1 with `rustfmt`, `clippy` and `llvm-tools-preview` from `rust-toolchain.toml`. Every crate inherits the workspace lints and `#![forbid(unsafe_code)]` policy. An unsafe exception requires an ADR and a Miri job.
- Keep the spec graph and verification state machine in pure `monst-domain`. Its only permitted dependency is workspace `monst-proto`. Keep I/O and Tokio outside the domain. Define ports as traits. Adapters depend inward on the domain, and `monstd` wires the ports to their adapters.
- Keep Clippy `pedantic` enabled. Outside tests, deny `unwrap_used`, `expect_used`, `panic`, `todo`, `dbg_macro` and `print_stdout`. Preserve `missing_docs` as a deny lint in `monst-proto` and `monst-plugin-host`. Format with the checked-in rustfmt configuration.
- Give every ID its own newtype, such as `SpecId(Ulid)`, `CriterionId` or `RunId`. Parse raw input into typed values at the edge. Use typestates such as `Run<Authoring>`, `Run<Implementing>` and `Run<Arbitrating>` for lifecycle transitions. Mark public enums `#[non_exhaustive]`.
- Use one `thiserror` error enum per library crate. Restrict `anyhow` to the `monst` and `monstd` binaries.
- Offload blocking Git, tree-sitter and LCOV work to `spawn_blocking` or a dedicated pool. Use bounded channels for backpressure. Own tasks in a `JoinSet` with a `CancellationToken` and join them during shutdown. Document cancellation safety on every public async function.
- Use nextest for unit and integration tests, `proptest` for graph operations, lineage and conflict graphs, and `insta` for API payloads, spec views and prompts. Fuzz the spec parser, commit trailers and LCOV ingestion with `cargo-fuzz`. Use `cargo-mutants` weekly for `monst-domain` and `monst-loop` and `loom` for scheduler and merge-queue primitives as those components arrive.

## Mandatory local CI gate

Run `./scripts/ci.sh` before claiming a task is complete. The GitHub workflow invokes the same script by lane (`lint`, `build`, `test`, `policy`, `openspec`, `fuzz`, plus optional `browser`). It uses Bash, Python 3, OpenSpec CLI and the Cargo tools in the workflow.

1. `cargo fmt --all --check`, `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings`, the Cargo dependency boundary check, `cargo build --locked --workspace --all-targets --all-features`, and `cargo check --manifest-path fuzz/Cargo.toml --locked`.
2. `cargo nextest run --locked --workspace --all-features`, `cargo test --locked --workspace --all-features --doc`, `cargo llvm-cov nextest --locked --package monst-domain --all-features --fail-under-lines 80`, and `python3 -m unittest discover -s tests/ci -v`.
3. `cargo deny --locked --all-features check` for licenses, advisories and duplicate dependencies, followed by `cargo machete --skip-target-dir --skip scripts/semver-baseline` for unused dependencies. Workspace packages are private while the project license is undecided.
4. `cargo semver-checks check-release` for `monst-proto` and `monst-plugin-host` against their independent frozen M0 snapshots under `scripts/semver-baseline/m0/`.
5. `cargo sqlx prepare --check --workspace` over all targets and features against a migrated SQLite database (created in a temporary directory when `DATABASE_URL` is unset), and `openspec validate --all --strict`.
6. Optional lanes: `./scripts/ci.sh fuzz` compiles and runs bounded nightly ASan fuzzing for `fuzz/fuzz_targets/spec_parser.rs` (run as an independent CI job), and `./scripts/ci.sh browser` invokes `scripts/browser-gate.sh` when present or skips honestly before E2 ships (`MONST_REQUIRE_BROWSER_GATE=1` makes it required).

LLVM measures executable lines. Docs-only crates and empty stubs can have zero executable lines, so an empty crate has no coverage to report. M0's test-only domain smoke gives nextest an executable test and lets CI enforce and report the 80% line floor. Replace the smoke with tests of domain behavior as that code lands. Run MonstLoop's hidden spec tests once M6 makes them available.

The M0 semver snapshots capture the `0.1.0` crate roots, which expose no public items yet. When either crate ships its first accepted public API, advance that crate's baseline in a reviewed follow-up to the accepted revision or published version. Fetch the baseline revision in CI if using Git. Keep that reference fixed across subsequent API changes until the next accepted release.

## Skills and MCP routing

- Use Context7 for version-matched Dioxus 0.7, `sqlx`, `gix`, `iroh`, `loro`, `ort` and `wasmtime` APIs. Resolve the library and request docs for the version used by the workspace. Use Playwright MCP for live browser verification and screenshots starting in M2.
- Use pstack `/interrogate` to settle ambiguous requirements, `/blast-radius` before broad changes and `/create-verification-skill` for repeatable checks. Apply `principle-encode-lessons-in-structure` when a lesson can become a repository rule or an automated check.
- Use Matt Pocock `/grill-with-docs` to reconcile a change with current specs and domain language. Use `/to-spec` and `/to-tickets` to turn the agreed behavior into work, `/tdd` for behavior and `/improve-codebase-architecture` for boundary changes. Use `/ubiquitous-language` for naming and the Git guardrails skill when working with Git.
- Use the project OtherSkill hook and `otherskill.config.json` to route existing Rust, Postgres, MCP, Playwright, Docker and OpenRouter skills. The installed inventory is in `.claude/skill-sources.md`.
- Defer the Tauri skills to M8 and the Trail of Bits skills to M9.
