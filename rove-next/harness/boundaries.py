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
    "rove-audio": {"rove-sdk", "rove-dsp", "rove-graph", "rove-bridge"},
    "rove-runtime": {"rove-core", "rove-sdk", "rove-audio"},
}
actual_packages = {p["name"] for p in data["packages"]}
if actual_packages != set(allowed):
    raise SystemExit(f"Workspace differs from policy: {actual_packages ^ set(allowed)}")
for p in data["packages"]:
    name = p["name"]
    if name not in allowed:
        raise SystemExit("Unreviewed package: " + name)
    actual = {d["name"] for d in p["dependencies"]}
    if not actual <= allowed[name]:
        raise SystemExit(f"{name}: forbidden dependencies {actual - allowed[name]}")
for name in ("rove-dsp", "rove-transport"):
    source = (root / "crates" / name / "src/lib.rs").read_text()
    if "#![no_std]" not in source or "extern crate alloc" in source:
        raise SystemExit(name + ": allocation-free boundary missing")
print("Dependency boundaries passed")
