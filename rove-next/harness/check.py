#!/usr/bin/env python3
"""Shared local/agent/CI entry point. Fail closed on any failed command."""
import pathlib
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parents[1]
TASKS = [
    [sys.executable, "harness/boundaries.py"],
    ["cargo", "fmt", "--all", "--", "--check"],
    ["cargo", "test", "--workspace", "--all-targets", "--locked"],
    ["cargo", "clippy", "--workspace", "--all-targets", "--locked", "--", "-D", "warnings"],
]
for cmd in TASKS:
    print("+", " ".join(cmd), flush=True)
    result = subprocess.run(cmd, cwd=ROOT)
    if result.returncode:
        sys.exit(result.returncode)
