#!/usr/bin/env python3
"""Scan an isolated snapshot of inventoried DSP files, never approve imports."""
import argparse
import hashlib
import json
import pathlib
import subprocess
import sys
import tempfile

import dsp_intake
import scancode_backend

FAMILIES = {
    "filter": ("filter", "biquad", "equalizer", "crossover", "svf"),
    "delay": ("delay", "chorus", "flanger", "phaser"),
    "reverb": ("reverb", "diffusion", "shimmer"),
    "dynamics": ("compress", "limiter", "gate", "expander"),
    "spectral": ("fft", "spectral", "vocoder"),
    "sampling": ("grain", "sampler", "resample"),
    "synthesis": ("oscillator", "synth", "modal", "wavetable"),
    "modulation": ("lfo", "envelope", "sequencer", "trigger"),
    "distortion": ("distortion", "shaper", "saturat", "exciter"),
}


def families(path):
    name = path.lower()
    return [family for family, words in FAMILIES.items()
            if any(word in name for word in words)] or ["unclassified"]


def classify(entry, scan):
    expression = scan.get("detected_license_expression_spdx")
    if not scan or scan.get("scan_errors"):
        state = "scan-incomplete"
    elif not isinstance(expression, str) or not expression.strip():
        state = "license-not-detected"
    else:
        state = "license-evidence-found"
    return {**entry, "families": families(entry["path"]),
            "license_expression_spdx": expression,
            "copyrights": scan.get("copyrights", []),
            "evidence_status": state, "review": "pending"}


def combine(inventory, scan):
    records = {}
    for item in scan["files"]:
        if item.get("type") != "file":
            continue
        path = item["path"]
        if path in records:
            raise ValueError(f"duplicate scan record: {path}")
        records[path] = item
    expected = {entry["path"] for entry in inventory["entries"]}
    unexpected = records.keys() - expected
    if unexpected:
        raise ValueError(f"unexpected scan files: {sorted(unexpected)}")
    entries = [classify(entry, records.get(entry["path"], {}))
               for entry in inventory["entries"]]
    return {**inventory, "entries": entries, "status": "unreviewed",
            "scan_scope": "selected committed source and license files only",
            "missing_scan_records": sorted(expected - records.keys())}


def snapshot(source, inventory, target):
    for entry in inventory["entries"]:
        path = pathlib.PurePosixPath(entry["path"])
        if path.is_absolute() or ".." in path.parts or not path.parts:
            raise ValueError("invalid source path")
        data = dsp_intake.git(source, "show", f"{inventory['revision']}:{path}")
        if hashlib.sha256(data).hexdigest() != entry["sha256"]:
            raise ValueError(f"blob hash mismatch: {path}")
        dest = target.joinpath(*path.parts)
        dest.parent.mkdir(parents=True, exist_ok=True)
        with dest.open("xb") as handle:
            handle.write(data)


def audit(source, output):
    source = pathlib.Path(source).resolve(strict=True)
    output = pathlib.Path(output).resolve()
    for root in (dsp_intake.ROOT, source):
        if output == root or root in output.parents:
            raise ValueError("report directory must be outside both source trees")
    manifest = dsp_intake.inventory(source)
    if not manifest["entries"]:
        raise ValueError("no candidate files")
    output.mkdir(parents=True, exist_ok=False)
    (output / "inventory.json").write_text(json.dumps(manifest, indent=2) + "\n")
    with tempfile.TemporaryDirectory(prefix="rove-dsp-audit-") as directory:
        target = pathlib.Path(directory) / "snapshot"
        target.mkdir()
        snapshot(source, manifest, target)
        raw = output / "scancode.json"
        command = scancode_backend.scan_command(target, raw, strip_root=True)
        (output / "scanner-command.json").write_text(json.dumps(command, indent=2) + "\n")
        result = subprocess.run(command, capture_output=True, text=True,
                                timeout=1800, check=False)
        (output / "scancode.log").write_text(result.stdout + result.stderr)
        if result.returncode:
            raise ValueError(f"ScanCode failed ({result.returncode}); see {output}")
        report = combine(manifest, json.loads(raw.read_text()))
        (output / "review.json").write_text(json.dumps(report, indent=2) + "\n")
        if report["missing_scan_records"] or any(
                entry["evidence_status"] == "scan-incomplete" for entry in report["entries"]):
            raise ValueError("scan incomplete; review report before retrying")
    print(f"Unreviewed evidence: {output / 'review.json'}")
    return 0


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source")
    parser.add_argument("output")
    args = parser.parse_args()
    try:
        return audit(args.source, args.output)
    except (OSError, ValueError, KeyError, subprocess.SubprocessError) as exc:
        print(f"Audit: {exc}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main())
