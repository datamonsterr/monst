#!/usr/bin/env python3
"""Create and operate a temporary Monstrator project with a dummy Claude executable."""

import argparse
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import time
from urllib.request import Request, urlopen

TASKS = (
    ("session-control", "Session controls", "E5.TS1.T2", "01M8HJAB27W7EJZSHEGWP4F2KH",
     "01M8HJAB27510ES03M2BDWW4KC", "TS1-monstrator-scheduling.md", "src/control.txt", []),
    ("event-contract", "Daemon event contract", "E5.TS4.T1", "01M8HJAB277M02RCZ7CGRZQSXE",
     "01M8HJAB27VCAXGB0MNJDKPAF5", "TS4-daemon-plugin-boundary.md", "src/events.txt", []),
    ("queue-revalidation", "Worktree queue revalidation", "E5.TS1.T1", "01M8HJAB278ACJV6XMX2ZMZZXC",
     "01M8HJAB279H8706CGVS0QMHCK", "TS1-monstrator-scheduling.md", "src/control.txt", []),
    ("checkpoint-handoff", "Checkpoint handoff", "E5.TS2.T1", "01M8HJAB27B0J2TMZXA138CM4H",
     "01M8HJAB27AD5F66RTR5W5WKRW", "TS2-worker-checkpoints.md", "src/handoff.txt", ["session-control"]),
)

def git(repository, *arguments):
    return subprocess.check_output(["git", "-C", repository, *arguments], text=True).strip()

def prepare(seconds):
    root = Path(tempfile.mkdtemp(prefix="monstrator-demo-"))
    repository = root / "project"
    repository.mkdir()
    git(repository, "init", "-q", "-b", "main")
    git(repository, "config", "user.name", "Monstrator fixture")
    git(repository, "config", "user.email", "fixture@localhost")
    source = Path(__file__).resolve().parents[2] / "specs/E5-monstrator"
    target = repository / "specs/E5-monstrator"
    target.mkdir(parents=True)
    for path in source.glob("*.md"):
        (target / path.name).write_bytes(path.read_bytes())
    adr = repository / "docs/adr/001-session-events.md"
    adr.parent.mkdir(parents=True)
    adr.write_text("# Session events\n\nThe daemon owns durable project event order.\n", encoding="utf-8")
    git(repository, "add", ".")
    git(repository, "commit", "-qm", "Seed deterministic Monstrator project")
    revision = git(repository, "rev-parse", "HEAD")
    worker = root / "dummy-claude"
    worker.write_text(f"#!{sys.executable}\n" + WORKER.replace("__HOLD_SECONDS__", str(seconds)), encoding="utf-8")
    worker.chmod(0o700)
    tasks = []
    for key, title, handle, spec_id, criterion, source_file, traced, dependencies in TASKS:
        spec_path = f"specs/E5-monstrator/{source_file}"
        tasks.append({
            "context": {
                "task": key, "spec_id": spec_id, "spec_path": spec_path, "handle": handle,
                "title": title, "revision": revision, "criteria": [criterion], "dependencies": dependencies,
                "instruction": f"Fixture task {key} publishes test-only project evidence.",
                "traced_files": [traced], "adrs": ["docs/adr/001-session-events.md"],
                "ranked_context": [{"spec_id": spec_id, "source": spec_path, "text": title}],
            },
            "approval": {"approved_by": "fixture-operator", "approved_at_ms": 1},
        })
    accounts = []
    for index, alias in enumerate(("local-cedar", "local-maple")):
        directory = root / alias
        directory.mkdir()
        accounts.append({"alias": alias, "directory": str(directory), "model": "fixture-sonnet",
                         "projects": ["project"], "capacity": 2, "priority": 2 - index})
    configuration = {
        "claude_executable": str(worker), "worker_timeout_seconds": seconds + 30,
        "orchestrator": {
            "state_directory": str(root / "state"), "worktree_directory": str(root / "worktrees"),
            "projects": [{"project": "project", "repository": str(repository), "target": "main", "tasks": tasks}],
            "accounts": accounts,
        },
    }
    path = root / "sessions.json"
    path.write_text(json.dumps(configuration, indent=2) + "\n", encoding="utf-8")
    path.chmod(0o600)
    print(root)

