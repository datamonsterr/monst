#!/usr/bin/env python3
"""Exercise the E2 binaries through Git, MCP stdio, and the browser."""

from contextlib import contextmanager
import argparse
import hashlib
import json
import os
from pathlib import Path
import select
import subprocess
from tempfile import TemporaryDirectory


ROOT = Path(__file__).resolve().parents[2]
EPIC = "01M8HGQKDHYZSGWCNH4J3DNVW5"
TECH = "01M8HGQKDH06HPQ0MS1ZJQ571D"
TASK = "01M8HGQKDHV18Z6J0ERZYAVK7J"
CRITERION = "01M8HGQKDH28YGF4S25PHX9E9B"
EMPTY = "01M8HGQKDHRHXB1NXH05G28TP0"
EPIC_MARKDOWN = f'''---
id: "{EPIC}"
handle: E2
kind: epic
status: draft
---

# E2 Trace and spec search

Browse the [technical spec](TS1-trace.md).
'''
TECH_MARKDOWN = f'''---
id: "{TECH}"
handle: E2.TS1
kind: tech
parent_id: "{EPIC}"
status: draft
---

# E2.TS1 Git tracing

## E2.TS1.T1 Check Git trailers

**ID** `{TASK}`

Inspect static attribution across repository history.

### E2.TS1.T1.AC1 Validate the trailer

**ID** `{CRITERION}`

Report unknown terminal trailers.

## E2.TS1.T2 Index declarations

**ID** `{EMPTY}`

A task with no traced files.
'''


def git(project, *args, success=True, env=None):
    result = subprocess.run(
        ["git", "-C", str(project), *args], capture_output=True, text=True, env=env,
    )
    assert (result.returncode == 0) == success, (args, result.stderr)
    return result


def fixture(project, binary):
    git(project, "init", "-q", "-b", "main")
    git(project, "config", "user.name", "Monst E2 Integration")
    git(project, "config", "user.email", "monst-e2@example.invalid")
    (project / ".gitignore").write_text("/.monst/\n", encoding="utf-8")
    spec_dir = project / "specs/E2-trace-spec-search"
    spec_dir.mkdir(parents=True)
    (spec_dir / "spec.md").write_text(EPIC_MARKDOWN, encoding="utf-8")
    (spec_dir / "TS1-trace.md").write_text(TECH_MARKDOWN, encoding="utf-8")
    for handle, suffix in [("E1", "A"), ("E10", "B"), ("E11", "C")]:
        other = project / "specs" / f"{handle}-ordering"
        other.mkdir()
        (other / "spec.md").write_text(
            EPIC_MARKDOWN.split("Browse")[0].replace(EPIC, EPIC[:-1] + suffix).replace("E2", handle),
            encoding="utf-8",
        )

    hook_dir = project / "scripts/git-hooks"
    hook_dir.mkdir(parents=True)
    for relative in ["scripts/git-hooks/commit-msg", "scripts/monstd-local.sh"]:
        target = project / relative
        target.write_bytes((ROOT / relative).read_bytes())
        target.chmod(0o755)
    git(project, "add", ".")
    git(project, "commit", "-qm", "Baseline fixtures")
    git(project, "config", "core.hooksPath", "scripts/git-hooks")
    started_at = git(project, "rev-parse", "HEAD").stdout.strip()
    env = {**os.environ, "MONSTD": str(binary)}
    (project / "traced.rs").write_text("// @spec E2.TS1.T1\npub fn traced() {}\n", encoding="utf-8")
    (project / "trailer-only.txt").write_text("Static history fixture\n", encoding="utf-8")
    git(project, "add", "traced.rs", "trailer-only.txt")
    assert "missing terminal Spec:" in git(project, "commit", "-qm", "Missing trailer", success=False, env=env).stderr
    assert "unknown Spec handle" in git(project, "commit", "-qm", "Unknown trailer\n\nSpec: E2.TS1.T9", success=False, env=env).stderr
    git(project, "commit", "-qm", "Deliver static trace\n\nSpec: E2.TS1.T1\nSpec: E2.TS1.T1.AC1", env=env)
    revision = git(project, "rev-parse", "HEAD").stdout.strip()
    result = subprocess.run(
        [binary, "--project", project, "trace", "verify-range", "--boundary", started_at],
        capture_output=True, text=True, check=True, timeout=30,
    )
    assert f"{started_at}..{revision}" in result.stderr
    (project / "tag-only.rs").write_text("// @spec E2.TS1.T1\npub fn tag_only() {}\n", encoding="utf-8")
    print("Git hook and delivery range passed", flush=True)
    return revision


