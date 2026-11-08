#!/usr/bin/env python3
"""Writes assets/atlas/bank.json: the Atlas sheet bank, one patch per sound, built from a few architectures.
Run: python3 tools/gen_atlas.py assets/atlas/bank.json   (levels are then trimmed by atlas::preset_tests::calibrate_atlas)"""
import json, sys, copy

MACROS = ["CHARACTER", "COLOR", "MOTION", "SPACE", "SHAPE", "ENERGY", "TEXTURE"]
PAGES = ["Source", "Tone", "Motion", "Space"]
OUT = []


def prm(id, name, mn, mx, df, page, curve=None, unit=None):
    d = {"id": id, "name": name, "min": mn, "max": mx, "default": df, "page": page}
    if curve:
        d["curve"] = curve
    if unit:
        d["unit"] = unit
    return d


def finish(name, cat, char, desc, params, voice, vout, glob, out, macros, settings, voices, amp_env, boost=None, tags=()):
    """Assembles a v2 patch.  `macros` is {macro: [(param, amount)...]}; state B moves the params named in `boost` (id: new value)."""
    st_b = {k: v for k, v in (boost or {}).items()}
    p = {
        "version": 2, "name": name, "category": cat, "tags": [char] + list(tags), "author": "ROVE", "description": desc,
        "kind": "instrument", "voices": voices, "amp_env": amp_env, "visual": "scope", "page_names": PAGES,
        "params": params,
        "macros": [{"name": m, "targets": [{"param": a, "amount": amt} for a, amt in macros.get(m, [])]} for m in MACROS if macros.get(m)],
        "voice": voice, "voice_out": vout, "global": glob, "out": out, "settings": settings,
        "states": [{"params": {}}, {"params": st_b}],
    }
    assert len(name) <= 24, name
    assert len(desc) >= 24 and desc.endswith("."), name
    ids = [q["id"] for q in params]
    assert len(ids) == len(set(ids)), name
    for m in p["macros"]:
        for t in m["targets"]:
            assert t["param"] in ids, (name, t)
    for k in st_b:
        assert k in ids, (name, k)
    OUT.append(p)


def tail(params, glob, verb, size, chorus=None, damp=0.5):
    """Global chain: optional chorus, then a reverb send.  Returns the (left, right) output expressions."""
    dry = "voices"
    if chorus is not None:
        params.append(prm("chorus", "Chorus", 0, 1, chorus, 3))
        glob.append({"id": "wide", "type": "chorus", "in": {"in": "voices", "rate": 0.3, "depth": 0.55, "mix": "chorus"}})
        dry = "wide"
    params.append(prm("verb", "Reverb", 0, 1, verb, 4))
    params.append(prm("size", "Room Size", 0.3, 0.98, size, 4))
    glob.append({"id": "room", "type": "reverb", "in": {"in": dry, "size": "size", "damp": damp, "mod": 0.35}})
    return {"left": dry + " + room * verb", "right": dry + " * 0.96 + room * verb * 1.05"}


def env(a=0.005, d=0.3, s=0.8, r=0.4):
    return {"attack": a, "decay": d, "sustain": s, "release": r}


# ------------------------------------------------------------------ Plaits engines
def plaits(name, cat, char, desc, engine, harm, timbre, morph, decay, verb=0.25, size=0.75, root=48, scale=1, voices=4, level=1.0, boost=None, amp_env=True, e=None, chorus=None, tags=()):
    params = [prm("harm", "Harmonics", 0, 1, harm, 1), prm("timbre", "Timbre", 0, 1, timbre, 1), prm("morph", "Morph", 0, 1, morph, 2),
              prm("decay", "Decay", 0, 1, decay, 2), prm("level", "Level", 0.2, 2, level, 1)]
    glob = []
    out = tail(params, glob, verb, size, chorus)
    voice = [{"id": "p", "type": "plaits", "engine": engine, "in": {"freq": "pitch", "harm": "harm", "timbre": "timbre", "morph": "morph", "decay": "decay", "gate": "gate"}}]
    macros = {"CHARACTER": [("harm", 0.5)], "COLOR": [("timbre", 0.5)], "SHAPE": [("morph", 0.5)], "TEXTURE": [("decay", 0.4)], "SPACE": [("verb", 0.6)], "ENERGY": [("level", 0.3), ("timbre", 0.2)]}
    settings = {"root": root, "scale": scale}
    settings.update(e or {})
    boost = boost or {"harm": min(1, harm + 0.4), "timbre": min(1, timbre + 0.35), "morph": min(1, morph + 0.4)}
    finish(name, cat, char, desc, params, voice, "p * level", glob, out, macros, settings, voices, amp_env, boost, tags=("plaits", engine) + tuple(tags))


# ------------------------------------------------------------------ subtractive
def sub(name, cat, char, desc, w1="saw", w2="saw", det=0.1, mixb=0.5, pw=0.5, cutoff=1500, res=0.3, envamt=2.0, fdecay=0.3, drive=1.5, subl=0.0, chorus=0.2, verb=0.2, size=0.7,
        voices=8, e=None, root=48, scale=2, level=1.0, glide=0.0, boost=None, ladder=True, lfo=0.0, lforate=0.4):
    params = [prm("mixb", "Osc Blend", 0, 1, mixb, 1), prm("det", "Detune", 0, 1, det, 1, unit=None), prm("pw", "Pulse Width", 0, 1, pw, 1),
              prm("sub", "Sub Level", 0, 1, subl, 1), prm("cutoff", "Cutoff", 40, 14000, cutoff, 2, curve="exp", unit="Hz"), prm("res", "Resonance", 0, 1, res, 2),
              prm("envamt", "Filter Env", 0, 6, envamt, 2), prm("fdecay", "Filter Decay", 0.02, 3, fdecay, 2, curve="exp", unit="s"),
              prm("drive", "Drive", 1, 10, drive, 2), prm("lfo", "Filter Wobble", 0, 1, lfo, 3), prm("lforate", "Wobble Rate", 0.1, 12, lforate, 3, curve="exp", unit="Hz"),
              prm("level", "Level", 0.2, 2, level, 1)]
    if w1 == "supersaw":
        a = {"id": "a", "type": "supersaw", "in": {"freq": "pitch", "detune": "det", "mix": 0.7}}
    else:
        a = {"id": "a", "type": "osc", "wave": w1, "in": {"freq": "pitch", "pw": "0.5 - (pw - 0.5) * 0.9" if w1 == "pulse" else 0.5}}
    b = {"id": "b", "type": "osc", "wave": w2, "in": {"freq": "pitch * pow(2, det * 0.5)", "pw": "0.5 - (pw - 0.5) * 0.9" if w2 == "pulse" else 0.5}}
    voice = [a, b, {"id": "low", "type": "osc", "wave": "sine", "in": {"freq": "pitch / 2"}},
             {"id": "fenv", "type": "adsr", "in": {"a": 0.003, "d": "fdecay", "s": 0.25, "r": 0.3}},
             {"id": "wob", "type": "lfo", "shape": "tri", "in": {"rate": "lforate"}},
             {"id": "f", "type": "ladder" if ladder else "filter", "in": {"in": "mix(a, b, mixb) * 0.6", "cutoff": "clamp(cutoff * (1 + fenv * envamt) * (1 + wob * lfo * 0.8), 30, 16000)", "res": "res"}}]
    if ladder:
        voice[-1]["in"]["drive"] = "drive"
    else:
        voice[-1]["mode"] = "lp"
    glob = []
    out = tail(params, glob, verb, size, chorus)
    macros = {"CHARACTER": [("mixb", 0.5)], "COLOR": [("cutoff", 0.5)], "MOTION": [("lfo", 0.6)], "SHAPE": [("res", 0.4)], "ENERGY": [("envamt", 0.4), ("level", 0.2)], "TEXTURE": [("drive", 0.4)], "SPACE": [("verb", 0.6)]}
    settings = {"root": root, "scale": scale, "glide": glide}
    settings.update(e or env())
    boost = boost or {"cutoff": min(14000, cutoff * 3), "res": min(1, res + 0.3), "mixb": min(1, mixb + 0.4)}
    finish(name, cat, char, desc, params, voice, "f * level * 0.6 + low * sub * 0.4", glob, out, macros, settings, voices, True, boost, tags=("subtractive",))


