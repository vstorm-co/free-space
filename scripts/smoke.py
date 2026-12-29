"""Install the package just built, start the program and check that it keeps running.

Meant for a throwaway computer: on Windows and Linux it installs the package for real.
The program gets an empty home folder and no Docker.

    python3 scripts/smoke.py target/release/bundle
"""

import os
import platform
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

RUNS_FOR = 10


def run(*command: str | Path) -> None:
    subprocess.run(command, check=True, timeout=300)


def only(folder: Path, pattern: str) -> Path:
    found = list(folder.glob(pattern))
    if len(found) != 1:
        sys.exit(f"Expected one {pattern} in {folder}, found {len(found)}")
    return found[0]


def install_macos(bundle: Path, work: Path) -> list[str]:
    image, mount = only(bundle / "dmg", "*.dmg"), work / "image"
    run("hdiutil", "attach", image, "-nobrowse", "-readonly", "-mountpoint", mount)
    try:
        app = work / "Free Space.app"
        run("ditto", mount / app.name, app)
    finally:
        run("hdiutil", "detach", mount)
    run("codesign", "--verify", "--deep", "--strict", "--verbose=2", app)
    return [str(app / "Contents/MacOS/free-space")]


def install_windows(bundle: Path, work: Path) -> list[str]:
    target = work / "app"
    # NSIS reads everything after /D= as the folder, so it is last and never quoted.
    setup = only(bundle / "nsis", "*.exe")
    subprocess.run(f'"{setup}" /S /D={target}', check=True, timeout=300)
    return [str(only(target, "free-space.exe"))]


def install_linux(bundle: Path, _work: Path) -> list[str]:
    run("sudo", "apt-get", "install", "-y", "xvfb", only(bundle / "deb", "*.deb").resolve())
    return ["xvfb-run", "--auto-servernum", "free-space"]


def main() -> None:
    bundle = Path(sys.argv[1])
    install = {"Darwin": install_macos, "Windows": install_windows, "Linux": install_linux}
    work = Path(tempfile.mkdtemp())
    home = work / "home"
    home.mkdir()
    command = install[platform.system()](bundle, work)
    environment = os.environ | {
        "HOME": str(home),
        "USERPROFILE": str(home),
        "DOCKER_HOST": "unix:///nonexistent.sock",
    }
    program = subprocess.Popen(command, env=environment)
    time.sleep(RUNS_FOR)
    code = program.poll()
    if code is not None:
        sys.exit(f"The program ended by itself with code {code}")
    program.terminate()
    program.wait(timeout=30)
    print(f"Started and still running after {RUNS_FOR} seconds")
    # Windows keeps files of a program that has just ended for a moment.
    shutil.rmtree(work, ignore_errors=True)


if __name__ == "__main__":
    main()
