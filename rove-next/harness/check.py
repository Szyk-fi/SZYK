#!/usr/bin/env python3
"""One shared check runner. No gate may substitute weaker versions of a task."""
import argparse
import pathlib
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parents[1]
FAST = [
    [sys.executable, "-B", "harness/test_policy.py"],
    [sys.executable, "harness/ratchet.py"],
    ["cargo", "fmt", "--all", "--", "--check"],
]
FULL = [
    [sys.executable, "harness/boundaries.py"],
    ["cargo", "test", "--workspace", "--all-targets", "--locked"],
    ["cargo", "clippy", "--workspace", "--all-targets", "--locked", "--", "-D", "warnings"],
]

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mode", choices=("fast", "full"), nargs="?", default="full")
    args = parser.parse_args()
    tasks = FAST + (FULL if args.mode == "full" else [])
    for cmd in tasks:
        print("+", " ".join(cmd), flush=True)
        result = subprocess.run(cmd, cwd=ROOT)
        if result.returncode:
            return result.returncode
    return 0

if __name__ == "__main__":
    sys.exit(main())