# ------------------------------------------------------------------ two-operator FM
def fm(name, cat, char, desc, ratio=1.0, index=2.0, idecay=0.4, fb=0.0, bright=6000, tremolo=0.0, tremrate=5.0, chorus=0.2, verb=0.2, size=0.7,
       voices=8, e=None, root=48, scale=1, level=1.0, boost=None, ratio2=0.0):
    params = [prm("ratio", "Ratio", 0.25, 8, ratio, 1), prm("index", "FM Index", 0, 8, index, 1), prm("idecay", "Index Decay", 0.02, 4, idecay, 1, curve="exp", unit="s"),
              prm("ratio2", "Second Mod", 0, 8, ratio2, 2), prm("fb", "Feedback", 0, 1, fb, 2), prm("bright", "Brightness", 200, 14000, bright, 2, curve="exp", unit="Hz"),
              prm("trem", "Tremolo", 0, 1, tremolo, 3), prm("tremrate", "Tremolo Rate", 0.5, 12, tremrate, 3, curve="exp", unit="Hz"), prm("level", "Level", 0.2, 2, level, 1)]
    voice = [{"id": "ienv", "type": "adsr", "in": {"a": 0.002, "d": "idecay", "s": 0.2, "r": 0.3}},
             {"id": "modb", "type": "osc", "wave": "sine", "in": {"freq": "pitch * ratio2 + 0.01"}},
             {"id": "moda", "type": "osc", "wave": "sine", "in": {"freq": "pitch * ratio", "pm": "moda * fb * 0.4 + modb * ratio2 * 0.15"}},
             {"id": "c", "type": "osc", "wave": "sine", "in": {"freq": "pitch", "pm": "moda * index * (0.15 + ienv * 0.85) * 0.6"}},
             {"id": "tr", "type": "lfo", "in": {"rate": "tremrate"}},
             {"id": "lp", "type": "filter", "mode": "lp", "in": {"in": "c * (1 - trem * 0.5 * (0.5 + tr * 0.5))", "cutoff": "bright", "res": 0.1}}]
    glob = []
    out = tail(params, glob, verb, size, chorus)
    macros = {"CHARACTER": [("ratio", 0.15)], "COLOR": [("bright", 0.5)], "MOTION": [("trem", 0.6)], "SHAPE": [("fb", 0.5)], "ENERGY": [("index", 0.35), ("level", 0.2)], "TEXTURE": [("idecay", 0.3)], "SPACE": [("verb", 0.6)]}
    settings = {"root": root, "scale": scale}
    settings.update(e or env())
    boost = boost or {"index": min(8, index * 2 + 0.5), "idecay": min(4, idecay * 2), "bright": min(14000, bright * 1.8)}
    finish(name, cat, char, desc, params, voice, "lp * level * 0.7", glob, out, macros, settings, voices, True, boost, tags=("fm",))


# ------------------------------------------------------------------ Karplus-Strong strings
def string(name, cat, char, desc, fb=0.985, damp=0.3, pick=4000, hard=0.004, drive=1.0, body=0.0, echo=0.0, chorus=0.0, verb=0.2, size=0.7, voices=8, root=52, scale=3, level=1.0, e=None, boost=None, detune=0.0):
    params = [prm("fb", "Sustain", 0.9, 0.9995, fb, 1), prm("damp", "String Damping", 0, 1, damp, 1), prm("pick", "Pick Brightness", 200, 14000, pick, 1, curve="exp", unit="Hz"),
              prm("hard", "Pick Hardness", 0.0005, 0.03, hard, 2, curve="exp", unit="s"), prm("drive", "Body Drive", 1, 12, drive, 2), prm("echo", "Echo", 0, 1, echo, 3),
              prm("level", "Level", 0.2, 2, level, 1)]
    voice = [{"id": "hit", "type": "ad", "in": {"a": 0.0003, "d": "hard"}}, {"id": "n", "type": "noise"},
             {"id": "ex", "type": "filter", "mode": "lp", "in": {"in": "n * hit * (0.5 + vel)", "cutoff": "pick", "res": 0.1}},
             {"id": "s", "type": "comb", "in": {"in": "ex * 3", "freq": "pitch", "fb": "fb", "damp": "damp"}},
             {"id": "d", "type": "drive", "mode": "tube", "in": {"in": "s", "gain": "drive", "tone": 0.6}}]
    if detune:
        voice.insert(4, {"id": "s2", "type": "comb", "in": {"in": "ex * 3", "freq": "pitch * (1 + %s)" % detune, "fb": "fb", "damp": "damp"}})
        voice[-1]["in"]["in"] = "(s + s2) * 0.6"
    glob = []
    if echo is not None:
        params.append(prm("etime", "Echo Time", 0.05, 1, 0.33, 3))
        glob.append({"id": "ech", "type": "delay", "max": 1.2, "in": {"in": "voices", "time": "etime", "fb": 0.4, "damp": 0.5}})
    out = tail(params, glob, verb, size, chorus if chorus else None)
    out = {"left": out["left"] + " + ech * echo", "right": out["right"] + " + ech * echo * 0.85"}
    macros = {"CHARACTER": [("damp", 0.4)], "COLOR": [("pick", 0.4)], "MOTION": [("echo", 0.5)], "SPACE": [("verb", 0.6)], "SHAPE": [("hard", 0.4)], "ENERGY": [("level", 0.3), ("pick", 0.2)], "TEXTURE": [("drive", 0.4)]}
    settings = {"root": root, "scale": scale}
    settings.update(e or {})
    boost = boost or {"fb": min(0.9995, fb + 0.01), "pick": min(14000, pick * 2), "damp": max(0, damp - 0.15)}
    finish(name, cat, char, desc, params, voice, "d * level * 0.8", glob, out, macros, settings, voices, False, boost, tags=("string", "karplus"))


# ------------------------------------------------------------------ modal bars, bells, plates
def modal(name, cat, char, desc, structure=0.45, damp=0.4, bright=0.6, hard=0.005, tone=3000, drift=0.05, echo=0.2, verb=0.3, size=0.8, voices=8, root=60, scale=9, level=1.0, e=None, boost=None, chorus=None):
    params = [prm("structure", "Structure", 0, 1, structure, 1), prm("damp", "Damping", 0, 1, damp, 1), prm("bright", "Brightness", 0, 1, bright, 1),
              prm("hard", "Mallet Hardness", 0.001, 0.04, hard, 2, curve="exp", unit="s"), prm("tone", "Mallet Tone", 200, 12000, tone, 2, curve="exp", unit="Hz"),
              prm("drift", "Drift", 0, 0.4, drift, 3), prm("delay", "Echo", 0, 1, echo, 3), prm("level", "Level", 0.2, 2, level, 1)]
    voice = [{"id": "hit", "type": "ad", "in": {"a": 0.0005, "d": "hard"}}, {"id": "n", "type": "noise"},
             {"id": "click", "type": "filter", "mode": "lp", "in": {"in": "n * hit * (0.4 + vel)", "cutoff": "tone", "res": 0.1}},
             {"id": "wander", "type": "lfo", "shape": "smooth", "in": {"rate": 0.3}},
             {"id": "body", "type": "modal", "in": {"in": "click * 4", "freq": "pitch", "structure": "clamp(structure + wander * drift, 0, 1)", "damp": "damp", "bright": "bright"}}]
    glob = [{"id": "echo", "type": "delay", "max": 1, "in": {"in": "voices", "time": 0.36, "fb": 0.4, "damp": 0.5}}]
    out = tail(params, glob, verb, size, chorus)
    out = {"left": out["left"] + " + echo * delay * 0.8", "right": out["right"] + " + echo * delay * 0.65"}
    macros = {"CHARACTER": [("structure", 0.5)], "COLOR": [("bright", 0.5)], "MOTION": [("drift", 0.6)], "SPACE": [("verb", 0.6)], "SHAPE": [("damp", 0.4)], "ENERGY": [("level", 0.3), ("tone", 0.2)], "TEXTURE": [("hard", 0.4)]}
    settings = {"root": root, "scale": scale}
    settings.update(e or {})
    boost = boost or {"structure": min(1, structure + 0.4), "damp": max(0, damp - 0.2), "bright": min(1, bright + 0.3)}
    finish(name, cat, char, desc, params, voice, "body * level * 3", glob, out, macros, settings, voices, False, boost, tags=("modal",))


