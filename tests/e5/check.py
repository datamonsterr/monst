#!/usr/bin/env python3
"""Exercise the E5 Monstrator UI through desktop, handset, composer, and offline flows."""

import argparse
from contextlib import contextmanager
import json
from pathlib import Path
import re
import select
import shutil
import subprocess
import sys


ROOT = Path(__file__).resolve().parents[2]
FIXTURE = ROOT / "scripts/fixtures/monstrator.py"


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


def review_screen(page, name, screenshots, axe_script):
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


def assert_no_horizontal_overflow(page, label):
    metrics = page.evaluate("""() => ({
        innerWidth: window.innerWidth,
        scrollWidth: document.documentElement.scrollWidth,
        overflow: Array.from(document.querySelectorAll("main *"))
            .filter((el) => {
                const box = el.getBoundingClientRect();
                return box.width > 0 && Math.max(box.right, box.left + el.scrollWidth) > window.innerWidth + 1;
            })
            .slice(0, 12)
            .map((el) => ({
                tag: el.tagName.toLowerCase(),
                className: el.className,
                offsetWidth: el.offsetWidth,
                scrollWidth: el.scrollWidth,
                right: Math.round(el.getBoundingClientRect().right * 100) / 100,
            })),
    })""")
    assert metrics["scrollWidth"] == metrics["innerWidth"] and not metrics["overflow"], (label, metrics)


