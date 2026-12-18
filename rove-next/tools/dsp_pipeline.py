#!/usr/bin/env python3
"""Run native DSP generator checks and the unchanged workspace diagnostics."""
import argparse
import pathlib
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parents[1]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--write", action="store_true", help="regenerate owned outputs before checking")
    parser.add_argument("--metadata-only", action="store_true", help="skip compiled workspace diagnostics")
    args = parser.parse_args()
    commands = [
        ["tools/test_dsp_codegen.py"],
        ["tools/test_dsp_catalog_coverage.py"],
        ["tools/test_dsp_validation.py"],
        ["tools/test_dsp_accelerator.py"],
        ["tools/test_dsp_intake.py"],
        ["tools/test_dsp_batch.py"],
        ["tools/test_dsp_audit.py"],
        ["tools/test_faust_candidate.py"],
        ["tools/test_dsp_bench_report.py"],
        ["tools/test_faust_compile.py"],
    ]
    if args.write:
        commands.append(["tools/dsp_codegen.py", "--write"])
    commands.append(["tools/dsp_codegen.py"])
    if not args.metadata_only:
        commands.append(["tools/dsp_validation.py"])
    results = []
    for command in commands:
        print("\n=== " + " ".join(command) + " ===", flush=True)
        status = subprocess.run([sys.executable, *command], cwd=ROOT, check=False).returncode
        results.append((command[0], status))
        # Never compile partially generated metadata after a failed write.
        if args.write and command[-1] == "--write" and status:
            break
    print("\n=== DSP PIPELINE SUMMARY ===", flush=True)
    for name, status in results:
        print(f"{name}: {'PASS' if status == 0 else 'FAIL (' + str(status) + ')'}")
    return int(any(status != 0 for _, status in results))


if __name__ == "__main__":
    sys.exit(main())
