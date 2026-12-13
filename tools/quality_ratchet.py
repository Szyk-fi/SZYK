#!/usr/bin/env python3
"""AQH-inspired retrospective ratchet, using the reviewed pre-harness Git tree."""
import argparse
import collections
import pathlib
import re
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parents[1]
BASE = "937761afda063f9fef4077337cb67fec3ae8f3c0"
PATTERNS = {
    "suppressions": r"#\s*\[\s*(?:allow|expect)\s*\(",
    "ignored_tests": r"#\s*\[\s*ignore\b",
    "tests": r"#\s*\[\s*test\s*\]",
    "assertions": r"\b(?:debug_)?assert(?:_eq|_ne)?\s*!",
    "branch_tokens": r"\b(?:if|match|while|for)\b",
    "unsafe_tokens": r"\bunsafe\b",
}
def git(*args):
    return subprocess.check_output(["git", *args], cwd=ROOT)

def measures(s):
    return dict(lines=len(s.splitlines()), **{k:len(re.findall(v,s)) for k,v in PATTERNS.items()})

def source(p):
    return p.endswith(".rs") and p.startswith(("src/", "examples/"))

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--report", action="store_true")
    args = parser.parse_args()
    paths = set(git("ls-files", "-z").decode().split("\0"))
    old_paths = set(git("ls-tree", "-r", "--name-only", "-z", BASE).decode().split("\0"))
    errors = []
    totals = collections.Counter()
    count = 0
    for p in sorted(paths | old_paths):
        if not source(p):
            continue
        old = measures(git("show", BASE+":"+p).decode("utf-8")) if p in old_paths else measures("")
        f = ROOT / p
        now = measures(f.read_text(encoding="utf-8")) if f.is_file() else measures("")
        count += 1
        totals.update(now)
        if p in paths and f.is_file():
            for k, limit in (("lines",max(800,old["lines"])),("branch_tokens",max(100,old["branch_tokens"])),
                             ("suppressions",old["suppressions"]),("ignored_tests",old["ignored_tests"]),("unsafe_tokens",old["unsafe_tokens"])):
                if now[k] > limit:
                    errors.append(f"{p}: {k} {now[k]} > {limit}; simplify or request owner review.")
        for k in ("tests","assertions"):
            if now[k] < old[k]:
                errors.append(f"{p}: {k} decreased {old[k]} -> {now[k]}; review test moves or weakening.")
    print(f"Scanned {count} Rust paths: {dict(totals)}")
    print("Lexical metrics are approximations, not AST complexity or semantic proof.")
    for error in errors:
        print(error)
    return 0 if args.report or not errors else 1

if __name__ == "__main__":
    sys.exit(main())
