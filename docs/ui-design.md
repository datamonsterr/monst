# Monst screen design

M0 design documentation for the full product. The milestone on each screen is its proposed first delivery in the product roadmap. The [interactive screen preview](screen-preview.html) uses illustrative fixtures and can be opened locally in a browser.

## Product model

Monst opens to a project and puts its specification in the main reading area. A person can start at a criterion, inspect why it has its current status, and follow it to a revision, file, commit, run, milestone, design, or infrastructure requirement. People who arrive through a notification land at the specific decision or incident with the project, criterion, and revision already in view.

The shell takes three layout ideas from the local t3code checkout. Its shell gives navigation and the primary view separate space, project folders group work in a persistent sidebar, and thread details open beside the active work. Monst uses the same division of space for a project rail, a spec reading area, and an inspector tied to the selected object. Documents, evidence tables, and graph nodes provide the hierarchy. Brief Q&A and run output appear inside their associated views.

The architecture and the t3code layout references are available here. [Monst architecture](architecture.md), [t3code app shell](https://github.com/pingdotgg/t3code/blob/66c4b889e26b103b825469669bb61c2f08e264e3/apps/web/src/components/AppSidebarLayout.tsx), [thread guidance](https://github.com/pingdotgg/t3code/blob/66c4b889e26b103b825469669bb61c2f08e264e3/docs/user/thread-sidebar.md), [project folder row](https://github.com/pingdotgg/t3code/blob/66c4b889e26b103b825469669bb61c2f08e264e3/apps/web/src/components/sidebar/SidebarProjectFolderHeader.tsx), [inspector](https://github.com/pingdotgg/t3code/blob/66c4b889e26b103b825469669bb61c2f08e264e3/apps/web/src/components/chat/V2ItemInspector.tsx).

### Rollout

| Milestone | Design handoff |
| --- | --- |
| M0–M1 | Screen design, bootstrap, and the CLI graph foundation. |
| M2 | Read-only web viewer served by `monstd`. Project entry, spec tree, search, detail, linked files and commits, timeline. |
| M3 | Q&A, editor, visual review, approval, revisions and lineage, milestones, dependencies, deferrals. |
| M4 | Coverage evidence, health dashboard, drift and orphans. |
| M5 | Orchestrator graph, sessions, checkpoints, snapshots and failover, decisions ledger, initial account pool. |
| M6–M7 | Redacted hidden-test verdicts and human escalations. Then role-based routing and classifier metrics. |
| M8 | Paired desktop and handset shells, remote session control, push. The handset starts at the live graph after pairing. |
| M9 | Skills, per-session optimization, scoped credentials, permission profiles, and local audit. |
| M10 | Operations, portfolio, and design artifacts. |
| M11 | Infrastructure planning and stress results, Cloud collaboration and organization controls. |

## Information architecture

### Desktop

Use a compact toolbar about 46 px high for the sidebar toggle, project switcher,
search, connection and, when available, **Needs review** and the active device or
organization. The collapsible left feature sidebar groups project views vertically
by the work they support (**Specs**, **Work**, **Sessions**, **Accounts**, and later
hubs as they ship) above the contextual outline or fleet session switcher.
**Project settings** groups skills, routing, accounts, secrets, audit and
integrations. The project switcher or global settings expose Projects,
Portfolio, Devices and Cloud.

Use 224–272 px for the expanded left sidebar (collapsing to a 52 px icon rail
on desktop via the toolbar toggle or `Ctrl+B`/`Cmd+B`) and 240–320 px for the
collapsible right inspector at full width. Give the rest to the reading or
conversation area and keep spec prose around 65–75 characters per line. At
800–1199 px the inspector can move below the content or collapse cleanly. Below
800 px use the handset pattern.

```text
┌──────────────────────────────────────────────────────────────────────────┐
│ ◧ ◈ Acme Checkout      Search specs                         Local daemon │
├──────────────────┬───────────────────────────────────┬───────────────────┤
│ ☰ Specs          │ Payment retries                   │ Details    [Hide] │
│ ◉ Work           │ E3.TS2.T7 · Approved              │ Revision 4        │
│ ▤ Sessions       │ Overview   Links   Timeline       │ Source            │
│ ⚷ Accounts       │                                   │ Verification      │
│ ───────────────  │ Preserve the order through a      │ Last evaluated    │
│ ▾ Checkout       │ transient payment error.          │ revision 3        │
│   ▾ Payment      │                                   │                   │
│     Payment retries                                  │                   │
└──────────────────┴───────────────────────────────────┴───────────────────┘
```

The outline keeps its scroll and expansion state while the center changes, and
the icon rail keeps all primary feature routes reachable when collapsed.
The inspector shows one identified selection and its actions and evidence.
Opening an object as the main page preserves a path back to the originating
list. A collapsed inspector has a visible **Run context** / **Details** toggle.
Wide review, graph, matrix and diff surfaces can claim the main area without
disturbing the project rail.

### Handset

Use a single scroll column above a compact, dark bottom bar. Give every
available primary workspace view a named touch target in the bar, including
**Specs**, **Work**, **Sessions** and **Accounts** as they become available.
Indicate the current view and keep **Search** and **Menu** reachable from the
bar. Reserve room for the bar and the handset safe area below the page content
and command composer. Each screen starts with its own heading and local
actions. Run context or selection details use an accessible disclosure.

**Menu** opens a nearly full-height modal with the project switcher, connection
status and available fleet sessions. The Specs workspace also includes its
outline. Group sessions under expandable project names and let the drawer
contents scroll independently with **Close** always within reach. Set initial
focus to **Close**, keep keyboard focus inside the drawer while open, and return
focus to **Menu** on dismissal. Give bar controls and drawer rows touch targets
at least 44 × 44 px.
Where available, **Needs review** jumps to pending human decisions. Opening a
criterion, run or inspector item opens its detail. Back restores the
originating list filters, scroll and focus.

```text
┌───────────────────────────────────────────────┐   ┌──────────────────────────────┐
│ Session controls                [Running]     │   │ Project menu          Close  │
│                                               │   ├──────────────────────────────┤
│                                               │   │ All projects          Daemon │
│ ▸ Worker output & events                      │   │ Sessions                     │
│                                               │   │ ▾ Monst                      │
│ [ / command composer                      ]   │   │   Session controls           │
│ [ Run context & controls                 ▾ ]  │   │   Daemon event contract      │
├───────────────────────────────────────────────┤   │   …                          │
│ Specs  Work  Sessions  Accounts  Search  Menu │   │                              │
└───────────────────────────────────────────────┘   └──────────────────────────────┘
```

On a handset a state matrix shows the selected state’s ordered events, an evidence table becomes one card per record, and a comparison uses one pane at a time with a paired row or a before/after toggle. All can still be read in a linear order. Choose columns or filters explicitly where truncating would hide information such as a plan removal or an evidence source.

### Shared visual and interaction details

- Use a dark-only palette across desktop, handset and embedded views. Use `#101211` for the canvas, `#181b19` for panels, `#141715` for the rail, `#edf1ee` for text, `#a5afa9` for muted text, and `#303832` for dividers. Use `#82d3b9` for the primary accent, `#20322b` for selected surfaces, `#efb77c` for warnings, and `#ec9a9b` for errors. Pair status colors with text. Use compact sans typography, medium-weight headings and monospace for handles, paths, hashes and stable IDs.
- Give each screen one primary heading. Omit breadcrumbs, duplicate headings and decorative eyebrows. Keep hierarchy in the expandable rail or sheet and expose relevant parent or child links with their records.
- Place title and scope first, work or evidence second, and provenance next to the relevant number or event. Show approval state, recorded evidence and connection status in separate positions. Use named counts when they support a decision and display **Unavailable** when a denominator or permission is missing.
- Use native link, button, list, table and form semantics. The shell has a skip link and landmarks for project navigation, main, inspector and handset views. Focus follows a new screen heading, returns to the invoking control when dismissing a sheet or dialog with Close or Escape, and stays in the affected area after an error. Use labelled text actions, visible focus, 44 × 44 px handset targets, and a reduced-motion option. Where a tree or grid uses arrow keys, keep an ordinary list or grouped form available. Avoid an auto-scrolling stream stealing focus.
- In comparison, use aligned before/after rows and text for added, removed and changed fields. Offer the graph as a keyboard-operable list of nodes and relationships. Range changes, pointer gestures, resizing and drag actions each have a button or keyboard counterpart.

## Route, state, and permission rules

Routes below are proposed application URL templates. `:projectId` identifies an authorized project, and `:specId` is its permanent ULID. The changeable handle is the visible label. A revision-specific share link includes `?rev=N`, and a section link uses its fragment. Inspectors use a typed selection parameter `?inspect=<kind>:<id>` where the primary route has room. The same selection opens its canonical detail route on handset. Back closes the most recent inspection or restores the originating list. Shell view filters worth sharing use query parameters. Pane sizes and last-open state are device preferences. An old handle resolves through lineage to a canonical link when there is a unique authorized match, or opens the lineage choices when it split.

| State | Shared treatment |
| --- | --- |
| Blank | Distinguish no project, no records, no matches and a feature that has yet to ship or be configured. Offer the next authorized action or a link out. |
| Loading | Keep the route title and surrounding navigation. Use a content-shaped placeholder with an accessible loading label. For refresh, retain already loaded rows with an updating indicator. |
| Error | Keep scope and inputs. Explain which part failed and offer Retry, inspect connection, or return to the parent view. Stale-revision and permission failures have their own recovery. An inaccessible resource may use the same response as a missing resource to avoid exposing its existence. |
| Disconnected | Name the unavailable connection (daemon, Cloud, or provider). Show permitted cached data with a last confirmed time. Keep drafts locally where eligible. Pause live updates and require an authoritative response for consequential actions. An unknown submission shows **Checking outcome** on reconnect using the original request identity before offering a retry. |

The daemon or Cloud API authorizes every read and intent. For local screens the catalog uses capability labels **Read**, **Edit specs**, **Review specs**, **Operate runs**, **Manage project**, **Manage credentials**, **Read audit** and **Approve apply**. These labels describe the design and require implementation mapping to actual permission profiles. Device pairing authenticates a client and the session still needs the named authority. Cloud introduces organization roles and resource membership. A viewer can read permitted material, a reviewer can decide authorized reviews, a maintainer can manage assigned projects and edit, and an owner can manage organization access and policy. Decide and apply remain separately authorized. Explain why an otherwise discoverable action is unavailable. Omit restricted details and controls when their presence would disclose a protected resource.

### Identity, progress and evidence

| Concept | Visible representation |
| --- | --- |
| Spec | Handle and title in lists. Permanent ID, revision and Git provenance in Details. Lifecycle reads Draft, Approved, Verified, Deferred or Retired as returned. Historical revisions stay identifiable. |
| Link | Show target, source, trust, and observed commit. Coverage is **Proven**, commit trailer is **High**, symbol tag is **Medium**, agent claim is **Hint**. Preserve disagreeing rows so a drift issue can explain the contradiction. |
| Verification | Show passing, failing, waiting, stale, or quarantined with the criterion and revision. A revision change marks its tests stale until regenerated and evaluated. Approved can coexist with waiting for verification. |
| Claimed / verified | Two independent fractions. Claimed is completed worker checkpoints over recorded checkpoints. Verified is criteria passing hidden checks for the applicable revision over in-scope criteria. Example `5 of 6 checkpoints claimed` and `1 of 4 criteria verified`. At M5 use **Verification unavailable** until verdicts exist. |
| Activity | Show source event, actor, timestamp, object, revision or commit, and a route where access permits. Display a bookmarkable time or event anchor for an individual row. |

## Screen catalog

Each section identifies the desktop job and its handset adaptation. State descriptions add screen-specific handling to the shared states. Component names are design boundaries for future Dioxus work.

### Entry, shell, and M2 spec viewer

| Surface and route | Composition and boundary | Actions and permissions |
| --- | --- | --- |
| Project entry · M2 · `/`, `/projects` | `AppShell` frames the connection and project list. `ProjectLanding` shows permitted projects, attached daemon or organization, and recent spec. Handset opens one project list with a clear switch action. | Read lists and opens projects. A local repository attach flow, when enabled, requires Manage project and identifies the daemon that owns the path. The browser can present a daemon-side selection. Native folder choice is a Tauri capability at M8. |
| Spec tree and detail · M2 · `/projects/:projectId/specs`, `/projects/:projectId/specs/:specId?rev=N` | `SpecTree` groups epics, technical specs, tasks, criteria, and cross-cutting NFRs. `SpecReader` shows the title, body, children and relevant metadata. `ContextInspector` handles one selected object. Handset opens the outline from **Menu** and the selected resource in a dedicated reader. | Read selects a node or revision, opens a child and copies its stable link. |
| Spec search · M2 · `/projects/:projectId/search?q=&kind=` | `SpecSearch` shows matched handles, titles and body excerpts where available. Keep term and kind filters in the URL. Open it from the desktop toolbar or the handset bottom navigation. | Read queries the project’s permitted spec index and follows a hit to its canonical detail. |
| Links · M2, coverage M4 · `/projects/:projectId/specs/:specId/links?rev=N&source=` | `SpecLinks` lists files, symbols and commits with provenance, and adds related artifacts as modules ship. Rows open a bounded detail in the inspector or a handset screen. | Read filters by source and opens authorized records. Repository links require the appropriate access. |
| Timeline · M2, revisions and lineage M3 · `/projects/:projectId/specs/:specId/timeline?rev=N#event-:eventId` | `SpecTimeline` begins with indexed commit events. Later revisions, split or merge lineage, evidence and verdicts appear as attributable events with filters by kind. Handset uses a chronological list. | Read opens a commit, revision, recorded event or a successor spec when permitted. |

**When empty,** project entry offers connection or authorized attach. An empty index shows repository and index status. Search with no matches retains the query. Links and timeline name the selected revision and missing records. **While loading,** keep the selected project and resource heading while each pane resolves. **On error,** repo missing, parse failure, index error, and missing revision give distinct recovery paths. **When disconnected,** show an authorized cached tree and reader when available, label its time, and flag offline search coverage. The current M2 revision and timeline stay readable without an edit or approval control.

### Q&A, editor, state grid, and approval

| Surface and route | Composition and boundary | Actions and permissions |
| --- | --- | --- |
| Interview · M3 · `/projects/:projectId/intake`, `/projects/:projectId/intake/:intakeId` | `IntakeInterview` focuses one question, previous answer, and the spec area it affects. Show remaining gaps by behavior, state, error path or domain. The same sequence fits handset. | Edit specs starts an idea, answers or revises, explicitly defers a question with reason, saves draft, and reviews the gap critic’s findings. The decider proposes completion from coverage. |
| Editor · M3 · `/projects/:projectId/specs/:specId/edit?base=N` | `SpecEditor` pairs a Markdown field with structure and rendered content. A draft is grounded in an identified base revision. Phone uses Edit and Preview controls across one column. | Edit specs edits and submits a draft for review. Link and criterion identity changes surface existing references before submitting. |
| State by event · M3 · `/projects/:projectId/specs/:specId/state-grid?rev=N&state=` | `StateEventGrid` shows state rows, event columns, and outcome cells with criterion links. An empty intersection says **Undefined**. External calls have an explicit error path. Handset selects a state, then opens an event row. | Edit specs fills an outcome, explicitly documents inapplicability with a reason where permitted, and returns to review. Review specs inspects unresolved cells and assumptions. |
| Revision review · M3 · `/projects/:projectId/specs/:specId/review/:revision` | `SpecReview` walks through goal, behavior diagram, state grid, critical error paths and changed criteria. The inspector shows gaps and decisions. The approval confirmation names the revision. Handset uses sequential sections with a final decision summary. | Review specs approves or requests changes with a reason. Edit specs reworks and resubmits. The daemon revalidates the bound revision, required completeness and permissions on submit. Approval of changed criteria causes stale verification for those criteria when hidden tests exist. |

```text
Desktop · Review revision 4
State          Submit            Gateway 429           Timeout
Ready          → Attempting      — Inapplicable        — Inapplicable
Attempting     — Ignore          → Waiting · AC3       • Undefined
Waiting        — Ignore          → Stop after cap      → Failed · AC4

Handset · Attempting
Submit         Ignore duplicate submit
Gateway 429    Move to Waiting · AC3
Timeout        Undefined → Open gap
               Approve revision 4 unavailable · 1 required outcome missing
```

**When empty,** begin an interview, start a draft, or explicitly identify undefined cells. An unsubmitted draft has no decision. **While loading,** keep the active question or editor input during generation and saving, and indicate whether the critic or decider is running. **On error,** preserve answers and edits, show recoverable field errors and any newer revision, and offer compare before resubmitting. **When disconnected,** keep permissible local draft edits and show the last confirmed revision. Review and generation wait for the authoritative service.

### Milestones, dependencies, and deferrals

| Surface and route | Composition and boundary | Actions and permissions |
| --- | --- | --- |
| Milestone list and gate · M3 · `/projects/:projectId/milestones`, `/projects/:projectId/milestones/:milestoneId` | `MilestoneGate` shows gate text, in-scope criteria, verified fraction, blockers and deferred history. Show verification unavailable before M6. Handset stacks gate and criterion rows. | Read opens contributing criteria. Manage project defines milestone, gate, and proposed membership. The UI reads gate evaluation and provenance from the daemon. |
| Dependencies · M3 · `/projects/:projectId/dependencies?task=` | `DependencyView` shows task graph and upstream/downstream lists. Edges name API, data, or order. Handset lists dependencies first with the graph available. | Manage project proposes dependency changes. The daemon validates the graph and returns a cycle path or invalid dependency with links. Read inspects blockers. |
| Deferral review · M3 · `/projects/:projectId/milestones/:milestoneId/deferrals/:deferralId` | `DeferralReview` compares source and destination milestone, reason, criterion revision, and gate impact. Keep the history visible from both milestones. Handset stacks from, to, and effect. | Manage project proposes a move and reason. Review specs approves or returns the proposal when authorized. The service revalidates target and current membership. |

**When empty,** name the next action for a project without milestones or dependencies. Label an empty gate as unconfigured. **While loading,** keep gate definition and selected task visible while counts or edges resolve. **On error,** display the cycle, conflicting membership, stale impact, or missing destination at its point of action. **When disconnected,** show last known gate and edges with timestamps. Preserve a draft reason locally and wait for an authoritative response before changing scope.

### Evidence, drift, and orphans

| Surface and route | Composition and boundary | Actions and permissions |
| --- | --- | --- |
| Spec health · M4 · `/projects/:projectId/evidence?spec=&range=&commit=` | `EvidenceDashboard` shows coverage, bugs and churn by spec. Show trace recall, blast radius and duplication when measured. Each number names its denominator, source, commit and time range. Handset keeps the selected scope above ordered metric panels and evidence rows. | Read changes scope, follows a metric to its source run, and opens related symbols or bugs. |
| Drift and orphan list · M4 · `/projects/:projectId/evidence/drift?kind=&spec=` | `DriftList` groups conflicting, missing and orphan links. Include affected criterion or symbol, last observed commit, and blocked status when reported by the merge gate. | Read filters and opens findings. Manage project can request a permitted evidence refresh. |
| Finding detail · M4 · `/projects/:projectId/evidence/drift/:findingId` | `DriftDetail` compares observed coverage to trailer, tag or claim, with links to runs and code provenance. An orphan view shows symbol location and last index observations. Handset presents paired observations vertically. | Read inspects both sides. Manage project routes a proposed correction to a source owner or linked criterion. Resolution follows refreshed evidence or an audited disposition as supported. |

**When empty,** distinguish no coverage run from no findings at a known commit. **While loading,** keep each panel scoped while counts and records resolve. **On error,** preserve the last valid result after an ingestion error and show the affected source with Retry if allowed. **When disconnected,** freeze graphs and counts at their last confirmed commit. Mark live merge-gate state unavailable until reconnection.

### Live work, sessions, runs, and checkpoints

| Surface and route | Composition and boundary | Actions and permissions |
| --- | --- | --- |
| Live work · M5, paired phone M8 · `/projects/:projectId/work?view=session\|list\|graph&task=&inspect=` | `LiveWork` defaults to a conversation-first session workbench: a Fleet session switcher in the left sidebar, a scrollable activity/output stream in the center, a bottom contextual command composer issuing typed approved-work daemon commands (`/start`, `/pause`, `/resume`, `/integrate`, `/cancel`; freeform chat is disabled in E5), and a collapsible right run context/controls panel (accessible disclosure on handset). **List** and **Graph** views remain in the view switcher with dependency and traced-file conflict edges, claimed vs verified counts, spend, model and sanitized account label. | Read selects runs, tasks, and views without losing route context. Operate runs issues typed approved-work commands from the composer, inspector controls, or graph/list rows while preserving approval constraints. |
| Sessions · M5, remote M8 · `/projects/:projectId/sessions`, `/projects/:projectId/sessions/new?spec=`, `/projects/:projectId/sessions/:sessionId` | `SessionView` lists current sessions and history. `SessionStart` reviews approved task and revision, daemon, worktree intent, permission profile and available route. `SessionControls` shows queued, running, pausing, paused, resuming, ended or failed from the daemon. Handset uses a short confirmation with project and daemon repeated. | Operate runs starts the session on the daemon, requests pause, and resumes from the last durable snapshot when available. A pending pause stays visible until acknowledged. Offer the applicable revision and checkpoint on resume. Show conflicts or changed policy before submission. |
| Run details · M5 · `/projects/:projectId/runs/:runId` | `RunDetail` places claimed and verified counters beside checkpoint, output, worktree, routing and wait reason. Decisions ledger links to ADRs and scoped shared-module decisions. Handset reads summary, checkpoints and output in that order, with a pauseable stream. | Read inspects authorized run events and decisions. Operate runs follows session controls and can see eligible failover choices where policy permits. |
| Checkpoint and failover · M5 · `/projects/:projectId/runs/:runId/checkpoints/:checkpointId` | `CheckpointDetail` shows plan source, criterion IDs, claimed result, last durable snapshot commit and recovery event. Flag a checkpoint with no criterion as **No linked criterion**. A failover row identifies the prior and new route, reason, and snapshot used in a readable sequence. | Read opens criterion, decision or permitted commit. Operate runs requests recovery from a valid snapshot through the parent session. Snapshot capture and automatic account failover are daemon events. |

**When empty,** no runs provides Start session where authorized. A harness without an emitted plan shows checkpoints unavailable. The first snapshot can be pending separately. **While loading,** show initial snapshot loading, then stream connection state. Keep transitions and graphs stable when a run updates. **On error,** surface worktree creation failure, missing checkpoint and route exhaustion at their point of action. Recovery shows the last durable commit. **When disconnected,** freeze graph and streams with event time. Disable control submissions while the daemon is unreachable, keep the Start draft, and reconcile any prior pending request when connected again.

### Hidden verdicts and human escalation

| Surface and route | Composition and boundary | Actions and permissions |
| --- | --- | --- |
| Verdicts · M6 · `/projects/:projectId/runs/:runId/verdicts?criterion=` | `VerdictList` shows criterion and revision, pass or fail, iteration, redacted observation, related affected criteria, and overseer disposition. Show sequential UI checks and a distinct quarantined state. Use the same readable rows on handset. | Read locates the criterion, previous redacted decisions and configured caps. Worker contexts receive the spec-level observation and permitted identifiers. |
| Needs review · M3 for spec reviews, M6 for loop escalations · `/projects/:projectId/reviews?kind=&status=` | `ReviewQueue` lists the decision due, role needed, spec revision and age. Deferral and infra review appear when enabled. On handset enter from top navigation or an authorized notification deep link. | Read sees accessible items, and the appropriate reviewer opens an actionable item. |
| Escalation · M6, classifier M7 · `/projects/:projectId/escalations/:escalationId` | `EscalationReview` shows relevant approved language, alternative readings, redacted observed behavior and previous dispositions. Show the iteration or token cap and parked run when applicable. Handset reviews the same material in ordered sections before enabling a decision. | Review specs can send the worker back for a code retry, send a criterion to the test author for regeneration, request a clarification through a new revision, or confirm the run should remain stopped. Uphold or override the automated disposition with a reason. Preserve the decision and author for audit and training. Operate runs resumes a permitted parked run. |

The entire client reads the same redacted verdict projection. Sealed tests remain mounted only for the test runner. No UI projection includes source, assertion, test filenames or expected values. Distinguish verdict, overseer action and human decision in the record. A retry or override does not mark a criterion verified.

**When empty,** no verdicts can mean the run has yet to be evaluated. No pending reviews shows the current scope. **While loading,** keep current revision and waiting or verifying state while a disposition arrives. **On error,** preserve a drafted reason and show the newer revision or already recorded decision when the review is stale. **When disconnected,** keep redacted permitted data at the last confirmed time. Require a live service before recording a decision or restart.

### Device pairing and handset access

| Surface and route | Composition and boundary | Actions and permissions |
| --- | --- | --- |
| Pairing · M8 · `/pair`, `/settings/devices/pair` | `PairDevice` shows a daemon-issued QR and expiry on the trusted device, scan or open invitation on handset, then daemon identity and authorized device confirmation. `NativeBridge` provides Tauri QR scanning and deep-link intake. | A trusted device with pairing authority issues an invite. The connecting device exchanges its Ed25519 device identity through the pairing service. Offer an equivalent invite entry path for a device without native scanning. |
| Device list · M8 · `/settings/devices` | `DeviceList` shows name, current-device indicator, last seen, and paired or revoked state. Handset shows one device per row and can use OS biometric unlock. | Device administrator renames or revokes a device from another authorized paired device and sees the impact before confirming. Users manage notification and unlock preferences for their own device. |
| Handset entry and notification · M8 · `/projects/:projectId/work?view=list` and destination review, session or run route | `HandsetShell` restores the selected daemon and project, opens Live work, and handles notification deep links through the same authorized route resolver. Generic lock-screen copy carries minimal context. | Read opens the graph or active runs after unlock. Session and review controls use their own permissions. |

**When empty,** offer pairing when no daemon is attached and show why a selected daemon has no projects. **While loading,** name the pair or relay operation and keep a cancellable progress step. **On error,** expired, used, invalid, or revoked invite states offer the correct next action. **When disconnected,** distinguish unreachable daemon and lost Cloud sync, offer reconnect, and keep only eligible cached data. Revoked sessions return to entry and clear protected cached views.

### Skills, routing, and improvement

| Surface and route | Composition and boundary | Actions and permissions |
| --- | --- | --- |
| Skills and task bundle · M9 · `/projects/:projectId/settings/skills`, `/projects/:projectId/settings/skills/:skillId`, `/projects/:projectId/specs/:specId/skills` | `SkillRegistry` shows version and origin. `TaskSkillBundle` shows selection by tag, traced file or policy, expected context cost, and observed usage. Handset opens a skill or reason from ordered rows. | Read inspects selected skills and applied history. Manage project changes eligible bundles or selection policy and can inspect the affected task scope. |
| Model routing · M7 · `/projects/:projectId/settings/routing?role=` | `RoutingPolicy` shows ordered models, harness choices, account-pool constraints and observed cost by role. Roles include test author, gap critic, worker, overseer and session analyst as available. Handset expands each role and has labelled reorder buttons. | Read inspects permitted applied policy. Manage project edits the order and eligibility, reviews impact and saves a versioned change. A selection preview explains why a route is eligible or constrained. |
| Performance metrics · M4 evidence inputs, M6–M7 loop metrics, M9 growth · `/projects/:projectId/metrics?scope=&range=` | `ProjectMetrics` brings together trace recall, escape rate, override rate, iterations and human minutes where measured. Cost per verified criterion names model spend and the criteria passing hidden tests and staying bug-free for 30 days. Mark cohorts still within that window. Handset uses labelled chart summaries and underlying values. | Read scopes the measured cohort, route or time range and inspects provenance. |
| Session improvement · M9 · `/projects/:projectId/sessions/:sessionId/analysis` | `SessionAnalysis` shows repeated reads, failing tool calls, wrong turns, proposed skills or settings changes, and measured before/after cost or failures. Context compression can be proposed within the same review. | Read inspects the comparison. Manage project reviews, applies or enables scoped automatic changes under policy, and can inspect or revert an applicable prior change. |

**When empty,** explain an empty registry, default routing or insufficient cohort. A lacking post-change measurement is pending. **While loading,** keep policy version and cohort visible while estimates and analysis load. **On error,** show the affected role, inaccessible source or invalid policy without losing edits. **When disconnected,** read the last confirmed policy and metrics as historical. Preserve drafts and require service validation to activate changes.

### Accounts, secrets, permissions, and local audit

| Surface and route | Composition and boundary | Actions and permissions |
| --- | --- | --- |
| Harness account pool · M5 with M9 credential support · `/projects/:projectId/settings/accounts` | `AccountPool` shows alias, harness, eligibility, rate limit or reset, usage and last authentication check. Handset opens one account detail before actions. | Manage credentials adds, reauthenticates or disables an account via the authorized flow. Manage project manages project eligibility. Read access can show sanitized usage only. |
| Secrets and leases · M9 · `/projects/:projectId/settings/secrets`, `/projects/:projectId/settings/secrets/:secretId` | `SecretReferences` shows provider, reference alias, project/session scope, expiry and lease state. New vault input is write-only in the UI. Shell keychain integration can broker device access via Tauri. | Manage credentials configures a vault reference or adapter, tests scoped access, rotates reference and revokes an eligible lease. Confirmation names dependent operations. Existing secrets are represented by metadata. |
| Permission profiles · M9 · `/projects/:projectId/settings/permissions` | `PermissionProfiles` shows harness, project scope, credential TTL, egress allowlist and command approval policy. Handset compares proposed and active settings vertically. | Manage credentials or delegated policy authority saves profile changes and reviews their effect. An authorized human handles destructive-command requests scoped to a live run and the specific operation. |
| Local audit · M9 · `/projects/:projectId/settings/audit?actor=&action=&from=`, `/projects/:projectId/settings/audit/:eventId` | `AuditLog` lists append-only events with who, what, target, session, result and date. Show redacted metadata for secret reads, permission decisions and, when available, infrastructure applies. | Read audit filters and inspects allowed records. Role policy governs any export. |

**When empty,** explain no configured accounts, vault, profiles or events without exposing protected metadata. **While loading,** show authentication, vault access or filtering progress inline. **On error,** distinguish expired auth, vault lock, unavailable provider and denied scope. Keep sanitized information available. **When disconnected,** preserve eligible timestamps and redacted metadata. Wait for the daemon before authenticating, issuing or revoking credentials, or changing policy.

### CI, billing, alerts, and portfolio

| Surface and route | Composition and boundary | Actions and permissions |
| --- | --- | --- |
| CI · M10 · `/projects/:projectId/operations/ci?spec=&commit=` | `CiStatus` lists check, revision or commit, status, provider and linked criteria. Handset surfaces the latest failing records with provenance. | Read inspects the provider run or related criterion with upstream authorization. Manage project configures eligible integrations. |
| Billing · M10 · `/projects/:projectId/operations/billing?spec=&run=&range=` | `BillingBreakdown` shows cost by spec or run, currency, source and last ingestion. Label estimated amounts and rows whose attribution is unknown. Handset opens scoped cost rows with a summary strip. | Read uses cost scope if permitted, changes date filters, and inspects an attribution. Manage project configures the provider and thresholds under policy. |
| Alerts · M10 · `/projects/:projectId/operations/alerts?status=`, `/projects/:projectId/operations/alerts/:alertId` | `AlertInbox` and `AlertDetail` show trigger, impact, related specs, delivery status and a suggested fix when available. Handset opens incident details before the acknowledgement action. | A project operator acknowledges or routes an alert. Manage project configures routing and converts an eligible suggested fix into a linked MonstLoop task draft. |
| Portfolio · M10 · `/portfolio?org=&status=` | `Portfolio` compares permitted projects by latest milestone, verified / in-scope criteria, blocked work and pending decisions. Phone shows one project summary row and expands milestone detail. Unavailable denominators and differing periods are explicit. | Read filters and opens assigned projects. Project administrators configure supported outbound GitHub Issues or Linear sync and inspect results. External trackers link back to the Monst criterion. |

**When empty,** show whether an integration is unset, a period has no data, the alert inbox is clear, or no projects match. **While loading,** give provider panels independent status. **On error,** mark delayed or rejected ingestion at the source and preserve other panels. **When disconnected,** timestamp cached provider records and project totals. Pause acknowledgements, routing changes, and outbound sync while their authority is unavailable.

### Design artifacts, annotation, and visual diff

| Surface and route | Composition and boundary | Actions and permissions |
| --- | --- | --- |
| Design index · M10 · `/projects/:projectId/design?spec=` | `DesignIndex` groups screens by spec and shows reference revision and linked criterion coverage. Handset lists artifact title and status with a contained thumbnail if available. | Read opens approved or permitted draft artifacts. Edit specs requests a design from criteria or starts extraction of candidate criteria from an existing design. |
| Design preview and annotation · M10 · `/projects/:projectId/design/:designId?rev=N&annotation=` | `DesignArtifactFrame` hosts the visual artifact with desktop/handset viewport controls. `AnnotationList` pairs selectable regions with related criteria, comments and disposition. Handset can switch between preview and annotation list. Text anchors give every pin an alternative. | Authorized participants comment or select an element and link a criterion. Edit specs proposes extraction or revision. Review specs handles the resulting spec revision through the regular approval flow. |
| Visual comparison · M10 · `/projects/:projectId/design/:designId/diffs/:diffId` | `DesignDiff` shows reference and captured rendering at matched viewport, criterion, revision, commit and capture time. Desktop supports aligned views and text change rows. Handset switches between reference, actual, and a readable difference list. | Read inspects captures. A reviewer records a disposition when permitted. The check result enters MonstLoop with its own criterion revision and flake/verification state. |

**When empty,** identify missing artifacts, criterion links, reference or capture. **While loading,** reserve the canvas bounds while artifact and annotations resolve. **On error,** keep the criterion list available if an artifact or capture fails. Old annotations on superseded revisions remain identifiable. **When disconnected,** show the last permitted versions, allow draft comments where policy permits, and require the service for submitted annotations and review actions.

### Infrastructure and stress results

| Surface and route | Composition and boundary | Actions and permissions |
| --- | --- | --- |
| Topology · M11 · `/projects/:projectId/infra?environment=&spec=` | `InfraTopology` renders typed-config resources and dependencies with NFR links. The accessible resource list names targets and edge direction. Handset shows this list first with a canvas toggle. | Read inspects environment and associated requirements. Manage project drafts an authorized config change and requests an OpenTofu plan. |
| Plan and apply review · M11 · `/projects/:projectId/infra/plans/:planId` | `InfraPlanReview` presents target, plan identity, baseline revision, generated time, the full proposed additions, changes and removals, and linked NFRs. Group by resource. On handset place environment and removals before the decision. `ApplyJob` links to resulting long-running run and audit event. | Approve apply explicitly approves the exact plan and target or requests changes with a reason. The daemon validates currency, scope and signed-in authority before apply. A changed plan requires new approval. A failed or partial apply shows the last known step and next authorized action. |
| Stress results · M11 · `/projects/:projectId/infra/stress/:resultId` | `StressResults` paints k6 outcomes onto the same topology, with linked latency, throughput, error or cost conditions. Include environment, time window, sample volume and threshold. Handset orders failures by linked requirement and pairs each finding with its measured value. | Read inspects bottlenecks and opens NFR or run provenance. Operate runs requests a stress run where the target and permissions allow. |

**When empty,** explain missing NFR, topology, generated plan or stress run. **While loading,** show planning, applying or testing stage and event time. **On error,** preserve the exact failed plan or result, surface partial application and show the latest environment state returned by the daemon. **When disconnected,** keep last confirmed plan and results visibly dated. Approval and apply require live daemon state. Reconnect to confirm a submission already in progress.

### Monst Cloud collaboration, permissions, and sync

| Surface and route | Composition and boundary | Actions and permissions |
| --- | --- | --- |
| Organization and project membership · M11 · `/orgs`, `/orgs/:orgId`, `/orgs/:orgId/projects/:projectId/access` | `OrgWorkspace` and `ProjectAccess` show organization, shared projects, owning daemon and effective project access. Handset presents one organization or project row at a time. | Org members open their allowed projects. Owners and delegated maintainers manage eligible invitations and project membership. Restricted targets return a safe access response. |
| Co-editing and shared artifacts · M11 · `/projects/:projectId/specs/:specId/edit?base=N`, `/orgs/:orgId/projects/:projectId/artifacts?type=` | `CollaborativeEditor` augments the editor with presence, local-save and sync status, current revision and remote changes. `SharedArtifacts` links permitted design and infra records. Handset keeps the editor or selected artifact primary and summarizes presence. | Maintainers or explicitly authorized editors co-edit through Loro CRDT. Reviewers approve a bound revision through the standard review. Sharing governed by organization policy covers graph, spec docs, metrics, design and infra. Source code and hidden tests stay local by default. |
| Organization roles, SSO and audit · M11 · `/orgs/:orgId/settings/members`, `/orgs/:orgId/settings/sso`, `/orgs/:orgId/settings/audit` | `OrgMembers`, `SingleSignOn` and `OrgAudit` show members, roles and effective scope, OIDC or SAML configuration and audit history. Use accessible role-change previews and date/actor filters on both form factors. | Owners configure access, invitations, SSO and policies. Authorized audit readers inspect or export records. Role edits cite affected project access and require confirmed authority. |
| Local/Cloud sync · M11 · `/orgs/:orgId/projects/:projectId/sync` | `SyncStatus` shows local daemon, shared project, last sync, pending changes, artifact policy and any issue requiring review. On handset the same status opens from the connection control. | Authorized members inspect sync. Maintainers resolve a surfaced conflict where permitted and retry a recoverable transfer. Organization policy controls opt-in and scope for sensitive artifacts. |

**When empty,** offer the permitted join, invitation or sharing step, or explain that a project is local. **While loading,** separate identity verification, membership, document load and sync progress. **On error,** separate SSO failure, revoked membership, permission changes and conflicts involving approved revisions. Keep eligible local drafts. **When disconnected,** the local daemon can continue eligible work and the editor shows queued offline document edits. Revalidate access on reconnect and surface merge outcome. Role changes and Cloud approvals require Cloud authority, and live run and infrastructure control require the owning daemon.

## Implementation boundaries

The M2 viewer uses Dioxus 0.7 server rendering with native HTML links and a local stylesheet. The planned browser bundle uses Dioxus WebAssembly. Tauri 2 wraps the shared UI at M8. Dioxus owns screen layout and route state. The static companion preview illustrates the design from local fixtures.

| Boundary | Responsibility |
| --- | --- |
| Dioxus route and shell | `AppShell`, collapsible `FeatureSidebar` (desktop icon rail on collapse), `HandsetShell`, collapsible `ContextInspector` (handset disclosure), `ReviewQueue`, and route-level error/loading/connection presenters. The shared shell owns the dark palette, toolbar density, handset bottom bar and accessible project drawer. A route maps typed data to its screen. The inspector reuses the selected resource’s detail component in a side panel or a handset disclosure. |
| Client to daemon or Cloud | Share `monst-proto` types. HTTP reads and commands and WebSocket event updates use the typed API. The data layer handles canonical routes, snapshots, event gaps and reconciliation. Services own permissions, stored audit, graph/evidence state, queues, sessions, secret reads, and verdict redaction. |
| Dioxus graph and `monst-ui-graph` | `DependencyView`, `LiveWork`, and `InfraTopology` own typed selections, state, readable list and controls. The wrapper uses Cytoscape.js with ELK through wasm-bindgen to measure, lay out, draw, hit-test, pan and zoom. The wrapper accepts authorized node and edge IDs, labels and styles and returns selected IDs and viewport events. Derive both graph and list from the same data. Wrapper failure leaves the list and navigation available. |
| Editor, visual artifacts and comparisons | Dioxus owns draft state, pin list, viewport controls, annotation records, comparison rows and review flow. The design frame isolates artifact rendering and only emits allowed selection events. Artifact content has no direct access to privileged shell or daemon commands. Infrastructure change lists and textual state matrices remain ordinary UI. |
| Tauri `NativeBridge` | Packaging, window chrome, updates, OS notifications, approved deep links, QR scan and optional folder picker and biometric/keychain integration. Dioxus supplies browser equivalents or a capability message. Every native link passes through the same resource and access checks. |

## Walkthroughs for design review

| Flow | Expected result |
| --- | --- |
| Read a spec | Enter a project, search for a criterion, open its tree location, follow a link, then inspect an earlier revision in the timeline. The original search and selection remain recoverable by Back. |
| Approve a revision | Answer an interview question, close an undefined state/event, and inspect the changed criteria. The reviewer sees the same revision in the decision and any later verdict marks its own revision. |
| Recover a session | A user starts work from the handset, opens a skipped or blocked task from Live work, and safely resumes a session from a durable snapshot after a rate-limit failover. Worker claims and verified criteria retain their separate totals. |
| Settle ambiguity | Open a permission-checked escalation, read the redacted observations and choose request spec clarification. The recorded decision links back to its run and later to the revised criterion. |
| Read evidence | Follow a drift finding from a dashboard through contradictory sources to the affected commit. Compare it with a fresh result and the gate effect. |
| Review a consequential change | Review an infrastructure plan or approve a deferral from handset. Target, affected criteria and changes are visible before the decision, and a stale plan or proposal has an explicit recovery. |
| Recover a connection | In a run, disconnect the handset and reopen the cached view. Its time and controls show their state. Reconnect and reconcile from the service before accepting another input. |