class Mcp:
    def __init__(self, process):
        self.process = process
        self.id = 0

    def send(self, message):
        self.process.stdin.write(json.dumps({"jsonrpc": "2.0", **message}) + "\n")
        self.process.stdin.flush()

    def request(self, method, params=None):
        self.id += 1
        request = {"id": self.id, "method": method}
        if params is not None:
            request["params"] = params
        self.send(request)
        ready, _, _ = select.select([self.process.stdout], [], [], 30)
        assert ready, f"timed out calling {method}"
        line = self.process.stdout.readline()
        assert line, f"MCP disconnected during {method}"
        reply = json.loads(line)
        assert reply["id"] == self.id, reply
        return reply

    def tool(self, name, arguments, failure=False):
        reply = self.request("tools/call", {"name": name, "arguments": arguments})
        if failure:
            assert "error" in reply or reply["result"].get("isError"), reply
            return reply
        assert "result" in reply and not reply["result"].get("isError"), reply
        return reply["result"]["structuredContent"]


@contextmanager
def child(args, **kwargs):
    with subprocess.Popen(args, text=True, **kwargs) as process:
        try:
            yield process
        finally:
            if process.poll() is None:
                process.terminate()
                try:
                    process.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    process.kill()
                    process.wait()


def cli(binary, project, *args):
    result = subprocess.run(
        [binary, "spec", "--project", project, *args],
        capture_output=True, text=True, check=True, timeout=30,
    )
    return result.stdout


