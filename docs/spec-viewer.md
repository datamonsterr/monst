# Trace and browse Monst specs

## Start the local viewer

From the checkout, run:

```sh
scripts/monstd-local.sh
```

Open `http://127.0.0.1:7824/projects`. The daemon attaches one worktree. Use
`monstd --project /path/to/checkout --listen 127.0.0.1:7824` when running the
binary directly. It creates and refreshes the same spec index used by
[`monst spec`](spec-cli.md). The browser process reads the committed index.
Rerun `scripts/monstd-local.sh trace reconcile` to refresh the spec and trace
data after source or commit changes. The checkout label in the viewer shows the
revision captured at startup.

The local project is `local`. The outline is at `/projects/local/specs`, with a
graph at `?view=graph`. A spec has a permanent URL
`/projects/local/specs/<ULID>`. A handle at the same route redirects to the
canonical ULID. Add `/links` or `/timeline` to inspect attribution. Events are
ordered by Git committer time from newest to oldest, with the full commit ID in
ascending order when times match. A timeline row can be linked with
`#event-<commit-id>`. Search uses the same full-text index as the CLI. Press
`/` to focus search on desktop. On handset, **Search** is in the bottom bar and
**Menu** opens the project and spec tree.

A commit trailer attributes a commit and its changed paths to the named spec.
A tag such as `// @spec E2.TS1.T3` in a comment immediately above a named Rust
declaration attributes both the declaration and its file. An intervening blank
line starts a new comment group. A Rust attribute attached to the declaration
can appear between the tag and the item. The trace index labels both sources as
static. Git file links remain available at their original commit when a working
file is edited or removed. A tag from an edited or untracked file records
working-tree attribution without a commit ID. The worktree-specific trace database lives at
`$(git rev-parse --absolute-git-dir)/monst-trace.sqlite`. Reconciliation reports
unresolved trailers and tags with their commit or file and line.

## Validate delivery commits

In a standalone checkout, install the project hook with:

```sh
git config --local core.hooksPath scripts/git-hooks
```

If using a linked worktree, keep other worktrees' hooks independent by configuring
`core.hooksPath` with `git config --worktree` when `extensions.worktreeConfig` is
already enabled, or by passing `git -c core.hooksPath=scripts/git-hooks commit`
for a delivery commit. Existing hook installations can call
`scripts/monstd-local.sh trace validate-message "$1"` from their `commit-msg`
hook.

Use a blank line before the terminal trailer block. Use a separate trailer for
each referenced task or criterion:

```text
Build the spec trace verifier

Spec: E2.TS1.T1
Spec: E2.TS1.T1.AC2
```

Check every reachable delivery commit, including those created without the
hook:

```sh
scripts/monstd-local.sh trace verify-range
```

The command reports the commit count and checked range on success, or each
offending commit and diagnostic on failure. The activation commit is recorded in
`.monst-trace-base`. Use `--boundary <commit>` for a different project or a
checkout with different delivery ancestry.

## Use the local MCP tools

A stdio client can launch `scripts/monstd-local.sh mcp`. To use a previously built
binary, set `MONSTD` to its absolute path. The project MCP configuration adds the
same server as `monst` for Claude Code.

| Tool | Input | Structured result |
| --- | --- | --- |
| `spec.search` | `query`, a literal full-text phrase | `results` with ULID, handle, kind, title, status, parent ID and relative Markdown path |
| `spec.status` | `identity`, a handle or ULID | `node` and its immediate `children`, each with identity, status and source |
| `spec.context` | `identity`, a task handle or ULID | `task`, task Markdown `body`, `criteria` with Markdown bodies, ranked `files`, and `has_static_links` |
| `spec.create` | `kind` (`epic`, `tech`, `task`, `criterion`), `handle`, single-line `title`, optional parent handle or ULID as `parent`, optional Markdown `body` | Created draft's `id`, `handle`, and repository-relative `path` |

Search with no matches returns an empty array. Context combines files linked to
the task or its immediate criteria and includes every distinct attribution for
each file. Commit trailer paths precede tag-only paths. Paths with the same
source rank sort in ascending order. An untraced task still returns its
criteria with empty `files` and `has_static_links: false`. The authoring tool
lets the shared Markdown writer choose the path.

## Start or resume a delivery task in Claude Code

```sh
scripts/claude-task.sh E2.TS1.T1 "Verify the delivery trailer workflow."
scripts/claude-task.sh --resume <session-id> E2.TS1.T2 "Review Rust symbol attribution."
```

The launcher supplies the task handle and selects the checkout's Monst MCP
server. In an existing Claude Code conversation with the server enabled, start
each task with `Monst task E2.TS1.T2` on the first prompt line. The
`UserPromptSubmit` hook binds the task to the current session. Repository tool
calls remain blocked until that task's `spec.context` call succeeds. If context
fails, fix MCP or the task handle and retry with a fresh task-start prompt.

Successful starts are appended to the worktree's
`$(git rev-parse --absolute-git-dir)/monst-claude/starts.jsonl` with the task,
spec ID, session ID, and Claude tool-use ID. Use `--print` for a scripted launch
that returns the Claude session ID in JSON.

## Run the integration checks

Build the binaries, install the Playwright Python package with its Chromium
engine, and run:

```sh
cargo build --locked -p monst-cli -p monst-daemon
python3 -m playwright install chromium
python3 tests/e2/check.py --monst target/debug/monst --monstd target/debug/monstd
```

Use the binary paths in Cargo's configured target directory if it differs from
`target`. Pass `--browser webkit` to run with an installed WebKit engine. The
check uses a temporary repository for Git hook, MCP, Claude hook replay and
viewer verification. It compares Markdown content and Git status before and
after browser navigation.
