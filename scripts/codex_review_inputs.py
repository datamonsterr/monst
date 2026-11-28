"""Select only the changed screenshots that belong to the pull request evidence."""

import argparse
import hashlib
import json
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


def changed_screenshots(repo: Path, base: str) -> list[Path]:
    paths = subprocess.check_output(
        ["git", "diff", "--name-only", "--no-renames", "--diff-filter=AM", "-z",
         f"{base}...HEAD", "--", str(SCREENSHOT_FOLDER)], cwd=repo
    )
    images = []
    for item in paths.decode().split("\0"):
        path = Path(item)
        if path.suffix != ".png":
            continue
        file = repo / path
        if (
            file.is_symlink() or not file.is_file()
            or not file.resolve().is_relative_to(repo.resolve() / SCREENSHOT_FOLDER)
            or file.stat().st_size > 3 * 1024 * 1024
        ):
            raise ValueError(f"expected a regular PNG evidence file under {SCREENSHOT_FOLDER}: {path}")
        with file.open("rb") as image:
            if image.read(len(PNG_SIGNATURE)) != PNG_SIGNATURE:
                raise ValueError(f"invalid PNG evidence file: {path}")
        images.append(path)
    return images


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("base", help="Pull request base commit")
    parser.add_argument("reference", type=Path, help="Temporary path for the pinned T3 Code reference")
    options = parser.parse_args()
    args = ["--ephemeral", "--output-schema", ".github/codex/review.schema.json"]
    images = changed_screenshots(Path.cwd(), options.base)
    if images:
        with urllib.request.urlopen(REFERENCE_URL, timeout=20) as response:
            reference = response.read(512 * 1024)
        if hashlib.sha256(reference).hexdigest() != REFERENCE_SHA256:
            raise ValueError("T3 Code design reference did not match its pinned checksum")
        options.reference.write_bytes(reference)
        args.extend(["--image", str(options.reference)])
        for image in images:
            args.extend(["--image", str(image)])
    print(json.dumps(args))


if __name__ == "__main__":
    main()
