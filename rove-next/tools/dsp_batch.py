#!/usr/bin/env python3
"""Apply explicitly reviewed native DSP patches in an isolated worktree."""
import argparse
import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import re
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[2]
PREFIX = "rove-next/"
INVENTORY = PREFIX + "migration/recent-dsp-integration.tsv"
DSP = PREFIX + "crates/rove-dsp/"
SHA = re.compile(r"[0-9a-f]{40}")
DIGEST = re.compile(r"[0-9a-f]{64}")
MAX_PATCH = 8 * 1024 * 1024


def require(condition, message):
    if not condition:
        raise ValueError(message)


def digest(data):
    return hashlib.sha256(data).hexdigest()


def git(root, *args, data=None):
    return subprocess.check_output(
        ["git", "--literal-pathspecs", "-C", str(root), *args], input=data)


def outside(path, root):
    return path != root and root not in path.parents


def repo_root(path):
    return Path(git(path, "rev-parse", "--show-toplevel").decode().strip()).resolve()


def key(row):
    require(isinstance(row, dict), "expected package object")
    parts = tuple(row.get(k) for k in ("library", "module", "revision"))
    require(all(isinstance(x, str) and x.strip() for x in parts), "invalid package identity")
    require(SHA.fullmatch(parts[2]), "package revision must be pinned")
    return parts


def relative_path(value):
    require(isinstance(value, str) and bool(value), "missing relative path")
    path = PurePosixPath(value)
    require(not path.is_absolute() and ".." not in path.parts
            and path.as_posix() == value and "\\" not in value
            and all(ord(c) >= 32 for c in value), f"invalid relative path: {value!r}")
    return path


def read_json(path):
    data = path.read_bytes()
    obj = json.loads(data)
    require(isinstance(obj, dict) and type(obj.get("schema")) is int
            and obj["schema"] == 1, f"invalid schema: {path}")
    return obj, digest(data)


def verify_sources(root, plan_dir, item, package):
    source = (plan_dir / item["source_checkout"]).resolve(strict=True)
    require(outside(source, root) and outside(root, source),
            "source checkout must be external")
    require(repo_root(source) == source, "source_checkout must be a Git root")
    revision = package["revision"]
    require(git(source, "rev-parse", "--verify", revision + "^{commit}").decode().strip()
            == revision, "source commit not found")
    files = package.get("files")
    require(isinstance(files, list) and files, "package has no source evidence")
    seen = set()
    for row in files:
        require(row.get("library") == package["library"]
                and row.get("revision") == revision, "inconsistent source identity")
        path = str(relative_path(row["path"]))
        require(path not in seen, "duplicate source path")
        seen.add(path)
        expected = row.get("sha256")
        require(isinstance(expected, str) and DIGEST.fullmatch(expected),
                "source digest missing or invalid")
        obj = revision + ":" + path
        entry = git(source, "ls-tree", "-z", revision, "--", path)
        require(entry.startswith((b"100644 blob ", b"100755 blob "))
                and entry.endswith(b"\t" + path.encode() + b"\0"), "not a regular source blob")
        require(git(source, "cat-file", "-t", obj).strip() == b"blob", "not a source blob")
        require(int(git(source, "cat-file", "-s", obj)) <= 16 * 1024 * 1024,
                "source blob too large")
        require(digest(git(source, "cat-file", "blob", obj)) == expected,
                f"source digest mismatch: {path}")


def prepare(root, queue_path, plan_path):
    require(repo_root(root) == root, "expected repository root")
    require(all(outside(p, root) for p in (queue_path, plan_path)),
            "queue and review plan must be outside the repository")
    queue, queue_sha = read_json(queue_path)
    plan, plan_sha = read_json(plan_path)
    require(plan.get("queue_sha256") == queue_sha, "review refers to a different queue")
    base = plan.get("base")
    require(isinstance(base, str) and SHA.fullmatch(base), "base must be a commit SHA")
    require(git(root, "rev-parse", "--verify", base + "^{commit}").decode().strip()
            == base, "base commit not found")
    require(isinstance(queue.get("packages"), list), "queue packages missing")
    candidates = {}
    for package in queue["packages"]:
        identity = key(package)
        require(identity not in candidates, f"duplicate queue package: {identity}")
        candidates[identity] = package
    require(isinstance(plan.get("packages"), list) and plan["packages"],
            "review plan has no approved packages")
    prepared, seen = [], set()
    for item in plan["packages"]:
        identity = key(item)
        require(identity in candidates and identity not in seen,
                f"unknown or duplicate reviewed package: {identity}")
        seen.add(identity)
        package = candidates[identity]
        require(item.get("approved") is True, f"explicit approval required: {identity}")
        for field in ("reviewer", "license_evidence", "implementation_notes", "source_checkout"):
            require(isinstance(item.get(field), str) and item[field].strip(),
                    f"missing review field: {field}")
        verify_sources(root, plan_path.parent, item, package)
        patch_path = (plan_path.parent / relative_path(item["patch"])).resolve(strict=True)
        require(plan_path.parent in patch_path.parents and outside(patch_path, root),
                "patch must reside beside the external review plan")
        require(patch_path.is_file() and 0 < patch_path.stat().st_size <= MAX_PATCH,
                "invalid patch size")
        patch = patch_path.read_bytes()
        require(item.get("patch_sha256") == digest(patch), "patch digest mismatch")
        prepared.append((identity, item, patch))
    return base, queue_sha, plan_sha, prepared


