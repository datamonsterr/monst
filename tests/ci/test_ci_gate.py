"""Verify the scripts/ci.sh gate entry point seam without mocking internal helpers."""

import os
from pathlib import Path
import shutil
import stat
import subprocess
import tempfile
import unittest


REPO_ROOT = Path(__file__).resolve().parents[2]
CI_SCRIPT = REPO_ROOT / "scripts" / "ci.sh"


class CiGateEntryPointTests(unittest.TestCase):
    def run_gate(self, *args: str, env_overrides: dict[str, str] | None = None) -> subprocess.CompletedProcess[str]:
        env = os.environ.copy()
        if env_overrides:
            env.update(env_overrides)
        return subprocess.run(
            ["bash", str(CI_SCRIPT), *args],
            cwd=REPO_ROOT,
            env=env,
            capture_output=True,
            text=True,
            check=False,
        )

    def test_help_lists_supported_lanes_and_unknown_lane_fails(self):
        help_res = self.run_gate("--help")
        self.assertEqual(help_res.returncode, 0, help_res.stderr)
        for lane in ("all", "lint", "build", "test", "policy", "openspec", "fuzz", "browser"):
            self.assertIn(lane, help_res.stdout)

        bad_res = self.run_gate("nonexistent-lane")
        self.assertNotEqual(bad_res.returncode, 0)

    def test_openspec_lane_executes_strict_validation(self):
        with tempfile.TemporaryDirectory() as tmp:
            openspec = Path(tmp) / "openspec"
            openspec.write_text(
                '#!/usr/bin/env bash\n[[ $# == 3 && $1 == validate && $2 == --all && $3 == --strict ]] || exit 42\n'
                'echo "called strict OpenSpec validation"\n',
                encoding="utf-8",
            )
            openspec.chmod(openspec.stat().st_mode | stat.S_IXUSR)
            res = self.run_gate("openspec", env_overrides={"PATH": f"{tmp}{os.pathsep}{os.environ['PATH']}"})
            self.assertEqual(res.returncode, 0, f"stdout:\n{res.stdout}\nstderr:\n{res.stderr}")
            self.assertIn("called strict OpenSpec validation", res.stdout)

    def test_workspace_and_stable_fuzz_compile_share_the_cargo_target(self):
        with tempfile.TemporaryDirectory() as tmp:
            cargo = Path(tmp) / "cargo"
            cargo.write_text('#!/usr/bin/env bash\nprintf "cargo %s\\n" "$*"\n', encoding="utf-8")
            cargo.chmod(cargo.stat().st_mode | stat.S_IXUSR)
            target = str(Path(tmp) / "shared target")
            res = self.run_gate("build", env_overrides={
                "PATH": f"{tmp}{os.pathsep}{os.environ['PATH']}", "CARGO_TARGET_DIR": target,
            })
            self.assertEqual(res.returncode, 0, res.stderr)
            self.assertIn("cargo build --locked --workspace", res.stdout)
            self.assertIn(f"cargo check --manifest-path fuzz/Cargo.toml --locked --target-dir {target}", res.stdout)

    def test_browser_lane_skips_honestly_when_absent_and_runs_when_present(self):
        with tempfile.TemporaryDirectory() as tmp:
            missing_script = str(Path(tmp) / "missing-browser-gate.sh")

            optional = self.run_gate(
                "browser",
                env_overrides={"MONST_BROWSER_GATE_SCRIPT": missing_script},
            )
            self.assertEqual(optional.returncode, 0, optional.stderr)
            self.assertIn("SKIPPED", optional.stdout)
            self.assertNotIn("PASSED", optional.stdout)

            required = self.run_gate(
                "browser",
                env_overrides={
                    "MONST_BROWSER_GATE_SCRIPT": missing_script,
                    "MONST_REQUIRE_BROWSER_GATE": "1",
                },
            )
            self.assertNotEqual(required.returncode, 0)

            gate_script = Path(tmp) / "browser-gate.sh"
            gate_script.write_text("#!/usr/bin/env bash\necho 'real-browser-gate-ran'\n", encoding="utf-8")
            gate_script.chmod(gate_script.stat().st_mode | stat.S_IXUSR)
            executed = self.run_gate(
                "browser",
                env_overrides={"MONST_BROWSER_GATE_SCRIPT": str(gate_script)},
            )
            self.assertEqual(executed.returncode, 0, executed.stderr)
            self.assertIn("real-browser-gate-ran", executed.stdout)

    def test_shellcheck_accepts_ci_script_if_installed(self):
        cmd = None
        if shutil.which("shellcheck") and subprocess.run(
            ["shellcheck", "--version"], capture_output=True, check=False
        ).returncode == 0:
            cmd = ["shellcheck"]
        elif shutil.which("mise"):
            probe = subprocess.run(
                ["mise", "x", "shellcheck@0.11.0", "--", "shellcheck", "--version"],
                capture_output=True,
                check=False,
            )
            if probe.returncode == 0:
                cmd = ["mise", "x", "shellcheck@0.11.0", "--", "shellcheck"]
        if cmd is None:
            self.skipTest("shellcheck not runnable")
        res = subprocess.run(
            [*cmd, str(CI_SCRIPT)],
            cwd=REPO_ROOT,
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(res.returncode, 0, f"shellcheck failed:\n{res.stdout}\n{res.stderr}")


if __name__ == "__main__":
    unittest.main()