def check_mcp(binary, cli_binary, project, revision, outside):
    args = [binary, "--project", project, "mcp"]
    with child(args, stdin=subprocess.PIPE, stdout=subprocess.PIPE) as process:
        mcp = Mcp(process)
        initialized = mcp.request("initialize", {
            "protocolVersion": "2025-11-25",
            "capabilities": {},
            "clientInfo": {"name": "monst-e2-integration", "version": "1"},
        })
        assert initialized["result"]["serverInfo"]["name"] == "monst", initialized
        mcp.send({"method": "notifications/initialized"})

        tools = mcp.request("tools/list")["result"]["tools"]
        assert {tool["name"] for tool in tools} == {"spec.search", "spec.context", "spec.status", "spec.create"}
        assert all(tool["inputSchema"]["type"] == "object" for tool in tools)
        assert all(tool["outputSchema"]["type"] == "object" for tool in tools)
        phrase = "unknown terminal trailers"
        search = mcp.tool("spec.search", {"query": phrase})["results"]
        assert [node["id"] for node in search] == [CRITERION], search
        assert cli(cli_binary, project, "search", phrase).strip().split("\t") == [search[0][field] for field in ("handle", "title", "path")]
        assert mcp.tool("spec.search", {"query": "unfindable"}) == {"results": []}
        assert mcp.tool("spec.search", {"query": ""}) == {"results": []}
        by_handle = mcp.tool("spec.status", {"identity": "E2.TS1.T1"})
        assert by_handle == mcp.tool("spec.status", {"identity": TASK})
        assert by_handle["children"][0]["id"] == CRITERION
        rendered = cli(cli_binary, project, "show", TASK)
        assert all(value in rendered for value in [TASK, CRITERION, by_handle["node"]["status"]]), rendered
        context = mcp.tool("spec.context", {"identity": "E2.TS1.T1"})
        assert context == mcp.tool("spec.context", {"identity": TASK})
        assert context["has_static_links"] and context["criteria"][0]["body"] == "Report unknown terminal trailers."
        assert [file["path"] for file in context["files"]] == ["traced.rs", "trailer-only.txt", "tag-only.rs"], context
        assert context["files"][0]["sources"] == [
            {"source": "commit_trailer", "revision": revision},
            {"source": "symbol_tag", "revision": revision},
        ]
        assert context["files"][-1]["sources"] == [{"source": "symbol_tag", "revision": None}]
        empty = mcp.tool("spec.context", {"identity": EMPTY})
        assert not empty["has_static_links"] and empty["files"] == []
        assert "requires a task" in str(mcp.tool("spec.context", {"identity": EPIC}, failure=True))
        assert "unknown spec" in str(mcp.tool("spec.context", {"identity": "E2.TS1.T99"}, failure=True))
        mcp.tool("spec.search", {"query": 42}, failure=True)
        draft = {"kind": "task", "handle": "E2.TS1.T8", "title": "A new draft", "parent": "E2.TS1", "body": "Authored by the shared writer."}
        created = mcp.tool("spec.create", draft)
        source = project / created["path"]
        assert source.is_file() and "Authored by the shared writer." in source.read_text(encoding="utf-8")
        assert created["id"] in cli(cli_binary, project, "show", created["handle"])
        assert mcp.tool("spec.status", {"identity": created["id"]})["node"]["status"] == "draft"
        saved = source.read_bytes()
        mcp.tool("spec.create", draft, failure=True)
        mcp.tool("spec.create", {**draft, "handle": "E2.TS1.T9", "parent": "E2.TS99"}, failure=True)
        mcp.tool("spec.create", {**draft, "handle": "E2.TS1.T9", "path": "../escape.md"}, failure=True)
        (project / "specs/E9-escape").symlink_to(outside, target_is_directory=True)
        mcp.tool("spec.create", {"kind": "epic", "handle": "E9", "title": "Escape"}, failure=True)
        (project / "specs/E9-escape").unlink()
        assert not list(outside.iterdir()) and source.read_bytes() == saved
    print("Live MCP discovery, CLI parity, ranking, errors and Markdown creation passed", flush=True)
    return context


def check_task_hook(project, context):
    session = "fixture-session"
    hook = ROOT / "scripts/claude-task-hook.py"
    env = {**os.environ, "CLAUDE_PROJECT_DIR": str(project)}

    def event(name, **kwargs):
        payload = {"hook_event_name": name, "session_id": session, "cwd": str(project), **kwargs}
        return subprocess.run(
            ["python3", str(hook)], input=json.dumps(payload), env=env, capture_output=True, text=True, timeout=10,
        )

    def start(handle):
        result = event("UserPromptSubmit", prompt=f"Monst task {handle}\n\nInvestigate.")
        assert result.returncode == 0 and handle in result.stdout
        assert event("PreToolUse", tool_name="Read").returncode == 2

    def context_event(name, handle, **kwargs):
        return event(name, tool_name="mcp__monst__spec_context", tool_input={"identity": handle}, **kwargs)

    start("E2.TS1.T1")
    assert context_event("PreToolUse", "E2.TS1.T2").returncode == 2
    assert context_event("PreToolUse", "E2.TS1.T1").returncode == 0
    assert context_event("PostToolUseFailure", "E2.TS1.T1").returncode == 2
    assert event("PreToolUse", tool_name="Read").returncode == 2
    assert context_event("PostToolUse", "E2.TS1.T1", tool_response=[{"type": "text", "text": json.dumps(context)}], tool_use_id="fixture-tool-1").returncode == 0
    assert event("PreToolUse", tool_name="Read").returncode == 0
    start("E2.TS1.T2")
    assert context_event("PostToolUse", "E2.TS1.T2", tool_response={"structuredContent": context}).returncode == 2
    assert event("PreToolUse", tool_name="Bash").returncode == 2
    second = {**context, "task": {**context["task"], "handle": "E2.TS1.T2", "id": EMPTY}}
    assert context_event("PostToolUse", "E2.TS1.T2", tool_response={"structuredContent": second}, tool_use_id="fixture-tool-2").returncode == 0
    log = project / ".git/monst-claude/starts.jsonl"
    records = [json.loads(line) for line in log.read_text(encoding="utf-8").splitlines()]
    assert [(entry["session_id"], entry["task"]) for entry in records] == [(session, "E2.TS1.T1"), (session, "E2.TS1.T2")]
    print("Claude hook event replay passed for two tasks in one session", flush=True)


