#!/usr/bin/env python3
"""Generate external Faust candidates and normalize their UI for adapter review."""
import argparse
import hashlib
import json
import math
import pathlib
import subprocess
import sys

import dsp_accelerator as accelerator

GROUPS = {"vgroup", "hgroup", "tgroup"}
CONTROLS = {"hslider", "vslider", "nentry", "button", "checkbox"}
METERS = {"hbargraph", "vbargraph"}


def numeric(value):
    if isinstance(value, bool):
        raise ValueError("boolean is not a numeric bound")
    number = float(value)
    if not math.isfinite(number):
        raise ValueError("nonfinite Faust UI value")
    return number


def channels(value):
    number = numeric(value)
    if number < 0 or number > 256 or not number.is_integer():
        raise ValueError("unsupported Faust channel count")
    return int(number)


def normalize_ui(document):
    controls, meters, unsupported = [], [], []
    addresses = set()

    def walk(items, groups):
        for item in items:
            kind = item["type"]
            label = str(item.get("label", ""))
            if kind in GROUPS:
                walk(item["items"], [*groups, label])
                continue
            if kind not in CONTROLS | METERS:
                unsupported.append({"type": kind, "label": label, "groups": groups})
                continue
            address = item.get("address")
            if not isinstance(address, str) or not address.startswith("/") or address in addresses:
                raise ValueError("missing or duplicate Faust UI address")
            addresses.add(address)
            row = {"address": address, "label": label, "groups": groups,
                   "type": kind, "metadata": item.get("meta", [])}
            if kind in {"button", "checkbox"}:
                row.update(min=0.0, max=1.0, default=0.0, step=1.0)
            else:
                lo, hi = numeric(item["min"]), numeric(item["max"])
                if lo > hi:
                    raise ValueError("reversed UI range")
                row.update(min=lo, max=hi)
                if kind in CONTROLS:
                    default, step = numeric(item["init"]), numeric(item["step"])
                    if not lo <= default <= hi or step < 0:
                        raise ValueError("invalid Faust default or step")
                    row.update(default=default, step=step)
            (controls if kind in CONTROLS else meters).append(row)

    walk(document["ui"], [])
    return {"inputs": channels(document["inputs"]), "outputs": channels(document["outputs"]),
            "controls": controls, "meters": meters, "unsupported": unsupported,
            "review": "pending", "qualification": "unqualified"}


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def generate(source, output, trusted):
    if not trusted:
        raise ValueError("review source and imports first; pass --reviewed-input explicitly")
    source = accelerator.existing_source(source, ".dsp")
    target = accelerator.external(output)
    if target == source.parent or source.parent in target.parents:
        raise ValueError("choose a fresh output directory outside the source directory")
    target.mkdir(parents=True, exist_ok=False)
    staged = target / "source.dsp"
    staged.write_bytes(source.read_bytes())
    version = subprocess.check_output(["faust", "--version"], text=True, timeout=30)
    # Compile a staged copy. Installed Faust libraries may still be resolved;
    # neither this directory nor the compiler is an OS security sandbox.
    command = ["faust", "-lang", "rust", "-json", "-O", str(target),
               "-o", str(target / "candidate.rs"), str(staged)]
    result = subprocess.run(command, cwd=target, capture_output=True, text=True,
                            timeout=120, check=False)
    (target / "compiler.log").write_text(result.stdout + result.stderr)
    if result.returncode:
        raise ValueError(f"Faust generation failed; see {target / 'compiler.log'}")
    rust = target / "candidate.rs"
    descriptions = sorted(target.glob("*.json"))
    if not rust.is_file() or len(descriptions) != 1:
        raise ValueError("expected Rust output and exactly one Faust JSON description")
    description = descriptions[0]
    raw = json.loads(description.read_text())
    manifest = normalize_ui(raw)
    manifest.update(schema=1, compiler=version.strip(), source_sha256=digest(staged),
                    rust_sha256=digest(rust), ui_sha256=digest(description),
                    dependency_review="pending", compile_status="not-checked",
                    compiler_options=raw.get("compile_options"),
                    library_list=raw.get("library_list", []),
                    include_pathnames=raw.get("include_pathnames", []))
    (target / "adapter-plan.json").write_text(json.dumps(manifest, indent=2) + "\n")
    print(f"Generated unqualified candidate: {target}")
    return 0


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source")
    parser.add_argument("output")
    parser.add_argument("--reviewed-input", action="store_true",
                        help="confirm source and imports are trusted for local compiler execution")
    args = parser.parse_args()
    try:
        return generate(args.source, args.output, args.reviewed_input)
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError) as exc:
        print(f"Faust candidate: {exc}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main())