def inventory_rows(data):
    lines = data.decode("utf-8").splitlines()
    require(bool(lines) and bool(lines[0]), "missing inventory header")
    require(all(len(row.split("\t")) == 8 for row in lines[1:]), "invalid inventory row")
    require(all(row.split("\t")[-1] == "unqualified" for row in lines[1:]),
            "qualification is not a batch operation")
    require(len(set(lines[1:])) == len(lines[1:]), "duplicate inventory row")
    return lines[0], set(lines[1:])


def validate_change(worktree, before, after):
    raw = git(worktree, "diff", "--name-status", "-z", "--no-renames", before, after)
    fields = raw.decode("utf-8").split("\0")[:-1]
    require(len(fields) % 2 == 0 and bool(fields), "empty or invalid patch")
    source = test = inventory = False
    paths = []
    for status, name in zip(fields[::2], fields[1::2]):
        path = relative_path(name)
        require(status in ("A", "M"), f"deletion/type change forbidden: {name}")
        info = git(worktree, "ls-tree", "-z", after, "--", name)
        require(info.startswith(b"100644 blob "), f"non-regular source file: {name}")
        if name.startswith(DSP + "src/") and path.suffix == ".rs":
            source = True
        elif name.startswith(DSP + "tests/") and path.suffix == ".rs" and status == "A":
            test = True
        elif name == INVENTORY and status == "M":
            previous = inventory_rows(git(worktree, "show", before + ":" + name))
            current = inventory_rows(git(worktree, "show", after + ":" + name))
            require(previous[0] == current[0] and previous[1] < current[1],
                    "inventory must preserve existing rows and add evidence")
            inventory = True
        else:
            raise ValueError(f"batch scope forbids: {name}")
        paths.append(name)
    require(source and test and inventory,
            "each patch must add a kernel test and inventory evidence alongside DSP code")
    return paths


def save_report(directory, report):
    temporary = directory / "report.tmp"
    temporary.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    temporary.replace(directory / "report.json")


def run_gate(worktree, directory, label, args):
    print(f"Running {label}; log: {directory / (label + '.log')}", flush=True)
    with (directory / (label + ".log")).open("xb") as log:
        process = subprocess.run([sys.executable, *args], cwd=worktree / "rove-next",
                                 stdout=log, stderr=subprocess.STDOUT,
                                 env={**os.environ, "PYTHONDONTWRITEBYTECODE": "1"})
    return process.returncode


def execute(root, output, base, queue_sha, plan_sha, prepared):
    require(outside(output, root) and outside(root, output),
            "run directory must be external")
    output.mkdir(parents=False, exist_ok=False)
    worktree = output / "worktree"
    report = {"schema": 1, "base": base, "queue_sha256": queue_sha,
              "plan_sha256": plan_sha, "worktree": str(worktree), "status": "running",
              "packages": [{"library": i[0], "module": i[1], "revision": i[2],
                            "reviewer": item["reviewer"], "patch_sha256": digest(patch),
                            "license_evidence": item["license_evidence"],
                            "implementation_notes": item["implementation_notes"],
                            "status": "pending"} for i, item, patch in prepared],
              "gates": {}}
    save_report(output, report)
    try:
        git(root, "worktree", "add", "--detach", str(worktree), base)
        for (_, _, patch), row in zip(prepared, report["packages"]):
            before = git(worktree, "write-tree").decode().strip()
            row["status"] = "applying"
            save_report(output, report)
            git(worktree, "apply", "--index", "--check", "-", data=patch)
            git(worktree, "apply", "--index", "-", data=patch)
            after = git(worktree, "write-tree").decode().strip()
            row["paths"] = validate_change(worktree, before, after)
            row["status"] = "staged-unvalidated"
            row["tree"] = after
            save_report(output, report)
        final_tree = git(worktree, "write-tree").decode().strip()
        for label, args in (
            ("inventory", ["tools/dsp_validation.py", "--inventory-only"]),
            ("fast", ["harness/check.py", "fast"]),
            ("full", ["harness/check.py", "full"]),
        ):
            report["gates"][label] = "running"
            save_report(output, report)
            status = run_gate(worktree, output, label, args)
            report["gates"][label] = status
            save_report(output, report)
            require(status == 0, f"{label} gate failed ({status}); inspect its log")
        require(git(worktree, "write-tree").decode().strip() == final_tree,
                "index changed during validation")
        git(worktree, "diff", "--quiet")
        report["status"] = "validated-unqualified"
        report["validated_tree"] = final_tree
        for row in report["packages"]:
            row["status"] = "batch-validated-unqualified"
    except (OSError, ValueError, subprocess.CalledProcessError, KeyboardInterrupt) as exc:
        report["status"] = "failed"
        report["error"] = str(exc) or type(exc).__name__
        raise
    finally:
        save_report(output, report)
    return report


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("queue", type=Path)
    parser.add_argument("plan", type=Path)
    parser.add_argument("--run", type=Path, metavar="NEW_EXTERNAL_DIRECTORY",
                        help="stage and validate reviewed patches (otherwise preflight only)")
    args = parser.parse_args()
    try:
        base, queue_sha, plan_sha, prepared = prepare(
            ROOT, args.queue.resolve(), args.plan.resolve())
        print(f"Preflight passed: {len(prepared)} explicitly reviewed patches", flush=True)
        if args.run is not None:
            output = args.run.resolve()
            execute(ROOT, output, base, queue_sha, plan_sha, prepared)
            print(f"Batch staged and validated, not committed or qualified: {output / 'report.json'}")
        return 0
    except (OSError, ValueError, KeyError, TypeError, subprocess.CalledProcessError,
            KeyboardInterrupt) as exc:
        print(f"DSP batch stopped: {exc}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main())