# ------------------------------------------------------------------ wavetable pads and leads
def wt(name, cat, char, desc, table="analog", pos=0.3, pos2=0.6, warp=0.1, det=0.08, cutoff=3500, res=0.15, motion=0.15, mrate=0.12, noise=0.0, chorus=0.5, verb=0.4, size=0.85,
       voices=6, e=None, root=48, scale=2, level=1.0, boost=None, fenv=0.0, glide=0.0):
    params = [prm("pos", "Table Position", 0, 1, pos, 1), prm("pos2", "Second Position", 0, 1, pos2, 1), prm("warp", "Warp", 0, 1, warp, 1), prm("det", "Detune", 0, 0.5, det, 1),
              prm("breath", "Air", 0, 0.6, noise, 1), prm("cutoff", "Cutoff", 100, 14000, cutoff, 2, curve="exp", unit="Hz"), prm("res", "Resonance", 0, 0.9, res, 2),
              prm("fenv", "Filter Env", 0, 4, fenv, 2), prm("motion", "Motion", 0, 0.5, motion, 3), prm("mrate", "Motion Rate", 0.02, 4, mrate, 3, curve="exp", unit="Hz"), prm("level", "Level", 0.2, 2, level, 1)]
    voice = [{"id": "wob", "type": "lfo", "shape": "smooth", "in": {"rate": "mrate", "phase": "vindex * 0.17"}},
             {"id": "w1", "type": "wavetable", "table": table, "in": {"freq": "pitch * pow(2, det / 12)", "pos": "clamp(pos + wob * motion, 0, 1)", "warp": "warp"}},
             {"id": "w2", "type": "wavetable", "table": table, "in": {"freq": "pitch * pow(2, -det / 12)", "pos": "clamp(pos2 - wob * motion, 0, 1)", "warp": "warp"}},
             {"id": "air", "type": "noise", "color": "pink"},
             {"id": "fe", "type": "adsr", "in": {"a": 0.01, "d": 0.8, "s": 0.3, "r": 0.5}},
             {"id": "f", "type": "filter", "mode": "lp", "in": {"in": "(w1 + w2) * 0.5 + air * breath * 0.4", "cutoff": "clamp(cutoff * (1 + fe * fenv), 60, 16000)", "res": "res"}}]
    glob = []
    out = tail(params, glob, verb, size, chorus)
    macros = {"CHARACTER": [("pos", 0.5)], "COLOR": [("cutoff", 0.5)], "MOTION": [("motion", 0.8)], "SPACE": [("verb", 0.6)], "SHAPE": [("warp", 0.5)], "ENERGY": [("level", 0.3), ("fenv", 0.3)], "TEXTURE": [("breath", 0.8)]}
    settings = {"root": root, "scale": scale, "glide": glide}
    settings.update(e or env(0.3, 0.6, 0.9, 1.6))
    boost = boost or {"pos": min(1, pos + 0.4), "pos2": max(0, pos2 - 0.4), "cutoff": min(14000, cutoff * 2.5), "warp": min(1, warp + 0.4)}
    finish(name, cat, char, desc, params, voice, "f * level * 1.4", glob, out, macros, settings, voices, True, boost, tags=("wavetable", table))


# ------------------------------------------------------------------ drones and textures
def drone(name, cat, char, desc, wave="supersaw", det=0.3, fold=1.3, cutoff=900, res=0.3, chaos=0.8, depth=0.35, dust=0.15, density=18, grains=0.35, gpitch=0, shift=0.0, tape=0.0,
          verb=0.55, size=0.8, voices=4, e=None, root=38, scale=2, level=1.0, boost=None, noise_color="pink", phase=0.0):
    params = [prm("det", "Detune", 0, 1, det, 1), prm("dust", "Noise", 0, 1, dust, 1), prm("folds", "Fold", 1, 6, fold, 2), prm("cutoff", "Cutoff", 60, 10000, cutoff, 2, curve="exp", unit="Hz"),
              prm("res", "Resonance", 0, 0.95, res, 2), prm("chaos", "Chaos Rate", 0.1, 20, chaos, 3, curve="exp", unit="Hz"), prm("depth", "Chaos Depth", 0, 1, depth, 3),
              prm("density", "Grain Density", 0, 60, density, 3), prm("grains", "Grain Level", 0, 1, grains, 3), prm("level", "Level", 0.2, 2, level, 1)]
    if wave == "supersaw":
        src = {"id": "s", "type": "supersaw", "in": {"freq": "pitch", "detune": "det", "mix": 0.7}}
    else:
        src = {"id": "s", "type": "osc", "wave": wave, "in": {"freq": "pitch * (1 + det * 0.01 * vindex)"}}
    voice = [src, {"id": "d", "type": "noise", "color": noise_color},
             {"id": "f1", "type": "fold", "in": {"in": "s * 0.5 + d * dust * 0.5", "amount": "folds"}},
             {"id": "map", "type": "chaos", "map": "lorenz", "in": {"rate": "chaos", "r": 0.6}},
             {"id": "f", "type": "filter", "mode": "lp", "in": {"in": "f1", "cutoff": "clamp(cutoff * (1 + map * depth * 2), 40, 14000)", "res": "res"}}]
    glob = [{"id": "cloud", "type": "grain", "in": {"in": "voices", "pos": 0.4, "size": 0.25, "density": "density", "pitch": gpitch, "spread": 0.6}}]
    dry = "voices + cloud * grains"
    if shift:
        params.append(prm("shift", "Shimmer", 0, 1, shift, 4))
        glob.append({"id": "up", "type": "shift", "in": {"in": "voices", "semis": 12, "window": 0.08}})
        dry += " + up * shift * 0.5"
    params.append(prm("verb", "Reverb", 0, 1, verb, 4))
    params.append(prm("size", "Room Size", 0.3, 0.98, size, 4))
    glob.append({"id": "tail", "type": "reverb", "in": {"in": dry, "size": "size", "damp": 0.55, "mod": 0.6}})
    out = {"left": dry + " + tail * verb", "right": "(" + dry + ") * 0.95 + tail * verb * 1.05"}
    macros = {"CHARACTER": [("det", 0.5)], "COLOR": [("cutoff", 0.5)], "MOTION": [("depth", 0.7)], "SPACE": [("verb", 0.5)], "SHAPE": [("folds", 0.4)], "ENERGY": [("level", 0.3)], "TEXTURE": [("grains", 0.6), ("density", 0.4)]}
    settings = {"root": root, "scale": scale}
    settings.update(e or env(0.8, 1.0, 1.0, 0.9))
    boost = boost or {"cutoff": min(10000, cutoff * 3), "depth": min(1, depth + 0.5), "grains": min(1, grains + 0.4)}
    finish(name, cat, char, desc, params, voice, "f * level * 0.9", glob, out, macros, settings, voices, True, boost, tags=("drone",))


