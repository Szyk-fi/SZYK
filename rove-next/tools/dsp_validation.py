#!/usr/bin/env python3
"""Collect all existing quality diagnostics; never replace the shared gate."""
import argparse
import csv
import pathlib
import re
import runpy
import shlex
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parents[1]
HEADER = [
    "category", "subcategory", "id", "module", "symbol",
    "processing", "storage", "qualification",
]
IDENT = re.compile(r"[A-Za-z_][A-Za-z0-9_]*")
SLUG = re.compile(r"[a-z0-9]+(?:-[a-z0-9]+)*")


def public_kernel(text, symbol):
    """Recognize a direct declaration or a local public storage-specializing alias."""
    name = re.escape(symbol)
    if re.search(r"(?m)^\s*pub\s+(?:struct|fn|enum)\s+" + name + r"\b", text):
        return True
    # Borrowed aliases preserve the API of generic storage engines. Require a
    # local public struct/enum target, not an arbitrary type or unresolved name.
    alias = re.search(r"(?m)^\s*pub\s+type\s+" + name +
                      r"\b[^;=]*=\s*([A-Za-z_][A-Za-z0-9_]*)\s*(?:<|;)", text)
    return bool(alias and re.search(r"(?m)^\s*pub\s+(?:struct|enum)\s+" +
                                   re.escape(alias.group(1)) + r"\b", text))


def inventory(root):
    """Check inventory structure, declarations and reachable public modules."""
    manifest = root / "migration/recent-dsp-integration.tsv"
    source = root / "crates/rove-dsp/src"
    failures = []
    ids = set()
    modules = {}
    count = 0

    def read(path):
        if path not in modules:
            try:
                modules[path] = path.read_text(encoding="utf-8")
            except OSError:
                modules[path] = ""
        return modules[path]

    with manifest.open(encoding="utf-8", newline="") as stream:
        reader = csv.reader(stream, delimiter="\t")
        if next(reader, None) != HEADER:
            return ["Invalid DSP inventory header"], 0
        for line, row in enumerate(reader, 2):
            count += 1
            if len(row) != len(HEADER) or not all(row):
                failures.append(f"line {line}: malformed inventory row")
                continue
            category, subcategory, key, module, symbol, processing, storage, qualification = row
            prefix = f"line {line} ({key}): "
            if not all(SLUG.fullmatch(v) for v in (category, subcategory, key)):
                failures.append(prefix + "invalid category or identifier")
            if key in ids:
                failures.append(prefix + "duplicate identifier")
            ids.add(key)
            if processing not in {"sample", "frame", "hop", "prepare", "offline"}:
                failures.append(prefix + "unknown processing class")
            if storage not in {"none", "inline", "borrowed"}:
                failures.append(prefix + "unknown storage class")
            if qualification != "unqualified":
                failures.append(prefix + "qualification change needs independent review")
            parts = module.split("/")
            if not all(IDENT.fullmatch(part) for part in parts) or not IDENT.fullmatch(symbol):
                failures.append(prefix + "invalid module or symbol")
                continue
            parent = source / "lib.rs"
            for index, part in enumerate(parts):
                if not re.search(r"(?m)^\s*pub\s+mod\s+" + re.escape(part) + r"\s*;", read(parent)):
                    failures.append(prefix + f"missing public module {part} in {parent.name}")
                parent = source.joinpath(*parts[:index + 1]).with_suffix(".rs")
            if not public_kernel(read(parent), symbol):
                failures.append(prefix + f"missing public declaration {symbol}")
    if count == 0:
        failures.append("DSP inventory is empty")
    return failures, count


def run(label, command):
    print(f"\n=== {label} ===", flush=True)
    print("+", shlex.join(command), flush=True)
    try:
        status = subprocess.run(command, cwd=ROOT, check=False).returncode
    except OSError as exc:
        print(f"Unable to start: {exc}", flush=True)
        status = 127
    print(f"Exit status: {status}", flush=True)
    return status


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--inventory-only", action="store_true")
    args = parser.parse_args()
    print("=== DSP INVENTORY (source inspection only) ===", flush=True)
    try:
        errors, count = inventory(ROOT)
    except (OSError, UnicodeError, csv.Error) as exc:
        errors, count = [str(exc)], 0
    for error in errors:
        print(error, flush=True)
    print(f"{count} entries inspected; {len(errors)} findings", flush=True)
    results = [("inventory", int(bool(errors)))]
    if not args.inventory_only:
        for label, command in (
            ("commit", ["git", "rev-parse", "HEAD"]),
            ("rustc", ["rustc", "--version"]),
            ("cargo", ["cargo", "--version"]),
        ):
            results.append((label, run(label, command)))
        # Load the protected runner's actual task lists without editing them.
        gate = runpy.run_path(str(ROOT / "harness/check.py"))
        for index, command in enumerate(gate["FAST"] + gate["FULL"], 1):
            label = f"shared gate {index}"
            results.append((label, run(label, command)))
    print("\n=== DIAGNOSTIC SUMMARY ===", flush=True)
    for label, status in results:
        print(f"{label}: {'PASS' if status == 0 else 'FAIL (' + str(status) + ')'}")
    print("Diagnostic collection only; does not qualify DSP or replace the shared gate.")
    return int(any(status != 0 for _, status in results))


if __name__ == "__main__":
    sys.exit(main())
