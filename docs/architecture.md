# Monst architecture

Monst is a planned self-hosted platform for implementing and verifying software specs with existing coding agents. People approve specs and settle ambiguous cases. Monst handles the context, execution, and evidence around those decisions. The current checkout is M0, the developer bootstrap.

## Requirements and delivery

The repository’s root `specs/` tree is the editable source for Monst product requirements. An epic directory contains `spec.md` and its `TS<n>-<slug>.md` documents. Epic and technical spec identities live in YAML frontmatter. Task and criterion identities live with their headings in the technical spec. `specs/nfr/` is reserved for cross-cutting specs. Project decisions live under `.monst/decisions/` as ADRs linked to spec ULIDs.

OpenSpec holds the current developer bootstrap contract and the delivery workflow. Each planned product change has a proposal, an implementation design, a checklist, and capability deltas that reference the canonical criteria in `specs/` by handle and owning technical spec ULID. When a requirement changes, update the source criterion and adjust any affected references. OpenSpec archives and the future runtime index preserve those references. The UI design describes the planned client flows. [M0 bootstrap](../openspec/specs/bootstrap/spec.md) · [M1 epic](../specs/E1-spec-graph-core/spec.md) · [M2 epic](../specs/E2-trace-spec-search/spec.md) · [UI design](ui-design.md)

## System architecture

```mermaid
flowchart LR
    subgraph clients["Clients"]
        CLI["monst CLI"]
        WEB["Browser · Dioxus"]
        SHELL["Desktop and mobile · Tauri"]
    end

    subgraph daemon["monstd"]
        API["Typed HTTP and WebSocket API"]
        MCP["MCP server"]
        CORE["Monst Core · sessions and typed events"]
        TRACE["MonsTrace · graph and context"]
        HOST["Plugin host · WASM and process plugins"]
        LOOP["MonstLoop"]
        ORCH["Monstrator"]
        SQL[("SQLite index and evidence")]
        SEALED[("Sealed test store")]
    end

    subgraph external["Local and external systems"]
        GIT["Git checkout and worktrees"]
        HARNESS["Coding harnesses"]
        RUNNER["Isolated test runner"]
        MODELS["Model providers"]
        CLOUD["Future Monst Cloud"]
        SERVICES["CI and infrastructure providers"]
    end

    CLI --> API
    WEB --> API
    SHELL --> API
    API --> CORE
    MCP --> TRACE
    CORE --> TRACE
    CORE --> HOST
    CORE --> LOOP
    CORE --> ORCH
    TRACE --> SQL
    TRACE <-->|Markdown and Git history| GIT
    LOOP --> SEALED
    SEALED -->|Runner-only mount| RUNNER
    LOOP <-->|Checks and criterion verdicts| RUNNER
    LOOP --> MODELS
    ORCH -->|Worktree and harness adapter| HARNESS
    ORCH --> GIT
    HARNESS -->|Task context| MCP
    HOST --> SERVICES
    CORE <-->|Opt-in graph sync| CLOUD
```

Clients share the typed daemon API. Harnesses use MCP for spec operations and session reporting, and the daemon owns the integrations with Git, models, test runners, and infrastructure. Built-in modules and external plugins register through a common plugin API. Typed events carry progress and evidence to plugins, dashboards, and paired devices.

The product starts with idea-to-spec interviews and human approval. MonstDesign iterates on interactive screens linked to criteria, with changes carried back to the source. MonstRA orders approved work, MonstLoop seals tests, and Monstrator starts workers in worktrees. Workers receive traced context. Test runs and coverage return verdicts and provenance to MonsTrace.

### Modules

