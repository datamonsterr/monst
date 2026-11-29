"""Run the GitHub review API contract tests through the CI test lane."""

from pathlib import Path
import subprocess
import unittest


class CodexReviewContext(unittest.TestCase):
    def test_github_api_contract(self):
        suite = Path(__file__).with_name("codex_review_context.test.cjs")
        result = subprocess.run(
            ["node", "--test", str(suite)], capture_output=True, text=True
        )
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
