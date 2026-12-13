"""Data-only cartridge capability checks; never execute a target build."""
import json
from pathlib import Path


CONTRACT_FORMAT = 1
MAX_CONTRACT = 65536


def object_json(raw, label):
    value = json.loads(raw)
    if not isinstance(value, dict):
        raise ValueError(f"{label} must be a JSON object")
    return value


def token(value, label):
    if not isinstance(value, str) or not value or len(value) > 80:
        raise ValueError(f"Invalid {label}")
    return value


def requirements(runtime, payload):
    """Infer required capabilities from actual payload, not a package claim."""
    features = {f"runtime:{token(runtime, 'runtime')}"}
    assets = []
    stages = 0
    controls = 0
    if runtime != "atlas":
        cfg = object_json(payload["template.json"], "Template")
        if cfg.get("category") != runtime:
            raise ValueError("Template runtime mismatch")
        if runtime == "effect":
            features.add("effect:" + token(cfg.get("kind"), "effect kind"))
        elif runtime == "effect_chain":
            chain = cfg.get("stages")
            if not isinstance(chain, list) or not chain or len(chain) > 4:
                raise ValueError("Effect chain requires one to four stages")
            stages = len(chain)
            for stage in chain:
                if not isinstance(stage, dict):
                    raise ValueError("Invalid effect stage")
                features.add("effect:" + token(stage.get("kind"), "effect kind"))
        elif runtime == "visualizer":
            features.add("visual:" + token(cfg.get("kind"), "visualizer kind"))
        elif runtime == "sampler":
            if "sample.wav" not in payload or not payload["sample.wav"]:
                raise ValueError("Sampler requires a bundled WAV asset")
            features.add("asset:wav")
            assets.append("sample.wav")
        if "ui.json" in payload:
            ui = object_json(payload["ui.json"], "Layout")
            features.add("layout:" + token(ui.get("layout"), "layout"))
            bindings = ui.get("controls")
            if not isinstance(bindings, list) or not 1 <= len(bindings) <= 6:
                raise ValueError("Invalid layout control count")
            controls = len(bindings)
            names = [token(v, "control binding") for v in bindings]
            if len(set(names)) != controls:
                raise ValueError("Duplicate layout control binding")
            features.update("control:" + v for v in names)
            if ui.get("page_size") is not None:
                page_size = ui["page_size"]
                if type(page_size) is not int or not 1 <= page_size <= 4:
                    raise ValueError("Invalid layout page size")
                features.add("layout:banked")
    return {"features": sorted(features), "bundled_assets": assets,
            "chain_stages": stages, "layout_controls": controls}


def check(build, runtime, payload):
    """Check a declared source contract; absence is explicitly unverified."""
    req = requirements(runtime, payload)
    path = Path(build) / "tools/app_maker_capabilities.json"
    if not path.exists() and not path.is_symlink():
        return {"status": "legacy_source_only", "requirements": req,
                "warning": "No capability contract; binary and schema unverified"}
    if path.is_symlink() or not path.is_file():
        raise ValueError("Capability contract must be a regular file")
    with path.open("rb") as f:
        raw = f.read(MAX_CONTRACT + 1)
    if len(raw) > MAX_CONTRACT:
        raise ValueError("Capability contract too large")
    cap = object_json(raw, "Capability contract")
    if type(cap.get("format")) is not int or cap["format"] != CONTRACT_FORMAT:
        raise ValueError("Unsupported capability contract format")
    features = cap.get("features")
    if not isinstance(features, list) or not all(isinstance(v, str) for v in features):
        raise ValueError("Invalid capability features")
    missing = sorted(set(req["features"]) - set(features))
    if missing:
        raise ValueError("Target capability missing: " + ", ".join(missing))
    for key in ("chain_stages", "layout_controls"):
        limit = cap.get("max_" + key)
        if type(limit) is not int or limit < 0:
            raise ValueError("Invalid capability limit: " + key)
        if req[key] > limit:
            raise ValueError(f"Target capability limit: {key} {req[key]} > {limit}")
    return {"status": "declared_source_compatible", "requirements": req,
            "warning": "Source declaration only; compiled binary and DSP unverified"}