# ------------------------------------------------------------------ drums (triggered by the pads; the pad's note sets the pitch where it makes sense)
def _drum(name, char, desc, params, voice, vout, macros, boost, glob=None, out=None, verb=0.15, size=0.5, root=36, level=1.0, voices=4, tags=("drum",)):
    glob = glob or []
    params.append(prm("level", "Level", 0.2, 2, level, 1))
    o = tail(params, glob, verb, size)
    macros = dict(macros)
    macros.setdefault("SPACE", [("verb", 0.6)])
    macros.setdefault("ENERGY", [("level", 0.3)])
    finish(name, "Drums", char, desc, params, voice, vout, glob, out or o, macros, {"root": root, "scale": 0, "attack": 0.001, "release": 0.05}, voices, False, boost, tags=tags)


def kick(name, char, desc, freq=50, bend=0.5, bendtime=0.04, decay=0.5, tone=0.0, click=0.0, verb=0.1, level=1.0, root=36):
    params = [prm("freq", "Body Pitch", 20, 200, freq, 1, curve="exp", unit="Hz"), prm("bend", "Sweep Depth", 0, 1, bend, 1), prm("bendtime", "Sweep Time", 0.005, 0.3, bendtime, 1, curve="exp", unit="s"),
              prm("decay", "Decay", 0.05, 2, decay, 2, curve="exp", unit="s"), prm("tone", "Drive", 0, 1, tone, 2), prm("click", "Click", 0, 1, click, 2)]
    voice = [{"id": "k", "type": "kick", "in": {"freq": "freq", "bend": "bend", "bendtime": "bendtime", "decay": "decay", "tone": "tone"}},
             {"id": "ce", "type": "ad", "in": {"a": 0.0003, "d": 0.012}}, {"id": "cn", "type": "noise"},
             {"id": "cf", "type": "filter", "mode": "hp", "in": {"in": "cn * ce * click", "cutoff": 2500, "res": 0.1}}]
    _drum(name, char, desc, params, voice, "(k + cf * 0.5) * level * 0.9", {"CHARACTER": [("freq", 0.3)], "COLOR": [("tone", 0.5)], "SHAPE": [("bend", 0.5)], "TEXTURE": [("click", 0.6)], "MOTION": [("bendtime", 0.4)]},
          {"decay": min(2, decay * 2), "tone": min(1, tone + 0.5), "bend": min(1, bend + 0.3)}, verb=verb, level=level, root=root)


def snare(name, char, desc, body=190, noise=0.7, nfilt=3500, nq=0.2, ndecay=0.16, bdecay=0.09, snap=0.5, verb=0.2, size=0.6, level=1.0, root=48, dr=1.5):
    params = [prm("body", "Body Pitch", 90, 400, body, 1, curve="exp", unit="Hz"), prm("bdecay", "Body Decay", 0.02, 0.5, bdecay, 1, curve="exp", unit="s"), prm("nmix", "Noise", 0, 1, noise, 1),
              prm("nfilt", "Noise Colour", 600, 12000, nfilt, 2, curve="exp", unit="Hz"), prm("nq", "Noise Focus", 0, 0.9, nq, 2), prm("ndecay", "Noise Decay", 0.03, 0.8, ndecay, 2, curve="exp", unit="s"),
              prm("snap", "Snap", 0, 1, snap, 2), prm("dr", "Drive", 1, 8, dr, 3)]
    voice = [{"id": "be", "type": "ad", "in": {"a": 0.0003, "d": "bdecay"}}, {"id": "ne", "type": "ad", "in": {"a": 0.0003, "d": "ndecay"}},
             {"id": "tn", "type": "osc", "wave": "tri", "in": {"freq": "body * (1 + be * 0.6)"}}, {"id": "wn", "type": "noise"},
             {"id": "nf", "type": "filter", "mode": "bp", "in": {"in": "wn * ne", "cutoff": "nfilt", "res": "nq"}},
             {"id": "hd", "type": "drive", "mode": "soft", "in": {"in": "tn * be * (1 - nmix * 0.4) + nf * nmix * (1 + snap)", "gain": "dr", "tone": 0.7}}]
    _drum(name, char, desc, params, voice, "hd * level * 0.5", {"CHARACTER": [("body", 0.3)], "COLOR": [("nfilt", 0.5)], "SHAPE": [("ndecay", 0.4)], "TEXTURE": [("snap", 0.6)], "MOTION": [("nq", 0.4)]},
          {"ndecay": min(0.8, ndecay * 2), "nfilt": min(12000, nfilt * 1.6), "snap": min(1, snap + 0.4)}, verb=verb, size=size, level=level, root=root)


def hat(name, char, desc, cutoff=7500, decay=0.05, tone=0.5, ring=0.0, verb=0.1, level=1.0, root=60):
    params = [prm("cutoff", "High-pass", 2000, 14000, cutoff, 1, curve="exp", unit="Hz"), prm("decay", "Decay", 0.01, 1.2, decay, 1, curve="exp", unit="s"), prm("tone", "Metallic", 0, 1, tone, 1),
              prm("ring", "Ring", 0, 1, ring, 2)]
    voice = [{"id": "he", "type": "ad", "in": {"a": 0.0003, "d": "decay"}}, {"id": "wn", "type": "noise"},
             {"id": "ma", "type": "osc", "wave": "square", "in": {"freq": "pitch * 5.1 + 3000"}}, {"id": "mb", "type": "osc", "wave": "square", "in": {"freq": "pitch * 7.3 + 4100"}},
             {"id": "hp", "type": "filter", "mode": "hp", "in": {"in": "(wn * (1 - tone * 0.6) + (ma * mb) * tone * 1.5 + ma * ring * 0.2) * he", "cutoff": "cutoff", "res": 0.15}}]
    _drum(name, char, desc, params, voice, "hp * level * 0.7", {"CHARACTER": [("tone", 0.5)], "COLOR": [("cutoff", 0.4)], "SHAPE": [("decay", 0.5)], "TEXTURE": [("ring", 0.6)]},
          {"decay": min(1.2, decay * 3), "tone": min(1, tone + 0.4), "cutoff": min(14000, cutoff * 1.4)}, verb=verb, level=level, root=root)


def tom(name, char, desc, bend=0.25, bendtime=0.08, decay=0.45, tone=0.1, verb=0.2, level=1.0, root=48, lo=70, hi=260):
    params = [prm("bend", "Sweep Depth", 0, 1, bend, 1), prm("bendtime", "Sweep Time", 0.005, 0.3, bendtime, 1, curve="exp", unit="s"), prm("decay", "Decay", 0.05, 2, decay, 2, curve="exp", unit="s"), prm("tone", "Drive", 0, 1, tone, 2)]
    voice = [{"id": "t", "type": "kick", "in": {"freq": "clamp(pitch, %d, %d)" % (lo, hi), "bend": "bend", "bendtime": "bendtime", "decay": "decay", "tone": "tone"}}]
    _drum(name, char, desc, params, voice, "t * level", {"CHARACTER": [("bend", 0.4)], "SHAPE": [("decay", 0.4)], "COLOR": [("tone", 0.5)], "MOTION": [("bendtime", 0.4)]},
          {"decay": min(2, decay * 2), "bend": min(1, bend + 0.4)}, verb=verb, level=level, root=root)


def clack(name, char, desc, f1=800, f2=0.0, wave="square", decay=0.04, q=0.5, nz=0.2, verb=0.15, level=1.0, root=60):
    """Metal and wood hits: one or two fixed-frequency tones through a band-pass, plus a little noise."""
    params = [prm("f1", "Tone A", 150, 4000, f1, 1, curve="exp", unit="Hz"), prm("f2", "Tone B", 0, 4000, f2, 1), prm("decay", "Decay", 0.01, 1, decay, 1, curve="exp", unit="s"),
              prm("q", "Focus", 0, 0.95, q, 2), prm("nz", "Noise", 0, 1, nz, 2)]
    voice = [{"id": "ce", "type": "ad", "in": {"a": 0.0002, "d": "decay"}}, {"id": "o1", "type": "osc", "wave": wave, "in": {"freq": "f1"}}, {"id": "o2", "type": "osc", "wave": wave, "in": {"freq": "f2 + 1"}},
             {"id": "wn", "type": "noise"}, {"id": "bp", "type": "filter", "mode": "bp", "in": {"in": "(o1 + o2 * (f2 > 1) + wn * nz) * ce", "cutoff": "f1 * 1.5", "res": "q"}}]
    _drum(name, char, desc, params, voice, "bp * level * 1.4", {"CHARACTER": [("f1", 0.3)], "SHAPE": [("decay", 0.5)], "COLOR": [("q", 0.4)], "TEXTURE": [("nz", 0.6)]},
          {"decay": min(1, decay * 3), "q": min(0.95, q + 0.3)}, verb=verb, level=level, root=root)