def check_browser(binary, project, revision, engine, executable, screenshots, axe_script):
    from playwright.sync_api import expect, sync_playwright

    def markdown():
        return {path: hashlib.sha256(path.read_bytes()).hexdigest() for path in (project / "specs").rglob("*.md")}

    def review_screen(page, name):
        if axe_script:
            page.evaluate(axe_script)
            violations = page.evaluate("""async () => {
                const tags = ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa'];
                const result = await axe.run(document, {runOnly: {type: 'tag', values: tags}});
                return result.violations.map(({id, nodes}) => ({id, targets: nodes.map(node => node.target)}));
            }""")
            assert not violations, (name, violations)
        if screenshots:
            page.screenshot(path=screenshots / f"{name}.png", animations="disabled")

    before = markdown()
    status = git(project, "status", "--porcelain=v1", "--", "specs").stdout
    args = [binary, "--project", project, "--listen", "127.0.0.1:0"]
    with child(args, stderr=subprocess.PIPE) as process:
        ready, _, _ = select.select([process.stderr], [], [], 30)
        assert ready, "viewer did not start"
        line = process.stderr.readline().strip()
        assert line.startswith("Monst is ready at "), line
        homepage = line.removeprefix("Monst is ready at ")
        specs = f"{homepage}/projects/local/specs"
        url = f"{specs}/{TASK}"
        with sync_playwright() as playwright:
            browser = getattr(playwright, engine).launch(executable_path=executable)
            page = browser.new_page(viewport={"width": 1440, "height": 1000}, color_scheme="light")
            errors = []
            external = []
            page.on("pageerror", lambda error: errors.append(str(error)))
            page.on("request", lambda request: external.append(request.url) if not request.url.startswith(homepage) else None)
            page.goto(homepage)
            page.get_by_role("link", name="Browse specs").click()
            expect(page.get_by_role("heading", name="Specs", exact=True)).to_be_visible()
            assert page.locator(".app-topbar").bounding_box()["height"] == 46
            assert page.locator("html").evaluate("(html) => getComputedStyle(html).backgroundColor") == "rgb(16, 18, 17)"
            assert page.get_by_role("navigation", name="Views", exact=True).count() == 0
            outline = page.get_by_role("navigation", name="Project navigation")
            assert outline.locator(".tree-list").first.locator(":scope > li > .tree-row .tree-handle").all_text_contents() == ["E1", "E2", "E10", "E11"]
            expand = outline.get_by_role("button", name="Toggle E2 children", exact=True)
            expect(expand).to_have_attribute("aria-expanded", "false")
            expand.focus()
            expand.press("Enter")
            expect(expand).to_have_attribute("aria-expanded", "true")
            expect(outline.get_by_role("link", name="E2.TS1 Git tracing")).to_be_visible()
            outline.get_by_role("link", name="E2 Trace and spec search").click()
            outline.get_by_role("link", name="E2.TS1 Git tracing").click()
            outline.get_by_role("link", name="E2.TS1.T1 Check Git trailers").click()
            expect(page).to_have_url(url)
            expect(page.get_by_role("heading", name="Check Git trailers")).to_be_visible()
            assert page.locator("h1").count() == 1
            assert page.get_by_role("navigation", name="Breadcrumb").count() == 0
            expect(page.get_by_role("complementary", name="Selection details").get_by_role("link", name="E2.TS1 Git tracing")).to_be_visible()
            expect(page.get_by_text("Inspect static attribution across repository history.")).to_be_visible()
            expect(page.get_by_role("main").get_by_role("link", name="E2.TS1.T1.AC1 Validate the trailer")).to_be_visible()
            expect(page.get_by_text("traced.rs", exact=True)).to_be_visible()
            expect(page.get_by_text("Symbol tag", exact=True).first).to_be_visible()
            expect(page.get_by_text("Commit trailer", exact=True).first).to_be_visible()
            traced_file = page.locator(".evidence-record").filter(has=page.get_by_text("traced.rs", exact=True))
            traced_file.get_by_text("Symbols (1)", exact=True).click()
            expect(page.get_by_text("traced", exact=True)).to_be_visible()
            page.reload()
            expect(page).to_have_url(url)
            expect(outline.locator('a[aria-current="page"]').last).to_contain_text("E2.TS1.T1")
            page.get_by_role("navigation", name="Spec detail views").get_by_text("Links", exact=True).click()
            expect(page).to_have_url(url + "/links")
            page.get_by_role("link", name="Deliver static trace").click()
            expect(page).to_have_url(url + "/timeline#event-" + revision)
            expect(page.get_by_text(revision, exact=True)).to_be_visible()
            expect(page.locator("time")).to_have_attribute("datetime", git(project, "show", "-s", "--format=%cI", revision).stdout.strip())
            review_screen(page, "spec-timeline")
            page.goto(f"{specs}/E2.TS1.T2/timeline")
            expect(page).to_have_url(f"{specs}/{EMPTY}/timeline")
            expect(page.get_by_text("No timeline events for this spec.")).to_be_visible()
            page.goto(f"{specs}/{EMPTY}/links")
            expect(page.get_by_text("No static file links for this spec.")).to_be_visible()
            response = page.goto(f"{specs}/unresolved")
            assert response.status == 404
            expect(page.get_by_role("alert")).to_contain_text("No indexed spec")
            page.goto(specs)
            page.get_by_role("link", name="Graph", exact=True).click()
            graph = page.get_by_role("region", name="Spec graph")
            assert graph.locator(".graph-branches .mono").all_text_contents() == ["E1", "E2", "E10", "E11"]
            graph.get_by_role("link", name="Expand E2 in graph").click()
            graph.get_by_role("link", name="Expand E2.TS1 in graph").click()
            review_screen(page, "spec-graph")
            graph.get_by_role("link", name="E2.TS1.T1 Check Git trailers").click()
            expect(page).to_have_url(url)
            page.keyboard.press("/")
            search = page.get_by_role("searchbox", name="Search specs")
            expect(search).to_be_focused()
            search.fill("unknown terminal trailers")
            search.press("Enter")
            expect(page.get_by_text("1 result", exact=True)).to_be_visible()
            assert page.get_by_role("searchbox").count() == 1
            expect(page.get_by_role("main").get_by_role("link", name="E2.TS1.T1.AC1 Validate the trailer")).to_be_visible()
            handset = browser.new_page(
                viewport={"width": 390, "height": 844}, has_touch=True, color_scheme="light",
            )
            handset.on("pageerror", lambda error: errors.append(str(error)))
            handset.on("request", lambda request: external.append(request.url) if not request.url.startswith(homepage) else None)
            handset.goto(homepage)
            expect(handset.locator(".app-topbar")).to_be_visible()
            expect(handset.get_by_role("navigation", name="Views", exact=True)).to_have_count(0)
            handset.goto(url)
            expect(handset.get_by_role("heading", name="Check Git trailers")).to_be_visible()
            assert handset.get_by_role("searchbox").count() == 0
            assert handset.get_by_role("navigation", name="Project navigation").count() == 0
            views = handset.get_by_role("navigation", name="Views", exact=True)
            expect(views).to_be_visible()
            expect(handset.locator(".app-topbar")).to_be_hidden()
            assert handset.locator("html").evaluate("(html) => getComputedStyle(html).colorScheme") == "dark"
            assert views.get_by_role("link").all_text_contents() == ["Specs", "Search"]
            nav_bounds = views.bounding_box()
            assert nav_bounds["y"] + nav_bounds["height"] == 844 and nav_bounds["height"] <= 60
            specs_link = views.get_by_role("link", name="Specs", exact=True)
            search_link = views.get_by_role("link", name="Search", exact=True)
            menu = views.get_by_role("button", name="Menu", exact=True)
            expect(specs_link).to_have_attribute("aria-current", "page")
            for target in (specs_link, search_link, menu):
                bounds = target.bounding_box()
                assert bounds["height"] >= 44 and bounds["width"] >= 44, bounds
            review_screen(handset, "spec-handset")
            menu.focus()
            handset.keyboard.press("Enter")
            sheet = handset.get_by_role("dialog")
            expect(sheet).to_be_visible()
            expect(sheet.get_by_role("button", name="Close menu")).to_be_focused()
            assert sheet.bounding_box()["height"] > 700
            expect(sheet.get_by_role("link", name="All projects")).to_be_visible()
            expect(sheet.get_by_role("link", name="E2.TS1.T1.AC1 Validate the trailer")).to_be_visible()
            review_screen(handset, "spec-handset-menu")
            for key in ("Shift+Tab", "Tab"):
                handset.keyboard.press(key)
                assert sheet.evaluate("(dialog) => dialog.contains(document.activeElement)")
            handset.keyboard.press("Escape")
            expect(sheet).to_have_count(0)
            expect(menu).to_be_focused()
            expect(menu).to_have_attribute("aria-expanded", "false")
            menu.click()
            sheet.get_by_role("button", name="Close menu").click()
            expect(menu).to_be_focused()
            search_link.click()
            expect(handset.get_by_role("heading", name="Search specs")).to_be_visible()
            expect(search_link).to_have_attribute("aria-current", "page")
            expect(handset.get_by_role("searchbox", name="Query")).to_be_visible()
            specs_link.click()
            expect(handset).to_have_url(specs)
            handset.get_by_role("link", name="Graph", exact=True).click()
            expect(handset.get_by_role("region", name="Spec graph")).to_be_visible()
            handset.goto(url + "/links")
            expect(handset.get_by_text("traced.rs", exact=True)).to_be_visible()
            handset.goto(url + "/timeline")
            expect(handset.get_by_text(revision, exact=True)).to_be_visible()
            assert handset.evaluate("document.documentElement.scrollWidth === innerWidth")
            assert not errors and not external, (errors, external)
            browser.close()
    assert markdown() == before and git(project, "status", "--porcelain=v1", "--", "specs").stdout == status
    print(f"Playwright {engine}: navigation, direct links, search, static trace, timeline, errors, dark handset menu, focus and read-only Markdown passed", flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--monstd", type=Path, required=True)
    parser.add_argument("--monst", type=Path, required=True)
    parser.add_argument("--browser", choices=("chromium", "webkit", "firefox"), default="chromium")
    parser.add_argument("--browser-executable", type=Path)
    parser.add_argument("--screenshots", type=Path)
    parser.add_argument("--axe-script", type=Path)
    args = parser.parse_args()
    if args.screenshots:
        args.screenshots.mkdir(parents=True, exist_ok=True)
    axe_script = args.axe_script.read_text(encoding="utf-8") if args.axe_script else None
    with TemporaryDirectory(prefix="monst-e2-") as folder:
        project = Path(folder) / "project"
        outside = Path(folder) / "outside"
        project.mkdir()
        outside.mkdir()
        daemon = args.monstd.resolve()
        revision = fixture(project, daemon)
        context = check_mcp(daemon, args.monst.resolve(), project, revision, outside)
        check_task_hook(project, context)
        check_browser(daemon, project, revision, args.browser, args.browser_executable, args.screenshots, axe_script)


if __name__ == "__main__":
    main()