def request(url, route, data=None):
    body = None if data is None else json.dumps(data).encode()
    headers = {} if body is None else {"Content-Type": "application/json"}
    with urlopen(Request(url.rstrip("/") + "/api/projects/project/sessions" + route, data=body, headers=headers), timeout=15) as response:
        return json.load(response)

def stage(url):
    for key, *_ in TASKS:
        receipt = request(url, "/commands", {"request_id": f"fixture-{key}", "command": {"type": "start", "task": key}})
        print(f"{key}: {receipt['run']}")
    print(f"Work: {url.rstrip('/')}/projects/project/work")

def wait(url):
    deadline = time.monotonic() + 12
    while time.monotonic() < deadline:
        value = request(url, "")
        runs = {item["task"]: item for item in value["runs"]}
        if len(runs) == len(TASKS):
            controls = runs["session-control"]
            blockers = {key: (run["blocker"] or {}).get("type") for key, run in runs.items()}
            if (controls.get("route") or {}).get("account") == "local-maple" and controls["checkpoints"] \
                    and blockers["queue-revalidation"] == "traced_files" and blockers["checkpoint-handoff"] == "dependencies":
                print(f"Run detail: {url.rstrip('/')}/projects/project/runs/{controls['run']}")
                return
        time.sleep(0.2)
    raise SystemExit("fixture did not reach the expected running/failover and blocked states")

WORKER = r'''
import json
import os
from pathlib import Path
import re
import sys
import time

def emit(kind, **fields):
    print(json.dumps({"type": kind, **fields}), flush=True)

def text(line):
    emit("assistant", message={"content": [{"type": "text", "text": line}]})

prompt = json.loads(sys.stdin.readline())["message"]["content"][0]["text"]
key = re.search(r"Fixture task ([a-z-]+)", prompt).group(1)
criterion = re.search(r"Approved criteria: ([A-Z0-9]+)", prompt).group(1)
account = Path(os.environ["CLAUDE_CONFIG_DIR"]).name
emit("system", subtype="init", session_id="fixture-session")
files = {"session-control": "control", "event-contract": "events",
         "queue-revalidation": "control", "checkpoint-handoff": "handoff"}
file = Path("src") / (files[key] + ".txt")
file.parent.mkdir(exist_ok=True)
if key == "session-control" and account == "local-maple":
    if not file.exists() or "checkpoint" not in file.read_text() or "Prior decision" not in prompt:
        emit("result", subtype="error_during_execution", is_error=True, errors=["Fixture recovery evidence missing"])
        sys.exit(2)
    text("Resumed from the saved checkpoint on local-maple and loaded the decision ledger.")
else:
    file.write_text(f"{key} checkpoint\n")
    text("Started the approved task in an isolated Git worktree.")
    text("MONST " + json.dumps({"operation": "plan.step", "step": "Record the first durable worktree change",
                               "criteria": [criterion], "claim": "complete"}))
    text("MONST " + json.dumps({"operation": "decision.record", "scope": "Event sequence",
                               "summary": "Publish checkpoint events after the Git snapshot becomes durable.",
                               "adr": "docs/adr/001-session-events.md"}))
    if key == "session-control" and account == "local-cedar":
        emit("rate_limit_event", rate_limit_info={"status": "rejected", "resetsAt": int(time.time()) + 300})
        sys.exit(0)
time.sleep(__HOLD_SECONDS__)
text("Completed worktree changes and recorded the worker claim.")
emit("result", subtype="success", result="Completed fixture work",
     usage={"input_tokens": 713, "output_tokens": 184}, total_cost_usd=0.0125)
'''

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    setup = commands.add_parser("prepare")
    setup.add_argument("--hold-seconds", type=int, default=180)
    for command in ("stage", "wait"):
        commands.add_parser(command).add_argument("url")
    args = parser.parse_args()
    if args.command == "prepare":
        prepare(max(1, args.hold_seconds))
    elif args.command == "stage":
        stage(args.url)
    else:
        wait(args.url)

if __name__ == "__main__":
    main()
