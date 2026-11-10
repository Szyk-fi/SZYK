#!/usr/bin/env python3
"""Fill a folder with a demo capture library for screenshots: python3 tools/nam_demo_card.py OUT_DIR.

Uses the repository's two small test models with different metadata, a few synthetic WaveNets of different cost,
and a handful of broken files. These are not real amp captures; they exist only to show the browser."""
import json, os, sys, random

out = sys.argv[1]
here = os.path.dirname(os.path.abspath(__file__))
data = os.path.join(here, "..", "tests", "data", "amp")
lstm = json.load(open(os.path.join(data, "ref_softclip_lstm16.nam")))
wave = json.load(open(os.path.join(data, "wavenet_a1_standard.nam")))

def put(rel, v, raw=None):
    path = os.path.join(out, "nam", rel)
    os.makedirs(os.path.dirname(path), exist_ok=True)
    if raw is not None:
        open(path, "wb").write(raw)
    else:
        json.dump(v, open(path, "w"))

def with_meta(base, **meta):
    v = json.loads(json.dumps(base))
    v["metadata"] = meta
    return v

def synth(ch, layers, **meta):
    k = 3
    n = ch + 1 + layers * (ch * ch * k + ch + ch + ch * ch + ch) + ch
    rnd = random.Random(ch * 100 + layers)
    w = [(rnd.random() - 0.5) * 0.5 for _ in range(n)]
    w[-1] = 0.05
    dils = [1 << (i % 9) for i in range(layers)]
    return {"version": "0.5.4", "architecture": "WaveNet", "sample_rate": 48000, "metadata": meta, "weights": w,
            "config": {"layers": [{"input_size": 1, "condition_size": 1, "head_size": 1, "channels": ch, "kernel_size": k, "dilations": dils, "activation": "Tanh", "gated": False, "head_bias": False}], "head": None, "head_scale": 1.0}}

put("Marshall-ish/Plexi Crunch.nam", with_meta(wave, name="Plexi Crunch (demo)", gear_make="Demo", gear_model="Plexi 50W", gear_type="amp_cab", tone_type="crunch", loudness=-17.2, input_level_dbu=9.0))
put("Marshall-ish/Plexi Lead.nam", with_meta(wave, name="Plexi Lead (demo)", gear_make="Demo", gear_model="Plexi 50W", gear_type="amp", tone_type="hi_gain", loudness=-14.0))
put("Fender-ish/Twin Clean.nam", with_meta(lstm, name="Twin Clean (demo)", gear_make="Demo", gear_model="Twin 85", gear_type="amp_cab", tone_type="clean", loudness=-21.5))
put("Fender-ish/Deluxe Edge.nam", with_meta(lstm, name="Deluxe Edge (demo)", gear_make="Demo", gear_model="Deluxe 22", gear_type="amp", tone_type="crunch"))
put("Pedals/Green Screamer.nam", with_meta(lstm, name="Green Screamer (demo)", gear_make="Demo", gear_model="Screamer", gear_type="pedal", tone_type="overdrive", loudness=-19.0))
put("Pedals/Fuzz Face.nam", with_meta(lstm, name="Fuzz Face (demo)", gear_make="Demo", gear_model="Face", gear_type="pedal", tone_type="fuzz"))
put("Pedals/Rat Box.nam", with_meta(lstm, name="Rat Box (demo)", gear_make="Demo", gear_model="Rat", gear_type="pedal", tone_type="hi_gain"))
put("Preamps/Channel Strip.nam", with_meta(lstm, name="Channel Strip (demo)", gear_type="preamp", tone_type="clean"))
put("Preamps/DI Warmth.nam", with_meta(lstm, name="DI Warmth (demo)", gear_type="di", tone_type="clean"))
put("Big/Complex Plexi.nam", synth(26, 12, name="Complex Plexi (demo)", gear_make="Demo", gear_model="Plexi 100W", gear_type="amp", tone_type="hi_gain", loudness=-16.0))
put("Big/Heavy Lead.nam", synth(21, 10, name="Heavy Lead (demo)", gear_type="amp", tone_type="hi_gain"))
put("Big/Monster Stack.nam", synth(34, 14, name="Monster Stack (demo)", gear_type="amp", tone_type="hi_gain"))
put("Mystery Capture.nam", {k: v for k, v in lstm.items() if k != "metadata"})
broken = wave.copy()
broken["config"] = json.loads(json.dumps(wave["config"]))
broken["config"]["layers"][0]["kernel_sizes"] = [3, 3, 3]
put("Newer/Next Gen A2.nam", broken)
conv = json.loads(json.dumps(lstm)); conv["architecture"] = "ConvNet"
put("Newer/Conv Net.nam", conv)
txt = json.dumps(wave)
put("Broken/Truncated Download.nam", None, raw=txt[: len(txt) // 3].encode())
short = json.loads(json.dumps(wave)); short["weights"] = short["weights"][:-10]
put("Broken/Short Weights.nam", short)
put("Broken/Empty.nam", None, raw=b"")
os.makedirs(os.path.join(out, "nam", "ir"), exist_ok=True)
print("demo card written to", out)
