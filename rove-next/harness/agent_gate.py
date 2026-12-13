#!/usr/bin/env python3
"""Claude/Codex adapter: shared checks, protected paths, bounded stop retry."""
import json
import pathlib
import re
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parents[1]
REPO = ROOT.parent
NAMES = {"Cargo.toml", "Cargo.lock", "clippy.toml", "rust-toolchain.toml",
         "AGENTS.md", "CLAUDE.md", "deny.toml"}
DIRS = {"harness", ".claude", ".codex", ".agents", ".githooks", ".ratchet"}
PATCH_PATH = re.compile(r"^\*\*\* (?:Add File|Update File|Delete File|Move to): (.+)$", re.M)
MUTATION = re.compile(r"(?:[>]|(?:^|[\s;|])(?:rm|mv|cp|tee|chmod|touch|sed|perl|python3?|node|ruby|apply_patch|git\s+(?:checkout|restore|reset|rm))\b)")

def protected(path, cwd):
    candidate = (pathlib.Path(cwd) / path).resolve()
    if candidate == REPO / ".github" or REPO / ".github" in candidate.parents:
        return True
    if candidate == ROOT:
        return True
    try:
        relative = candidate.relative_to(ROOT)
    except ValueError:
        return False
    return relative.name in NAMES or bool(set(relative.parts) & DIRS)

def guard(event):
    args = event.get("tool_input", {})
    if not isinstance(args, dict):
        return "Invalid tool input"
    cwd = args.get("workdir") or event.get("cwd") or ROOT
    for key in ("file_path", "path", "target_file", "new_path"):
        if isinstance(args.get(key), str) and protected(args[key], cwd):
            return "Protected quality or build file; request separate owner review."
    command = args.get("command", "")
    if isinstance(command, str):
        for path in PATCH_PATH.findall(command):
            if protected(path, cwd):
                return "Patch touches protected quality or build file."
        if event.get("tool_name") == "Bash" and MUTATION.search(command):
            # A heuristic, not a sandbox: scripts can hide their destinations.
            if re.search(r"(?:harness/|\.github/|\.codex/|\.claude/|\.agents/|\.githooks/|\.ratchet/|Cargo\.toml|Cargo\.lock|AGENTS\.md|CLAUDE\.md|clippy\.toml|deny\.toml|rust-toolchain\.toml)", command):
                # Allow invocation of read-only shared checks by their exact command.
                if re.fullmatch(r"\s*python3?\s+(?:\./)?harness/check\.py(?:\s+(?:fast|full))?\s*", command):
                    return None
                return "Shell command may modify protected files. Ask the owner for a reviewed policy change."
    return None

def main():
    mode = sys.argv[1]
    try:
        event = json.load(sys.stdin)
        if not isinstance(event, dict):
            raise ValueError("expected an event object")
    except (ValueError, OSError) as exc:
        print(f"Invalid hook event: {exc}", file=sys.stderr)
        return 2
    if mode == "guard":
        reason = guard(event)
        if reason:
            print(reason, file=sys.stderr)
            return 2
        return 0
    result = subprocess.run(
        [sys.executable, str(ROOT / "harness/check.py"), mode],
        cwd=ROOT, capture_output=True, text=True,
    )
    if result.returncode:
        failure = result.stdout + result.stderr
        if mode == "full" and event.get("stop_hook_active"):
            print(json.dumps({"systemMessage": "Quality gate still failed after retry; report the blocker honestly.\n" + failure[-12000:]}))
            return 0
        print(failure, file=sys.stderr)
        return 2
    if mode == "full":
        print("{}")
    return 0

if __name__ == "__main__":
    sys.exit(main())
