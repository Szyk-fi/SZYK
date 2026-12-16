#!/usr/bin/env python3
"""Check reviewed Faust candidates with the installed Rust architecture, externally."""
import argparse
import json
import os
import pathlib
import subprocess
import sys

import dsp_accelerator as accelerator
import faust_candidate as candidate

MANIFEST = """[package]
name = "rove-faust-check"
version = "0.1.0"
edition = "2021"
publish = false

[workspace]

[dependencies]
libm = "0.2"
num-traits = "0.2"
"""


def verified_source(folder):
    folder = accelerator.external(folder)
    plan = json.loads((folder / "adapter-plan.json").read_text())
    if plan.get("schema") != 1 or plan.get("qualification") != "unqualified":
        raise ValueError("expected an unqualified candidate plan")
    for filename, key in (("source.dsp", "source_sha256"), ("candidate.rs", "rust_sha256")):
        path = folder / filename
        if not path.is_file() or candidate.digest(path) != plan[key]:
            raise ValueError(f"candidate fingerprint mismatch: {filename}")
    if plan.get("unsupported"):
        raise ValueError("unsupported Faust widgets need manual architecture review")
    return folder / "source.dsp", plan


def compile_candidate(folder, output, reviewed, offline=False):
    if not reviewed:
        raise ValueError("pass --reviewed-input after reviewing source, imports and architecture")
    source, plan = verified_source(folder)
    target = accelerator.external(output)
    if target == source.parent or source.parent in target.parents:
        raise ValueError("choose a separate, new compile directory")
    version = subprocess.check_output(["faust", "--version"], text=True, timeout=30).strip()
    if version != plan["compiler"]:
        raise ValueError("Faust version changed; regenerate candidate first")
    archdir = subprocess.check_output(["faust", "-archdir"], text=True, timeout=30).strip()
    architecture = pathlib.Path(archdir) / "rust/minimal.rs"
    if not architecture.is_file():
        raise ValueError(f"installed Rust architecture missing: {architecture}")
    target.mkdir(parents=True, exist_ok=False)
    (target / "src").mkdir()
    staged = target / "source.dsp"
    staged.write_bytes(source.read_bytes())
    if candidate.digest(staged) != plan["source_sha256"]:
        raise ValueError("source changed during staging")
    (target / "Cargo.toml").write_text(MANIFEST)
    env = os.environ.copy()
    env["CARGO_TARGET_DIR"] = str(target / "target")
    optional = ["--offline"] if offline else []
    commands = [
        ("faust", ["faust", "-lang", "rust", "-a", str(architecture),
                   "-o", str(target / "src/main.rs"), str(staged)]),
        ("lock", ["cargo", "generate-lockfile", *optional]),
        ("check", ["cargo", "check", "--locked", *optional]),
    ]
    report = {"schema": 1, "compiler": version, "source_sha256": candidate.digest(staged),
              "architecture_sha256": candidate.digest(architecture),
              "architecture_path": str(architecture), "steps": [],
              "qualification": "unqualified", "compile_status": "failed"}
    for label, command in commands:
        status = accelerator.report_run(command, target, label, cwd=target,
                                        env=env, timeout=600)
        report["steps"].append({"name": label, "exit_status": status})
        if status:
            break
    if len(report["steps"]) == len(commands) and all(
            step["exit_status"] == 0 for step in report["steps"]):
        report["compile_status"] = "passed"
        report["lock_sha256"] = candidate.digest(target / "Cargo.lock")
        report["wrapped_rust_sha256"] = candidate.digest(target / "src/main.rs")
    (target / "compile-review.json").write_text(json.dumps(report, indent=2) + "\n")
    print(f"Faust compile check: {report['compile_status']} ({target})")
    return int(report["compile_status"] != "passed")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("candidate")
    parser.add_argument("output")
    parser.add_argument("--reviewed-input", action="store_true")
    parser.add_argument("--offline", action="store_true")
    args = parser.parse_args()
    try:
        return compile_candidate(args.candidate, args.output, args.reviewed_input, args.offline)
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError) as exc:
        print(f"Faust compile: {exc}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main())
