#!/usr/bin/env python3
"""Exercise the local accelerator on original, disposable fixtures."""
import argparse
import pathlib
import subprocess
import sys
import tempfile

import dsp_accelerator as accelerator
import dsp_audit
import faust_candidate
import faust_compile


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--offline", action="store_true", help="use cached Cargo dependencies")
    parser.add_argument("--full", action="store_true", help="also run the complete workspace pipeline")
    args = parser.parse_args()
    root = pathlib.Path(tempfile.mkdtemp(prefix="rove-smoke-"))
    print(f"Smoke artifacts: {root}", flush=True)
    source = root / "fixture"
    source.mkdir()
    dsp = source / "gain.dsp"
    dsp.write_text('// SPDX-License-Identifier: MIT\nprocess = _ * hslider("Gain", 1, 0, 2, 0.01);\n')
    results = []

    def step(name, action):
        try:
            status = action()
        except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError) as exc:
            print(f"{name}: {exc}", file=sys.stderr)
            status = 1
        results.append((name, status))
        return status

    def fixture_git():
        for command in (["init"], ["add", "."],
                        ["-c", "user.name=ROVE fixture", "-c", "user.email=fixture@example.invalid",
                         "-c", "commit.gpgsign=false", "commit", "-m", "Original smoke fixture"]):
            subprocess.run(["git", "-C", str(source), *command], check=True,
                           capture_output=True)
        return 0

    step("doctor", accelerator.doctor)
    if step("fixture-git", fixture_git) == 0:
        step("pinned-source-audit", lambda: dsp_audit.audit(source, root / "audit"))
    if step("faust-generation", lambda: faust_candidate.generate(dsp, root / "candidate", True)) == 0:
        step("faust-compile", lambda: faust_compile.compile_candidate(
            root / "candidate", root / "compile", True, args.offline))
    else:
        results.append(("faust-compile", 1))
    command = [sys.executable, "tools/dsp_pipeline.py"]
    if not args.full:
        command.append("--metadata-only")
    step("DSP pipeline", lambda: accelerator.run(command)[0])
    print("\n=== SMOKE SUMMARY ===")
    for name, status in results:
        print(f"{name}: {'PASS' if status == 0 else 'FAIL'}")
    print(f"Reports: {root}")
    return int(any(status != 0 for _, status in results))


if __name__ == "__main__":
    sys.exit(main())
