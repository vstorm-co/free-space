"""Check that the repository is ready for a release.

Prints the version when every manifest agrees on it and the changelog describes it.
With a file name as the argument, also writes the release notes there.
"""

import json
import re
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def notes(version: str) -> str | None:
    """The changelog section of `version`, without its heading."""
    changelog = (ROOT / "CHANGELOG.md").read_text(encoding="utf-8")
    heading = rf"^## {re.escape(version)}(?: .*)?$"
    found = re.search(rf"{heading}\n(.*?)(?=^## |\Z)", changelog, re.MULTILINE | re.DOTALL)
    return found[1].strip() if found else None


def main() -> int:
    cargo = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))
    version = cargo["workspace"]["package"]["version"]
    problems = []
    for path in ("app/package.json", "app/src-tauri/tauri.conf.json"):
        found = json.loads((ROOT / path).read_text(encoding="utf-8"))["version"]
        if found != version:
            problems.append((path, f"version is {found}, but Cargo.toml has {version}"))
    text = notes(version)
    if not text:
        problems.append(("CHANGELOG.md", f"no text under '## {version}'"))
    for path, problem in problems:
        print(f"::error file={path}::{problem}", file=sys.stderr)
    if problems:
        return 1
    if len(sys.argv) > 1:
        Path(sys.argv[1]).write_text(f"{text}\n", encoding="utf-8")
    print(version)
    return 0


if __name__ == "__main__":
    sys.exit(main())
