#!/usr/bin/env python3
"""Build ROVE, prune superseded simulator binaries, then optionally launch.

Only successful managed builds trigger cleanup. No dependency or user data removal.
macOS / Linux, Python 3.9+.
"""
import argparse
import fcntl
import hashlib
import json
import os
from pathlib import Path
import re
import stat
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
NAME = "slint_home_live"
HASHED = re.compile(r"slint_home_live-[0-9a-f]{16}")


def regular_executable(path):
    try:
        mode = path.lstat().st_mode
        return stat.S_ISREG(mode) and bool(mode & 0o111)
    except FileNotFoundError:
        return False


def digest(path):
    h = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            h.update(chunk)
    return h.digest()


def prune(executable, examples):
    """Keep the stable binary and the current hash (or identical copies)."""
    if examples.is_symlink() or executable.is_symlink():
        raise ValueError("unexpected symlink in executable layout")
    if executable.parent.resolve() != examples.resolve() or not regular_executable(executable):
        raise ValueError("unexpected Cargo executable path")
    if executable.name != NAME and not HASHED.fullmatch(executable.name):
        raise ValueError("unexpected Cargo executable name")

    stable = examples / NAME
    if not regular_executable(stable):
        print("Cleanup skipped: no regular stable Cargo example executable.", file=sys.stderr)
        return []
    if not stable.samefile(executable) and digest(stable) != digest(executable):
        print("Cleanup skipped: stable executable does not match Cargo result.", file=sys.stderr)
        return []
    candidates = sorted(p for p in examples.iterdir()
                        if HASHED.fullmatch(p.name) and regular_executable(p))
    keep = [p for p in candidates if p.samefile(executable)]
    if not keep:
        checksum = digest(executable)
        size = executable.stat().st_size
        keep = [p for p in candidates
                if p.stat().st_size == size and digest(p) == checksum]
    if not keep:
        print("Cleanup skipped: cannot identify current hash.", file=sys.stderr)
        return []

    removed = []
    for path in candidates:
        if path in keep or path == executable:
            continue
        if regular_executable(path) and not path.samefile(stable):
            try:
                size = path.stat().st_size
                path.unlink()
                removed.append((str(path), size))
            except OSError as err:
                print(f"Cleanup warning: {path.name}: {err}", file=sys.stderr)
    return removed


def build(root):
    root = root.resolve()
    target = root / "target"
    if target.is_symlink():
        raise ValueError("Refusing symlinked target directory")
    target.mkdir(exist_ok=True)
    release = target / "release"
    examples = release / "examples"
    debug = target / "debug"
    debug_examples = debug / "examples"
    lock_path = target / ".rove-build.lock"
    # O_NOFOLLOW prevents a symlinked lock from opening an unrelated file.
    fd = os.open(lock_path, os.O_CREAT | os.O_RDWR | os.O_NOFOLLOW, 0o600)
    with os.fdopen(fd, "r+") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        if release.is_symlink() or examples.is_symlink():
            raise ValueError("Refusing symlinked release directories")
        command = ["cargo", "build", "--release", "--example", NAME,
                   "--target-dir", str(target), "--message-format=json-render-diagnostics"]
        executable = None
        success = False
        with subprocess.Popen(command, cwd=root, stdout=subprocess.PIPE,
                              text=True, encoding="utf-8", errors="replace") as process:
            for line in process.stdout:
                try:
                    event = json.loads(line)
                except json.JSONDecodeError:
                    print(line.rstrip(), flush=True)
                    continue
                if not isinstance(event, dict):
                    continue
                if event.get("reason") == "compiler-message":
                    rendered = event.get("message", {}).get("rendered")
                    if rendered:
                        print(rendered, end="", file=sys.stderr, flush=True)
                if event.get("reason") == "compiler-artifact":
                    item = event.get("target", {})
                    if (item.get("name") == NAME and "example" in item.get("kind", [])
                            and event.get("executable")):
                        executable = Path(event["executable"])
                if event.get("reason") == "build-finished":
                    success = event.get("success") is True
            code = process.wait()
        if code != 0 or not success or executable is None:
            raise RuntimeError("Cargo did not report a successful simulator build; no cleanup performed.")
        if not executable.is_absolute():
            executable = root / executable
        if target.is_symlink() or release.is_symlink() or examples.is_symlink():
            raise ValueError("Unexpected symlink in build output; no cleanup performed")
        removed = prune(executable, examples)
        # Also prune superseded debug hashes, if a valid stable debug binary
        # and its current hash exist. Never remove the latest debug version.
        if not debug.is_symlink() and not debug_examples.is_symlink():
            stable_debug = debug_examples / NAME
            if regular_executable(stable_debug):
                removed += prune(stable_debug, debug_examples)
        for path, _ in removed:
            print(f"Removed {path}", flush=True)
        print(f"ROVE: {len(removed)} superseded simulator executable(s) removed "
              f"({sum(size for _, size in removed) / 1048576:.1f} MiB nominal).", flush=True)
        return executable


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--build-only", action="store_true", help="build and clean without launching")
    parser.add_argument("simulator_args", nargs=argparse.REMAINDER,
                        help="simulator options after --")
    args = parser.parse_args()
    simulator_args = args.simulator_args
    if simulator_args[:1] == ["--"]:
        simulator_args = simulator_args[1:]
    try:
        executable = build(ROOT)
    except (OSError, RuntimeError, ValueError) as err:
        print(f"ROVE: {err}", file=sys.stderr)
        return 1
    if args.build_only:
        return 0
    return subprocess.call([str(executable), *simulator_args], cwd=ROOT)


if __name__ == "__main__":
    sys.exit(main())
