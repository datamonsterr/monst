"""Verify .github/workflows/ci.yml contract, SHA pinning, and actionlint validity."""

from pathlib import Path
import re
import shutil
import subprocess
import unittest


REPO_ROOT = Path(__file__).resolve().parents[2]
WORKFLOWS_DIR = REPO_ROOT / ".github" / "workflows"
CI_WORKFLOW = WORKFLOWS_DIR / "ci.yml"


def find_actionlint() -> list[str] | None:
    if (
        shutil.which("actionlint")
        and subprocess.run(["actionlint", "-version"], capture_output=True, check=False).returncode == 0
        and shutil.which("shellcheck")
        and subprocess.run(["shellcheck", "--version"], capture_output=True, check=False).returncode == 0
    ):
        return ["actionlint"]
    if shutil.which("mise"):
        probe = subprocess.run(
            ["mise", "x", "actionlint@1.7.12", "shellcheck@0.11.0", "--", "actionlint", "-version"],
            capture_output=True,
            check=False,
        )
        if probe.returncode == 0:
            return ["mise", "x", "actionlint@1.7.12", "shellcheck@0.11.0", "--", "actionlint"]
    return None


class CiWorkflowContractTests(unittest.TestCase):
    def test_actionlint_validates_all_workflows(self):
        cmd = find_actionlint()
        if cmd is None:
            self.skipTest("actionlint not runnable")
        workflows = sorted(str(p) for p in WORKFLOWS_DIR.glob("*.yml"))
        self.assertTrue(workflows, "Expected at least one workflow YAML file")
        res = subprocess.run(
            [*cmd, *workflows],
            cwd=REPO_ROOT,
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(res.returncode, 0, f"actionlint failed:\n{res.stdout}\n{res.stderr}")

    def test_third_party_actions_are_full_sha_pinned_and_least_privileged(self):
        text = CI_WORKFLOW.read_text(encoding="utf-8")
        uses_refs = re.findall(r"^\s*-?\s*uses:\s*([^\s#]+)", text, flags=re.MULTILINE)
        self.assertGreaterEqual(len(uses_refs), 4, "Expected SHA-pinned checkout/toolchain/cache/artifact actions")
        for ref in uses_refs:
            if ref.startswith("./"):
                self.assertRegex(ref, r"^\./\.github/workflows/[\w-]+\.yml$")
                self.assertTrue((REPO_ROOT / ref).is_file())
                continue
            self.assertRegex(
                ref,
                r"^[^/]+/[^@]+@[0-9a-f]{40}$",
                f"Action reference is not pinned to a full 40-char commit SHA: {ref}",
            )

        self.assertRegex(text, r"(?m)^permissions:\s*(\{\}|$)")
        self.assertNotRegex(text, r"(?m)^\s*(packages|deployments|id-token|contents):\s*write\b")
        self.assertNotRegex(text, r"(?m)^\s*continue-on-error:\s*true\b")

    def test_workflow_configures_concurrency_stacked_prs_caching_lanes_and_artifact(self):
        text = CI_WORKFLOW.read_text(encoding="utf-8")
        self.assertRegex(text, r"(?m)^concurrency:")
        self.assertIn("cancel-in-progress:", text)
        self.assertRegex(text, r"(?m)^\s*pull_request:")
        self.assertRegex(text, r"(?m)^\s*push:")
        self.assertIn("actions/cache@", text)
        self.assertIn("actions/upload-artifact@", text)
        for lane in ("lint", "build", "test", "policy", "openspec", "fuzz"):
            self.assertIn(f"./scripts/ci.sh {lane}", text, f"Missing CI lane invocation: {lane}")

    def test_codex_review_waits_for_ci_and_requires_an_explicit_same_repo_opt_in(self):
        review = CI_WORKFLOW.read_text(encoding="utf-8").split("\n  codex-review:\n", 1)
        self.assertEqual(len(review), 2)
        self.assertIn("needs: [lint-and-build, test-and-coverage, policy-and-api, openspec, fuzz]", review[1])
        self.assertIn("github.event.pull_request.head.repo.full_name == github.repository", review[1])
        self.assertIn("vars.MONST_CODEX_REVIEW == 'true'", review[1])
        self.assertIn("vars.MONST_CODEX_APPROVALS == 'true'", review[1])


if __name__ == "__main__":
    unittest.main()
