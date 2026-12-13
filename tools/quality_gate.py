#!/usr/bin/env python3
"""ROVE quality entry point. Run from any directory; no installation or source edits."""
import argparse
import pathlib
import subprocess
import sys
try:
    import tomllib
except ModuleNotFoundError:
    tomllib = None

ROOT = pathlib.Path(__file__).resolve().parents[1]

def run(label, *cmd):
    print(f"\n=== {label} ===", flush=True)
    try:
        return subprocess.run(cmd, cwd=ROOT, check=False).returncode == 0
    except OSError as exc:
        print(exc, file=sys.stderr)
        return False

def profile():
    target = ROOT / "profiles/rove_bb.toml"
    if tomllib is not None:
        with target.open("rb") as f:
            p = tomllib.load(f)
    else:
        # Reuse the repository’s existing parser for this flat scalar profile.
        from gen_arch_map import parse_toml
        p = parse_toml(target.read_text(encoding="utf-8"))
    expected = {"soc": "RK3588S2", "panel_width": 1920, "panel_height": 1080,
                "target_fps": 60, "audio_rate_hz": 48000, "audio_period_frames": 128}
    wrong = {k: (p.get(k), v) for k, v in expected.items() if p.get(k) != v}
    if wrong:
        print("Target contract changed; review acceptance criteria:", wrong)
    return not wrong

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--full", action="store_true", help="Run existing complete Rust suite (requires native helpers and submodules)")
    args = parser.parse_args()
    checks = [
        ("Target contract", profile()),
        ("Architecture map", run("Architecture map", sys.executable, "tools/gen_arch_map.py", "--check")),
        ("Native viewer compile", run("Native viewer compile", "cargo", "check", "--locked", "--example", "slint_home_live")),
    ]
    for name in ("target_profile", "apps::dj::", "rack::", "out_pairs::", "docs_audit::"):
        checks.append((name, run(name, "cargo", "test", "--locked", "--lib", name)))
    if args.full:
        checks.append(("Complete suite", run("Complete suite", "cargo", "test", "--locked")))
    print("\nQuality results:")
    for label, ok in checks:
        print(f"{'PASS' if ok else 'FAIL'} {label}")
    print("Physical audio, GPU, display and sandbox behavior are NOT certified by this runner.")
    return 0 if all(ok for _, ok in checks) else 1

if __name__ == "__main__":
    sys.exit(main())