| Module | Tier | Responsibility and interfaces |
| --- | --- | --- |
| Monst Core | Core | One daemon, SQLite graph store, typed events, sessions, plugin host, typed API, auth, and pairing |
| MonsTrace | Core | Spec identity and lineage, Git and symbol links, coverage evidence, `spec.context`, drift, orphans, and spec health |
| MonstLoop | Core | Strong-model test authors, blind workers, independent verdicts, overseer decisions, and human escalation |
| Monstrator | Core | Harness adapters, account pools, role routing, dependency and conflict scheduling, checkpoints, and the live orchestration graph |
| MonstIn | Adoption | Q&A, a multi-model gap critic, state-by-event grids, domain checklists, and spec approval. Empty cells expose missing states, and external calls get explicit error paths |
| Monstimum | Adoption | Per-session analysis, repeat-read and failure detection, context compression, and measured improvements to skills and settings |
| Monstill | Adoption | Selects skill bundles from spec tags and traced files and feeds usage back to Monstimum |
| MonstKey | Adoption | Vault, existing secret-manager adapters, short-lived credentials, harness permission profiles, and audit |
| Monstey | Extension | CI status, cloud cost, and alerts attributed to specs. Suggested fixes become MonstLoop tasks |
| MonstRA | Core | Milestones, task dependency edges, approved deferrals, portfolio views, and outbound issue sync |
| MonstDesign | Extension | Interactive screens linked to criteria, design-to-spec updates, and visual checks for MonstLoop |
| MonstInfra | Extension | Typed infrastructure diagrams, approval-gated OpenTofu applies, and k6 results on the same diagram |
| Monst Cloud | Extension | Hosted graph, shared design and infra artifacts, offline-capable co-editing, org roles, SSO, and audit |

### Crate boundaries

The workspace follows a hexagonal layout. `monst-proto` defines shared IDs, DTOs, and events. `monst-domain` takes only `monst-proto` as a dependency and owns pure graph rules and loop state transitions. Ports are traits. Adapters handle I/O and the daemon wires them together.

| Area | Planned crates or directories |
| --- | --- |
| Storage and tracing | `monst-store` for source and database adapters and migrations, `monst-trace` for Git, tree-sitter, and coverage |
| Implementation | `monst-loop`, `monst-orchestrator`, and `monst-harness` |
| Integration | `monst-mcp`, `monst-plugin-host`, `monst-keys`, and `monst-net` |
| Entry points | `monst-daemon` builds `monstd`, and `monst-cli` builds `monst` |
| UI | `monst-ui`, `monst-ui-graph`, and `apps/tauri/` |
| Module extensions | `plugins/` houses Monstill, Monstimum, Monstey, MonstRA, MonstDesign, and MonstInfra |

Rust Edition 2024 and workspace linting apply throughout. The workspace forbids unsafe code. Clippy pedantic and the project lint rules gate CI, and the public protocol and plugin API require documentation. Parse identifiers at the edge into newtypes and encode loop transitions with typestate. Libraries use `thiserror` and binaries can use `anyhow`. Run blocking Git, tree-sitter, and coverage work off the async executor. Use bounded channels, joined tasks with cancellation, and documented cancellation behavior for public async calls. [Enforceable contributor rules](../CLAUDE.md)

Testing grows with the product. Nextest and llvm-cov cover Rust tests. Use property tests for graph and conflict operations, snapshots for API and prompts, fuzzing for Markdown, trailers and LCOV, mutation checks for the domain and loop, and loom for scheduling and merge queue primitives. Monst’s own hidden-test gate arrives with MonstLoop.

### Technology decisions

| Concern | Planned choice and rationale |
| --- | --- |
| Runtime and API | Tokio and Axum with Tower middleware for typed HTTP and WebSocket APIs |
| Data | sqlx with SQLite WAL and FTS5 locally, and Postgres behind the repository port for hosted collaboration |
| Source and evidence | gix for Git reads, Git CLI for worktrees and rebases, tree-sitter for source symbols, llvm-cov, c8/Istanbul and coverage.py normalized to LCOV, and OpenTelemetry trace IDs across frontend and backend |
| Plugins | Wasmtime and the WASI component model for sandboxed portable plugins, and JSON-RPC subprocesses for tools that need a separate process |
| Agents and routing | Direct Claude Agent SDK and Codex headless adapters, ACP where supported, and Monst’s own MCP surface for the shared graph |
| Classification and observability | ONNX through `ort` for the small local overseer, plus `tracing` and OpenTelemetry export |
| UI | Dioxus 0.7 builds one WebAssembly bundle served by `monstd` and wrapped by Tauri 2. The UI shares `monst-proto` with the daemon |
| Graph canvas | Cytoscape.js and ELK behind `monst-ui-graph` using wasm-bindgen. The wrapper contains graph-layout interop |
| Keys and devices | `age` and OS keychain via `keyring`, with iroh for QUIC, NAT traversal, and relay fallback |
| Collaboration and infrastructure | Loro CRDT for shared spec editing, typed config compiled to OpenTofu, and k6 for load tests |

