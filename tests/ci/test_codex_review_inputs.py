"""Exercise the review image selection against a normal Git checkout."""

import importlib.util
from pathlib import Path
import subprocess
import tempfile
import unittest


SCRIPT = Path(__file__).resolve().parents[2] / "scripts" / "codex_review_inputs.py"
SPEC = importlib.util.spec_from_file_location("codex_review_inputs", SCRIPT)
review = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(review)


class ReviewImages(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.project = Path(self.temp.name)
        self.git("init", "--quiet")
        self.git("-c", "user.name=Test", "-c", "user.email=test@example.test", "commit", "--quiet", "--allow-empty", "-m", "base")
        self.base = self.git("rev-parse", "HEAD")

    def git(self, *args):
        return subprocess.check_output(["git", *args], cwd=self.project, text=True).strip()

    def commit(self):
        self.git("add", ".")
        self.git("-c", "user.name=Test", "-c", "user.email=test@example.test", "commit", "--quiet", "-m", "evidence")

    def test_only_changed_tracked_screenshot_evidence_is_attached(self):
        folder = self.project / "docs" / "screenshots" / "e2"
        folder.mkdir(parents=True)
        (folder / "viewer.png").write_bytes(b"\x89PNG\r\n\x1a\ncontent")
        (self.project / "unrelated.png").write_bytes(b"\x89PNG\r\n\x1a\ncontent")
        self.commit()
        (folder / "untracked.png").write_bytes(b"\x89PNG\r\n\x1a\ncontent")
        self.assertEqual(review.changed_screenshots(self.project, self.base), [Path("docs/screenshots/e2/viewer.png")])

    def test_symlink_cannot_select_a_file_outside_the_evidence_directory(self):
        folder = self.project / "docs" / "screenshots" / "e2"
        folder.mkdir(parents=True)
        (folder / "linked.png").symlink_to("/etc/passwd")
        self.commit()
        with self.assertRaisesRegex(ValueError, "regular PNG"):
            review.changed_screenshots(self.project, self.base)


if __name__ == "__main__":
    unittest.main()