# ================================================================== the bank
# ---- Plaits engines, by what they are good for
plaits("Analog Filter Bass", "Bass", "round", "Plaits' filtered analog engine set low and dark: a rounded bass for lines.", "va_vcf", 0.25, 0.3, 0.45, 0.45, verb=0.05, root=36, voices=2, e=env(0.003, 0.3, 0.8, 0.15))
plaits("Waveshaper Bass", "Bass", "buzzy", "The waveshaper engine pushed into folds: a buzzing bass with bite.", "waveshaper", 0.55, 0.45, 0.35, 0.4, verb=0.05, root=36, voices=2, e=env(0.003, 0.3, 0.8, 0.15))
plaits("Two-Op FM Bass", "Bass", "hollow", "Plaits' two-operator FM, low and thin on the index: a hollow, woody bass.", "fm", 0.65, 0.6, 0.75, 0.3, verb=0.05, root=36, voices=2, e=env(0.003, 0.25, 0.7, 0.12))
plaits("Phase Distortion Lead", "Leads", "singing", "A phase-distortion tone with a bright, vocal edge for solo lines.", "phase_dist", 0.5, 0.6, 0.5, 0.6, verb=0.25, root=60, voices=2, e=env(0.01, 0.3, 0.8, 0.3))
plaits("Chiptune Lead", "Leads", "8-bit", "Pulse and arpeggio voices in the Plaits chiptune engine: a square-wave game lead.", "chiptune", 0.6, 0.5, 0.2, 0.7, verb=0.1, root=60, voices=2, e=env(0.002, 0.2, 0.85, 0.1))
plaits("Swarm Lead", "Leads", "thick", "Seven detuned saws that spread with the Timbre control: a wide, thick lead.", "swarm", 0.4, 0.5, 0.2, 0.7, verb=0.2, root=60, voices=2, e=env(0.01, 0.3, 0.85, 0.3))
plaits("String Machine Pad", "Pads", "ensemble", "The divide-down string-machine engine: a slow, wide, 70s ensemble pad.", "string_machine", 0.5, 0.5, 0.5, 0.8, verb=0.4, size=0.85, root=48, voices=6, e=env(0.4, 0.5, 0.9, 1.4), chorus=0.5)
plaits("Swarm Pad", "Pads", "shimmering", "A slow swarm of saws with a long attack: a moving pad.", "swarm", 0.7, 0.6, 0.7, 0.9, verb=0.5, size=0.9, root=48, voices=6, e=env(0.6, 0.6, 0.9, 2.0), chorus=0.4)
plaits("Additive Choir", "Pads", "vocal", "Additive harmonics shaped like voices: a soft choir under a melody.", "additive", 0.45, 0.5, 0.4, 0.85, verb=0.5, size=0.9, root=48, voices=6, e=env(0.5, 0.6, 0.9, 1.8))
plaits("Vowel Pad", "Pads", "talking", "The speech engine on slow vowels: a spoken-word pad that changes colour.", "speech", 0.3, 0.6, 0.5, 0.8, verb=0.4, size=0.85, root=48, voices=4, e=env(0.4, 0.6, 0.9, 1.5))
plaits("Chord Stack", "Keys", "stacked", "Plaits' chord engine: one key plays a full voiced chord.", "chord", 0.4, 0.5, 0.45, 0.65, verb=0.3, root=48, voices=3, e=env(0.005, 0.5, 0.7, 0.5))
plaits("Six-Op Tine A", "Keys", "tine", "The six-operator FM engine, bank A: a glassy tine for chords and arpeggios.", "fm6_a", 0.3, 0.5, 0.5, 0.55, verb=0.25, root=48, e=env(0.003, 0.5, 0.6, 0.5))
plaits("Six-Op Bell B", "Mallets & Bells", "metallic", "The six-operator FM engine, bank B: bell and mallet tones with long rings.", "fm6_b", 0.5, 0.5, 0.5, 0.7, verb=0.35, root=60, e=env(0.002, 0.8, 0.4, 1.0))
plaits("Six-Op Organ C", "Keys", "reedy", "The six-operator FM engine, bank C: organ-like reeds with a fast attack.", "fm6_c", 0.7, 0.5, 0.3, 0.8, verb=0.2, root=48, e=env(0.003, 0.3, 0.9, 0.2))
plaits("Two-Op FM Keys", "Keys", "electric", "Two-operator FM at a mid index: an electric-piano style key.", "fm", 0.5, 0.5, 0.5, 0.55, verb=0.25, root=48, e=env(0.002, 0.5, 0.5, 0.4))
plaits("Wavetable Keys", "Keys", "evolving", "The wavetable engine at a gentle position sweep: a soft evolving key.", "wavetable", 0.35, 0.5, 0.5, 0.6, verb=0.3, root=48, e=env(0.005, 0.5, 0.7, 0.5))
plaits("Plucked String", "Plucks", "natural", "The Plaits string model, plucked: a natural guitar-like note.", "string", 0.4, 0.55, 0.5, 0.6, verb=0.25, root=48, voices=6, amp_env=False, level=2.0)
plaits("Struck Bar", "Mallets & Bells", "woody", "The Plaits modal model struck: a bar with a short, warm ring.", "modal", 0.35, 0.5, 0.4, 0.45, verb=0.25, root=60, voices=6, amp_env=False)
plaits("Grainlet Bell", "Mallets & Bells", "glassy", "The grainlet engine set high: a thin glassy bell-like tone.", "grain", 0.7, 0.6, 0.6, 0.55, verb=0.4, size=0.9, root=72, e=env(0.003, 0.7, 0.4, 0.8))
plaits("Wave Terrain Drift", "Textures", "wandering", "The wave-terrain engine on a slow path: a drifting, shifting tone.", "wave_terrain", 0.5, 0.5, 0.5, 0.8, verb=0.45, size=0.9, root=48, e=env(0.3, 0.6, 0.9, 1.5))
plaits("Clocked Noise", "Textures", "rhythmic", "Clocked noise at a low rate: a stuttering, pitched noise texture.", "noise", 0.3, 0.5, 0.4, 0.7, verb=0.2, root=48, e=env(0.003, 0.3, 0.8, 0.3))
plaits("Dust Particles", "Textures", "crackling", "The particle engine: random sparkles in a cloud around the note.", "particle", 0.5, 0.45, 0.6, 0.8, verb=0.4, size=0.9, root=60, e=env(0.05, 0.4, 0.9, 0.8), level=2.0)
plaits("Robot Speech", "Leads", "mechanical", "The speech engine set to a harsh, robotic vowel for call-and-response lines.", "speech", 0.8, 0.4, 0.7, 0.6, verb=0.15, root=48, voices=2, e=env(0.005, 0.2, 0.9, 0.2))
plaits("Plaits Kick", "Drums", "deep", "The bass-drum engine: a round kick that follows the pad's pitch.", "bass_drum", 0.35, 0.35, 0.45, 0.55, verb=0.05, root=36, voices=2, amp_env=False)
plaits("Plaits Snare", "Drums", "snappy", "The snare engine: a tuned body and noise rattle.", "snare_drum", 0.5, 0.5, 0.5, 0.45, verb=0.15, root=48, voices=2, amp_env=False)
plaits("Plaits Hat", "Drums", "tight", "The hi-hat engine with a short decay for closed hats.", "hi_hat", 0.5, 0.5, 0.4, 0.2, verb=0.1, root=60, voices=2, amp_env=False)
plaits("Plaits Open Hat", "Drums", "washy", "The hi-hat engine with a long decay for open hats.", "hi_hat", 0.6, 0.6, 0.6, 0.75, verb=0.15, root=60, voices=2, amp_env=False)