The future ports start from sibling projects. Monstrator will port superorchestrator’s orchestration, account routing, and usage tracking at M5. Monstimum will port tokenimum’s session analysis and Monstill will port the OtherSkill selector at M9. OtherSkill currently routes project skills as a development tool. The eventual Rust UI takes interaction and layout inspiration from T3 Code, including its session workspace, with Monst’s own spec viewer, graph, and dashboards.

## Spec graph and evidence

The hierarchy is epic → technical spec → task → acceptance criterion, with a cross-cutting NFR kind. Every node gets a permanent ULID and a human handle such as `E3.TS2.T7.AC3`. Graph edges point to ULIDs. A handle and a source path can change while the node retains its identity. Split, merge, and rename events at M3 record lineage and the originating commit so dashboards can follow bug, commit, and coverage history.

Git holds the authored Markdown. SQLite holds a rebuildable graph and FTS5 index alongside runtime evidence. Back up the evidence as well as the repository. Scope hidden tests to a criterion ULID and a content-hash revision. An edit marks the existing revision’s tests stale and queues new ones.

| Records | Stored relationships |
| --- | --- |
| Spec source and index | `spec_node` stores ID, handle, kind, parent, status, and path. `spec_revision` stores body hash, approver, and time. `spec_lineage` stores split, merge, and rename at a commit. `spec_fts` indexes handle, title, and body |
| Trace | `code_symbol` stores file, name, kind, range, and hash. `spec_link` stores node and artifact, source, confidence, and revision. Commits, PRs, sessions, usage, and events retain their own IDs |
| Evidence | `hidden_test` binds a sealed test to a criterion revision. `loop_run` records decisions, iterations, model, tokens, and cost. `bug` tracks attribution and discovery and fix commits |
| Planning and operations | `decision` links an ADR to spec IDs. `milestone_item` and `task_dependency` track gates, approved deferrals, and execution order. `checkpoint` ties worker progress and worktree snapshots to criteria |

| Link source | Trust | Capture |
| --- | --- | --- |
| Runtime coverage | Proven | Spec tests execute files and symbols. End-to-end tests correlate frontend and backend through a trace ID |
| Commit trailer | High | Resolve a Git trailer such as `Spec: E3.TS2.T7` to a stable ID |
| Symbol tag | Medium | Resolve a tree-sitter-associated comment such as `// @spec E3.TS2.T7` |
| Worker claim | Hint | Record agent-provided attribution with its provenance |

M2 supplies static trailer and tag links. M4 adds runtime coverage and compares it with the static links. A disagreement raises drift. An unlinked symbol appears as an orphan. MonsTrace uses the provenance to rank task context and measure churn, bugs, coverage, blast radius, and duplication.

## Verification and orchestration

```mermaid
flowchart TD
    SPEC["Approved criterion revision"] --> AUTHOR["Strong-model test author"]
    SPEC --> WORKER["Blind worker with ranked context"]
    AUTHOR --> SEALED[("Sealed hidden tests")]
    WORKER --> CODE["Isolated worktree patch"]
    SEALED --> RUN["Isolated test runner"]
    CODE --> RUN
    RUN -->|Pass with evidence| GRAPH["Record verdict and coverage links"]
    RUN -->|Fail with criterion and behavior| OVER["Overseer"]
    OVER -->|Code misses criterion| WORKER
    OVER -->|Test exceeds criterion| AUTHOR
    OVER -->|Spec is ambiguous| HUMAN["Human clarification through MonstIn"]
    HUMAN --> SPEC
    OVER -->|Iteration or token cap| STOP["Park run with summary"]
```

