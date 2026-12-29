"""Fail unless every manifest carries the version given as the only argument."""

import json
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def main() -> int:
    expected = sys.argv[1]
    cargo = tomllib.loads((ROOT / "Cargo.toml").read_text())
    found = {
        "Cargo.toml": cargo["workspace"]["package"]["version"],
        "app/package.json": json.loads((ROOT / "app/package.json").read_text())["version"],
        "app/src-tauri/tauri.conf.json": json.loads(
            (ROOT / "app/src-tauri/tauri.conf.json").read_text()
        )["version"],
    }
    wrong = {path: version for path, version in found.items() if version != expected}
    for path, version in wrong.items():
        print(f"::error file={path}::version is {version}, expected {expected}")
    return 1 if wrong else 0


if __name__ == "__main__":
    sys.exit(main())