def check_handset(handset, homepage, screenshots, axe_script):
    from playwright.sync_api import expect

    project = f"{homepage}/projects/local"
    handset.goto(f"{project}/work")
    expect(handset.locator("[data-conversation-stream]")).to_be_visible()
    views = handset.get_by_role("navigation", name="Views", exact=True)
    expect(views).to_be_visible()
    expect(handset.locator(".app-topbar")).to_be_hidden()
    assert handset.get_by_role("navigation", name="Project navigation").count() == 0
    assert_no_horizontal_overflow(handset, "390px initial work view")

    nav_bounds = views.bounding_box()
    assert nav_bounds["y"] + nav_bounds["height"] == 844 and nav_bounds["height"] <= 60
    assert views.evaluate("(nav) => getComputedStyle(nav).backgroundColor") == "rgb(24, 27, 25)"
    destinations = {
        "Specs": ("specs", "Specs"),
        "Accounts": ("settings/accounts", "Eligible provider accounts"),
        "Search": ("search", "Search specs"),
        "Sessions": ("sessions", "Sessions"),
        "Work": ("work", None),
    }
    menu = views.get_by_role("button", name="Menu", exact=True)
    assert views.get_by_role("link").count() == len(destinations)
    for target in [menu, *(views.get_by_role("link", name=name, exact=True) for name in destinations)]:
        bounds = target.bounding_box()
        assert bounds["height"] >= 44 and bounds["width"] >= 44, bounds
        assert bounds["x"] >= 0 and bounds["x"] + bounds["width"] <= 390, bounds

    for name, (route, heading) in destinations.items():
        link = views.get_by_role("link", name=name, exact=True)
        link.tap()
        expect(handset).to_have_url(f"{project}/{route}")
        expect(link).to_have_attribute("aria-current", "page")
        expect(views.get_by_role("link")).to_have_count(len(destinations))
        expect(views.locator('[aria-current="page"]')).to_have_count(1)
        if heading:
            expect(handset.get_by_role("heading", name=heading, exact=True)).to_be_visible()
        if name in ("Specs", "Search"):
            menu.tap()
            drawer = handset.get_by_role("dialog")
            expect(drawer.get_by_text("Session controls", exact=True)).to_be_visible()
            drawer.get_by_role("button", name="Close menu").click()
            expect(menu).to_be_focused()

    composer = handset.locator("[data-composer-input]")
    composer.scroll_into_view_if_needed()
    composer.tap()
    expect(composer).to_be_focused()
    composer.blur()
    review_screen(handset, "work-handset", screenshots, axe_script)

    disclosure = handset.locator("[data-inspector-disclosure]")
    expect(disclosure).not_to_have_attribute("open", "")
    summary = disclosure.locator("summary")
    assert summary.bounding_box()["height"] >= 44
    summary.tap()
    expect(disclosure).to_have_attribute("open", "")
    summary.tap()
    handset.evaluate("window.scrollTo(0, 0)")

    menu.focus()
    handset.keyboard.press("Enter")
    drawer = handset.get_by_role("dialog")
    expect(drawer).to_be_visible()
    close = drawer.get_by_role("button", name="Close menu")
    expect(close).to_be_focused()
    assert drawer.bounding_box()["height"] >= 0.85 * 844
    expect(drawer.get_by_role("link", name="All projects")).to_be_visible()
    project_group = drawer.get_by_role("group", name="Monst", exact=True)
    group_toggle = project_group.locator("summary")
    assert group_toggle.bounding_box()["height"] >= 44
    run = project_group.get_by_role("link", name=re.compile("Session controls"))
    expect(run).to_be_visible()
    assert run.bounding_box()["height"] >= 44
    group_toggle.tap()
    expect(run).to_be_hidden()
    close.focus()
    handset.keyboard.press("Shift+Tab")
    expect(group_toggle).to_be_focused()
    handset.keyboard.press("Tab")
    expect(close).to_be_focused()
    group_toggle.tap()
    expect(run).to_be_visible()
    review_screen(handset, "work-handset-drawer", screenshots, axe_script)

    close.focus()
    for key in ("Shift+Tab", "Tab"):
        handset.keyboard.press(key)
        assert drawer.evaluate("(dialog) => dialog.contains(document.activeElement)")
    handset.keyboard.press("Escape")
    expect(drawer).to_have_count(0)
    expect(menu).to_be_focused()
    expect(menu).to_have_attribute("aria-expanded", "false")

    menu.tap()
    run.tap()
    expect(handset).to_have_url(re.compile(r"/projects/local/work\?inspect="))
    expect(handset.get_by_role("heading", name="Session controls", exact=True)).to_be_visible()
    expect(drawer).to_have_count(0)

    handset.set_viewport_size({"width": 320, "height": 640})
    assert_no_horizontal_overflow(handset, "320px canceled session controls")
    for target in (menu, *views.get_by_role("link").all()):
        bounds = target.bounding_box()
        assert bounds["width"] >= 44 and bounds["x"] + bounds["width"] <= 320, bounds

    fallback_font = handset.add_style_tag(content=':root { --font-body: "DejaVu Sans", sans-serif; }')
    try:
        assert_no_horizontal_overflow(handset, "320px wide fallback font")
        select = handset.locator("[data-composer-select]")
        select.evaluate("""(menu) => {
            menu.add(new Option(
                "/start consolidate-remote-worker-checkpoints — Start consolidate-remote-worker-checkpoints",
                "probe:consolidate-remote-worker-checkpoints"
            ));
        }""")
        try:
            assert_no_horizontal_overflow(handset, "320px wide fallback font and long composer command")
            assert handset.locator(".workspace-main").evaluate(
                "(main) => getComputedStyle(main).overflowX"
            ) == "visible"
            for target in (menu, *views.get_by_role("link").all()):
                bounds = target.bounding_box()
                assert bounds["width"] >= 44 and bounds["x"] + bounds["width"] <= 320, bounds
        finally:
            select.evaluate(
                '(menu) => menu.querySelector(\'option[value="probe:consolidate-remote-worker-checkpoints"]\')?.remove()'
            )
    finally:
        fallback_font.evaluate("(element) => element.remove()")


