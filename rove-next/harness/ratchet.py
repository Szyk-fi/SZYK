#!/usr/bin/env python3
"""Small, conservative source-text ratchet. No automatic baseline increases."""
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parents[1]
MAX_LINES = 400
SUPPRESSION = re.compile(r"#\s*!?\s*\[\s*(?:allow|expect|ignore)\b")
UNSAFE = re.compile(r"\bunsafe\s*(?:\{|fn\b|impl\b|trait\b|extern\b)")

def violations(text):
    errors = []
    if len(text.splitlines()) > MAX_LINES:
        errors.append("over 400 lines; split the module by responsibility")
    if SUPPRESSION.search(text):
        errors.append("lint suppression or ignored test; fix it or obtain a reviewed waiver")
    if UNSAFE.search(text):
        errors.append("unsafe source; isolate and obtain a reviewed safety policy change")
    return errors

def main():
    failures = []
    for path in sorted((ROOT / "crates").rglob("*.rs")):
        for error in violations(path.read_text()):
            failures.append(f"{path.relative_to(ROOT)}: {error}")
    if failures:
        print("\n".join(failures), file=sys.stderr)
        return 1
    print("Source-size and zero-suppression ratchet passed")
    return 0

if __name__ == "__main__":
    sys.exit(main())
