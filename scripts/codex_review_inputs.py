"""Select only the changed screenshots that belong to the pull request evidence."""

import argparse
from collections.abc import Iterator
import hashlib
import json
import os
from pathlib import Path
import subprocess
import urllib.request


PNG_SIGNATURE = b"\x89PNG\r\n\x1a\n"
SCREENSHOT_FOLDER = Path("docs/screenshots")
REFERENCE_URL = (
    "https://raw.githubusercontent.com/pingdotgg/t3code/"
    "66c4b889e26b103b825469669bb61c2f08e264e3/apps/marketing/src/assets/app-desktop.webp"
)
REFERENCE_SHA256 = "55e626c516dbec901e3d2980da75d9653285b861ab461f240f08ff20a56f7c2f"


def git(repo: Path, *args: str) -> bytes:
    return subprocess.check_output(["git", *args], cwd=repo)


def changed_screenshots(repo: Path, base: str, head: str) -> Iterator[tuple[str, bytes]]:
    changes = git(
        repo, "diff", "--raw", "--no-abbrev", "--no-ext-diff", "--no-textconv",
        "--no-renames", "--diff-filter=AMT", "-z", f"{base}...{head}", "--", str(SCREENSHOT_FOLDER),
    ).split(b"\0")[:-1]
    for change, raw_path in zip(changes[::2], changes[1::2], strict=True):
        if not raw_path.endswith(b".png"):
            continue
        path = os.fsdecode(raw_path)
        _, mode, _, blob, _ = change.decode("ascii").split()
        if mode not in {"100644", "100755"} or int(git(repo, "cat-file", "-s", blob)) > 3 * 1024 * 1024:
            raise ValueError(f"expected a regular PNG evidence file under {SCREENSHOT_FOLDER}: {path!r}")
        image = git(repo, "cat-file", "blob", blob)
        if not image.startswith(PNG_SIGNATURE):
            raise ValueError(f"invalid PNG evidence file: {path!r}")
        yield path, image


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("base", help="Pull request base commit")
    parser.add_argument("head", help="Pull request head commit")
    parser.add_argument("evidence", type=Path, help="New directory for review images and path manifest")
    options = parser.parse_args()
    options.evidence.mkdir()
    args = ["--ephemeral"]
    paths = {}
    for index, (path, image) in enumerate(changed_screenshots(Path.cwd(), options.base, options.head), start=1):
        staged = options.evidence / f"screenshot-{index}.png"
        staged.write_bytes(image)
        paths[staged.name] = path
        args.extend(["--image", str(staged)])
    if paths:
        with urllib.request.urlopen(REFERENCE_URL, timeout=20) as response:
            reference = response.read(512 * 1024)
        if hashlib.sha256(reference).hexdigest() != REFERENCE_SHA256:
            raise ValueError("T3 Code design reference did not match its pinned checksum")
        reference_file = options.evidence / "t3code-reference.webp"
        reference_file.write_bytes(reference)
        args[1:1] = ["--image", str(reference_file)]
    (options.evidence / "paths.json").write_text(json.dumps(paths), encoding="utf-8")
    print(json.dumps(args))


if __name__ == "__main__":
    main()