# ---- subtractive
sub("Saw Pluck", "Plucks", "bright", "A short saw note with a fast filter snap: a bright synth pluck for sequences.", w1="saw", w2="saw", det=0.12, mixb=0.4, cutoff=900, res=0.35, envamt=3.5, fdecay=0.16, e=env(0.002, 0.25, 0.0, 0.15), chorus=0.2, verb=0.2, voices=6)
sub("Acid Bass", "Bass", "squelchy", "A single saw through a resonant ladder with a fast envelope: a 303-style acid line.", w1="saw", w2="saw", mixb=0.0, det=0.0, cutoff=400, res=0.82, envamt=4.5, fdecay=0.2, drive=3.5, chorus=0.0, verb=0.05, voices=1, root=36, glide=0.08, e=env(0.002, 0.2, 0.7, 0.1))
sub("Sub Pulse Bass", "Bass", "heavy", "A narrow pulse with a sine sub: a heavy, steady bass that fills the low end.", w1="pulse", w2="square", pw=0.3, mixb=0.3, det=0.04, subl=0.8, cutoff=500, res=0.2, envamt=1.5, fdecay=0.3, chorus=0.0, verb=0.03, voices=2, root=36, e=env(0.002, 0.3, 0.9, 0.12))
sub("Reese Bass", "Bass", "growling", "Two detuned saws with a slow filter wobble: a dark, moving drum-and-bass bass.", w1="saw", w2="saw", det=0.6, mixb=0.5, cutoff=520, res=0.3, envamt=1.0, fdecay=0.5, drive=2.5, lfo=0.6, lforate=0.5, chorus=0.0, verb=0.05, voices=2, root=36, e=env(0.005, 0.5, 0.9, 0.2))
sub("Wobble Bass", "Bass", "pulsing", "A filter LFO at a tempo-friendly rate: a classic dubstep wobble bass.", w1="saw", w2="square", det=0.1, mixb=0.4, cutoff=600, res=0.5, envamt=0.5, drive=3.0, lfo=0.9, lforate=3.0, chorus=0.0, verb=0.03, voices=1, root=36, e=env(0.005, 0.3, 0.9, 0.1))
sub("Square Lead", "Leads", "hollow", "A plain square with a gentle filter: a clean, hollow lead for melodies.", w1="square", w2="square", det=0.02, mixb=0.3, cutoff=3500, res=0.2, envamt=1.0, fdecay=0.4, chorus=0.2, verb=0.25, voices=2, root=60, glide=0.04, e=env(0.005, 0.3, 0.85, 0.25))
sub("Sync Lead", "Leads", "cutting", "Two bright saws, one a fifth above, with a resonant filter peak: a cutting solo lead.", w1="saw", w2="saw", det=0.4, mixb=0.5, cutoff=4500, res=0.5, envamt=2.0, fdecay=0.25, drive=2.0, chorus=0.1, verb=0.2, voices=2, root=60, e=env(0.003, 0.3, 0.8, 0.25))
sub("Supersaw Stab", "Leads", "trance", "Seven detuned saws with a quick decay: a wide trance chord stab.", w1="supersaw", w2="saw", det=0.55, mixb=0.0, cutoff=2200, res=0.2, envamt=2.5, fdecay=0.3, chorus=0.3, verb=0.3, voices=6, root=48, e=env(0.002, 0.3, 0.2, 0.3))
sub("Brass Section", "Keys", "brassy", "Detuned saws with a slow filter swell on each note: a synth brass section.", w1="saw", w2="saw", det=0.2, mixb=0.5, cutoff=700, res=0.15, envamt=3.0, fdecay=0.35, chorus=0.25, verb=0.2, voices=6, root=48, e=env(0.05, 0.3, 0.75, 0.25))
sub("Soft Analog Pad", "Pads", "warm", "Two slightly detuned saws through a low filter and a long attack: a warm background pad.", w1="saw", w2="saw", det=0.18, mixb=0.5, cutoff=1100, res=0.1, envamt=0.5, fdecay=1.2, chorus=0.6, verb=0.45, size=0.88, voices=6, root=48, e=env(0.6, 0.6, 0.9, 1.6))
sub("Pulse Width Pad", "Pads", "hollow", "A pulse wave with a wide width and a long release: an airy, nasal pad.", w1="pulse", w2="pulse", pw=0.8, det=0.15, mixb=0.5, cutoff=1800, res=0.15, envamt=0.8, fdecay=1.0, chorus=0.6, verb=0.4, voices=6, root=48, e=env(0.4, 0.6, 0.9, 1.4))
sub("Organ Drawbars", "Keys", "church", "Sine and triangle partials with no filter movement: a simple organ for held chords.", w1="tri", w2="square", det=0.0, mixb=0.25, cutoff=5000, res=0.0, envamt=0.0, fdecay=0.1, subl=0.5, chorus=0.0, verb=0.2, voices=8, root=48, ladder=False, e=env(0.004, 0.1, 1.0, 0.08))
sub("Clav Bite", "Keys", "funky", "A pulse with a very short filter envelope: a percussive clavinet-like key.", w1="pulse", w2="pulse", pw=0.35, det=0.03, mixb=0.4, cutoff=1500, res=0.3, envamt=3.5, fdecay=0.1, chorus=0.0, verb=0.1, voices=6, root=48, e=env(0.002, 0.15, 0.0, 0.1))
sub("Detuned Triangle Keys", "Keys", "soft", "Soft triangles with a slight detune and a long gentle decay: a mellow key sound.", w1="tri", w2="tri", det=0.12, mixb=0.5, cutoff=2500, res=0.05, envamt=0.5, fdecay=0.6, chorus=0.3, verb=0.3, voices=8, root=48, ladder=False, e=env(0.004, 0.8, 0.3, 0.5))
sub("Wide Saw Arp", "Leads", "bouncy", "A bright saw with a tight, fast decay: the sound to play arpeggios through.", w1="saw", w2="saw", det=0.08, mixb=0.3, cutoff=1800, res=0.35, envamt=3.0, fdecay=0.12, chorus=0.25, verb=0.25, voices=6, root=60, e=env(0.002, 0.2, 0.0, 0.12))
sub("Dirty Mono Bass", "Bass", "gritty", "A square and a saw through hard drive: a gritty, aggressive mono bass.", w1="square", w2="saw", det=0.05, mixb=0.5, cutoff=700, res=0.4, envamt=2.0, fdecay=0.15, drive=8.0, chorus=0.0, verb=0.02, voices=1, root=36, e=env(0.002, 0.2, 0.8, 0.08))