The test author and worker use the same approved criterion. The worker receives spec text, ranked files, linked ADRs, the shared-module index, and the run’s decisions ledger. Agents use `decision.record` for decisions such as a new shared utility or interface. On retry, the overseer relays the criterion ID and observed behavior. Hidden assertion details, expected values, and test paths stay in the test process.

Run hidden tests for every spec linked to changed files. UI checks use Playwright and screenshot comparisons against design references. Require two consecutive passes and quarantine a flaky check. Each criterion starts with a default six-iteration cap and receives a token budget informed by prior runs. The overseer starts with rules and labeled disputes. Later training starts from a strong-model golden set, weights human overrides more highly, and uses project override rates to decide when to retrain.

Monstrator selects models by role. A strong model authors tests, a two- or three-vendor ensemble critiques gaps, inexpensive workers implement, a small classifier arbitrates, and a low-cost session analyst measures waste. Route and account settings are configuration, and Monstimum measures their cost per accepted criterion.

The scheduler reads MonstRA task dependencies and the MonsTrace file conflict graph. Independent tasks run in distinct Git worktrees. Overlapping tasks run in sequence or share a worker. Finished work enters a merge queue, rebases, and reruns linked hidden tests before merge. After merging, duplication checks and new-helper counts feed the spec dashboard.

A checkpoint records a step from the harness plan, its criterion IDs, and a snapshot commit when the worker finishes the step. A replacement agent or account resumes from the last snapshot on failure or rate limits. A milestone groups criteria and has a gate. The orchestration graph shows claimed checkpoint progress alongside verified criterion progress, together with the worker’s current task, wait state, model, account, and token spend.

## Deployment and security

The planned self-hosted deployment is one static Linux or macOS daemon or a container. One local data directory holds SQLite, the sealed store, the vault, and logs. Clients pair by QR with Ed25519 keys, can revoke devices, and connect directly or through end-to-end encrypted iroh relays. Sessions run in local worktrees and stream output, approvals, and notifications to paired devices.

Workers and the test runner run as separate OS users with separate sandbox access. Linux uses bubblewrap and the planned macOS adapter uses sandbox-exec. Only the test runner receives the sealed-store mount. Worker network egress is scoped to an allowlist. MonstKey issues short-lived credentials scoped to the project. Destructive commands and every MonstInfra apply require human approval, with the planned infrastructure diff shown before apply. Secret reads, approvals, and infrastructure applies enter an append-only audit log.

| Threat | Control |
| --- | --- |
| Worker reads or rewrites hidden tests | OS identity and mount isolation, with source-free verdicts |
| Stolen phone | Revocable device keys and biometric unlock |
| Prompt injection from repo or network content | Scoped egress, no credentials in worker context, human approval for destructive commands |
| Leaked provider credentials | Short-lived scoped credentials and encrypted long-lived material |
| Unattended infrastructure changes | Human approval of the planned diff and audited apply |
| Relay sees traffic | End-to-end encrypted transport |

Monst Cloud will sync the graph, documents, metrics, and design and infrastructure artifacts. Source and hidden tests stay local by default. The hosted design uses Postgres row-level security per organization, OIDC and SAML, owner, maintainer, reviewer and viewer roles, and audit export. Local daemons can work offline and merge spec edits on reconnect.

## Roadmap and gates

```mermaid
flowchart LR
    FOUNDATION["Foundation · M0–M2<br/>Bootstrap, index, trace, and review"]
    PROOF["Proof · M3–M7<br/>Author, measure, orchestrate, and verify"]
    REACH["Reach · M8–M9<br/>Remote sessions and measured optimization"]
    EXTEND["Extend · M10<br/>Operations and design partners"]
    SCALE["Scale · M11<br/>Infrastructure and shared graph"]

    FOUNDATION -->|Review a traced spec| PROOF
    PROOF -->|Beat the strong-model baseline| REACH
    REACH -->|Run remotely and measure savings| EXTEND
    EXTEND -->|Weekly partner use| SCALE
```

The graph precedes agents and dashboards. The M2 viewer lets people review specs as the graph comes online. Full dashboards follow coverage and loop evidence. Extensions depend on passing the core gates, and cloud follows local use. Track M0–M2 in Markdown. M3 introduces MonstRA milestone tracking. Until the M5 handoff, superorchestrator drives Claude Code. Starting with M2 delivery, new features receive Monst specs and trace links. Claude Code Remote Control covers phone access until the M8 remote client arrives.

