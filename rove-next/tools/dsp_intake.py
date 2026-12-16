#!/usr/bin/env python3
"""Read pinned external Git blobs; never execute or import upstream code."""
import argparse
import hashlib
import json
import pathlib
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parents[2]
SUFFIXES = {".c", ".h", ".cpp", ".hpp", ".cc", ".rs", ".dsp"}
MAX_BYTES = 16 * 1024 * 1024


def git(root, *args):
    return subprocess.check_output(["git", "-C", str(root), *args])


def inventory(source):
    source = pathlib.Path(source).resolve(strict=True)
    if source == ROOT or ROOT in source.parents or source in ROOT.parents:
        raise ValueError("use an external source checkout")
    if pathlib.Path(git(source, "rev-parse", "--show-toplevel").decode().strip()).resolve() != source:
        raise ValueError("provide the checkout root")
    if git(source, "status", "--porcelain", "--untracked-files=all"):
        raise ValueError("source checkout must be clean")
    revision = git(source, "rev-parse", "HEAD").decode().strip()
    entries = []
    skipped = []
    for item in git(source, "ls-tree", "-r", "-z", revision).split(b"\0"):
        if not item:
            continue
        metadata, raw_path = item.split(b"\t", 1)
        mode, kind, oid = metadata.decode().split()
        path = raw_path.decode("utf-8")
        name = pathlib.PurePosixPath(path)
        if mode not in ("100644", "100755") or kind != "blob":
            skipped.append(path)
            continue
        license_file = name.name.lower().startswith(
            ("license", "licence", "copying", "notice", "copyright"))
        if name.suffix.lower() not in SUFFIXES and not license_file:
            continue
        size = int(git(source, "cat-file", "-s", oid))
        if size > MAX_BYTES:
            raise ValueError(f"oversized candidate: {path}")
        data = git(source, "cat-file", "blob", oid)
        entries.append({"path": path, "sha256": hashlib.sha256(data).hexdigest(),
                        "bytes": size, "kind": "license-evidence" if license_file else "source",
                        "review": "pending"})
    return {"schema": 1, "revision": revision, "status": "unreviewed",
            "skipped": sorted(skipped), "entries": sorted(entries, key=lambda x: x["path"])}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source")
    parser.add_argument("output")
    args = parser.parse_args()
    try:
        output = pathlib.Path(args.output).resolve()
        source = pathlib.Path(args.source).resolve()
        if output == ROOT or ROOT in output.parents or output == source or source in output.parents:
            raise ValueError("output must be outside both source trees")
        report = inventory(source)
        with output.open("x", encoding="utf-8") as handle:
            json.dump(report, handle, indent=2)
            handle.write("\n")
        print(f"Recorded {len(report['entries'])} unreviewed files in {output}")
        return 0
    except (OSError, ValueError, subprocess.CalledProcessError) as exc:
        print(f"Intake: {exc}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main())
