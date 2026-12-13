#!/usr/bin/env python3
"""Offline replacement of an existing generated cartridge, with retained backup.
Rollback is the same operation with current/target revisions reversed.
Never writes built-in apps; never runs or stops a ROVE process.
"""
import argparse
import fcntl
import json
import os
import sys
import tempfile
from pathlib import Path
import tomllib
import app_maker_library as lib


def plan(build, current, target):
    ident, runtime, old = lib.read_revision(current)
    next_id, next_runtime, new = lib.read_revision(target)
    if (ident, runtime) != (next_id, next_runtime):
        raise ValueError("Revisions must belong to the same application and runtime")
    build = lib.validate_target_runtime(build, next_runtime, new)
    saves = lib.clean_dir(build / "saves")
    apps = lib.clean_dir(saves / "apps")
    if saves.parent != build or apps.parent != saves:
        raise ValueError("Target storage escapes the selected build")
    workspace = lib.root().resolve()
    if apps.is_relative_to(workspace) or workspace.is_relative_to(apps):
        raise ValueError("Deployment target overlaps the App Maker workspace")
    if (build / "apps" / ident).exists() or (build / "apps" / ident).is_symlink():
        raise ValueError("Cannot replace a built-in app")
    installed = lib.clean_dir(apps / ident)
    if installed.parent != apps:
        raise ValueError("Installed app escapes the target directory")
    _, installed_runtime, actual = lib.load_cart(installed)
    if installed_runtime != runtime or lib.hashes(actual) != lib.hashes(old):
        raise ValueError("Installed files differ from the selected current revision")
    if {p.name for p in installed.iterdir()} != set(actual):
        raise ValueError("Installed app has extra local files; preserve them manually first")
    for key in ("audio_outputs", "note_outputs", "audio_in", "notes_in", "category", "module"):
        a = tomllib.loads(old["manifest.toml"].decode()).get(key)
        b = tomllib.loads(new["manifest.toml"].decode()).get(key)
        if a != b:
            raise ValueError(f"Routing contract changed: {key}; deploy as a separate app")
    lib.check_output_collisions(new, [build / "apps", apps], exclude=installed)
    return installed, old, new


def replace(build, current, target, *, offline=False):
    if not offline:
        raise ValueError("Quit the target ROVE app first and explicitly pass --offline")
    installed, _, _ = plan(build, current, target)
    state = installed.parent.parent / ".app-maker-deploy"
    state.mkdir(exist_ok=True)
    state = lib.clean_dir(state)
    if state.parent != installed.parent.parent:
        raise ValueError("Backup directory escapes the selected build")
    # Cooperating deployments are serialized. User must stop ROVE and other writers.
    lock_fd = os.open(state / "deploy.lock", os.O_CREAT | os.O_RDWR | os.O_NOFOLLOW, 0o600)
    with os.fdopen(lock_fd, "r+") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        installed, old, new = plan(build, current, target)
        if lib.hashes(old) == lib.hashes(new):
            raise ValueError("Selected revisions contain identical files")
        txn = Path(tempfile.mkdtemp(prefix=installed.name + "-", dir=state))
        backup_parent = txn / "backup"
        staged_parent = txn / "staged"
        backup_parent.mkdir()
        staged_parent.mkdir()
        backup = backup_parent / installed.name
        staged = lib.write_new(staged_parent / installed.name, new)
        if lib.hashes(lib.load_cart(staged)[2]) != lib.hashes(new):
            raise ValueError("Staged data verification failed")
        receipt = {"id": installed.name, "installed": str(installed),
                   "current": str(current), "target": str(target),
                   "previous_sha256": lib.hashes(old), "next_sha256": lib.hashes(new)}
        (txn / "transaction.json").write_text(json.dumps(receipt, indent=2), encoding="utf-8")
        # Two renames on the same filesystem; not a single atomic swap. The
        # old directory is retained, including file metadata, outside discovery.
        if installed.stat().st_dev != staged.stat().st_dev:
            raise ValueError("Backup/staging must be on the same filesystem as installed app")
        if lib.hashes(lib.load_cart(installed)[2]) != lib.hashes(old):
            raise ValueError("Installed files changed while preparing deployment")
        installed.rename(backup)
        try:
            if installed.exists() or installed.is_symlink():
                raise ValueError("Another writer recreated the installed app")
            staged.rename(installed)
        except BaseException:
            if not installed.exists() and not installed.is_symlink():
                backup.rename(installed)
            raise
        return backup


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("action", choices=["plan", "replace"])
    p.add_argument("--build", type=Path, required=True)
    p.add_argument("--current", type=Path, required=True)
    p.add_argument("--target", type=Path, required=True)
    p.add_argument("--offline", action="store_true", help="Confirm target ROVE and other writers are stopped")
    args = p.parse_args()
    library = lib.clean_dir(lib.roots()[1])
    for revision in (args.current, args.target):
        revision = lib.clean_dir(revision)
        if revision.parent.parent != library:
            raise ValueError("Select revisions directly inside the App Library")
    if args.action == "plan":
        installed, _, _ = plan(args.build, args.current, args.target)
        print(f"Ready to replace {installed}; no files changed. Source compatibility only.")
    else:
        backup = replace(args.build, args.current, args.target, offline=args.offline)
        print(f"Replaced cartridge. Previous files retained in {backup}")
        print("Restart a compatible ROVE build. To roll back, reverse --current and --target.")


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, KeyError, TypeError) as e:
        print(f"Deployment: {e}", file=sys.stderr)
        sys.exit(1)
