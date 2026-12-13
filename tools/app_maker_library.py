#!/usr/bin/env python3
"""Save data-only ROVE cartridges outside any build; explicitly import a saved revision.

Python 3.11+. No source code or executable files are copied. The destination
build must already support the cartridge's runtime; this does not build it.
"""
import argparse
import hashlib
import json
import re
import shutil
import sys
import tomllib
from pathlib import Path
import app_maker_contract as contract

MAX_FILE = 32 * 1024 * 1024
ID = re.compile(r"made_[a-z0-9_]{1,120}\Z")
def root():
    home = Path.home()
    return (home / "Library/Application Support" if sys.platform == "darwin" else home / ".local/share") / "SZYK/ROVE App Maker"
def roots():
    return root() / "Sandbox" / "apps", root() / "App Library"

def clean_dir(p):
    p = Path(p)
    if p.is_symlink() or not p.is_dir():
        raise ValueError(f"Not a regular directory: {p}")
    return p.resolve(strict=True)

def read_file(p, limit=MAX_FILE):
    if p.is_symlink() or not p.is_file():
        raise ValueError(f"Not a regular file: {p}")
    with p.open("rb") as f:
        data = f.read(limit + 1)
    if len(data) > limit:
        raise ValueError(f"File too large: {p.name}")
    return data

def load_cart(folder, library=False, expected_id=None):
    folder = clean_dir(folder)
    manifest = tomllib.loads(read_file(folder / "manifest.toml", 65536).decode())
    allowed_manifest = {"id", "name", "module", "category", "studio_tag", "description", "audio_outputs", "notes_in", "data", "audio_in", "note_outputs"}
    if set(manifest) - allowed_manifest:
        raise ValueError("Manifest contains unsupported fields")
    ident = manifest.get("id")
    if not isinstance(ident, str) or not ID.fullmatch(ident):
        raise ValueError("Not a generated App Maker cartridge ID")
    if ident != (expected_id if library else folder.name):
        raise ValueError("Manifest ID does not match package ID")
    module = manifest.get("module")
    data = manifest.get("data")
    files = {"manifest.toml"}
    category = manifest.get("category")
    if module == "atlas" and data == "patch.json" and category == "instrument":
        files.add("patch.json")
        if (folder / "maker.json").exists():
            files.add("maker.json")
        runtime = "atlas"
    elif module == "maker_cartridge" and data == "template.json":
        files.add("template.json")
        config = json.loads(read_file(folder / "template.json", 16384))
        if not isinstance(config, dict):
            raise ValueError("Template must be a JSON object")
        runtime = config.get("category")
        categories = {"effect": "effect", "effect_chain": "effect", "sequencer": "sequencer",
                      "sampler": "instrument", "visualizer": "utility"}
        if runtime not in categories or category != categories[runtime]:
            raise ValueError("Template and manifest category differ or unsupported category")
        if runtime == "sampler":
            files.add("sample.wav")
        if (folder / "ui.json").exists():
            files.add("ui.json")
    else:
        raise ValueError("Only generated Atlas and typed Maker cartridges can be saved")
    # Ignore RUN.txt, which contains shell instructions; never distribute it.
    allowed = files | ({"package.json"} if library else {"RUN.txt", "lineage.json"})
    if any(p.name not in allowed or p.is_symlink() or not p.is_file() for p in folder.iterdir()):
        raise ValueError("Package contains unexpected files, folders or symlinks")
    payload = {}
    for name in sorted(files):
        limit = MAX_FILE if name == "sample.wav" else 2 * 1024 * 1024
        payload[name] = read_file(folder / name, limit)
        if name.endswith(".json"):
            json.loads(payload[name])
    return ident, runtime, payload

def hashes(payload):
    return {name: hashlib.sha256(data).hexdigest() for name, data in payload.items()}

def write_new(dest, payload, receipt=None):
    # Exclusive directory creation prevents replacement. Manifest written last.
    dest.mkdir()
    try:
        for name, data in payload.items():
            if name != "manifest.toml":
                with (dest / name).open("xb") as f:
                    f.write(data)
        if receipt is not None:
            with (dest / "package.json").open("x", encoding="utf-8") as f:
                json.dump(receipt, f, indent=2, sort_keys=True)
        with (dest / "manifest.toml").open("xb") as f:
            f.write(payload["manifest.toml"])
    except BaseException:
        shutil.rmtree(dest)
        raise
    return dest