# ---- FM
fm("FM Tine Piano", "Keys", "tine", "A 1:1 FM pair with a decaying index: the classic electric-piano tine.", ratio=1.0, index=2.2, idecay=0.5, bright=7000, e=env(0.002, 0.8, 0.2, 0.4), chorus=0.3, verb=0.2)
fm("FM Bell", "Mallets & Bells", "clangorous", "A non-integer ratio with a long index decay: a bell with an inharmonic strike.", ratio=3.51, index=3.2, idecay=1.8, bright=9000, e=env(0.002, 1.5, 0.0, 1.5), verb=0.35, root=60)
fm("FM Marimba", "Mallets & Bells", "woody", "A 4:1 ratio with a short index decay: a wooden mallet tone.", ratio=4.0, index=1.6, idecay=0.12, bright=3500, e=env(0.002, 0.6, 0.0, 0.3), verb=0.2, root=60)
fm("FM Bass Pluck", "Bass", "plucky", "A 1:1 FM pair at a low pitch with a fast index decay: a rounded plucked bass.", ratio=1.0, index=3.0, idecay=0.16, bright=2500, e=env(0.002, 0.25, 0.6, 0.12), voices=2, root=36, chorus=0.0, verb=0.04)
fm("FM Glass Pad", "Pads", "glassy", "A high ratio with a slow index: a glassy, evolving pad.", ratio=2.0, index=1.2, idecay=2.5, bright=6000, tremolo=0.3, tremrate=0.8, e=env(0.5, 0.8, 0.9, 1.6), voices=6, chorus=0.5, verb=0.5, size=0.9)
fm("FM Clavinet", "Keys", "clicky", "A 2:1 ratio with a fast index drop and a feedback edge: a bright clav.", ratio=2.0, index=2.6, idecay=0.07, fb=0.4, bright=8000, e=env(0.002, 0.2, 0.1, 0.1), chorus=0.0, verb=0.1)
fm("FM Organ", "Keys", "sustained", "Stacked simple ratios with no index decay: a drawbar-style organ.", ratio=2.0, index=1.0, idecay=4.0, ratio2=3.0, bright=6000, tremolo=0.5, tremrate=6.0, e=env(0.004, 0.1, 1.0, 0.1), chorus=0.0, verb=0.2)
fm("FM Vibraphone", "Mallets & Bells", "mellow", "A 1:4 ratio with tremolo: a vibraphone with a slow motor.", ratio=4.0, index=0.8, idecay=1.2, bright=5000, tremolo=0.7, tremrate=4.5, e=env(0.002, 1.5, 0.1, 1.2), verb=0.3, root=60)
fm("FM Brass", "Leads", "bold", "A 1:1 pair with an index that rises on attack: a brassy FM lead.", ratio=1.0, index=3.5, idecay=0.35, bright=5000, e=env(0.04, 0.3, 0.8, 0.2), voices=4, chorus=0.2, verb=0.2)
fm("FM Metal Drone", "Drones", "harsh", "A noisy feedback FM drone with a very slow index: a metallic, held tone.", ratio=1.41, index=4.0, idecay=3.5, fb=0.8, bright=4500, e=env(1.0, 1.0, 1.0, 3.0), voices=4, root=36, verb=0.5, size=0.92, chorus=0.3)

# ---- plucked strings
string("Nylon Guitar", "Plucks", "round", "A soft pick on a nylon string: a warm, quickly rounded note.", fb=0.988, damp=0.45, pick=2500, hard=0.006, root=52, e={})
string("Steel Guitar", "Plucks", "bright", "A hard pick on steel: a bright note with a long ring.", fb=0.995, damp=0.2, pick=7000, hard=0.003, drive=1.5, root=52, e={})
string("Harp Strings", "Plucks", "airy", "Long open strings with a light touch and a large room: a harp.", fb=0.997, damp=0.25, pick=4500, hard=0.004, verb=0.4, size=0.88, root=60, scale=1, e={})
string("Koto Pentatonic", "Plucks", "pointed", "A tight, bright pluck locked to a Hirajoshi scale: a koto.", fb=0.99, damp=0.3, pick=6000, hard=0.002, root=57, scale=12, e={})
string("Muted Bass String", "Bass", "dull", "A palm-muted low string with heavy damping: a short, woody bass note.", fb=0.96, damp=0.7, pick=1200, hard=0.008, root=36, voices=2, verb=0.03, e={})
string("Banjo Twang", "Plucks", "twangy", "A very bright, short string with body drive: a banjo-style pluck.", fb=0.975, damp=0.15, pick=9000, hard=0.0015, drive=4.0, root=52, e={})
string("Detuned Twelve String", "Plucks", "shimmering", "Two slightly detuned strings per note: a chorusing twelve-string.", fb=0.994, damp=0.3, pick=5500, hard=0.004, detune=0.004, chorus=0.3, root=52, e={})
string("Echo Pluck", "Plucks", "dubbed", "A clean pluck feeding a long echo: a plucked note that repeats into space.", fb=0.985, damp=0.4, pick=4000, hard=0.004, echo=0.6, verb=0.3, root=57, e={})

# ---- modal
modal("Marimba Bar", "Mallets & Bells", "warm", "A wooden bar with a soft mallet: a warm marimba.", structure=0.4, damp=0.55, bright=0.4, hard=0.008, tone=2000, root=60, e={})
modal("Vibraphone Bar", "Mallets & Bells", "ringing", "A metal bar with low damping: a long vibraphone ring.", structure=0.5, damp=0.15, bright=0.55, hard=0.004, tone=4000, echo=0.3, verb=0.4, root=60, e={})
modal("Tubular Bell", "Mallets & Bells", "solemn", "A plate-like structure with a hard strike: a long orchestral chime.", structure=0.85, damp=0.1, bright=0.7, hard=0.002, tone=6000, verb=0.45, size=0.9, root=57, e={})
modal("Glass Plate", "Mallets & Bells", "icy", "A thin plate struck hard and bright: a short glassy tick.", structure=0.95, damp=0.35, bright=0.9, hard=0.0015, tone=9000, root=72, e={})
modal("Kalimba Tines", "Mallets & Bells", "plinky", "A short bar with a soft click: a kalimba thumb piano.", structure=0.35, damp=0.5, bright=0.5, hard=0.003, tone=3500, root=60, scale=8, e={})
modal("Resonant Pipe", "Mallets & Bells", "hollow", "A tuned string-like structure with heavy damping: a short woody pipe note.", structure=0.05, damp=0.6, bright=0.25, hard=0.006, tone=1500, root=48, e={})
modal("Gong Wash", "Drones", "washing", "A heavy plate with almost no damping and a deep reverb: a gong that fades slowly.", structure=1.0, damp=0.05, bright=0.4, hard=0.012, tone=1500, drift=0.2, verb=0.5, size=0.82, root=36, voices=3, e={"release": 1.2})
modal("Bar Drift", "Mallets & Bells", "unstable", "A bar whose structure wanders: a slowly detuning, odd mallet tone.", structure=0.5, damp=0.3, bright=0.6, hard=0.005, tone=3000, drift=0.4, echo=0.4, root=60, e={})

# ---- wavetable
wt("Analog Wave Pad", "Pads", "classic", "The analog table swept slowly with a slight detune: a rounded pad.", table="analog", pos=0.25, pos2=0.5, det=0.1, cutoff=2800, motion=0.2, mrate=0.1, chorus=0.5, verb=0.4)
wt("Vocal Table Pad", "Pads", "airy", "The vocal table with breath noise: an ah-oh pad that opens and closes.", table="vocal", pos=0.4, pos2=0.75, noise=0.2, cutoff=4500, motion=0.35, mrate=0.15, chorus=0.5, verb=0.5, size=0.9)
wt("Glass Table Pad", "Pads", "cold", "The glass table at a high position: a pale, bell-like pad with a long release.", table="glass", pos=0.55, pos2=0.8, warp=0.2, det=0.06, cutoff=6000, motion=0.25, mrate=0.08, chorus=0.4, verb=0.55, size=0.92, e=env(0.5, 0.6, 0.9, 2.5))
wt("Metal Table Texture", "Textures", "clangy", "The metal table with heavy warp: a hard, clanging texture that shifts with MORPH.", table="metal", pos=0.5, pos2=0.2, warp=0.6, det=0.25, cutoff=5000, res=0.3, motion=0.4, mrate=0.3, chorus=0.3, verb=0.4)
wt("Digital Lead", "Leads", "edgy", "The digital table fast and bright, with a filter snap: a hard, edgy lead.", table="digital", pos=0.6, pos2=0.8, warp=0.35, det=0.04, cutoff=7000, res=0.3, fenv=1.5, motion=0.1, mrate=1.5, chorus=0.15, verb=0.2, voices=2, root=60, e=env(0.004, 0.3, 0.8, 0.25), glide=0.05)
wt("Evolving Keys", "Keys", "morphing", "A table sweep that moves on every note: keys that change tone as they ring.", table="analog", pos=0.15, pos2=0.7, det=0.07, cutoff=3500, fenv=1.5, motion=0.4, mrate=0.7, chorus=0.3, verb=0.3, voices=6, e=env(0.004, 0.8, 0.4, 0.5))
wt("Choir Lead", "Leads", "human", "The vocal table with light vibrato speed: a solo voice-like lead.", table="vocal", pos=0.3, pos2=0.5, det=0.03, noise=0.1, cutoff=5000, motion=0.15, mrate=5.0, chorus=0.2, verb=0.3, voices=2, root=60, e=env(0.05, 0.3, 0.9, 0.4), glide=0.06)
wt("Digital Pad Dark", "Pads", "murky", "The digital table through a low filter: a dark, grainy pad for the back of a mix.", table="digital", pos=0.3, pos2=0.45, warp=0.4, cutoff=800, res=0.25, motion=0.3, mrate=0.12, chorus=0.6, verb=0.5, root=36, e=env(0.8, 0.6, 0.9, 2.0))
wt("Glass Arp Tone", "Plucks", "crystalline", "The glass table with a short filter snap: a clear tone for arps.", table="glass", pos=0.7, pos2=0.9, det=0.02, cutoff=1500, fenv=3.0, motion=0.05, mrate=0.5, chorus=0.2, verb=0.3, root=60, e=env(0.002, 0.3, 0.0, 0.25))
wt("Metal Bell Pad", "Pads", "bell-like", "The metal table at a low warp with a long attack: a pad built of bell partials.", table="metal", pos=0.8, pos2=0.6, warp=0.1, det=0.12, cutoff=5500, motion=0.2, mrate=0.05, chorus=0.4, verb=0.6, size=0.93, e=env(0.7, 0.7, 0.9, 3.0))

