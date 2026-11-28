# Monst

Monst is a planned self-hosted, Rust-native platform for running coding agents against a traceable spec graph. A spec breaks into tasks and testable acceptance criteria. Stable IDs connect those criteria to source, commits, and eventually coverage and hidden-test verdicts. Monst will use existing coding harnesses as workers and give each task the context that belongs to it.

| Milestone | Status | Deliverable |
| --- | --- | --- |
| M0 · Bootstrap | Current checkout | Rust workspace, local checks, agent setup, and architecture and product specs |
| M1 · Graph core | Planned | Markdown graph, SQLite search, and the spec CLI |
| M2 · Trace and spec search | Planned | Git and symbol links, task context via MCP, and a read-only spec viewer |
| M3 · [Spec authoring and planning](specs/E3-spec-authoring-planning/spec.md) | Draft | MonstIn, revision review, and MonstRA planning |
| M4 · [Coverage and evidence](specs/E4-evidence/spec.md) | Draft | Rust coverage, drift and orphan findings, and spec health |
| M5 · [Monstrator](specs/E5-monstrator/spec.md) | Draft | Claude workers, worktree scheduling, checkpoints, and the live graph |
| M6 · [MonstLoop v1](specs/E6-monstloop/spec.md) | Draft | Sealed verification, rule-based arbitration, and a cost baseline |
| M7 · [Cheap workers](specs/E7-cheap-workers/spec.md) | Draft | Additional harnesses, role-based routing, and the ONNX overseer |
| M8 · [Remote sessions](specs/E8-remote/spec.md) | Draft | Paired desktop and handset clients, sessions, and notifications |
| M9 · [Self-optimizing](specs/E9-self-optimizing/spec.md) | Draft | Session improvement, skill selection, and scoped credentials |
| M10 · [Operations and design](specs/E10-operations-design/spec.md) | Draft | CI, billing, alerts, portfolio, and visual review |
| M11 · [Infrastructure and cloud](specs/E11-infra-cloud/spec.md) | Draft | Infrastructure plans and stress evidence, hosted graph, and co-editing |

## Work in this checkout

Use Git, Bash, Python 3, rustup, and Node.js 20.19 or later with npm and npx. The checkout selects the pinned stable Rust release and its formatting, lint, and coverage components through [rust-toolchain.toml](rust-toolchain.toml). Install the Cargo utilities listed below and use OpenSpec **1.3.1**. Claude Code and OtherSkill are needed for the Claude agent workflow.

```sh
rustup show active-toolchain
cargo install --locked cargo-binstall
cargo binstall --no-confirm --locked cargo-nextest cargo-llvm-cov cargo-deny cargo-machete cargo-semver-checks cargo-fuzz cargo-mutants
cargo install --locked sqlx-cli --no-default-features --features rustls,sqlite,postgres
npm install -g @fission-ai/openspec@1.3.1
npx -y jscpd --version
```

Run the local Rust gate and validate the spec setup from the checkout root. The Rust gate checks formatting, Clippy, crate dependencies, tests, domain coverage, dependency policy, API compatibility, and SQLx query metadata. [Agent and gate guide](CLAUDE.md)

```sh
./scripts/ci.sh
openspec validate --all --strict
openspec list
openspec list --specs
```

## Start an agent

1. Open Claude Code or Codex from the checkout root. Read [CLAUDE.md](CLAUDE.md) for the project conventions. OpenSpec is initialized for both harnesses. In Claude Code, use `/opsx:explore` to inspect a change. In Codex, invoke the `openspec-explore` skill. A later implementation session can use Claude Code’s `/opsx:apply` or Codex’s `openspec-apply-change` with the selected change name.
2. For Claude skill routing, install the OtherSkill launcher and supply an OpenRouter credential via `OPENROUTER_API_KEY` or OtherSkill’s private credential store. An existing global OtherSkill Claude hook reads the Monst config from the prompt’s working directory. If you have no global hook, run `otherskill setup --agent claude --scope project --portable --non-interactive` from the checkout root. The project uses `perplexity/pplx-decider-v1.3:free` with `perplexity/pplx-decider-flash-v1.3:free` as the fallback. The inventory records pinned upstream revisions and local restore commands for three Git-ignored packs. [OtherSkill project config](otherskill.config.json) · [Phase 2 skill inventory](.claude/skill-sources.md)
3. Review the project’s MCP configuration before starting Claude Code. A fresh Claude user may need to personally approve **context7** and **playwright** in the project trust prompt. After approval, check connection status with `/mcp` inside Claude Code. The project-only diagnostic below prints just the names declared in `.mcp.json`. Use Context7 for version-specific dependency docs and Playwright for browser verification beginning at M2. [Project MCP configuration](.mcp.json)

```sh
otherskill doctor --live
otherskill find --agent claude --prompt 'Review Edition 2024 async Tokio and sqlx code conventions for a Rust adapter' --json
node -e 'console.log(Object.keys(JSON.parse(require("node:fs").readFileSync(".mcp.json", "utf8")).mcpServers).join("\n"))'
npx -y @playwright/mcp@latest install-browser chrome-for-testing
```

## Specs and design

Open the local spec viewer or set up Git hooks and task startup using the [spec viewer and trace guide](docs/spec-viewer.md).

| Document | Use it for |
| --- | --- |
| [Architecture](docs/architecture.md) | Modules, data model, operating boundaries, and the milestone gates |
| [UI design](docs/ui-design.md) · [Screen preview](docs/screen-preview.html) | Planned screens and review flows |
| [M0 bootstrap](openspec/specs/bootstrap/spec.md) | Current setup requirements and checks |
| [M1 source epic](specs/E1-spec-graph-core/spec.md) · [OpenSpec change](openspec/changes/m1-graph-core/proposal.md) | Graph core requirements and delivery plan |
| [M2 source epic](specs/E2-trace-spec-search/spec.md) · [OpenSpec change](openspec/changes/m2-trace-spec-search/proposal.md) | Trace, MCP, and viewer requirements and delivery plan |

Edit Monst product requirements in the root `specs/` Markdown. OpenSpec change artifacts hold proposals, implementation design, and checklist state. Capabilities reference the source criteria by handle and include the owning technical spec’s stable ID. M0’s developer bootstrap requirements live in the current OpenSpec bootstrap capability. The post-M0 product code will index the root `specs/` tree.