def save(source, sandbox, library, parent=None):
    sandbox = clean_dir(sandbox)
    source = clean_dir(source)
    if source.parent != sandbox:
        raise ValueError("Select an app directly inside the sandbox apps folder")
    ident, runtime, payload = load_cart(source)
    library.mkdir(parents=True, exist_ok=True)
    library = clean_dir(library)
    if library == sandbox or library.is_relative_to(sandbox) or sandbox.is_relative_to(library):
        raise ValueError("Library and sandbox must be separate")
    # A checkout stores its parent in local-only metadata. An explicit parent
    # also supports typed edits saved into a newly created working folder.
    lineage = source / "lineage.json"
    if parent is None and lineage.is_file():
        record = json.loads(read_file(lineage, 65536))
        if not isinstance(record, dict):
            raise ValueError("Invalid working-copy lineage")
        family = record.get("family")
        revision = record.get("revision")
        if not isinstance(family, str) or not ID.fullmatch(family) or type(revision) is not int or not 1 <= revision <= 9999:
            raise ValueError("Invalid working-copy lineage")
        parent = library / family / f"v{revision:04d}"
        if record.get("parent_sha256") != hashes(read_revision(parent)[2]):
            raise ValueError("Working-copy parent changed")
    parent_receipt = None
    if parent is not None:
        parent = clean_dir(parent)
        if parent.parent.parent != library or not re.fullmatch(r"v[0-9]{4}", parent.name):
            raise ValueError("Parent must be a saved library revision")
        family, parent_runtime, parent_payload = read_revision(parent)
        if family != parent.parent.name or parent_runtime != runtime:
            raise ValueError("Parent application identity or runtime differs")
        parent_receipt = {"revision": int(parent.name[1:]), "sha256": hashes(parent_payload)}
        # Keep the published app ID stable, independently of the working ID.
        payload = with_id(payload, family)
        ident = family
    appdir = library / ident
    appdir.mkdir(exist_ok=True)
    appdir = clean_dir(appdir)
    for n in range(1, 10000):
        dest = appdir / f"v{n:04d}"
        receipt = {"format": 1, "id": ident, "runtime": runtime,
                   "revision": n, "sha256": hashes(payload),
                   "validation": "package integrity only; no runtime certification"}
        if parent_receipt is not None:
            receipt["parent"] = parent_receipt
        try:
            return write_new(dest, payload, receipt)
        except FileExistsError:
            continue
    raise ValueError("Too many revisions")

def read_revision(package):
    package = clean_dir(package)
    receipt = json.loads(read_file(package / "package.json", 65536))
    if not isinstance(receipt, dict) or receipt.get("format") != 1:
        raise ValueError("Unsupported package format")
    ident, runtime, payload = load_cart(package, library=True, expected_id=receipt.get("id"))
    if receipt.get("runtime") != runtime or receipt.get("sha256") != hashes(payload):
        raise ValueError("Package checksum or runtime mismatch")
    return ident, runtime, payload

def with_id(payload, candidate):
    copy = dict(payload)
    manifest = payload["manifest.toml"].decode()
    manifest, count = re.subn(r"(?m)^id\s*=\s*[^\r\n]+$", lambda _: "id = " + json.dumps(candidate), manifest)
    if count != 1 or tomllib.loads(manifest).get("id") != candidate:
        raise ValueError("Cannot safely rewrite manifest ID")
    copy["manifest.toml"] = manifest.encode()
    return copy

