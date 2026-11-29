"""Verify Git ignore rules and tracked index hygiene via real Git CLI seams."""

from pathlib import Path, PurePosixPath
import re
import subprocess
import unittest


REPO_ROOT = Path(__file__).resolve().parents[2]


class GitIgnoreHygieneTests(unittest.TestCase):
    def git_check_ignore(self, *paths: str) -> set[str]:
        result = subprocess.run(
            ["git", "check-ignore", "--no-index", *paths],
            cwd=REPO_ROOT,
            capture_output=True,
            text=True,
            check=False,
        )
        if result.returncode not in (0, 1):
            self.fail(f"git check-ignore failed ({result.returncode}): {result.stderr}")
        return {line.strip() for line in result.stdout.splitlines() if line.strip()}

    def test_locally_generated_and_sensitive_paths_are_ignored(self):
        should_ignore = [
            "target/debug/monst",
            ".monst/spec.sqlite",
            ".monst/spec.sqlite-wal",
            ".claude/settings.local.json",
            "fuzz/target/release/spec_parser",
            "fuzz/corpus/spec_parser/seed-1",
            "fuzz/artifacts/spec_parser/crash-1",
            "fuzz/coverage/spec_parser/summary",
            ".env",
            ".env.local",
            ".env.production.local",
            "apps/web/.env.local",
            "spec.sqlite",
            "indexes/project.sqlite",
            "indexes/project.sqlite3-journal",
            "monst.db",
            "project.db-wal",
            "tests/fixtures/reference.sqlite-shm",
            "default_12345.profraw",
            "coverage.profdata",
            "lcov.info",
            "apps/tauri/target/debug/monst-desktop",
            "apps/tauri/src-tauri/target/release/monst-desktop",
            "apps/tauri/dist/index.html",
            "apps/web/dist/app.js",
            "apps/web/node_modules/pkg/index.js",
            "node_modules/pkg/index.js",
            "playwright-report/index.html",
            "test-results/run/trace.zip",
            ".playwright-mcp/console.log",
            "playwright/.cache/chromium",
            "scripts/__pycache__/codex_review_inputs.cpython-311.pyc",
            "tests/ci/__pycache__/test_codex_review_inputs.cpython-311.pyc",
        ]
        ignored = self.git_check_ignore(*should_ignore)
        missing = [path for path in should_ignore if path not in ignored]
        self.assertEqual(missing, [], f"Expected ignored paths were not ignored: {missing}")

    def test_canonical_sources_lockfiles_fixtures_sqlx_and_screenshots_are_preserved(self):
        must_preserve = [
            "specs/E1-spec-graph-core/spec.md",
            "specs/E1-spec-graph-core/TS3-spec-commands.md",
            "openspec/specs/bootstrap/spec.md",
            "Cargo.lock",
            "fuzz/Cargo.lock",
            ".sqlx/query-1c42a9223e8a743c2d2492e834041c0bed6e614d3fadbf841ba958cb7a3770d4.json",
            ".sqlx/query-next.json",
            "crates/monst-store/tests/fixtures/epic.md",
            "crates/monst-store/tests/fixtures/reference.sqlite",
            "tests/fixtures/example/nested.db",
            "tests/fixtures/sample.json",
            "tests/ci/test_codex_review_inputs.py",
            "fuzz/seeds/spec_parser/valid-epic.md",
            "docs/screenshots/e2/viewer.png",
            "docs/screenshots/e2/handset.png",
            ".env.example",
            "apps/web/.env.example",
            ".claude/skills/statechart/scripts/test/corpus/Login/ChartRun.out",
        ]
        ignored = self.git_check_ignore(*must_preserve)
        self.assertEqual(sorted(ignored), [], f"Preserved paths were unexpectedly ignored: {sorted(ignored)}")

    def test_tracked_index_contains_no_generated_or_sensitive_artifact_paths(self):
        tracked = subprocess.check_output(
            ["git", "ls-files", "-z"],
            cwd=REPO_ROOT,
        ).decode("utf-8").split("\0")
        disallowed = re.compile(
            r"(^|/)(target|dist|node_modules|playwright-report|test-results|\.playwright-mcp|"
            r"\.monst|\.env($|\.(?!example$))|"
            r".*\.profraw|.*\.profdata|.*\.pem|.*\.key|.*\.p12|lcov\.info)(/|$)"
            r"|^fuzz/(artifacts|corpus|coverage|target)(/|$)",
            re.IGNORECASE,
        )
        database = re.compile(r"\.(?:sqlite3?|db)(?P<sidecar>-wal|-shm|-journal)?$", re.IGNORECASE)
        flagged = []
        for path in tracked:
            match = database.search(path)
            is_generated_database = match and (
                match.group("sidecar") or "fixtures" not in PurePosixPath(path).parts
            )
            if disallowed.search(path) or is_generated_database:
                flagged.append(path)
        self.assertEqual(flagged, [], f"Disallowed tracked artifact paths found: {flagged}")


if __name__ == "__main__":
    unittest.main()
