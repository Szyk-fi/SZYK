#!/usr/bin/env python3
"""Enforce dependency boundaries using Cargo's actual resolved metadata."""
import json
import pathlib
import subprocess

root = pathlib.Path(__file__).resolve().parents[1]
data = json.loads(subprocess.check_output(
    ["cargo", "metadata", "--locked", "--format-version", "1"], cwd=root
))
allowed = {
    "rove-core": set(),
    "rove-dsp": set(),
    "rove-transport": set(),
    "rove-graph": set(),
    "rove-bridge": set(),
    "rove-sdk": {"rove-core"},
    "rove-audio": {"rove-sdk", "rove-dsp", "rove-graph", "rove-bridge", "rtrb"},
    "rtrb": set(),
    "rove-runtime": {"rove-core", "rove-sdk", "rove-audio", "rove-transport"},
}
# Approved test-only allocator instrumentation. Never permit it in runtime
# or transitive production dependencies.
test_only = {"allocation-counter": "0.8.1"}
actual_packages = {p["name"] for p in data["packages"]}
if actual_packages != set(allowed) | set(test_only):
    raise SystemExit(f"Workspace differs from policy: {actual_packages ^ (set(allowed) | set(test_only))}")
for p in data["packages"]:
    name = p["name"]
    if name == "rtrb":
        if p["version"] != "0.3.5" or not p["source"] or any(d["kind"] != "dev" for d in p["dependencies"]):
            raise SystemExit("Unreviewed routing queue dependency")
        continue
    if name in test_only:
        if p["version"] != test_only[name] or p["dependencies"] or not p["source"]:
            raise SystemExit("Unexpected test dependency metadata: " + name)
        continue
    for d in p["dependencies"]:
        if d["name"] == "rtrb" and (name != "rove-audio" or d["kind"] is not None):
            raise SystemExit("Routing queue dependency escaped the audio boundary")
        if d["name"] in test_only and (name != "rove-audio" or d["kind"] != "dev"):
            raise SystemExit("Allocator instrumentation escaped test scope")
    actual = {d["name"] for d in p["dependencies"] if d["name"] not in test_only}
    if not actual <= allowed[name]:
        raise SystemExit(f"{name}: forbidden dependencies {actual - allowed[name]}")
for name in ("rove-dsp", "rove-transport"):
    source = (root / "crates" / name / "src/lib.rs").read_text()
    if "#![no_std]" not in source or "extern crate alloc" in source:
        raise SystemExit(name + ": allocation-free boundary missing")
print("Dependency boundaries passed")