# ---- drones and textures
drone("Dust Drone", "Drones", "granular", "Detuned saws folded and filtered by a chaos map, with a grain cloud: a restless low drone.", det=0.35, fold=1.2, cutoff=900, chaos=0.8, depth=0.35, density=18, grains=0.4, verb=0.6)
drone("Deep Sub Drone", "Drones", "huge", "A sine drone with a slow fold and no grain cloud: a deep floor tone.", wave="sine", det=0.2, fold=1.8, cutoff=400, res=0.2, chaos=0.2, depth=0.15, dust=0.05, density=0, grains=0.0, verb=0.4, root=28)
drone("Shimmer Drone", "Drones", "bright", "A drone with an octave-up shifter in the reverb: a glowing, rising shimmer.", det=0.4, fold=1.1, cutoff=2500, chaos=0.5, depth=0.25, density=10, grains=0.2, shift=0.8, verb=0.6, size=0.82, root=43)
drone("Brown Noise Rumble", "Drones", "rumbling", "Brown noise through a resonant low filter that chaos pushes around: a storm-like rumble.", wave="sine", det=0.0, dust=0.95, fold=1.0, cutoff=250, res=0.55, chaos=2.0, depth=0.6, density=0, grains=0.0, noise_color="brown", verb=0.4, root=24)
drone("Gritty Fold Drone", "Drones", "harsh", "Heavy wavefolding on triangles: a rough, buzzing, held tone.", wave="tri", det=0.5, fold=4.5, cutoff=3000, res=0.4, chaos=1.5, depth=0.5, dust=0.25, density=6, grains=0.2, verb=0.4, root=36)
drone("Grain Cloud", "Textures", "scattered", "A soft saw feeding a dense grain cloud: a hazy cloud that follows the notes you hold.", det=0.2, fold=1.0, cutoff=1800, chaos=0.4, depth=0.2, dust=0.1, density=45, grains=0.9, gpitch=12, verb=0.5, e=env(0.6, 0.6, 1.0, 1.0))
drone("Low Grain Pad", "Textures", "murky", "Grains pitched down an octave: a thick, slow texture.", det=0.3, fold=1.3, cutoff=1200, chaos=0.3, depth=0.3, density=30, grains=0.8, gpitch=-12, verb=0.65, root=36)
drone("Lorenz Wanderer", "Textures", "unpredictable", "A Lorenz map driving the filter fast: an unpredictable, moving tone.", det=0.25, fold=2.0, cutoff=1500, res=0.55, chaos=9.0, depth=0.9, density=5, grains=0.1, verb=0.45)
drone("Noise Air", "Textures", "breathy", "Pink noise with a high shifter and a big room: a breath of air under a melody.", wave="sine", det=0.0, dust=1.0, fold=1.0, cutoff=5000, res=0.3, chaos=0.7, depth=0.4, density=20, grains=0.3, shift=0.4, verb=0.55, size=0.82, root=60)
drone("Octave Cathedral", "Drones", "vast", "Wide saws, a shimmering octave and an almost endless room: a cathedral-size sustained chord.", det=0.55, fold=1.0, cutoff=1800, chaos=0.3, depth=0.2, dust=0.05, density=8, grains=0.2, shift=0.6, verb=0.7, size=0.84, root=43)

# ---- drums
kick("808 Kick", "boomy", "A long sine with a small sweep: a deep, sustained 808 kick.", freq=48, bend=0.3, bendtime=0.07, decay=0.9)
kick("Punch Kick", "tight", "A fast sweep and a short decay with a click: a kick that cuts through a mix.", freq=58, bend=0.7, bendtime=0.03, decay=0.28, tone=0.3, click=0.7)
kick("Distorted Kick", "hard", "A kick driven into square-ish clipping: a hard, rough techno kick.", freq=52, bend=0.55, bendtime=0.05, decay=0.45, tone=0.85, click=0.4)
snare("Tight Snare", "crisp", "A short body with a focused noise burst: a tight pop snare.", body=210, noise=0.65, nfilt=4200, nq=0.3, ndecay=0.12, bdecay=0.07)
snare("Fat Snare", "heavy", "A low body and a long noise tail: a big rock snare.", body=160, noise=0.8, nfilt=2800, nq=0.1, ndecay=0.28, bdecay=0.12, dr=3.0)
snare("Rim Shot Snare", "sharp", "A tuned body with a very short noise ping: a rimshot crack.", body=330, noise=0.35, nfilt=6500, nq=0.5, ndecay=0.05, bdecay=0.05, snap=0.9)
hat("Closed Hat", "ticky", "A very short high-passed burst: a closed hat for steady patterns.", cutoff=8000, decay=0.04, tone=0.5)
hat("Open Hat", "sizzling", "A longer burst with the metallic tone up: an open hat.", cutoff=7000, decay=0.4, tone=0.7, ring=0.3)
tom("Low Tom", "round", "A deep tom whose pitch follows the pad: a low tom with a long sweep.", bend=0.3, bendtime=0.09, decay=0.6, lo=60, hi=180)
tom("High Tom", "tuned", "A shorter, higher tom with a small sweep: a tuned high tom for fills.", bend=0.15, bendtime=0.04, decay=0.3, lo=120, hi=400, root=60)
clack("Cowbell", "metallic", "Two square tones through a narrow band-pass: a cowbell for latin patterns.", f1=560, f2=845, wave="square", decay=0.22, q=0.6, nz=0.05)
clack("Wood Block", "dry", "A single short tone with a quick decay: a high wood block click.", f1=1800, f2=0.0, wave="tri", decay=0.035, q=0.4, nz=0.1)
clack("Rim Click", "clicky", "A square burst with a little noise through a band-pass: a short rim click.", f1=900, f2=0.0, wave="square", decay=0.02, q=0.7, nz=0.4)
clack("Claves", "woody", "A higher, resonant wood tone: claves with a bright ring.", f1=2500, f2=0.0, wave="sine", decay=0.1, q=0.85, nz=0.02)

names = [p["name"] for p in OUT]
assert len(set(n.lower() for n in names)) == len(names), [n for n in names if names.count(n) > 1]
json.dump(OUT, open(sys.argv[1], "w"), indent=1, sort_keys=False)
import collections
print(len(OUT), "patches", dict(collections.Counter(p["category"] for p in OUT)))