def check_handset_drawer_scroll(handset, monstd, repo, fixture_root, sessions):
    from playwright.sync_api import expect

    config = json.loads(sessions.read_text())
    config["orchestrator"]["state_directory"] = str(fixture_root / "drawer-state")
    config["orchestrator"]["worktree_directory"] = str(fixture_root / "drawer-worktrees")
    drawer_config = fixture_root / "drawer-sessions.json"
    drawer_config.write_text(json.dumps(config))
    drawer_config.chmod(0o600)
    with child([
        str(monstd), "--project", str(repo), "--sessions", str(drawer_config), "--listen", "127.0.0.1:0",
    ], stderr=subprocess.PIPE) as process:
        ready, _, _ = select.select([process.stderr], [], [], 30)
        assert ready, "long drawer fixture did not start"
        line = process.stderr.readline().strip()
        assert line.startswith("Monst is ready at "), line
        homepage = line.removeprefix("Monst is ready at ")
        commands = f"{homepage}/api/projects/local/sessions/commands"
        runs = []
        # This task waits for a dependency, so it can be staged and canceled without a worker.
        for index in range(18):
            started = handset.request.post(commands, data={
                "request_id": f"drawer-start-{index}",
                "command": {"type": "start", "task": "checkpoint-handoff"},
            })
            assert started.ok, started.text()
            runs.append(started.json()["run"])
            canceled = handset.request.post(commands, data={
                "request_id": f"drawer-cancel-{index}",
                "command": {"type": "cancel", "run": runs[-1]},
            })
            assert canceled.ok, canceled.text()
        assert len(set(runs)) == 18

        handset.set_viewport_size({"width": 390, "height": 844})
        handset.goto(f"{homepage}/projects/local/work")
        handset.get_by_role("button", name="Menu", exact=True).tap()
        drawer = handset.get_by_role("dialog")
        close = drawer.get_by_role("button", name="Close menu")
        expect(close).to_be_visible()
        project_group = drawer.get_by_role("group", name="Monst", exact=True)
        expect(project_group.get_by_role("link")).to_have_count(len(runs))
        last = project_group.get_by_role("link").last
        expect(last).not_to_be_in_viewport()
        last.scroll_into_view_if_needed()
        expect(last).to_be_in_viewport()
        expect(close).to_be_in_viewport()
        assert drawer.locator(".project-menu-body").evaluate("(body) => body.scrollTop > 0")
        last_url = last.get_attribute("href")
        last.tap()
        expect(handset).to_have_url(homepage + last_url)
        expect(handset.get_by_role("heading", name="Checkpoint handoff", exact=True)).to_be_visible()


