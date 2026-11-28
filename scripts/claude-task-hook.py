#!/usr/bin/env python3
"""Enforce one successful Monst context call at each Claude Code task start."""

from datetime import datetime, timezone
import fcntl
import json
import os
from pathlib import Path
import re
import subprocess
import sys


START = re.compile(r"^Monst task (E[0-9]+\.TS[0-9]+\.T[0-9]+)\s*$")
CONTEXT_TOOLS = {"mcp__monst__spec_context", "mcp__monst__spec.context"}


def stop(message):
    print(message, file=sys.stderr)
    return 2


def tool_result(value):
    """Read the tool result from structured content or Claude's text-block representation."""
    if isinstance(value, str):
        try:
            return tool_result(json.loads(value))
        except json.JSONDecodeError:
            return None
    if isinstance(value, list):
        for block in value:
            if (result := tool_result(block)) is not None:
                return result
        return None
    if not isinstance(value, dict) or value.get("isError") or value.get("error"):
        return None
    if isinstance(value.get("task"), dict) and isinstance(value.get("criteria"), list):
        return value
    for key in ("structuredContent", "structured_content", "content", "text"):
        if key in value and (result := tool_result(value[key])) is not None:
            return result
    return None


def handle_event(data, directory, session, started):
    stage = directory / f"{session}.json"
    event = data["hook_event_name"]
    if started:
        task = started.group(1)
        temporary = stage.with_suffix(".tmp")
        temporary.write_text(json.dumps({"task": task, "pending": True}), encoding="utf-8")
        temporary.replace(stage)
        print(json.dumps({"hookSpecificOutput": {
            "hookEventName": "UserPromptSubmit",
            "additionalContext": f"Monst task {task} is pending context. Call Monst spec.context now with identity {task}.",
        }}))
        return 0
    if not stage.exists() or event == "UserPromptSubmit":
        return 0
    state = json.loads(stage.read_text(encoding="utf-8"))
    if not state["pending"]:
        return 0
    task = state["task"]
    tool = data.get("tool_name")
    if event == "PreToolUse":
        if tool == "ToolSearch":
            return 0
        if tool in CONTEXT_TOOLS and data.get("tool_input", {}).get("identity") == task:
            return 0
        return stop(f"Monst task {task} needs a successful spec.context call for {task} before repository tools can run.")
    if tool not in CONTEXT_TOOLS:
        return 0
    if event == "PostToolUseFailure":
        return stop(f"Monst task {task} could not load spec.context. Check MCP and retry the task.")
    if event != "PostToolUse":
        return 0
    result = tool_result(data.get("tool_response"))
    if result is None or result["task"].get("handle") != task:
        return stop(f"Monst task {task} has no matching successful spec.context result. Check MCP and retry the task.")
    entry = {
        "time": datetime.now(timezone.utc).isoformat(),
        "session_id": session,
        "task": task,
        "spec_id": result["task"].get("id"),
        "tool": "spec.context",
        "tool_use_id": data.get("tool_use_id"),
        "status": "success",
    }
    with (directory / "starts.jsonl").open("a", encoding="utf-8") as log:
        log.write(json.dumps(entry, separators=(",", ":")) + "\n")
    temporary = stage.with_suffix(".tmp")
    temporary.write_text(json.dumps({"task": task, "pending": False}), encoding="utf-8")
    temporary.replace(stage)
    return 0


def main():
    data = json.load(sys.stdin)
    session = data["session_id"]
    if not re.fullmatch(r"[a-zA-Z0-9-]{1,100}", session):
        return stop("Monst could not identify the Claude Code session.")
    event = data["hook_event_name"]
    prompt = data.get("prompt", "").partition("\n")[0]
    started = START.fullmatch(prompt) if event == "UserPromptSubmit" else None
    if event == "UserPromptSubmit" and prompt.startswith("Monst task ") and not started:
        return stop("Monst requires a task handle such as E2.TS1.T1 on the first prompt line.")
    if event == "UserPromptSubmit" and not started:
        return 0
    root = os.environ.get("CLAUDE_PROJECT_DIR") or data["cwd"]
    metadata = subprocess.run(
        ["git", "-C", root, "rev-parse", "--absolute-git-dir"],
        check=True, capture_output=True, text=True,
    ).stdout.rstrip("\n")
    directory = Path(metadata) / "monst-claude"
    if started:
        directory.mkdir(mode=0o700, exist_ok=True)
    if not directory.exists():
        return 0
    with (directory / "lock").open("a", encoding="utf-8") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        return handle_event(data, directory, session, started)


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (OSError, ValueError, KeyError, subprocess.SubprocessError, TypeError) as error:
        sys.exit(stop(f"Monst task startup could not verify context: {error}"))