def checkout(package, sandbox, library):
    """Make an editable copy. A collision forks to a distinct app ID."""
    package = clean_dir(package)
    library = clean_dir(library)
    sandbox = clean_dir(sandbox)
    if package.parent.parent != library or not re.fullmatch(r"v[0-9]{4}", package.name):
        raise ValueError("Select a numbered revision directly inside the App Library")
    if sandbox == library or sandbox.is_relative_to(library) or library.is_relative_to(sandbox):
        raise ValueError("Library and sandbox must be separate")
    ident, runtime, payload = read_revision(package)
    if package.parent.name != ident:
        raise ValueError("Library family and package ID differ")
    for n in range(1, 10000):
        candidate = ident if n == 1 else f"{ident[:105]}_work_{n}"
        dest = sandbox / candidate
        copy = with_id(payload, candidate) if candidate != ident else dict(payload)
        copy["lineage.json"] = json.dumps({"family": ident, "revision": int(package.name[1:]), "parent_sha256": hashes(payload)}, indent=2).encode()
        try:
            return write_new(dest, copy)
        except FileExistsError:
            continue
    raise ValueError("No available working-copy ID")

def check_output_collisions(payload, roots, exclude=None):
    incoming = tomllib.loads(payload["manifest.toml"].decode())
    for directory in roots:
        if not directory.is_dir():
            continue
        for manifest_path in sorted(directory.glob("*/manifest.toml")):
            if exclude is not None and manifest_path.parent == exclude:
                continue
            # Fail closed if an installed manifest cannot be inspected.
            existing = tomllib.loads(read_file(manifest_path, 65536).decode())
            for key in ("audio_outputs", "note_outputs"):
                labels = incoming.get(key, [])
                other = existing.get(key, [])
                if not isinstance(labels, list) or not isinstance(other, list):
                    raise ValueError(f"Cannot safely compare {key}")
                collisions = [label for label in labels if label in other]
                if collisions:
                    raise ValueError(f"Existing app uses {key} {collisions!r}; rename the incoming app and its outputs first")

def validate_target_runtime(build, runtime, payload):
    build = clean_dir(build)
    if not (build / "Cargo.toml").is_file() or not (build / "apps").is_dir():
        raise ValueError("Select a ROVE source/build folder containing Cargo.toml and apps/")
    source = build / "src/apps"
    if runtime == "atlas":
        if not (source / "atlas.rs").is_file():
            raise ValueError("Target lacks Atlas runtime")
    else:
        maker = source / "maker_cartridge.rs"
        if not maker.is_file():
            raise ValueError("Target lacks Maker cartridge runtime; update/rebuild target first")
        code = read_file(maker, 2 * 1024 * 1024).decode()
        required = {"effect": "Template::Effect", "effect_chain": "Template::EffectChain",
                    "sequencer": "Template::Sequencer", "sampler": "Template::Sampler",
                    "visualizer": "Template::Visualizer"}
        if required[runtime] not in code:
            raise ValueError(f"Target lacks the {runtime} runtime")
        cfg = json.loads(payload["template.json"])
        kinds = [cfg.get("kind")] if runtime == "effect" else [s.get("kind") for s in cfg.get("stages", [])] if runtime == "effect_chain" else []
        if kinds:
            effects = source / "maker_cartridge/effects.rs"
            catalog = read_file(effects, 2 * 1024 * 1024).decode() if effects.is_file() else code
            if any(not isinstance(k, str) or f'"{k}"' not in catalog for k in kinds):
                raise ValueError("Target source does not advertise every requested effect algorithm")
        # A source check is not a guarantee of matching binary or schema.
    contract.check(build, runtime, payload)
    return build

def import_preflight(package, build, apps_dir=None):
    """Read-only check of dependencies and deployment destination."""
    ident, runtime, payload = read_revision(package)
    build = validate_target_runtime(build, runtime, payload)
    dest_root = Path(apps_dir) if apps_dir else build / "saves" / "apps"
    prospective = dest_root.resolve()
    if apps_dir is None and prospective != build / "saves" / "apps":
        raise ValueError("Default apps directory escapes the selected build")
    workspace = root().resolve()
    if prospective == workspace or prospective.is_relative_to(workspace) or workspace.is_relative_to(prospective):
        raise ValueError("Import targets must be outside the App Maker workspace")
    package = clean_dir(package)
    if prospective == package or prospective.is_relative_to(package):
        raise ValueError("Target cannot be inside the saved package")
    if dest_root.is_symlink() or (dest_root.exists() and not dest_root.is_dir()):
        raise ValueError("Target apps directory must be a regular directory")
    for candidate in (build / "apps" / ident, prospective / ident):
        if candidate.exists() or candidate.is_symlink():
            raise ValueError("App ID already exists; existing app was not changed")
    check_output_collisions(payload, [build / "apps", prospective])
    report = contract.check(build, runtime, payload)
    report.update(id=ident, runtime=runtime, destination=str(prospective / ident),
                  integrity="verified", operation="new_import", binary_verified=False)
    return report, prospective, payload