| Milestone | Delivers | Gate |
| --- | --- | --- |
| M0 · Bootstrap | Rust workspace and gates, OpenSpec, agent setup, initial product specs and docs | Empty-crate CI passes and M1 and M2 exist as hand-written Markdown with IDs |
| M1 · Spec graph core | `monst-proto`, `monst-domain`, `monst-store`, Markdown parser, SQLite and FTS5, spec CLI | Monst’s own specs are queryable in the graph and the parser completes a recorded fuzz run |
| M2 · Trace and spec search | Trailer hook, tree-sitter and tags, static links, four spec MCP tools, read-only viewer | Every commit in the delivery range has a trailer, Claude Code calls `spec.context` per task, and a Monst spec is reviewed in the viewer |
| M3 · Spec authoring and planning | MonstIn, grid and gap critic, editor and approvals, revisions and lineage, MonstRA dependencies and deferrals | M4 is authored in MonstIn, approved in the UI, and tracked in a MonstRA milestone |
| M4 · Evidence | Rust coverage ingestion, drift and orphan alerts, spec-health dashboard | Measured trace recall stays above 90% on Monst’s own repo |
| M5 · Monstrator | Superorchestrator port, Claude adapter, worktrees, decisions ledger, account pool, checkpoint resume, live graph | Monst builds itself and a rate-limited worker resumes from the last checkpoint on another account |
| M6 · MonstLoop v1 | Separate author and workers, OS-isolated tests, rule-based overseer and labeled decisions | Cost per verified criterion beats the strong-model baseline across 30 or more criteria |
| M7 · Cheap workers | Codex, DeepSeek and OpenCode adapters, role-based routing, ONNX overseer | Overseer override rate falls below 10% and worker cost per criterion drops |
| M8 · Remote | System service, iroh pairing, Tauri desktop and phone, push notifications | A full week of work runs from phone and laptop away from the daemon machine |
| M9 · Self-optimizing | Monstimum, Monstill in routing, MonstKey vault and credentials | Applied improvements show measured savings in tokens or failures |
| M10 · Operations and design | Monstey, MonstRA portfolio, MonstDesign and UI diffs | Design partners use Monst every week |
| M11 · Infra and cloud | Typed infra and stress-test diagram, approval-gated applies, hosted graph and shared editing | Organizations share a spec graph across projects |

## Success measures and risks

The primary measure divides total model spend by criteria that passed hidden tests and stayed bug-free for 30 days. Compare on the same specs against a single strong-model run.

| Measure | Initial target |
| --- | --- |
| Cost per verified criterion | Below one strong-model run on the same specs |
| Escape rate | Post-verification bugs decline each month |
| Overseer override rate | Below 10%, with retraining above the target |
| Trace recall | Static links include over 90% of coverage-proven files |
| Duplication trend | New duplicate blocks and helpers stay flat across 50 or more merged specs |
| Human minutes per spec | Approval and arbitration time falls as MonstIn improves |
| Iterations per criterion | Stable, with spikes investigated as spec or test problems |

| Risk | Early signal | Response |
| --- | --- | --- |
| Harness vendor adds a spec graph | New native spec or orchestration features | Preserve cross-harness operation, blind verification, and self-hosting |
| Loops cost too much | Cost per verified criterion rises above baseline | Tighten caps, tune routing, and improve test author quality |
| Incorrect links erode trust | Trace recall falls or agents miss files | Prioritize coverage evidence and gate merges on drift alerts |
| Hidden tests misread a spec | One spec attracts repeated human overrides | Escalate and correct the spec revision or test |
| UI checks stall loops | Pass and fail alternate on the same criterion | Quarantine the check, retry, and require two consistent passes |
| Extension work outpaces proof | Core metrics stagnate as module scope grows | Require core gates before extension work |
| Dioxus migration churn | Breaking framework changes | Pin 0.7 and keep the UI on the `monst-proto` boundary |
