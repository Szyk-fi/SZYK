#!/usr/bin/env python3
"""Offline replacement of an existing generated cartridge, with retained backup.
Rollback is the same operation with current/target revisions reversed.
Never writes built-in apps; never runs or stops a ROVE process.
"""
import argparse
from contextlib import contextmanager
import fcntl
import json
import os
import sys
import tempfile
from pathlib import Path
import tomllib
import app_maker_library as lib


def target_paths(build):
    build = lib.clean_dir(build)
    if not (build / "Cargo.toml").is_file() or not (build / "apps").is_dir():
        raise ValueError("Select a ROVE build folder")
    saves = lib.clean_dir(build / "saves")
    apps = lib.clean_dir(saves / "apps")
    if saves.parent != build or apps.parent != saves:
        raise ValueError("Target storage escapes the selected build")
    workspace = lib.root().resolve()
    if apps.is_relative_to(workspace) or workspace.is_relative_to(apps):
        raise ValueError("Deployment target overlaps the App Maker workspace")
    return build, apps, saves / ".app-maker-deploy"


@contextmanager
def deployment_lock(state):
    fd = os.open(state / "deploy.lock", os.O_CREAT | os.O_RDWR | os.O_NOFOLLOW, 0o600)
    with os.fdopen(fd, "r+") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        yield


def sync_directory(path):
    fd = os.open(path, os.O_RDONLY | os.O_DIRECTORY)
    try:
        os.fsync(fd)
    finally:
        os.close(fd)


def sync_files(directory):
    for p in directory.iterdir():
        if p.is_file() and not p.is_symlink():
            with p.open("rb") as f:
                os.fsync(f.fileno())
    sync_directory(directory)


def plan(build, current, target):
    ident, runtime, old = lib.read_revision(current)
    next_id, next_runtime, new = lib.read_revision(target)
    if (ident, runtime) != (next_id, next_runtime):
        raise ValueError("Revisions must belong to the same application and runtime")
    build = lib.validate_target_runtime(build, next_runtime, new)
    build, apps, _ = target_paths(build)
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
    sync_directory(state.parent)
    # Cooperating deployments are serialized. User must stop ROVE and other writers.
    with deployment_lock(state):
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
        sync_files(staged)
        sync_directory(staged_parent)
        sync_directory(backup_parent)
        sync_files(txn)
        sync_directory(state)
        # Two renames on the same filesystem; not a single atomic swap. The
        # old directory is retained, including file metadata, outside discovery.
        if installed.stat().st_dev != staged.stat().st_dev:
            raise ValueError("Backup/staging must be on the same filesystem as installed app")
        if lib.hashes(lib.load_cart(installed)[2]) != lib.hashes(old):
            raise ValueError("Installed files changed while preparing deployment")
        installed.rename(backup)
        try:
            sync_directory(backup_parent)
            sync_directory(installed.parent)
            if installed.exists() or installed.is_symlink():
                raise ValueError("Another writer recreated the installed app")
            staged.rename(installed)
        except BaseException:
            if not installed.exists() and not installed.is_symlink():
                backup.rename(installed)
                sync_directory(installed.parent)
                sync_directory(backup_parent)
            raise
        sync_directory(installed.parent)
        sync_directory(staged_parent)
        return backup


def transaction_info(build, transaction):
    build, apps, state = target_paths(build)
    state = lib.clean_dir(state)
    txn = lib.clean_dir(transaction)
    if state.parent != apps.parent or txn.parent != state:
        raise ValueError("Select a transaction directly inside the target deployment directory")
    record = json.loads(lib.read_file(txn / "transaction.json", 65536))
    if not isinstance(record, dict):
        raise ValueError("Invalid transaction receipt")
    ident = record.get("id")
    if not isinstance(ident, str) or not lib.ID.fullmatch(ident):
        raise ValueError("Invalid transaction app ID")
    installed = apps / ident
    if record.get("installed") != str(installed):
        raise ValueError("Transaction belongs to a different installation")
    if (build / "apps" / ident).exists() or (build / "apps" / ident).is_symlink():
        raise ValueError("Cannot recover over a built-in app")
    backup = txn / "backup" / ident
    staged = txn / "staged" / ident
    def digest(path):
        if not path.exists() and not path.is_symlink():
            return None
        try:
            folder = lib.clean_dir(path)
            if folder != path:
                raise ValueError("Aliased transaction path")
            _, _, payload = lib.load_cart(folder)
            if set(payload) != {p.name for p in folder.iterdir()}:
                return "invalid"
            return lib.hashes(payload)
        except (OSError, ValueError, TypeError, KeyError):
            return "invalid"
    old = record.get("previous_sha256")
    new = record.get("next_sha256")
    if not isinstance(old, dict) or not isinstance(new, dict) or not old or not new:
        raise ValueError("Invalid transaction checksums")
    actual, saved, pending = digest(installed), digest(backup), digest(staged)
    # Completed historical transactions have no staged copy. Do not mistake
    # them for the interrupted first rename if an app is deleted later.
    if actual is None and saved == old and pending == new:
        status = "recoverable"
    elif actual == new and saved == old:
        status = "deployed"
    elif actual == old:
        status = "previous_installed"
    else:
        status = "manual_review"
    return {"transaction": str(txn), "id": ident, "status": status,
            "installed": str(installed), "backup": str(backup),
            "backup_verified": saved == old, "staged_verified": pending == new}


def transactions(build):
    _, _, state = target_paths(build)
    if not state.exists():
        return []
    state = lib.clean_dir(state)
    rows = []
    for txn in sorted(state.iterdir()):
        if txn.is_symlink() or not txn.is_dir():
            continue
        try:
            rows.append(transaction_info(build, txn))
        except (OSError, ValueError, TypeError, KeyError) as e:
            rows.append({"transaction": str(txn), "status": "manual_review", "error": str(e)})
    return rows


def recover(build, transaction, *, offline=False):
    if not offline:
        raise ValueError("Quit ROVE and other writers first; explicitly pass --offline")
    _, _, state = target_paths(build)
    state = lib.clean_dir(state)
    with deployment_lock(state):
        info = transaction_info(build, transaction)
        if info["status"] != "recoverable":
            raise ValueError("Recovery requires a missing installed app and verified backup/staging; no files replaced")
        installed = Path(info["installed"])
        backup = Path(info["backup"])
        _, runtime, payload = lib.load_cart(backup)
        build = lib.validate_target_runtime(build, runtime, payload)
        lib.check_output_collisions(payload, [build / "apps", installed.parent])
        if installed.exists() or installed.is_symlink():
            raise ValueError("Installed destination is occupied; refusing recovery")
        backup.rename(installed)
        sync_directory(installed.parent)
        sync_directory(backup.parent)
        return installed


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("action", choices=["plan", "replace", "transactions", "recover"])
    p.add_argument("--build", type=Path, required=True)
    p.add_argument("--current", type=Path)
    p.add_argument("--target", type=Path)
    p.add_argument("--transaction", type=Path)
    p.add_argument("--offline", action="store_true", help="Confirm target ROVE and other writers are stopped")
    args = p.parse_args()
    if args.action == "transactions":
        print(json.dumps(transactions(args.build), indent=2))
        return
    if args.action == "recover":
        if args.transaction is None:
            p.error("recover requires --transaction")
        print(f"Recovered {recover(args.build, args.transaction, offline=args.offline)}")
        return
    if args.current is None or args.target is None:
        p.error("plan/replace require --current and --target")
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
