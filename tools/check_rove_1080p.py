#!/usr/bin/env python3
"""Check all built-in app 1080p captures; no extra packages required.
This is structural render coverage, not a visual or interaction certification.
"""
import csv
import struct
import sys
import tomllib
from pathlib import Path

root = Path(__file__).resolve().parents[1]
output = Path(sys.argv[1]) if len(sys.argv) > 1 else root / "target" / "rove-1080p"
paths = sorted((root / "apps").glob("*/manifest.toml")) + sorted((root / "apps").glob("*.toml"))
ids = {tomllib.loads(p.read_text(encoding="utf-8"))["id"] for p in paths}
expected = {(app, view) for app in ids for view in ("play", "menu")}
with (output / "coverage.csv").open(newline="", encoding="utf-8") as file:
    rows = list(csv.DictReader(file))
actual = {(r["app"], r["view"]) for r in rows}
errors = []
if len(rows) != len(expected):
    errors.append(f"coverage rows: {len(rows)}, expected {len(expected)}")
for app, view in sorted(expected - actual):
    errors.append(f"missing report row: {app}/{view}")
for app, view in sorted(actual - expected):
    errors.append(f"unexpected report row: {app}/{view}")
for r in rows:
    if (r["width"],r["height"]) != ("1920","1080"):
        errors.append(f"incorrect report resolution: {r}")
def check_png(name):
    p = output / (name + ".png")
    try:
        with p.open("rb") as f:
            h = f.read(24)
        if len(h) != 24 or h[:8] != b"\x89PNG\r\n\x1a\n" or h[12:16] != b"IHDR":
            raise ValueError("invalid PNG header")
        if struct.unpack(">II",h[16:24]) != (1920,1080):
            raise ValueError("wrong physical dimensions")
    except (OSError,ValueError) as e:
        errors.append(f"{p.name}: {e}")
for app,view in sorted(expected):
    check_png(f"{app}-{view}-1920x1080")
for name in ("launcher","startup-szyk","startup-rove"):
    check_png(f"{name}-1920x1080")
print(f"{len(ids)} built-in apps; {len(expected)} app/view captures expected; 3 shell captures")
if errors:
    print("\n".join(errors),file=sys.stderr)
    sys.exit(1)
print("PASS: native 1080p PNG headers and complete catalog coverage; visual review still required")