def check_e5(monstd, browser_name, executable, screenshots, axe_script):
    from playwright.sync_api import expect, sync_playwright

    prep = subprocess.run(
        [sys.executable, str(FIXTURE), "prepare", "--hold-seconds", "90"],
        capture_output=True, text=True, check=True, timeout=30,
    )
    fixture_root = Path(prep.stdout.strip())
    try:
        repo = fixture_root / "project"
        sessions = fixture_root / "sessions.json"
        args = [
            str(monstd),
            "--project", str(repo),
            "--sessions", str(sessions),
            "--listen", "127.0.0.1:0",
        ]
        with child(args, stderr=subprocess.PIPE) as process:
            ready, _, _ = select.select([process.stderr], [], [], 30)
            assert ready, "monstd did not start"
            line = process.stderr.readline().strip()
            assert line.startswith("Monst is ready at "), line
            homepage = line.removeprefix("Monst is ready at ")

            subprocess.run(
                [sys.executable, str(FIXTURE), "stage", homepage],
                check=True, timeout=20,
            )
            subprocess.run(
                [sys.executable, str(FIXTURE), "wait", homepage],
                check=True, timeout=25,
            )

            with sync_playwright() as playwright:
                browser = getattr(playwright, browser_name).launch(executable_path=executable)
                errors = []
                external = []

                def attach_listeners(p):
                    p.on("pageerror", lambda err: errors.append(str(err)))
                    p.on(
                        "request",
                        lambda req: external.append(req.url)
                        if not req.url.startswith(homepage) and not req.url.startswith("ws://127.0.0.1")
                        else None,
                    )

                page = browser.new_page(viewport={"width": 1440, "height": 1000}, color_scheme="light")
                attach_listeners(page)

                # 1. Start on Specs and verify collapsible left feature sidebar + icon rail
                page.goto(f"{homepage}/projects/local/specs")
                assert page.locator(".app-topbar").bounding_box()["height"] == 46
                assert page.locator("html").evaluate("(el) => getComputedStyle(el).backgroundColor") == "rgb(16, 18, 17)"
                sidebar = page.get_by_role("navigation", name="Project navigation")
                expect(sidebar.get_by_role("link", name="Specs")).to_be_visible()
                expect(sidebar.get_by_role("link", name="Work")).to_be_visible()

                toggle = page.locator("[data-sidebar-toggle]")
                expect(toggle).to_have_attribute("aria-expanded", "true")
                expanded_width = sidebar.bounding_box()["width"]
                assert expanded_width >= 220, expanded_width

                toggle.click()
                expect(toggle).to_have_attribute("aria-expanded", "false")
                collapsed_width = sidebar.bounding_box()["width"]
                assert collapsed_width <= 64, collapsed_width
                expect(sidebar.get_by_role("link", name="Work")).to_be_visible()

                # Navigate via icon rail directly to Live work
                sidebar.get_by_role("link", name="Work").click()
                expect(page).to_have_url(f"{homepage}/projects/local/work")
                expect(toggle).to_have_attribute("aria-expanded", "false")
                review_screen(page, "work-sidebar-collapsed", screenshots, axe_script)

                # Restore sidebar via Ctrl+B
                page.keyboard.press("Control+b")
                expect(toggle).to_have_attribute("aria-expanded", "true")
                assert sidebar.bounding_box()["width"] >= 220

                # 2. Conversation-first Live work surface
                assert page.locator("h1").count() == 1
                expect(page.get_by_text("Live daemon stream connected")).to_be_visible()
                expect(page.get_by_text("Approved commands only")).to_be_visible()

                # Switch to the session-control run in the left Fleet sidebar
                sidebar.locator(".work-thread-link", has_text="Session controls").click()
                expect(page.locator("h1")).to_contain_text("Session controls")
                stream = page.locator("[data-conversation-stream]")
                expect(stream.get_by_text("Session controls", exact=True)).to_have_count(0)
                expect(stream).to_contain_text("Resumed from the saved checkpoint on local-maple")
                expect(stream).to_contain_text("Verification unavailable")
                expect(stream).to_contain_text("Decision · Event sequence")
                review_screen(page, "work-session", screenshots, axe_script)

                # 3. Right run context & controls collapsible panel
                inspector = page.get_by_role("complementary", name="Run context & controls")
                expect(inspector).to_be_visible()
                context_toggle = page.locator(".work-workbench-head [data-inspector-toggle]")
                expect(context_toggle).to_have_attribute("aria-expanded", "true")
                context_toggle.click()
                expect(context_toggle).to_have_attribute("aria-expanded", "false")
                expect(inspector).to_be_hidden()
                context_toggle.click()
                expect(context_toggle).to_have_attribute("aria-expanded", "true")
                expect(inspector).to_be_visible()

                # 4. Contextual bottom composer:
                # - Enter in empty composer field must NOT submit
                # - Freeform chat is rejected inline
                # - Explicit /pause or button submit executes the real typed command
                composer_input = page.locator("[data-composer-input]")
                expect(composer_input).to_have_attribute("placeholder", "Type / for approved commands")
                before_url = page.url
                composer_input.focus()
                composer_input.press("Enter")
                expect(page).to_have_url(before_url)
                feedback = page.locator("[data-composer-feedback]")
                expect(feedback).to_be_visible()

                composer_input.fill("please refactor everything")
                composer_input.press("Enter")
                expect(feedback).to_be_visible()
                expect(feedback).to_contain_text("Freeform worker chat is not supported in E5")

                composer_input.fill("/")
                slash_menu = page.locator("[data-composer-menu]")
                expect(slash_menu).to_be_visible()
                expect(slash_menu).to_contain_text("/pause")
                composer_input.fill("/pause")

                # Keep a second view on the same run to exercise live command updates
                # even if the pause completes before the POST redirect renders.
                live_view = browser.new_page()
                attach_listeners(live_view)
                live_view.goto(page.url)
                expect(live_view.locator("[data-composer-submit]")).to_have_text("Pause session")

                composer_input.press("Enter")
                expect(page).to_have_url(re.compile(r"/projects/local/work\?inspect="))
                expect(page.locator("[data-active-run-state]")).to_have_text("Paused")
                live_state = live_view.locator("[data-active-run-state]")
                expect(live_state).to_have_text("Paused")
                expect(live_view.locator("[data-composer-submit]")).to_have_text("Resume session")

                # Capture duplicate submissions before navigation, while the same form is open.
                requests = live_view.locator("[data-work-composer]").evaluate("""(form) => {
                    const input = form.querySelector('[data-composer-input]');
                    const requests = [];
                    const capture = (event) => {
                        event.preventDefault();
                        requests.push(Object.fromEntries(new FormData(form)));
                    };
                    form.addEventListener('submit', capture);
                    for (const command of ['', '', '/cancel', '/cancel']) {
                        input.value = command;
                        form.requestSubmit();
                    }
                    input.value = '';
                    form.removeEventListener('submit', capture);
                    return requests;
                }""")
                resume, resume_retry, cancel, cancel_retry = requests
                assert resume == resume_retry and cancel == cancel_retry, requests
                assert resume["action"] == "resume" and cancel["action"] == "cancel", requests
                assert resume["target"] == cancel["target"], requests
                assert resume["request_id"] and cancel["request_id"], requests
                assert resume["request_id"] != cancel["request_id"], requests

                # Clicking primary submit button with empty input executes selected command (/resume)
                expect(composer_input).to_have_value("")
                submit = page.locator("[data-composer-submit]")
                expect(submit).to_have_text("Resume session")
                submit.click()
                expect(page.locator("[data-active-run-state]")).to_contain_text(re.compile(r"Starting|Running|Queued"))

                # Cancellation is still available as an explicit command on the live view.
                expect(live_state).to_have_text("Running")
                live_input = live_view.locator("[data-composer-input]")
                live_input.fill("/cancel")
                live_input.press("Enter")
                expect(live_state).to_have_text("Cancelled")
                live_view.close()

                # 5. List and Graph views remain intact
                views = page.get_by_role("navigation", name="Work view")
                views.get_by_role("link", name="List", exact=True).click()
                expect(page).to_have_url(re.compile(r"view=list"))
                expect(page.locator(".work-list")).to_be_visible()

                views.get_by_role("link", name="Graph", exact=True).click()
                expect(page).to_have_url(re.compile(r"view=graph"))
                expect(page.locator(".work-graph-canvas")).to_be_visible()
                review_screen(page, "work-graph", screenshots, axe_script)

                # 6. Sessions & Accounts routes via sidebar
                sidebar.get_by_role("link", name="Sessions", exact=True).click()
                expect(page.get_by_role("heading", name="Sessions", exact=True)).to_be_visible()
                sidebar.get_by_role("link", name="Accounts", exact=True).click()
                expect(page.get_by_role("heading", name="Eligible provider accounts")).to_be_visible()

                # 7. Handset views, accessible project drawer, and composer
                handset = browser.new_page(
                    viewport={"width": 390, "height": 844}, has_touch=True, color_scheme="light",
                )
                attach_listeners(handset)
                check_handset(handset, homepage, screenshots, axe_script)
                long_drawer = browser.new_page(has_touch=True, color_scheme="light")
                long_drawer.on("pageerror", lambda err: errors.append(str(err)))
                check_handset_drawer_scroll(long_drawer, monstd, repo, fixture_root, sessions)
                long_drawer.close()
                handset.close()

                # 8. Reconnect gating: keep controls disabled until authoritative snapshot arrives
                ws_page = browser.new_page(viewport={"width": 1440, "height": 1000}, color_scheme="light")
                attach_listeners(ws_page)
                ws_connections = []
                last_snapshot_frame = []

                def handle_ws(ws):
                    idx = len(ws_connections)
                    ws_connections.append(ws)
                    if idx == 0:
                        server = ws.connect_to_server()
                        def on_server_msg(msg):
                            if isinstance(msg, str) and '"type":"snapshot"' in msg:
                                last_snapshot_frame.append(msg)
                            ws.send(msg)
                        server.on_message(on_server_msg)
                        ws.on_message(lambda msg: server.send(msg))

                ws_page.route_web_socket("**/api/projects/local/sessions/events", handle_ws)
                ws_page.goto(f"{homepage}/projects/local/work")
                expect(ws_page.locator("[data-stream-label]")).to_have_text("Live daemon stream connected")
                expect(ws_page.locator("[data-composer-submit]")).to_be_enabled()
                # The initial WebSocket snapshot replaces the server-rendered timestamp.
                expect(ws_page.locator("[data-stream-time]")).to_contain_text("Last confirmed")
                assert ws_connections and last_snapshot_frame
                ws_connections[0].close()
                expect(ws_page.locator("[data-composer-submit]")).to_be_disabled()
                # Wait for reconnect open (idx == 1) without snapshot: controls stay disabled
                expect(ws_page.locator("[data-stream-label]")).to_contain_text("Reconnecting")
                assert len(ws_connections) >= 2
                expect(ws_page.locator("[data-composer-submit]")).to_be_disabled()
                # Deliver authoritative snapshot -> controls re-enable
                ws_connections[-1].send(last_snapshot_frame[-1])
                expect(ws_page.locator("[data-stream-label]")).to_have_text("Live daemon stream connected")
                expect(ws_page.locator("[data-composer-submit]")).to_be_enabled()
                ws_page.close()

                # 9. Offline / disconnected shell consistency
                page.goto(f"{homepage}/projects/local/work")
                expect(page.get_by_text("Live daemon stream connected")).to_be_visible()
                process.terminate()
                process.wait(timeout=10)
                expect(page.locator("[data-stream-label]")).to_contain_text("Daemon disconnected")
                expect(page.locator("[data-connection-label]").first).to_have_text("Daemon unavailable")
                expect(page.locator("#project-menu [data-connection-label]")).to_have_text("Daemon unavailable")
                expect(page.locator("[data-composer-offline]")).to_be_visible()
                expect(page.locator("[data-composer-submit]")).to_be_disabled()
                review_screen(page, "work-offline", screenshots, axe_script)

                assert not errors and not external, (errors, external)
                browser.close()
    finally:
        shutil.rmtree(fixture_root, ignore_errors=True)

    print(f"Playwright {browser_name}: E5 collapsible sidebar, conversation-first workbench, composer pause/resume/cancel, handset drawer/disclosure, and offline shell passed", flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--monstd", type=Path, required=True)
    parser.add_argument("--browser", choices=("chromium", "webkit", "firefox"), default="chromium")
    parser.add_argument("--browser-executable", type=Path)
    parser.add_argument("--screenshots", type=Path)
    parser.add_argument("--axe-script", type=Path)
    args = parser.parse_args()
    if args.screenshots:
        args.screenshots.mkdir(parents=True, exist_ok=True)
    axe_script = args.axe_script.read_text(encoding="utf-8") if args.axe_script else None
    check_e5(args.monstd.resolve(), args.browser, args.browser_executable, args.screenshots, axe_script)


if __name__ == "__main__":
    main()
