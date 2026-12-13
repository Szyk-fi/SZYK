#!/usr/bin/env python3
"""Opt-in hook install. Never overwrite another hook or change shared Git config."""
import os
import pathlib
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parents[1]
repo = ROOT.parent
custom = subprocess.run(
    ["git", "config", "--get", "core.hooksPath"],
    cwd=repo, capture_output=True, text=True,
)
if custom.returncode == 0:
    sys.exit("Custom core.hooksPath is configured; integrate the supplied hook manually.")
if custom.returncode != 1:
    sys.exit("Cannot inspect Git hook configuration.")
path = pathlib.Path(subprocess.check_output(
    ["git", "rev-parse", "--git-path", "hooks/pre-commit"],
    cwd=repo, text=True,
).strip())
if not path.is_absolute():
    path = repo / path
source = (ROOT / ".githooks/pre-commit").read_bytes()
path.parent.mkdir(parents=True, exist_ok=True)
try:
    with path.open("xb") as f:
        f.write(source)
except FileExistsError:
    if path.read_bytes() != source:
        sys.exit(f"Existing hook preserved: {path}. Integrate manually.")
os.chmod(path, 0o755)
print(f"Installed scoped ROVE Next pre-commit gate: {path}")