def import_app(package, build, apps_dir=None):
    report, dest_root, payload = import_preflight(package, build, apps_dir)
    dest_root.mkdir(parents=True, exist_ok=True)
    dest_root = clean_dir(dest_root)
    if dest_root / report["id"] != Path(report["destination"]):
        raise ValueError("Target apps directory changed after preflight")
    return write_new(dest_root / report["id"], payload)


def catalog(library, query=""):
    """Read-only searchable index. Corrupt packages are reported, not hidden."""
    if not library.exists():
        return []
    library = clean_dir(library)
    rows = []
    for family in sorted(library.iterdir()):
        if not ID.fullmatch(family.name) or family.is_symlink() or not family.is_dir():
            continue
        for revision in sorted(family.iterdir(), reverse=True):
            if not re.fullmatch(r"v[0-9]{4}", revision.name):
                continue
            entry = {"id": family.name, "revision": revision.name, "path": str(revision)}
            try:
                ident, runtime, payload = read_revision(revision)
                if ident != family.name:
                    raise ValueError("Family ID mismatch")
                manifest = tomllib.loads(payload["manifest.toml"].decode())
                receipt = json.loads(read_file(revision / "package.json", 65536))
                req = contract.requirements(runtime, payload)
                entry.update(name=manifest.get("name", ident), runtime=runtime,
                             requirements=req,
                             parent=receipt.get("parent", {}).get("revision"),
                             bytes=sum(map(len, payload.values())), integrity="verified")
            except (OSError, ValueError, TypeError, KeyError) as e:
                entry.update(name=family.name, integrity="invalid", error=str(e))
            if query.casefold() in " ".join(str(entry.get(k, "")) for k in ("id", "name", "runtime", "revision")).casefold():
                rows.append(entry)
    return rows

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="action", required=True)
    p = sub.add_parser("save", help="Copy a sandbox cartridge into the revisioned app library")
    p.add_argument("--app", type=Path, required=True)
    p.add_argument("--parent", type=Path, help="Explicit saved parent revision for a new working cartridge")
    p = sub.add_parser("import", help="Explicitly copy a library revision into an existing build")
    p.add_argument("--package", type=Path, required=True)
    p.add_argument("--build", type=Path, required=True)
    p.add_argument("--apps-dir", type=Path, help="Override the target's SD apps folder")
    p = sub.add_parser("check", help="Read-only new-import compatibility report")
    p.add_argument("--package", type=Path, required=True)
    p.add_argument("--build", type=Path, required=True)
    p.add_argument("--apps-dir", type=Path, help="Override the target's SD apps folder")
    p = sub.add_parser("checkout", help="Copy a library revision into the sandbox for editing")
    p.add_argument("--package", type=Path, required=True)
    p = sub.add_parser("list", help="Search saved applications and revision history")
    p.add_argument("--query", default="")
    p = sub.add_parser("paths")
    args = parser.parse_args()
    sandbox, library = roots()
    if args.action == "paths":
        print(f"Sandbox apps: {sandbox}\nApp Library: {library}")
        return
    if args.action == "list":
        print(json.dumps(catalog(library, args.query), indent=2, ensure_ascii=False))
        return
    if args.action == "save":
        print(save(args.app, sandbox, library, args.parent))
    elif args.action == "checkout":
        print(checkout(args.package, sandbox, library))
    else:
        package = clean_dir(args.package)
        if not package.is_relative_to(clean_dir(library)):
            raise ValueError("Select a saved revision from the App Library")
        if args.action == "check":
            report, _, _ = import_preflight(package, args.build, args.apps_dir)
            print(json.dumps(report, indent=2))
        else:
            print(import_app(package, args.build, args.apps_dir))
            print("Imported data only. Restart a compatible ROVE build to discover it.")
if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, KeyError, TypeError) as e:
        print(f"App library: {e}", file=sys.stderr)
        sys.exit(1)
