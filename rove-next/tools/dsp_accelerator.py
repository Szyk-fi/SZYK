#!/usr/bin/env python3
"""Optional development tools; never replace the protected ROVE quality gate."""
import argparse
import json
import os
import pathlib
import re
import shutil
import subprocess
import sys
import tempfile
import time

import scancode_backend

ROOT = pathlib.Path(__file__).resolve().parents[1]
TOOLS = {
    "faust": ["faust", "--version"],
    "tree-sitter": ["tree-sitter", "--version"],
    "scancode": ["scancode", "--version"],
    "nextest": ["cargo", "nextest", "--version"],
    "sccache": ["sccache", "--version"],
    "fuzz": ["cargo", "fuzz", "--version"],
    "bacon": ["bacon", "--version"],
    "coverage": ["cargo", "llvm-cov", "--version"],
    "rust": ["rustc", "--version"],
    "rustfmt": ["rustfmt", "--version"],
}
BREW = ["faust", "tree-sitter-cli", "cargo-nextest", "sccache", "cargo-fuzz",
        "bacon", "cargo-llvm-cov", "pipx"]
LAB_TEMPLATES = ROOT / "tools/accelerator_lab"
NAME = re.compile(r"[A-Za-z0-9_][A-Za-z0-9_-]{0,63}")


def run(command, cwd=ROOT, env=None, capture=False, timeout=None):
    """No shell evaluation; return an explicit failure for unavailable commands."""
    print("+", json.dumps([str(value) for value in command]), flush=True)
    try:
        result = subprocess.run([str(value) for value in command], cwd=cwd,
                                env=env, text=True, capture_output=capture,
                                timeout=timeout, check=False)
        return result.returncode, (result.stdout or "") + (result.stderr or "")
    except subprocess.TimeoutExpired:
        return 124, "command timed out"
    except OSError as exc:
        return 127, str(exc)


def doctor():
    results = {}
    for key, command in TOOLS.items():
        try:
            if key == "scancode":
                command = scancode_backend.version_command()
            status, output = run(command, capture=True, timeout=120 if key == "scancode" else 30)
        except (OSError, ValueError, subprocess.SubprocessError) as exc:
            status, output = 1, str(exc)
        results[key] = {"status": status, "version": output.strip()[:4000]}
    print(json.dumps(results, indent=2))
    print("Criterion is a dev dependency in the separate benchmark lab, not a CLI.")
    print("Tree-sitter grammars, nightly Rust and llvm-tools are separate prerequisites.")
    return int(any(value["status"] != 0 for value in results.values()))


def install_plan():
    return [
        ["brew", "install", *BREW],
        ["pipx", "install", "scancode-toolkit"],
        ["rustup", "component", "add", "llvm-tools-preview"],
        ["rustup", "toolchain", "install", "nightly", "--profile", "minimal"],
    ]


def install(apply):
    commands = install_plan()
    if not apply:
        for command in commands:
            print(" ".join(command))
        return 0
    if sys.platform != "darwin" or not shutil.which("brew") or not shutil.which("rustup"):
        raise ValueError("Mac setup requires existing Homebrew and rustup; see accelerator guide")
    for command in commands:
        # Existing isolated ScanCode installations should not be overwritten.
        if command[0] == "pipx" and scancode_backend.native_executable():
            continue
        status, _ = run(command)
        if status:
            return status
    print("Run pipx ensurepath if scancode is not on PATH, then run doctor.")
    return 0


def external(path):
    resolved = pathlib.Path(path).expanduser().resolve()
    # Do not place generated files or dependency manifests in the repository.
    if resolved == ROOT.parent or ROOT.parent in resolved.parents:
        raise ValueError("choose a location outside the repository")
    return resolved


def new_report_dir():
    return pathlib.Path(tempfile.mkdtemp(prefix="rove-accelerator-"))


def existing_source(path, suffix=None):
    resolved = pathlib.Path(path).expanduser().resolve(strict=True)
    if suffix and (not resolved.is_file() or resolved.suffix.lower() != suffix):
        raise ValueError(f"expected a {suffix} source file")
    return resolved


def cache_env(enabled):
    env = os.environ.copy()
    if enabled:
        wrapper = shutil.which("sccache")
        if not wrapper:
            raise ValueError("sccache not installed; run doctor")
        if env.get("RUSTC_WRAPPER") not in (None, "", wrapper, "sccache"):
            raise ValueError("existing RUSTC_WRAPPER would be overridden")
        env["RUSTC_WRAPPER"] = wrapper
        env["CARGO_INCREMENTAL"] = "0"
    return env


def report_run(command, directory, label, cwd=ROOT, env=None, timeout=None):
    started = time.monotonic()
    status, output = run(command, cwd=cwd, env=env, capture=True, timeout=timeout)
    (directory / f"{label}.log").write_text(output, encoding="utf-8")
    (directory / f"{label}.json").write_text(json.dumps({
        "argv": [str(value) for value in command], "exit_status": status,
        "elapsed_seconds": time.monotonic() - started,
    }, indent=2) + "\n", encoding="utf-8")
    print(output, end="" if output.endswith("\n") else "\n")
    print(f"Reports: {directory}")
    return status


