# Bootstrap

## Purpose

M0 prepares the empty Rust workspace, local checks, and spec-first agent workflow for M1 and M2.

## Requirements

### Requirement: M0 workspace and checks

The checkout SHALL provide an Edition 2024 Cargo workspace, a pinned stable toolchain with `rustfmt`, `clippy`, and `llvm-tools-preview`, and the local entry point documented in `CLAUDE.md` for required checks.

#### Scenario: Verify the scaffold

- **WHEN** a contributor installs the documented toolchain and gate tools and runs `./scripts/ci.sh`
- **THEN** the applicable workspace checks succeed on the bootstrap crates

#### Scenario: Verify installed utilities

- **WHEN** the contributor checks the tool versions on the path
- **THEN** the Rust components, cargo-binstall, nextest, cargo-llvm-cov, cargo-deny, cargo-machete, cargo-semver-checks, sqlx-cli, cargo-fuzz, cargo-mutants, and jscpd have runnable version commands

### Requirement: Agent skills and project MCP

The checkout SHALL document agent routing, maintain the pinned skill inventory in `.claude/skill-sources.md`, and register project-scoped Context7 and Playwright servers. The OtherSkill project configuration SHALL use only free decision routes.

#### Scenario: Check the skill router

- **WHEN** OtherSkill has a valid local OpenRouter credential and the contributor runs the project’s routing check
- **THEN** OtherSkill uses the project bank and free model chain to select relevant skills for a representative Rust task

#### Scenario: Check server discovery and startup

- **WHEN** a contributor validates `.mcp.json`, trusts the project servers in Claude Code, and lists the registered project servers
- **THEN** Context7 and Playwright are discoverable and start using their declared project commands

### Requirement: Spec-first milestone handoff

The checkout SHALL provide README, architecture and UI design documentation and hand-written M1 and M2 Markdown under `specs/`. Each epic, technical spec, task and acceptance criterion SHALL have a stable ULID and a human handle. The pending OpenSpec changes SHALL index the source criteria and track delivery.

#### Scenario: Verify bootstrap and pending work

- **WHEN** a contributor runs `openspec validate --all --strict`, `openspec list`, and `openspec list --specs`
- **THEN** strict validation passes, bootstrap is the current capability, and M1 and M2 appear as pending changes with all implementation tasks unchecked