def prepare_lab(path):
    target = external(path)
    if target.exists():
        raise ValueError("lab directory must not already exist")
    audio = json.dumps(str(ROOT / "crates/rove-audio"))
    sdk = json.dumps(str(ROOT / "crates/rove-sdk"))
    # Read all templates before creating the lab, and write only outside the repo.
    files = {}
    for template, destination in (
        ("bench.toml.in", "benchmark/Cargo.toml"),
        ("bench.rs.in", "benchmark/benches/effects.rs"),
        ("lib.rs.in", "benchmark/src/lib.rs"),
        ("fuzz.toml.in", "fuzz/Cargo.toml"),
        ("fuzz.rs.in", "fuzz/fuzz_targets/effects.rs"),
    ):
        text = (LAB_TEMPLATES / template).read_text(encoding="utf-8")
        files[destination] = text.replace("@AUDIO@", audio).replace("@SDK@", sdk)
    target.mkdir(parents=True, exist_ok=False)
    for name, content in files.items():
        destination = target / name
        destination.parent.mkdir(parents=True, exist_ok=True)
        destination.write_text(content, encoding="utf-8")
    print(f"Created external development lab: {target}")
    print("Review the generated manifests; run lab-lock before bench or fuzz.")
    return 0


def lab_path(path, kind):
    target = external(path) / kind
    if not (target / "Cargo.toml").is_file():
        raise ValueError("run lab-init first")
    return target


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="action", required=True)
    sub.add_parser("doctor")
    setup = sub.add_parser("install")
    setup.add_argument("--apply", action="store_true", help="explicitly install development tools")
    for action in ("fast", "validate"):
        p = sub.add_parser(action)
        p.add_argument("--cache", action="store_true")
    sub.add_parser("cache-stats")
    sub.add_parser("watch")
    sub.add_parser("coverage")
    faust = sub.add_parser("faust")
    faust.add_argument("source")
    scan = sub.add_parser("scan")
    scan.add_argument("source")
    parse = sub.add_parser("parse")
    parse.add_argument("sources", nargs="+")
    for action in ("lab-init", "lab-lock", "bench", "fuzz"):
        p = sub.add_parser(action)
        p.add_argument("lab")
        if action == "fuzz":
            p.add_argument("--seconds", type=int, default=60)
    args = parser.parse_args(argv)
    action = args.action
    try:
        if action == "doctor":
            return doctor()
        if action == "install":
            return install(args.apply)
        if action == "lab-init":
            return prepare_lab(args.lab)
        if action == "lab-lock":
            for kind, cmd in (
                ("benchmark", ["cargo", "generate-lockfile"]),
                ("fuzz", ["cargo", "+nightly", "generate-lockfile"]),
            ):
                status, _ = run(cmd, cwd=lab_path(args.lab, kind))
                if status:
                    return status
            return 0
        if action == "watch":
            return run(["bacon", "--job", "check-all"], env=os.environ.copy())[0]
        if action == "cache-stats":
            return run(["sccache", "--show-stats"])[0]
        if action == "validate":
            # Never weaken or substitute the existing workspace gate.
            return run([sys.executable, "tools/dsp_pipeline.py"], env=cache_env(args.cache))[0]
        if action == "fast":
            # Supplementary feedback, not qualification.
            return run(["cargo", "nextest", "run", "--workspace", "--all-targets", "--locked"],
                       env=cache_env(args.cache))[0]
        directory = new_report_dir()
        if action == "coverage":
            return report_run(["cargo", "llvm-cov", "--workspace", "--locked", "--json",
                               "--output-path", directory / "coverage.json"],
                              directory, "coverage")
        if action == "faust":
            source = existing_source(args.source, ".dsp")
            return report_run(["faust", "-lang", "rust", "-o", directory / "candidate.rs", source],
                              directory, "faust", cwd=source.parent)
        if action == "scan":
            source = existing_source(args.source)
            return report_run(scancode_backend.scan_command(source, directory / "licenses.json"),
                              directory, "scancode")
        if action == "parse":
            sources = [existing_source(path) for path in args.sources]
            if any(not source.is_file() for source in sources):
                raise ValueError("parse requires explicit files and configured grammars")
            return report_run(["tree-sitter", "parse", "--quiet", "--stat", *sources],
                              directory, "tree-sitter")
        if action == "bench":
            env = os.environ.copy()
            env["CRITERION_HOME"] = str(directory / "criterion-data")
            return report_run(["cargo", "bench", "--locked", "--bench", "effects"],
                              directory, "criterion", cwd=lab_path(args.lab, "benchmark"),
                              env=env)
        if action == "fuzz":
            if not 1 <= args.seconds <= 3600:
                raise ValueError("fuzz duration must be 1..3600 seconds")
            target = lab_path(args.lab, "fuzz")
            if not (target / "Cargo.lock").is_file():
                raise ValueError("run lab-lock first")
            # cargo-fuzz owns its external manifest and artifact directories.
            return report_run(["cargo", "+nightly", "fuzz", "run", "--fuzz-dir", target, "effects",
                               "--", f"-max_total_time={args.seconds}"],
                              directory, "fuzz", cwd=ROOT)
    except (OSError, ValueError, subprocess.SubprocessError) as exc:
        print(f"Accelerator: {exc}", file=sys.stderr)
        return 1
    return 1


if __name__ == "__main__":
    sys.exit(main())
