#!/usr/bin/env python3
"""Generate assets/presets/pomplemouse.json (the Pomplemouse factory bank).

Every value is written in real units (Hz, seconds, cents, picks by name) and
converted to the app's 0..1 parameter space with the same maths as
src/apps/pomplemouse/params.rs.  The control table comes from
`PM_DUMP=/tmp/pm_models.json cargo test --release --bin portamax-sim \
   pomplemouse -- --include-ignored dump_the_control_table`.
Optional level trim: PM_TRIM_FILE=name<TAB>master<TAB>peak (from the
`trim_the_levels` ignored test) scales each preset's Master towards 0.5 peak.

Run: python3 tools/gen_pomplemouse.py [control_table.json]
"""
import json, math, os, re, sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
TABLE = sys.argv[1] if len(sys.argv) > 1 else "/tmp/pm_models.json"
OUT = os.path.join(ROOT, "assets", "presets", "pomplemouse.json")
T = json.load(open(TABLE))
GLOB = {g["label"]: g for g in T["globals"]}
MODELS = {m["name"]: m for m in T["models"]}
MODEL_ORDER = [m["name"] for m in T["models"]]
for g in T["globals"]:
    GLOB[g["label"]] = g
SEQ_NOTE0, SEQ_FLAG0 = T["pat_note"], T["pat_flag"]
DEFS = {d["label"]: d["def"] for d in T["defs"]}


def norm(k, spec, v):
    kind = spec["k"]
    if kind == "amt":
        return min(1.0, max(0.0, float(v)))
    if kind == "bi":
        return min(1.0, max(0.0, (float(v) + 1) / 2))
    if kind == "pick":
        items = spec["items"]
        if isinstance(v, str):
            want = v.upper().replace("_", " ")
            if want not in [i.upper() for i in items]:
                raise SystemExit("bad pick %r for %s, items %s" % (v, k, items))
            idx = [i.upper() for i in items].index(want)
        else:
            n = str(int(v))
            up = [i.upper() for i in items]
            idx = up.index(n) if n in up else up.index("+" + n) if "+" + n in up else int(v)
        return idx / (len(items) - 1)
    if kind in ("exp", "time"):
        lo, hi = spec["lo"], spec["hi"]
        v = min(max(float(v), lo), hi)
        return math.log(v / lo) / math.log(hi / lo)
    if kind in ("lin", "note", "whole"):
        lo, hi = spec["lo"], spec["hi"]
        return min(1.0, max(0.0, (float(v) - lo) / (hi - lo)))
    raise SystemExit("unknown kind %s for %s" % (kind, k))


def parse(s):
    """'Osc1 Wave=SAW Cutoff=900' -> [(label, value)]"""
    out, words = [], []
    for tok in s.split():
        if "=" in tok:
            a, b = tok.split("=", 1)
            words.append(a.replace("_", " "))
            out.append((" ".join(words), b))
            words = []
        else:
            words.append(tok.replace("_", " "))
    if words:
        raise SystemExit("dangling words %r in %r" % (words, s))
    return out


def val(b):
    try:
        return float(b)
    except ValueError:
        return b


# ---- patterns -------------------------------------------------------------
NOTE = {"c": 0, "d": 2, "e": 4, "f": 5, "g": 7, "a": 9, "b": 11}


def midi(tok):
    m = re.match(r"^([a-g])([#b]?)(-?\d)", tok)
    n = NOTE[m.group(1)] + (1 if m.group(2) == "#" else -1 if m.group(2) == "b" else 0)
    return 12 * (int(m.group(3)) + 1) + n


def seq(spec):
    """16 tokens: note name + modifiers (* accent, ~ slide, _ tie, :2 ratchet), '.' rest."""
    toks = spec.split()
    toks += ["."] * (16 - len(toks))
    vals = {}
    for i, t in enumerate(toks[:16]):
        if t == ".":
            note, fl = 60, 0
        else:
            note = midi(t)
            fl = 1
            if "*" in t:
                fl |= 2
            if "~" in t:
                fl |= 4
            if "_" in t:
                fl |= 8
            m = re.search(r":(\d)", t)
            if m:
                fl |= int(m.group(1)) << 4
        vals["Seq %d Note" % (i + 1)] = note / 127.0
        vals["Seq %d Flags" % (i + 1)] = fl / 63.0
    return vals


def drums(**lanes):
    vals = {}
    for lane, pat in lanes.items():
        name = {"kick": "Drum Kick", "snare": "Drum Snare", "clap": "Drum Clap", "chat": "Drum CHat",
                "ohat": "Drum OHat", "tom": "Drum Tom", "perc": "Drum Perc", "rim": "Drum Rim",
                "acc": "Drum Accent"}[lane]
        pat = pat.replace(" ", "")
        bits = sum(1 << i for i, c in enumerate(pat[:16]) if c not in ".-")
        vals[name] = bits / 65535.0
    return vals


# ---- bank construction ------------------------------------------------------
PRESETS = []


def panel_values(layer, model, over):
    m = MODELS[model]
    by_label = {s["label"]: s for s in m["slots"]}
    vals = {}
    for s in m["slots"]:
        vals["%s P%02d" % (layer, s["slot"] + 1)] = s["def"]
    for label, b in over:
        if label not in by_label:
            raise SystemExit("model %s has no control %r (have %s)" % (model, label, list(by_label)))
        s = by_label[label]
        vals["%s P%02d" % (layer, s["slot"] + 1)] = norm(label, s, val(b))
    return vals


def add(cat, name, model, desc, panel="", g="", b=None, extra=None, model_b=None):
    """model: A model.  panel: A panel overrides.  g: global overrides.  b: (model_b, panel overrides)."""
    v = {}
    v["A Model"] = norm("A Model", GLOB["A Model"], model)
    v.update(panel_values("A", model, parse(panel)))
    if b:
        mb, pb = b
        v["B Model"] = norm("B Model", GLOB["B Model"], mb)
        v.update(panel_values("B", mb, parse(pb)))
    for label, bv in parse(g):
        if label not in GLOB:
            raise SystemExit("no global %r in %s" % (label, name))
        v[label] = norm(label, GLOB[label], val(bv))
    if extra:
        v.update(extra)
    PRESETS.append({"name": name, "category": cat,
                    "character": desc[0], "purpose": desc[1], "values": v})


# ============================== LADDER MONO ==================================
M = "LADDER MONO"
add("Bass", "Round Sub", M, ("Warm, fat and low", "Rounded sub bass that sits under a kick"),
    "Range=32' Osc1_Wave=SQR Osc2_Wave=SAW Osc3_Wave=TRI Osc1_Level=.8 Osc2_Level=.5 Osc3_Level=.3 Cutoff=420 Resonance=.15 Env_Amount=.3 Attack=.003 Decay=.35 Sustain=.6 Release=.12 Drive=.25".replace("_", " "),
    "Pump_Source=KICK Pump_Depth=.5".replace("_", " "))
add("Bass", "Squelch Box", M, ("Wet resonant squelch", "Acid style squelchy bass line voice"),
    "Range=16' Osc1_Wave=SAW Osc2_Wave=SAW Osc3_Wave=SQR Osc1_Level=.9 Osc2_Level=.0 Osc3_Level=.0 Cutoff=380 Resonance=.78 Env_Amount=.8 Attack=.001 Decay=.22 Sustain=.1 Release=.1 Drive=.45 Glide=.18".replace("_", " "),
    "Echo_Mix=.2 Echo_Sync=1/8. Echo_Feedback=.4".replace("_", " "))
add("Bass", "Thick Three", M, ("Three oscillators, beating", "Wide fat bass with slow detune beating"),
    "Range=32' Osc1_Wave=SAW Osc2_Wave=SAW Osc3_Wave=SAW Osc1_Level=.8 Osc2_Level=.8 Osc3_Level=.7 Osc2_Detune=-14 Osc3_Pitch=-12 Cutoff=700 Resonance=.25 Env_Amount=.4 Decay=.5 Sustain=.5 Release=.15 Drive=.3".replace("_", " "))
add("Bass", "Pluck Low", M, ("Short and woody", "Staccato pluck bass for pattern work"),
    "Range=16' Osc1_Wave=PULSE Osc2_Wave=SQR Osc1_Level=.8 Osc2_Level=.4 Osc3_Level=.0 Cutoff=250 Resonance=.35 Env_Amount=.7 Decay=.14 Sustain=0 Release=.06 Drive=.2".replace("_", " "))
add("Bass", "Rubber Walk", M, ("Gliding and bouncy", "Portamento bass for slow funky lines"),
    "Range=16' Osc1_Wave=SAW Osc2_Wave=TRI Osc1_Level=.8 Osc2_Level=.6 Osc3_Level=.0 Cutoff=520 Resonance=.4 Env_Amount=.45 Decay=.3 Sustain=.3 Release=.1 Glide=.35 Drive=.2".replace("_", " "))
add("Leads", "Fat Detuned Saw", M, ("Huge detuned saw lead", "Main solo lead with a wide beating stack"),
    "Range=8' Osc1_Wave=SAW Osc2_Wave=SAW Osc3_Wave=SAW Osc1_Level=.8 Osc2_Level=.8 Osc3_Level=.7 Osc2_Detune=14 Osc3_Pitch=12 Cutoff=3200 Resonance=.2 Env_Amount=.35 Key_Track=.7 Attack=.005 Decay=.4 Sustain=.8 Release=.25 Glide=.08 Drive=.3".replace("_", " "),
    "Echo_Mix=.28 Echo_Sync=1/8. Echo_Feedback=.45 Echo_Tone=.45 Reverb_Mix=.15 Mod_Type=CHORUS Mod_Mix=.3".replace("_", " "))
add("Leads", "Sunset Solo", M, ("Singing and warm", "Smooth mono lead with delay for melodies"),
    "Range=8' Osc1_Wave=PULSE Osc2_Wave=SAW Osc3_Wave=TRI Osc1_Level=.7 Osc2_Level=.7 Osc3_Level=.3 Osc2_Detune=7 Cutoff=2400 Resonance=.3 Env_Amount=.3 Key_Track=.6 Attack=.02 Decay=.5 Sustain=.7 Release=.3 Glide=.2".replace("_", " "),
    "Echo_Mix=.35 Echo_Sync=1/8. Echo_Feedback=.5 Echo_Heads=1+2 Reverb_Mix=.2".replace("_", " "))
add("Leads", "Square Whistle", M, ("Hollow and pure", "Clear square lead with light vibrato-like glide"),
    "Range=4' Osc1_Wave=SQR Osc2_Wave=SQR Osc1_Level=.8 Osc2_Level=.5 Osc3_Level=0 Osc2_Detune=5 Cutoff=5200 Resonance=.15 Env_Amount=.2 Attack=.01 Decay=.3 Sustain=.8 Release=.2 Glide=.12".replace("_", " "),
    "Echo_Mix=.25 Reverb_Mix=.18".replace("_", " "))
add("Leads", "Wire Cry", M, ("Edgy and bright", "Cutting synth lead, hot filter drive"),
    "Range=8' Osc1_Wave=SAW Osc2_Wave=PULSE Osc3_Wave=SAW Osc1_Level=.9 Osc2_Level=.6 Osc3_Level=.5 Osc2_Detune=-9 Osc3_Pitch=7 Cutoff=4200 Resonance=.45 Env_Amount=.5 Decay=.25 Sustain=.65 Release=.2 Drive=.6".replace("_", " "),
    "Echo_Mix=.22 Reverb_Mix=.12".replace("_", " "))
add("Textures", "Noise Sweeper", M, ("Breathy wind sweeps", "Noise riser and filtered wash"),
    "Range=8' Osc1_Wave=TRI Osc1_Level=.2 Osc2_Level=0 Osc3_Level=0 Noise=.9 Cutoff=900 Resonance=.55 Env_Amount=.8 Attack=1.2 Decay=1.5 Sustain=.4 Release=1.2".replace("_", " "),
    "Reverb_Mix=.4 Reverb_Size=.8 Echo_Mix=.3".replace("_", " "))
add("Bass", "Drive Machine", M, ("Gritty overdriven", "Dirty driving bass for the dance floor"),
    "Range=16' Osc1_Wave=SAW Osc2_Wave=SAW Osc3_Wave=SQR Osc1_Level=.9 Osc2_Level=.7 Osc3_Level=.5 Osc2_Detune=9 Osc3_Pitch=-12 Cutoff=600 Resonance=.35 Env_Amount=.5 Decay=.25 Sustain=.4 Release=.1 Drive=.85".replace("_", " "),
    "Pump_Source=BOTH Pump_Depth=.6".replace("_", " "))
add("Leads", "Ping Lead", M, ("Short bright blips", "Staccato lead for arpeggios"),
    "Range=8' Osc1_Wave=PULSE Osc2_Wave=SAW Osc1_Level=.8 Osc2_Level=.4 Osc3_Level=0 Cutoff=1800 Resonance=.3 Env_Amount=.65 Decay=.18 Sustain=.15 Release=.12".replace("_", " "),
    "Arp_Mode=UP Arp_Rate=1/16 Arp_Octaves=2 Arp_Gate=40 Echo_Mix=.3 Echo_Sync=1/8. Echo_Feedback=.5".replace("_", " "))

# ============================== CHORUS POLY ==================================
M = "CHORUS POLY"
add("Pads", "Wobbling Strings", M, ("Lush chorus string pad", "Classic wobbling chorus pad strings for chords"),
    "Saw=.9 Pulse=.4 Pulse_Width=.5 PWM=.35 Sub=.2 Cutoff=3000 Resonance=.1 Env_Amount=.15 Attack=.6 Decay=1 Sustain=.8 Release=.9 LFO_Rate=.4 Chorus=I+II".replace("_", " "),
    "Reverb_Mix=.25 Reverb_Size=.75".replace("_", " "))
add("Pads", "Sunset Wash", M, ("Warm slow glow", "Wide slow pad for the end of a song"),
    "Saw=.8 Pulse=.6 PWM=.6 Sub=.3 Cutoff=1800 Resonance=.12 Env_Amount=.2 Attack=1.1 Decay=1.5 Sustain=.85 Release=1.6 LFO_Rate=.25 Chorus=I+II".replace("_", " "),
    "Echo_Mix=.25 Echo_Sync=1/4 Echo_Feedback=.5 Reverb_Mix=.35 Reverb_Size=.85".replace("_", " "))
add("Keys", "Chorus Chords", M, ("Smooth stabs", "Rich chord stabs with a bit of motion"),
    "Saw=.8 Pulse=.5 PWM=.4 Sub=.1 Cutoff=2600 Resonance=.15 Env_Amount=.35 Attack=.02 Decay=.8 Sustain=.5 Release=.4 Chorus=I+II".replace("_", " "),
    "Reverb_Mix=.2 Echo_Mix=.15".replace("_", " "))
add("Keys", "Warm Stabs", M, ("Short soft stabs", "Short chord hits for funk and house"),
    "Saw=.7 Pulse=.6 PWM=.2 Cutoff=1500 Resonance=.2 Env_Amount=.5 Attack=.005 Decay=.25 Sustain=.1 Release=.2 Chorus=II".replace("_", " "),
    "Pump_Source=BOTH Pump_Depth=.4 Reverb_Mix=.15".replace("_", " "))
add("Pads", "Glass Choir", M, ("Airy and thin", "High airy pad with gentle chorus shimmer"),
    "Saw=.4 Pulse=.7 PWM=.7 Sub=0 HPF=2 Cutoff=5000 Resonance=.15 Env_Amount=.1 Attack=.9 Decay=1.5 Sustain=.8 Release=1.4 Chorus=I+II".replace("_", " "),
    "Reverb_Mix=.4 Reverb_Size=.9".replace("_", " "))
add("Arps", "Glassy Arp", M, ("Glassy plucked arpeggio", "Clear sparkling arpeggio over chords"),
    "Saw=.4 Pulse=.7 PWM=.3 Cutoff=3800 Resonance=.3 Env_Amount=.45 Attack=.002 Decay=.3 Sustain=.05 Release=.3 Chorus=I+II".replace("_", " "),
    "Arp_Mode=UP Arp_Rate=1/16 Arp_Octaves=3 Arp_Gate=45 Echo_Mix=.35 Echo_Sync=1/8. Echo_Feedback=.55 Reverb_Mix=.2".replace("_", " "))
add("Arps", "Sparkle Stairs", M, ("Bright high steps", "Sparkly high arp climbing through octaves"),
    "Saw=.5 Pulse=.6 PWM=.2 HPF=1 Cutoff=6500 Resonance=.25 Env_Amount=.3 Decay=.2 Sustain=0 Release=.25 Chorus=II".replace("_", " "),
    "Arp_Mode=UP/DOWN Arp_Rate=1/16 Arp_Octaves=4 Arp_Gate=35 Echo_Mix=.3 Echo_Sync=1/8. Reverb_Mix=.25".replace("_", " "))
add("Bass", "Chorus Bass", M, ("Soft chorus low end", "Low rounded poly bass with chorus width"),
    "Saw=.6 Pulse=.5 PWM=.2 Sub=.8 Cutoff=700 Resonance=.2 Env_Amount=.3 Decay=.5 Sustain=.5 Release=.15 Chorus=I".replace("_", " "))
add("Leads", "Poly Lead", M, ("Round singing lead", "Soft chorus lead that glides over chords"),
    "Saw=.8 Pulse=.4 PWM=.4 Cutoff=2800 Resonance=.25 Env_Amount=.3 Attack=.01 Decay=.5 Sustain=.75 Release=.3 LFO_Pitch=.1 Chorus=I+II".replace("_", " "),
    "Echo_Mix=.28 Echo_Feedback=.45 Reverb_Mix=.18".replace("_", " "))
add("Textures", "Slow Pulse Width", M, ("Breathing pulse width", "Evolving pad with strong pulse width motion"),
    "Saw=0 Pulse=.9 PWM=.9 Sub=.1 Cutoff=2200 Resonance=.2 Env_Amount=.1 Attack=1.5 Release=1.5 LFO_Rate=.2 Chorus=I+II".replace("_", " "),
    "Mod_Type=PHASER Mod_Mix=.3 Reverb_Mix=.3".replace("_", " "))
add("Keys", "Pulse Organ", M, ("Hollow organ chords", "Organ-like pulse chords with plenty of chorus"),
    "Saw=0 Pulse=.9 PWM=.1 Sub=.4 Cutoff=3500 Resonance=.05 Env_Amount=0 Attack=.005 Decay=.1 Sustain=1 Release=.08 Chorus=I+II".replace("_", " "),
    "Reverb_Mix=.2".replace("_", " "))
# ================================ PAD POLY ===================================
M = "PAD POLY"
add("Pads", "Sunset Pad", M, ("Slow sunlit pad", "Evolving wide pad with phase modulation"),
    "A_Wave=SAW+PULSE B_Wave=SAW B_Level=.6 B_Fine=.1 Cutoff=2000 Resonance=.15 Env_Amount=.25 Attack=1 Release=1.4 LFO_Rate=.3",
    "Reverb_Mix=.35 Reverb_Size=.85 Mod_Type=CHORUS Mod_Mix=.35")
add("Pads", "Velvet Drift", M, ("Soft drifting velvet", "Dark smooth pad for ballads"),
    "A_Wave=PULSE B_Wave=TRI B_Level=.7 Cutoff=1100 Resonance=.1 Env_Amount=.2 Attack=1.3 Release=1.8",
    "Reverb_Mix=.4 Echo_Mix=.2 Echo_Sync=1/4")
add("Pads", "Phase Bloom", M, ("Opening and metallic", "Pad that blooms through phase modulation"),
    "A_Wave=SAW B_Wave=SQR B_Level=.5 PM_Env>A_Freq=.5 PM_B>A_Freq=.4 Cutoff=2600 Resonance=.2 Attack=.9 Release=1.2 Filter_Decay=1.2",
    "Reverb_Mix=.3 Mod_Type=PHASER Mod_Mix=.3")
add("Keys", "Breath Keys", M, ("Soft airy keys", "Mellow chord keys with a slow bloom"),
    "A_Wave=PULSE B_Wave=TRI B_Level=.5 Cutoff=1800 Env_Amount=.35 Attack=.04 Release=.6 Filter_Decay=.6",
    "Reverb_Mix=.25")
add("Leads", "Sync Cry", M, ("Tearing hard sync", "Hard sync lead with a vocal bite"),
    "A_Wave=SAW B_Wave=SAW B_Level=.7 Sync=ON B_Freq=.55 PM_Env>A_Freq=.2 Cutoff=3800 Resonance=.3 Env_Amount=.4 Attack=.005 Release=.3",
    "Echo_Mix=.3 Echo_Sync=1/8. Reverb_Mix=.12")
add("Arps", "Phase Arp", M, ("Shimmering plucks", "Metallic arpeggio plucks"),
    "A_Wave=SAW B_Wave=SQR B_Level=.5 PM_Env>A_Freq=.4 Cutoff=3000 Env_Amount=.5 Attack=.002 Release=.3 Filter_Decay=.2",
    "Arp_Mode=UP Arp_Rate=1/16 Arp_Octaves=2 Arp_Gate=45 Echo_Mix=.3 Echo_Sync=1/8. Reverb_Mix=.2")
add("Textures", "Slow Glass", M, ("Cold and wide", "Long glassy drone"),
    "A_Wave=PULSE B_Wave=SQR B_Level=.4 B_Fine=.2 PM_B>A_Freq=.5 PM_B>Filter=.3 Cutoff=3600 Attack=2 Release=2 LFO_Rate=.15 LFO>Width=.6",
    "Reverb_Mix=.45 Reverb_Size=.9 Echo_Mix=.25")
add("Bass", "Phase Low", M, ("Round and deep", "Pad-engine low sustained bass"),
    "A_Wave=PULSE B_Wave=TRI B_Level=.8 Cutoff=600 Env_Amount=.3 Attack=.01 Release=.2 Filter_Decay=.3")
add("Pads", "Wide Ensemble", M, ("Detuned ensemble", "Wide ensemble pad for big chords"),
    "A_Wave=SAW+PULSE B_Wave=SAW B_Level=.9 B_Fine=.18 Cutoff=2800 Resonance=.1 Attack=.7 Release=1",
    "Mod_Type=CHORUS Mod_Mix=.45 Reverb_Mix=.3")
add("Keys", "Plastic Bell", M, ("Soft bell tone", "Round bell-like keys with phase modulation"),
    "A_Wave=SAW B_Wave=TRI B_Level=.4 B_Freq=.75 PM_B>A_Freq=.35 Cutoff=4000 Env_Amount=.4 Attack=.002 Release=.8 Filter_Decay=.7",
    "Reverb_Mix=.3 Echo_Mix=.2")

# ================================ SCREAMER ===================================
M = "SCREAMER"
add("Leads", "Scream Lead", M, ("Raw and aggressive", "Screaming dual filter lead"),
    "VCO1_Wave=SAW VCO2_Wave=SAW VCO2_Level=.7 VCO2_Fine=.1 LP_Cutoff=3200 LP_Peak=.45 HP_Cutoff=300 Scream=.6 Env>LP=.4 Attack=.005 Release=.25",
    "Echo_Mix=.3 Echo_Sync=1/8. Reverb_Mix=.15")
add("Bass", "Grind Bass", M, ("Dirty and heavy", "Heavy distorted bass for hard hits"),
    "VCO1_Wave=SAW VCO1_Range=16' VCO2_Wave=PULSE VCO2_Level=.6 LP_Cutoff=700 LP_Peak=.4 HP_Cutoff=40 Scream=.8 Env>LP=.5 Decay=.25 Sustain=.5 Release=.1",
    "Pump_Source=BOTH Pump_Depth=.55")
add("Leads", "Ring Bite", M, ("Metallic ring tone", "Ring-modulated bell lead"),
    "VCO1_Wave=PULSE VCO2_Wave=RING VCO2_Level=.8 VCO2_Interval=7 LP_Cutoff=4500 LP_Peak=.3 Scream=.3 Attack=.005 Release=.3",
    "Reverb_Mix=.2 Echo_Mix=.25")
add("Textures", "Whistle Rise", M, ("Rising whistle", "Resonant whistling sweeps"),
    "VCO1_Wave=PULSE VCO2_Wave=SAW VCO2_Level=.3 LP_Cutoff=1500 LP_Peak=.8 HP_Cutoff=400 HP_Peak=.6 Env>LP=.8 Attack=.8 Release=1",
    "Reverb_Mix=.4 Echo_Mix=.3")
add("Bass", "Pulse Crush", M, ("Thin crushed pulse", "Mid-range pulse bass with grit"),
    "VCO1_Wave=PULSE VCO1_Range=16' VCO2_Wave=PULSE VCO2_Level=.5 LP_Cutoff=1200 LP_Peak=.3 Scream=.5 Env>LP=.6 Decay=.18 Sustain=.2 Release=.1")
add("Keys", "Rough Stab", M, ("Short rough stab", "Tight hit for chord riffs"),
    "VCO1_Wave=SAW VCO2_Wave=PULSE VCO2_Level=.6 LP_Cutoff=1800 LP_Peak=.3 Env>LP=.6 Decay=.15 Sustain=0 Release=.12",
    "Echo_Mix=.2 Reverb_Mix=.1")
add("Leads", "Slide Cry", M, ("Slippery and loud", "Gliding mono lead for loud solos"),
    "VCO1_Wave=SAW VCO2_Wave=SAW VCO2_Level=.8 VCO2_Fine=.15 LP_Cutoff=2600 LP_Peak=.4 Scream=.4 Glide=.3 Attack=.01 Release=.3",
    "Echo_Mix=.3 Reverb_Mix=.2")
add("Textures", "Broken Radio", M, ("Static and strange", "Noisy detuned drone"),
    "VCO1_Wave=PULSE VCO2_Wave=RING VCO2_Level=.7 VCO2_Interval=5 Noise=.5 LP_Cutoff=2500 LP_Peak=.6 HP_Cutoff=800 Scream=.7 Attack=1 Release=1.5",
    "Reverb_Mix=.4 Mod_Type=FLANGER Mod_Mix=.4")
add("Arps", "Zap Arp", M, ("Fast zappy steps", "Biting arpeggio with filter zaps"),
    "VCO1_Wave=PULSE VCO2_Wave=SAW VCO2_Level=.4 LP_Cutoff=1200 LP_Peak=.55 Env>LP=.7 Decay=.14 Sustain=0 Release=.1",
    "Arp_Mode=UP Arp_Rate=1/16 Arp_Octaves=2 Arp_Gate=40 Echo_Mix=.3 Echo_Sync=1/8.")
add("Bass", "Low Scream", M, ("Growling low voice", "Growling bass that opens on hard notes"),
    "VCO1_Wave=SAW VCO1_Range=32' VCO2_Wave=SAW VCO2_Level=.5 LP_Cutoff=450 LP_Peak=.5 Scream=.6 Env>LP=.5 Decay=.3 Sustain=.4")

# ================================ CUBE MONO ==================================
M = "CUBE MONO"
add("Bass", "Cube Sub", M, ("Tight deep sub", "Precise sub bass with a short bounce"),
    "Saw=.7 Pulse=.3 Sub=.9 Sub_Mode=-1_OCT Cutoff=380 Resonance=.2 Env_Amount=.3 Decay=.25 Release=.1",
    "Pump_Source=KICK Pump_Depth=.5")
add("Bass", "Acid Line", M, ("Resonant acid", "Slide and accent acid bass for patterns"),
    "Saw=.9 Pulse=0 Sub=.1 Cutoff=350 Resonance=.8 Env_Amount=.8 Decay=.2 Accent=.7 Glide=.1",
    "Echo_Mix=.2 Echo_Sync=1/8. Echo_Feedback=.4")
add("Bass", "Pulse Walk", M, ("Hollow walking bass", "Round pulse bass with pulse width motion"),
    "Saw=.2 Pulse=.8 PWM=.4 Sub=.5 Sub_Mode=-2_OCT Cutoff=600 Resonance=.25 Env_Amount=.35 Decay=.3 Glide=.12")
add("Leads", "Cube Lead", M, ("Plain and strong", "Direct mono lead with bright filter"),
    "Saw=.8 Pulse=.5 PWM=.3 Sub=.3 Cutoff=2800 Resonance=.25 Env_Amount=.4 Attack=.005 Decay=.4 Release=.2 VCA=ENV",
    "Echo_Mix=.3 Echo_Sync=1/8. Reverb_Mix=.15")
add("Leads", "Wobble Lead", M, ("Wobbling filter", "Lead with tempo-free LFO filter wobble"),
    "Saw=.8 Pulse=.3 Cutoff=1400 Resonance=.4 LFO_Rate=.5 LFO>Filter=.6 Attack=.01 Release=.2",
    "Echo_Mix=.25 Reverb_Mix=.15")
add("Bass", "Dub Boom", M, ("Long low boom", "Long pitched sub for slow tracks"),
    "Saw=.4 Pulse=.1 Sub=1 Sub_Mode=-1_OCT Cutoff=220 Resonance=.15 Env_Amount=.2 Decay=.8 Release=.4")
add("Arps", "Cube Arp", M, ("Dry digital steps", "Dry mono arpeggio"),
    "Saw=.6 Pulse=.6 PWM=.2 Cutoff=1600 Resonance=.35 Env_Amount=.55 Decay=.15 Release=.1",
    "Arp_Mode=UP/DOWN Arp_Rate=1/16 Arp_Octaves=2 Arp_Gate=40 Echo_Mix=.28 Echo_Sync=1/8.")
add("Textures", "Sample And Hold", M, ("Random burbles", "Random stepped filter bubbling"),
    "Saw=.7 Pulse=.3 Cutoff=900 Resonance=.55 LFO_Rate=.7 LFO_Shape=S&H LFO>Filter=.7 LFO>Pitch=.1",
    "Reverb_Mix=.3 Echo_Mix=.3")
add("Bass", "Gate Bass", M, ("Hard on-off gate", "Gated bass that follows the note length"),
    "Saw=.8 Pulse=.5 Sub=.4 Cutoff=900 Resonance=.2 Env_Amount=.2 VCA=GATE",
    "Pump_Source=KICK Pump_Depth=.55")
add("Leads", "Square Pop", M, ("Poppy and clear", "Plucky square lead"),
    "Saw=0 Pulse=.9 PWM=.2 Sub=.2 Cutoff=2200 Resonance=.2 Env_Amount=.5 Decay=.18 Release=.1 VCA=ENV",
    "Echo_Mix=.3 Reverb_Mix=.1")
# ================================= DUO CAT ===================================
M = "DUO CAT"
add("Leads", "Duo Lead", M, ("Biting and bright", "Two-oscillator mono lead with sync option"),
    "Osc1_Wave=SAW Osc2_Wave=SAW Osc2_Interval=0 Osc2_Detune=8 Osc2_Level=.8 Sub=.2 Cutoff=3500 Resonance=.3 Slope=24_dB Env_Amount=.4 Attack=.005 Decay=.4 Sustain=.7 Release=.25",
    "Echo_Mix=.3 Echo_Sync=1/8. Echo_Feedback=.45 Reverb_Mix=.15")
add("Leads", "Sync Sweep", M, ("Classic sync tearing", "Sync lead that sweeps with the envelope"),
    "Osc1_Wave=SAW Osc2_Wave=SAW Sync=ON Osc2_Interval=7 Osc2_Level=.8 Cutoff=5000 Resonance=.2 Slope=12_dB Env_Amount=.5 Decay=.3 Sustain=.6 Release=.2",
    "Echo_Mix=.25 Reverb_Mix=.12")
add("Bass", "Cat Bass", M, ("Thumping and tight", "Dual-oscillator tight bass"),
    "Osc1_Wave=SAW Osc2_Wave=PULSE Osc2_Interval=-12 Osc2_Level=.8 Sub=.5 Cutoff=500 Resonance=.35 Slope=24_dB Env_Amount=.6 Decay=.2 Sustain=.3 Release=.1",
    "Pump_Source=KICK Pump_Depth=.5")
add("Bass", "Fat Duo", M, ("Fat and thick", "Fat detuned bass with fat mode"),
    "Osc1_Wave=SAW Osc2_Wave=SAW Osc2_Detune=14 Osc2_Level=.9 Sub=.6 Fat=.8 Cutoff=800 Resonance=.2 Slope=24_dB Env_Amount=.35 Decay=.4 Sustain=.5 Release=.15")
add("Keys", "Duo Brass", M, ("Brassy swell", "Warm brass-like chord swell"),
    "Osc1_Wave=SAW Osc2_Wave=SAW Osc2_Detune=10 Osc2_Level=.9 Cutoff=1500 Resonance=.15 Slope=24_dB Env_Amount=.6 Attack=.08 Decay=.5 Sustain=.6 Release=.3",
    "Reverb_Mix=.2")
add("Textures", "Fifth Drone", M, ("Open fifth drone", "Slow open fifth for dark scenes"),
    "Osc1_Wave=PULSE Osc2_Wave=PULSE Osc2_Interval=7 Osc2_Level=.9 Pulse_Width=.3 Cutoff=1200 Resonance=.2 Attack=1.2 Release=1.5 LFO_Rate=.3 LFO>Filter=.3",
    "Reverb_Mix=.4 Echo_Mix=.25")
add("Leads", "Pulse Cat", M, ("Reedy pulse", "Narrow pulse lead for melodies"),
    "Osc1_Wave=PULSE Osc2_Wave=PULSE Osc2_Detune=6 Pulse_Width=.25 Osc2_Level=.7 Cutoff=3200 Resonance=.25 Slope=12_dB Env_Amount=.3 Decay=.3 Sustain=.7 Release=.2 LFO_Rate=.4 LFO>Filter=.15",
    "Echo_Mix=.3 Reverb_Mix=.15")
add("Arps", "Duo Arp", M, ("Fast bright steps", "Straight bright arpeggio"),
    "Osc1_Wave=SAW Osc2_Wave=PULSE Osc2_Interval=12 Osc2_Level=.5 Cutoff=2600 Resonance=.3 Env_Amount=.5 Decay=.15 Sustain=0 Release=.1",
    "Arp_Mode=UP Arp_Rate=1/16 Arp_Octaves=2 Arp_Gate=45 Echo_Mix=.3 Echo_Sync=1/8.")
add("Keys", "Two Tone Stab", M, ("Short two-tone hit", "Chord stab with a stacked fifth"),
    "Osc1_Wave=SAW Osc2_Wave=SAW Osc2_Interval=7 Osc2_Level=.7 Cutoff=1800 Env_Amount=.55 Decay=.18 Sustain=0 Release=.15",
    "Pump_Source=BOTH Pump_Depth=.4 Reverb_Mix=.12")
add("Textures", "Noise Cat", M, ("Hissing wind", "Noisy filter breath"),
    "Osc1_Wave=SAW Osc2_Wave=SAW Osc2_Level=.2 Noise=.8 Cutoff=1500 Resonance=.6 Env_Amount=.5 Attack=.9 Release=1.2 LFO_Rate=.35 LFO>Filter=.4",
    "Reverb_Mix=.4")

# =============================== ANALOG KEYS =================================
M = "ANALOG KEYS"
add("Keys", "Plucky Digital Keys", M, ("Bell-like pluck", "Plucky electric keys with wave motion"),
    "Wave=.55 Wave_Env=.5 Twin_Detune=.2 Digital=.4 Cutoff=5000 Resonance=.15 Filter_Env=.4 Attack=.002 Decay=.8 Sustain=.1 Release=.5 Velocity=.7",
    "Echo_Mix=.2 Reverb_Mix=.25 Mod_Type=CHORUS Mod_Mix=.3")
add("Keys", "Glass Keys", M, ("Cold glassy keys", "Glass-like electric piano tones"),
    "Wave=.7 Wave_Env=.4 Twin_Detune=.15 Digital=.7 Cutoff=7000 Filter_Env=.2 Attack=.002 Decay=1 Sustain=.1 Release=.7",
    "Reverb_Mix=.3 Echo_Mix=.2")
add("Arps", "Motion Arp", M, ("Moving rhythmic steps", "Arp with a gated motion lane filter"),
    "Wave=.5 Twin_Detune=.25 Cutoff=3000 Resonance=.3 Filter_Env=.3 Decay=.4 Sustain=.3 Release=.3 Motion=.7 Motion_Dest=BOTH Motion_Rate=1/16 Motion_Lane=ZIGZAG",
    "Arp_Mode=UP Arp_Rate=1/16 Arp_Octaves=2 Echo_Mix=.3 Echo_Sync=1/8. Reverb_Mix=.2")
add("Pads", "Motion Pad", M, ("Slowly shifting", "Evolving pad with smooth motion"),
    "Wave=.4 Twin_Detune=.4 Cutoff=2500 Filter_Env=.2 Attack=.9 Decay=1.5 Sustain=.8 Release=1.3 Motion=.6 Motion_Dest=CUTOFF Motion_Rate=1/4 Motion_Smooth=.9 Motion_Lane=TRIANGLE",
    "Reverb_Mix=.4 Mod_Type=CHORUS Mod_Mix=.35")
add("Keys", "Warm Analog Keys", M, ("Round and warm", "Warm vintage-like keys for chords"),
    "Wave=.3 Twin_Detune=.15 Sub=.3 Cutoff=2200 Drive=.2 Filter_Env=.3 Attack=.004 Decay=.9 Sustain=.35 Release=.4",
    "Mod_Type=CHORUS Mod_Mix=.3 Reverb_Mix=.2")
add("Bass", "Key Bass", M, ("Punchy key bass", "Punchy bass played from keys"),
    "Wave=.3 Sub=.8 Twin_Detune=.1 Cutoff=700 Resonance=.2 Drive=.3 Filter_Env=.5 Decay=.3 Sustain=.3 Release=.15",
    "Pump_Source=KICK Pump_Depth=.5")
add("Leads", "Wave Lead", M, ("Moving single-line lead", "Lead with wave position sweep"),
    "Wave=.6 Wave_Env=.7 Wave_LFO=.3 Twin_Detune=.3 Cutoff=4500 Resonance=.2 Filter_Env=.35 Attack=.01 Decay=.6 Sustain=.6 Release=.3",
    "Echo_Mix=.3 Echo_Sync=1/8. Reverb_Mix=.2")
add("Arps", "Gated Lane", M, ("Rhythmic gating", "Gated level motion for rhythmic chords"),
    "Wave=.5 Twin_Detune=.3 Cutoff=3500 Attack=.002 Decay=1 Sustain=.8 Release=.2 Motion=.9 Motion_Dest=LEVEL Motion_Rate=1/16 Motion_Lane=GATED",
    "Reverb_Mix=.2 Echo_Mix=.25 Echo_Sync=1/8.")
add("Textures", "Random Walk", M, ("Random drifting", "Random motion for texture beds"),
    "Wave=.5 Twin_Detune=.35 Cutoff=2800 Resonance=.3 Attack=.6 Sustain=.8 Release=1 Motion=.8 Motion_Dest=BOTH Motion_Rate=1/8 Motion_Lane=RANDOM_A",
    "Reverb_Mix=.4 Echo_Mix=.3")
add("Keys", "Digital Bell", M, ("Clean bell hit", "High clean bell keys"),
    "Wave=.8 Wave_Env=.3 Digital=.9 Twin_Detune=.1 Cutoff=9000 Attack=.001 Decay=1.4 Sustain=0 Release=1",
    "Reverb_Mix=.3 Echo_Mix=.2")

# ================================== VOCO =====================================
M = "VOCO"
add("Voices", "Robot Voice", M, ("Metal robot speech", "Vocoder robot voice from the voice input"),
    "Mode=VOCODER Carrier=SAW+HISS Source=BOTH Bandwidth=.55 Input_Gain=.7 Sibilance=.6 Level=.8 Brightness=.2 Attack=.01 Release=.25",
    "Echo_Mix=.15 Reverb_Mix=.15")
add("Voices", "Talking Machine", M, ("Synthetic speech", "Built-in speech formant machine"),
    "Mode=FORMANT Source=SPEECH Carrier=SAW Vowel=1 Vowel_LFO=.6 Vowel_Depth=.7 Attack=.02 Release=.3 Speech_Rate=4",
    "Echo_Mix=.25 Echo_Sync=1/8. Reverb_Mix=.2")
add("Voices", "Formant Lead", M, ("Vocal singing lead", "Tape-echoed formant lead"),
    "Mode=FORMANT Source=SPEECH Carrier=SAW Detune=.15 Vowel=0.5 Vowel_LFO=.35 Vowel_Depth=.4 Vibrato=.25 Attack=.03 Release=.35 Brightness=.15",
    "Echo_Mix=.4 Echo_Sync=1/8. Echo_Feedback=.55 Echo_Heads=1+2+3 Reverb_Mix=.2")
add("Voices", "Choir Vowels", M, ("Soft sung vowels", "Slow choir-like vowel pad"),
    "Mode=FORMANT Source=SPEECH Carrier=SAW Detune=.3 Vowel=2 Vowel_LFO=.2 Vowel_Depth=.8 Breath=.1 Attack=.7 Release=1.2",
    "Reverb_Mix=.4 Reverb_Size=.85 Mod_Type=CHORUS Mod_Mix=.3")
add("Voices", "Hiss Vocoder", M, ("Airy whisper", "Whispering vocoder with plenty of hiss"),
    "Mode=VOCODER Carrier=SAW+HISS Source=VOICE_IN Bandwidth=.7 Input_Gain=.8 Sibilance=.9 Dry_Carrier=.1 Attack=.01 Release=.2",
    "Reverb_Mix=.25")
add("Voices", "Pulse Talk", M, ("Buzzy talking pulse", "Thin vocoder with a pulse carrier"),
    "Mode=VOCODER Carrier=PULSE Source=BOTH Bandwidth=.4 Input_Gain=.7 Sibilance=.5 Brightness=.3 Attack=.01 Release=.2",
    "Echo_Mix=.2 Echo_Sync=1/8.")
add("Voices", "Deep Voice", M, ("Dark low speech", "Low shifted speech machine"),
    "Mode=FORMANT Source=SPEECH Carrier=SAW Formant_Shift=-5 Vowel=3 Vowel_LFO=.5 Vowel_Depth=.5 Attack=.02 Release=.3 Speech_Rate=2.5",
    "Echo_Mix=.2 Reverb_Mix=.25")
add("Voices", "Squeaky Voice", M, ("High squeaky speech", "Small high voice for playful hooks"),
    "Mode=FORMANT Source=SPEECH Carrier=PULSE Formant_Shift=6 Vowel=1.5 Vowel_LFO=.6 Vowel_Depth=.6 Vibrato=.3 Attack=.01 Release=.2 Speech_Rate=5",
    "Echo_Mix=.3 Echo_Sync=1/8.")
add("Textures", "Whisper Pad", M, ("Breathy slow chord", "Slow breathy vowel bed"),
    "Mode=FORMANT Source=SPEECH Carrier=SAW+HISS Vowel=2.5 Vowel_LFO=.15 Vowel_Depth=.9 Breath=.6 Detune=.3 Attack=1.2 Release=1.5",
    "Reverb_Mix=.45 Reverb_Size=.9")
# ================================= POCKET ====================================
M = "POCKET"
add("Keys", "Pocket FM Keys", M, ("Tiny digital keys", "Plucky FM keys, bright and clean"),
    "Engine=FM Macro_1=.45 Macro_2=.4 Macro_3=.3 Attack=.002 Decay=.7 Sustain=.1 Release=.4 Cutoff=9000 Velocity=.7",
    "Reverb_Mix=.25 Echo_Mix=.2 Mod_Type=CHORUS Mod_Mix=.25")
add("Keys", "Bell FM", M, ("Metallic bell", "Inharmonic FM bell"),
    "Engine=FM Macro_1=.7 Macro_2=.6 Macro_3=.5 Attack=.001 Decay=1.5 Sustain=0 Release=1 Cutoff=12000",
    "Reverb_Mix=.35 Echo_Mix=.25")
add("Bass", "FM Bass", M, ("Hard digital bass", "Punchy FM bass"),
    "Engine=FM Macro_1=.3 Macro_2=.5 Macro_3=.2 Attack=.001 Decay=.25 Sustain=.2 Release=.1 Cutoff=3000 Transpose=-12",
    "Pump_Source=KICK Pump_Depth=.5")
add("Keys", "String Pluck", M, ("Plucked string", "Karplus plucked string guitar-like tones"),
    "Engine=STRING Macro_1=.6 Macro_2=.5 Macro_3=.3 Attack=.001 Decay=1.2 Sustain=0 Release=.6 Cutoff=7000",
    "Reverb_Mix=.25 Echo_Mix=.25 Echo_Sync=1/8.")
add("Arps", "Pluck Arp", M, ("Bright plucked steps", "Plucked string arpeggio"),
    "Engine=STRING Macro_1=.5 Macro_2=.6 Decay=.6 Sustain=0 Release=.4 Cutoff=8000",
    "Arp_Mode=UP Arp_Rate=1/16 Arp_Octaves=2 Arp_Gate=60 Echo_Mix=.35 Echo_Sync=1/8. Reverb_Mix=.2")
add("Bass", "String Bass", M, ("Woody low string", "Low plucked bass"),
    "Engine=STRING Macro_1=.4 Macro_2=.3 Decay=.7 Sustain=0 Release=.3 Cutoff=2500 Transpose=-12",
    "Reverb_Mix=.1")
add("Drums", "Pocket Drums", M, ("Tiny drum voice", "Pitched small drum hits"),
    "Engine=DRUM Macro_1=.5 Macro_2=.4 Macro_3=.4 Attack=.001 Decay=.25 Sustain=0 Release=.2 Cutoff=12000",
    "Reverb_Mix=.1")
add("Textures", "Crushed Sample", M, ("Lo-fi grit", "Lo-fi crunchy sample engine pad"),
    "Engine=SAMPLE Macro_1=.5 Macro_2=.5 Macro_3=.4 Lo-Fi=.7 Attack=.2 Decay=1 Sustain=.6 Release=.8 Cutoff=5000",
    "Reverb_Mix=.3 Echo_Mix=.3")
add("Leads", "Fold Lead", M, ("Folded harmonics", "Bright wavefolded FM lead"),
    "Engine=FM Macro_1=.35 Macro_2=.7 Macro_3=.4 Fold=.6 Attack=.005 Decay=.4 Sustain=.6 Release=.25 Vibrato=.2 Cutoff=8000",
    "Echo_Mix=.3 Echo_Sync=1/8. Reverb_Mix=.15")
add("Pads", "Spread Strings", M, ("Wide plucked wash", "Spread strings that ring together"),
    "Engine=STRING Macro_1=.8 Macro_2=.6 Spread=.8 Attack=.02 Decay=3 Sustain=.6 Release=1.5 Cutoff=9000",
    "Reverb_Mix=.4 Mod_Type=CHORUS Mod_Mix=.3")

# ================================== BOOM =====================================
M = "BOOM"
add("Drums", "Boom Kit", M, ("Deep round kit", "Round low kick, snare, clap and hats"),
    "Kick_Tune=48 Kick_Decay=.9 Kick_Punch=.5 Snare_Tone=190 Snare_Snap=.5 Snare_Decay=.25",
    "Reverb_Mix=.1")
add("Drums", "Long Boom", M, ("Long sub kick", "Very long low boom kick for slow sections"),
    "Kick_Tune=40 Kick_Decay=1.5 Kick_Punch=.3 Snare_Tone=170 Snare_Decay=.3 Drive=.2",
    "Reverb_Mix=.12")
add("Drums", "Tight Boom", M, ("Short and tight", "Tight short kit for fast patterns"),
    "Kick_Tune=55 Kick_Decay=.35 Kick_Punch=.7 Snare_Tone=210 Snare_Snap=.7 Snare_Decay=.15 C.Hat_Decay=.04 O.Hat_Decay=.3 Drive=.15")
add("Drums", "Dusty Boom", M, ("Soft and worn", "Soft saturated kit with a vintage feel"),
    "Kick_Tune=46 Kick_Decay=.8 Kick_Punch=.35 Snare_Tone=180 Snare_Snap=.3 Snare_Decay=.3 Hat_Tone=.3 Drive=.55",
    "Reverb_Mix=.1")
add("Drums", "Clap Room", M, ("Roomy claps", "Wide clap-centred kit"),
    "Kick_Tune=50 Kick_Decay=.7 Clap_Decay=.6 Clap_Spread=.8 Snare_Decay=.2 Hat_Level=.6",
    "Reverb_Mix=.25 Reverb_Size=.7")
add("Drums", "Boom Toms", M, ("Pitched toms", "Tom-heavy kit for fills"),
    "Kick_Tune=68 Kick_Decay=.3 Kick_Punch=.9 Snare_Tone=260 Snare_Snap=.2 Snare_Decay=.45 Tom_Tune=130 Tom_Decay=.6 Perc_Tune=500 Perc_Level=.8",
    "Reverb_Mix=.15")
add("Drums", "Hat Shimmer", M, ("Bright open hats", "Bright hat-forward kit"),
    "Kick_Tune=52 Kick_Decay=.6 Hat_Tone=.8 C.Hat_Decay=.06 O.Hat_Decay=.7 Hat_Level=.9",
    "Reverb_Mix=.1")
add("Drums", "Pump Kick", M, ("Kick only focus", "Kick-led kit for French touch sidechain"),
    "Kick_Tune=50 Kick_Decay=.7 Kick_Punch=.6 Snare_Tone=200 Hat_Level=.4 Drive=.2",
    "Pump_Source=KICK Pump_Depth=.2")

# ================================== SNAP =====================================
M = "SNAP"
add("Drums", "Snap Kit", M, ("Crisp punchy kit", "Punchy kit with crisp noisy hats"),
    "Kick_Tune=55 Kick_Decay=.5 Kick_Punch=.7 Snare_Tone=220 Snare_Snap=.7 Snare_Decay=.2",
    "Reverb_Mix=.1")
add("Drums", "Snap Hard", M, ("Hard and loud", "Harder kit with drive"),
    "Kick_Tune=58 Kick_Decay=.45 Kick_Punch=.9 Snare_Tone=240 Snare_Snap=.9 Snare_Decay=.18 Drive=.5",
    "Reverb_Mix=.08")
add("Drums", "Snap Dance", M, ("Four on the floor", "Dance kit with open hat swing"),
    "Kick_Tune=52 Kick_Decay=.55 Kick_Punch=.65 O.Hat_Decay=.5 Hat_Tone=.7 Hat_Level=.8 Clap_Decay=.3",
    "Pump_Source=KICK Pump_Depth=.15")
add("Drums", "Snap Rim", M, ("Dry and woody", "Dry rim-and-tom kit"),
    "Kick_Tune=48 Kick_Decay=.35 Rim_Tone=.7 Tom_Tune=150 Tom_Decay=.3 Perc_Level=.9 Snare_Decay=.12")
add("Drums", "Snap Wide", M, ("Wide and roomy", "Roomy kit with long reverb"),
    "Kick_Tune=54 Kick_Decay=.55 Snare_Decay=.35 Clap_Spread=.9 Clap_Decay=.5",
    "Reverb_Mix=.3 Reverb_Size=.8")
add("Drums", "Snap Perc", M, ("Percussive toms", "Perc and tom heavy loop kit"),
    "Kick_Tune=50 Kick_Decay=.4 Tom_Tune=170 Tom_Decay=.4 Perc_Tune=800 Perc_Decay=.3 Perc_Level=1",
    "Reverb_Mix=.12")
add("Drums", "Snap Lo", M, ("Lower and heavier", "Low tuned kit for halftime"),
    "Kick_Tune=42 Kick_Decay=.8 Kick_Punch=.5 Snare_Tone=160 Snare_Decay=.3 Drive=.3",
    "Reverb_Mix=.1")
add("Drums", "Snap Clean", M, ("Clean modern", "Clean transparent kit"),
    "Kick_Tune=56 Kick_Decay=.4 Kick_Punch=.6 Snare_Snap=.55 Hat_Tone=.6 Drive=0")

# ================================== PIANO ====================================
M = "PIANO"
add("Keys", "Warm Piano", M, ("Soft felt piano", "Warm piano chords for ballads"),
    "Hardness=.35 Tone=.45 Ring_Time=5 Felt=.5 Soundboard=.6",
    "Reverb_Mix=.25 Reverb_Size=.7")
add("Keys", "Bright Piano", M, ("Clear and hard", "Bright piano that cuts through"),
    "Hardness=.75 Tone=.7 Ring_Time=4 Hammer_Noise=.4 Soundboard=.5",
    "Reverb_Mix=.18")
add("Keys", "Felt Piano", M, ("Intimate and muted", "Close muted felt piano"),
    "Hardness=.15 Tone=.3 Ring_Time=3 Felt=.9 Hammer_Noise=.1",
    "Reverb_Mix=.2")
add("Keys", "Honky Piano", M, ("Detuned saloon", "Detuned old-time piano"),
    "Hardness=.6 Tone=.6 String_Detune=.7 Inharmonicity=.5 Ring_Time=3",
    "Reverb_Mix=.12")
add("Keys", "Wide Piano", M, ("Wide stereo piano", "Wide stereo piano with long tail"),
    "Hardness=.5 Tone=.55 Ring_Time=8 Stereo_Width=.9 Pedal=DOWN",
    "Reverb_Mix=.3 Reverb_Size=.8")
add("Keys", "Tremolo Keys", M, ("Pulsing tremolo", "Piano with tremolo for dreamy sections"),
    "Hardness=.3 Tone=.4 Ring_Time=6 Tremolo=.6",
    "Mod_Type=CHORUS Mod_Mix=.3 Reverb_Mix=.25")
add("Keys", "Dry Piano", M, ("Dry and close", "Short dry piano for rhythm parts"),
    "Hardness=.6 Tone=.5 Ring_Time=1.5 Damper=.3 Soundboard=.3",
    "Reverb_Mix=.05")
add("Keys", "Echo Piano", M, ("Echoing dreamy", "Tape-echoed piano"),
    "Hardness=.4 Tone=.5 Ring_Time=6",
    "Echo_Mix=.4 Echo_Sync=1/8. Echo_Feedback=.55 Echo_Heads=1+2+3 Reverb_Mix=.25")
# ================================== SONGS ====================================
FOUR = dict(kick="x...x...x...x...", clap="....x.......x...", chat="..x...x...x...x.", ohat="..x.......x.....")
HALF = dict(kick="x.....x...x.....", snare="........x.......", chat="x.x.x.x.x.x.x.x.", rim="..x.......x...x.")
FUNK = dict(kick="x..x..x...x..x..", snare="....x.......x..x", chat="x.xxx.xxx.xxx.xx", ohat="......x.......x.")
BEAT = dict(kick="x.......x.x.....", snare="....x.......x...", chat="xxxxxxxxxxxxxxxx", tom=".............x.x")
SONG_G = "Layers=STACK Seq=ON Seq_Rate=1/16 Seq_Length=16 Seq_Target=A "


def song(name, desc, a, ap, b, bp, notes, drum, g, length=16):
    add("Songs", name, a, desc, ap, SONG_G + "Seq_Length=%d " % length + g, b=(b, bp),
        extra={**seq(notes), **drums(**drum)})


song("Sunset Drive", ("Full song groove: round bass, boom kit, tape echo", "Complete bass-and-drums scene with French touch pump"),
     "LADDER MONO", "Range=32' Osc1_Wave=SQR Osc2_Wave=SAW Osc1_Level=.8 Osc2_Level=.5 Osc3_Level=.2 Cutoff=520 Resonance=.3 Env_Amount=.45 Decay=.3 Sustain=.4 Release=.1 Drive=.3 Glide=.1",
     "BOOM", "Kick_Tune=50 Kick_Decay=.7 Snare_Decay=.2",
     "a1* . a1 . a2 . a1 g1 a1* . a1 . c2 . e2 g1", FOUR,
     "Echo_Mix=.2 Echo_Sync=1/8. Echo_Feedback=.4 Pump_Source=KICK Pump_Depth=.55 Reverb_Mix=.1")
song("Grapefruit House", ("Acid line over a pumping beat", "Acid bass groove with ratchets and slides"),
     "CUBE MONO", "Saw=.9 Pulse=0 Sub=.2 Cutoff=420 Resonance=.78 Env_Amount=.8 Decay=.22 Accent=.8 Glide=.1",
     "SNAP", "Kick_Tune=54 Kick_Decay=.5 Kick_Punch=.7",
     "e2* e2 . e3~ g2 . e2* e2:2 . d3~ e2 . b2* e2 . g3~", FOUR,
     "Pump_Source=BOTH Pump_Depth=.5 Echo_Mix=.2 Echo_Sync=1/8. Reverb_Mix=.1")
song("Velvet Night", ("Slow night groove with soft pad notes", "Slow half-time song with chorus pad and tape delay"),
     "CHORUS POLY", "Saw=.8 Pulse=.5 PWM=.4 Sub=.3 Cutoff=1800 Env_Amount=.3 Attack=.1 Decay=1 Sustain=.5 Release=.9 Chorus=I+II",
     "BOOM", "Kick_Tune=44 Kick_Decay=1 Snare_Decay=.3",
     "d3_ . . . a3 . . . f3_ . . . c3 . a3 .", HALF,
     "Seq_Rate=1/16 Echo_Mix=.3 Echo_Sync=1/4 Echo_Feedback=.5 Reverb_Mix=.3 Pump_Source=KICK Pump_Depth=.3")
song("Glass Chase", ("Glassy arpeggio scene with crisp drums", "Fast glassy sequence with accent and ratchet"),
     "ANALOG KEYS", "Wave=.7 Twin_Detune=.2 Digital=.6 Cutoff=5500 Filter_Env=.3 Decay=.4 Sustain=.1 Release=.3",
     "SNAP", "Kick_Tune=55 Snare_Snap=.6",
     "a3* c4 e4 a4 e4 c4 a3 c4* e4 g4 b4 g4 e4:2 g4 b3 d4", FUNK,
     "Echo_Mix=.35 Echo_Sync=1/8. Echo_Feedback=.5 Reverb_Mix=.2 Pump_Source=KICK Pump_Depth=.3")
song("Moonlit Talk", ("A voice machine speaks over a beat", "Speech machine melody with kick and snare"),
     "VOCO", "Mode=FORMANT Source=SPEECH Carrier=SAW Vowel=1 Vowel_LFO=.6 Vowel_Depth=.6 Detune=.2 Attack=.01 Release=.2 Speech_Rate=4",
     "BOOM", "Kick_Tune=50 Kick_Decay=.6",
     "e3 . e3 g3 . e3 . d3 e3 . g3 a3 . g3 e3 .", BEAT,
     "Echo_Mix=.35 Echo_Sync=1/8. Echo_Feedback=.5 Reverb_Mix=.2")
song("Pocket Parade", ("Small and bouncy march", "FM bounce with snappy kit"),
     "POCKET", "Engine=FM Macro_1=.4 Macro_2=.45 Macro_3=.3 Decay=.3 Sustain=0 Release=.2 Cutoff=9000",
     "SNAP", "Kick_Tune=56 Kick_Decay=.4",
     "c4 . g3 . c4 e4 . g4 f4 . c4 . a3 . c4 e4", FUNK,
     "Echo_Mix=.25 Echo_Sync=1/8. Reverb_Mix=.15 Mod_Type=CHORUS Mod_Mix=.25")
song("Slow Burn", ("Piano arpeggio with a heartbeat kick", "Piano pattern with a slow low kick and wide reverb"),
     "PIANO", "Hardness=.4 Tone=.5 Ring_Time=6 Felt=.4",
     "BOOM", "Kick_Tune=42 Kick_Decay=1.2",
     "a3 e4 a4 c5 a4 e4 a3 e4 f3 c4 f4 a4 f4 c4 g3 d4", dict(kick="x.......x.......", rim="........x.......", chat="..............x."),
     "Reverb_Mix=.35 Reverb_Size=.8 Echo_Mix=.25 Echo_Sync=1/4")
song("Chrome Highway", ("Aggressive night drive", "Screaming bass line with a hard kit"),
     "SCREAMER", "VCO1_Wave=SAW VCO1_Range=16' VCO2_Wave=PULSE VCO2_Level=.6 LP_Cutoff=900 LP_Peak=.4 HP_Cutoff=60 Scream=.7 Env>LP=.5 Decay=.2 Sustain=.3 Release=.1",
     "SNAP", "Kick_Tune=56 Kick_Punch=.9 Drive=.4",
     "g1* . g1 g1 . bb1 . g1 c2* . c2 . d2 . f2~", FOUR,
     "Pump_Source=BOTH Pump_Depth=.55 Echo_Mix=.15")
song("Cat Walk", ("Funky strut", "Duo synth bass groove with funk drums"),
     "DUO CAT", "Osc1_Wave=SAW Osc2_Wave=PULSE Osc2_Interval=-12 Osc2_Level=.8 Sub=.4 Cutoff=600 Resonance=.35 Slope=24_dB Env_Amount=.6 Decay=.18 Sustain=.2 Release=.1",
     "BOOM", "Kick_Tune=50 Kick_Decay=.5",
     "d2* . d2 . f2 d2 . a2 c3* . a2 . g2 f2 . d2", FUNK,
     "Echo_Mix=.15 Pump_Source=KICK Pump_Depth=.3 Reverb_Mix=.08")
song("Late Pump", ("Heavy sidechain breathing", "Strongly pumping saw stabs for a dance floor"),
     "CHORUS POLY", "Saw=.9 Pulse=.3 Cutoff=2200 Env_Amount=.3 Decay=.5 Sustain=.6 Release=.2 Chorus=II",
     "SNAP", "Kick_Tune=52 Kick_Decay=.55",
     ". . g3 . . . g3 . . . bb3 . . . bb3 .", FOUR,
     "Pump_Source=BOTH Pump_Depth=.8 Pump_Release=.28 Echo_Mix=.2 Echo_Sync=1/8. Reverb_Mix=.15")
song("Dream Machine", ("Floating arpeggio over soft drums", "Pad arpeggio scene with very long reverb"),
     "PAD POLY", "A_Wave=SAW+PULSE B_Wave=SAW B_Level=.5 PM_Env>A_Freq=.3 Cutoff=3000 Env_Amount=.4 Attack=.01 Release=.8 Filter_Decay=.5",
     "BOOM", "Kick_Tune=46 Kick_Decay=.8",
     "c4 g4 e5 g4 c4 g4 e5 g4 a3 e4 c5 e4 f3 c4 a4 c4", dict(kick="x.......x.......", chat="..x...x...x...x.", clap="........x......."),
     "Echo_Mix=.35 Echo_Sync=1/8. Echo_Feedback=.55 Reverb_Mix=.35 Reverb_Size=.9")
song("Tape Lounge", ("Tape-drenched lounge", "Warm keys with heavy tape echo and brush-like drums"),
     "ANALOG KEYS", "Wave=.3 Twin_Detune=.15 Cutoff=2200 Drive=.2 Decay=.9 Sustain=.35 Release=.4",
     "BOOM", "Kick_Tune=46 Snare_Decay=.15 Hat_Level=.5",
     "c3 . e3 . g3 . b3 . a3 . f3 . d3 . g3 .", HALF,
     "Echo_Mix=.45 Echo_Sync=1/8. Echo_Feedback=.65 Echo_Heads=1+2+3 Echo_Wow=.5 Echo_Drive=.45 Reverb_Mix=.2")
song("Paper Moon", ("Plucked strings and soft beat", "String pluck melody with simple kit"),
     "POCKET", "Engine=STRING Macro_1=.5 Macro_2=.5 Decay=.9 Sustain=0 Release=.5 Cutoff=7000",
     "BOOM", "Kick_Tune=48 Kick_Decay=.6 Hat_Level=.5",
     "e4 . g4 b4 . g4 e4 . d4 . f4 a4 . f4 d4 .", dict(kick="x.......x.x.....", snare="....x.......x...", chat="x.x.x.x.x.x.x.x."),
     "Echo_Mix=.3 Echo_Sync=1/8. Reverb_Mix=.25")
song("Neon Rain", ("Cold neon arpeggio over a beat", "Chorus arpeggio with rain-like reverb"),
     "CHORUS POLY", "Saw=.4 Pulse=.7 Cutoff=4200 Env_Amount=.4 Decay=.3 Sustain=0 Release=.3 Chorus=I+II",
     "SNAP", "Kick_Tune=54 Hat_Level=.8",
     "a3 c4 e4 a4 c5 a4 e4 c4 g3 b3 d4 g4 b4 g4 d4 b3", FOUR,
     "Echo_Mix=.35 Echo_Sync=1/8. Echo_Feedback=.5 Reverb_Mix=.3 Pump_Source=KICK Pump_Depth=.35")
song("Dusty Disco", ("Swinging disco bass", "Swung bass groove with a dusty kit"),
     "CUBE MONO", "Saw=.6 Pulse=.5 Sub=.5 Cutoff=650 Resonance=.3 Env_Amount=.5 Decay=.2 Glide=.05",
     "BOOM", "Kick_Tune=50 Kick_Decay=.5 Drive=.5",
     "f2* . f3 f2 . f3 . f2 eb2* . eb3 eb2 . eb3 . eb2", FOUR,
     "Seq_Swing=30 Pump_Source=KICK Pump_Depth=.35 Reverb_Mix=.1")
song("Laser Picnic", ("Playful bleeps and blips", "Bouncy lead over bright snappy drums"),
     "LADDER MONO", "Range=8' Osc1_Wave=PULSE Osc2_Wave=SAW Osc1_Level=.8 Osc2_Level=.4 Cutoff=2000 Resonance=.3 Env_Amount=.6 Decay=.14 Sustain=0 Release=.1",
     "SNAP", "Kick_Tune=56 Hat_Level=.8",
     "c4 e4 g4 e4 c5 g4 e4 g4 d4 f4 a4 f4 d5 a4 f4 a4", BEAT,
     "Echo_Mix=.35 Echo_Sync=1/8. Echo_Feedback=.5 Reverb_Mix=.15")
song("Heat Haze", ("Slow shimmering heat", "Drifting pad notes with sparse percussion"),
     "PAD POLY", "A_Wave=PULSE B_Wave=TRI B_Level=.6 Cutoff=1600 Env_Amount=.3 Attack=.8 Release=1.5",
     "BOOM", "Kick_Tune=44 Kick_Decay=1",
     "d3_ . . . . . . . f3_ . . . . . c3 .", dict(kick="x.............x.", perc=".......x........", ohat="..........x....."),
     "Echo_Mix=.35 Echo_Sync=1/4 Echo_Feedback=.55 Reverb_Mix=.4 Reverb_Size=.9")
song("Sunday Funk", ("Relaxed funky keys groove", "Keys and kit with a laid back swing"),
     "ANALOG KEYS", "Wave=.4 Twin_Detune=.2 Cutoff=3000 Filter_Env=.4 Decay=.4 Sustain=.2 Release=.2",
     "SNAP", "Kick_Tune=52 Snare_Snap=.6",
     "e3* . . e3 . g3 . . a3* . . g3 . e3 . d3", FUNK,
     "Seq_Swing=20 Echo_Mix=.2 Reverb_Mix=.12")
# ================================== LAYERS ===================================
def layer(cat, name, desc, a, ap, b, bp, g):
    add(cat, name, a, desc, ap, g, b=(b, bp))


layer("Leads", "Stacked Saws", ("Two leads at once", "Mono lead layered with a poly saw for width"),
      "LADDER MONO", "Range=8' Osc1_Wave=SAW Osc2_Wave=SAW Osc3_Wave=SAW Osc2_Detune=12 Cutoff=3000 Env_Amount=.3 Sustain=.8 Release=.25",
      "CHORUS POLY", "Saw=.8 Pulse=.3 Cutoff=3000 Attack=.02 Sustain=.8 Release=.3 Chorus=I+II",
      "Layers=STACK A_Pan=-.3 B_Pan=.3 B_Level=.6 Echo_Mix=.3 Echo_Sync=1/8. Reverb_Mix=.15")
layer("Pads", "Piano And Pad", ("Piano on a warm cloud", "Piano chords layered over a slow pad"),
      "PIANO", "Hardness=.4 Tone=.5 Ring_Time=6",
      "PAD POLY", "A_Wave=SAW+PULSE B_Wave=TRI B_Level=.6 Cutoff=1600 Attack=1 Release=1.5",
      "Layers=STACK A_Level=.8 B_Level=.5 Reverb_Mix=.35 Reverb_Size=.85")
layer("Keys", "Bell And Pad", ("Bell over wash", "Keys bell with a pad underneath"),
      "ANALOG KEYS", "Wave=.75 Digital=.8 Cutoff=8000 Decay=1.2 Sustain=0 Release=.8",
      "CHORUS POLY", "Saw=.7 Pulse=.4 Cutoff=2000 Attack=.8 Release=1.2 Chorus=I+II",
      "Layers=STACK B_Level=.55 Reverb_Mix=.3 Echo_Mix=.2")
layer("Bass", "Split Bass Lead", ("Bass low, lead high", "Keyboard split with bass on the left and lead on the right"),
      "DUO CAT", "Osc1_Wave=SAW Osc2_Wave=PULSE Osc2_Interval=-12 Osc2_Level=.8 Sub=.5 Cutoff=500 Resonance=.3 Env_Amount=.6 Decay=.2 Sustain=.3",
      "SCREAMER", "VCO1_Wave=SAW VCO2_Wave=SAW VCO2_Level=.7 LP_Cutoff=3000 LP_Peak=.35 Scream=.4 Attack=.005 Release=.25",
      "Layers=SPLIT Split_Point=60 Echo_Mix=.2 Echo_Sync=1/8. Reverb_Mix=.12")
layer("Keys", "Split Piano Bass", ("Piano with a bass hand", "Bass in the left hand and piano in the right"),
      "CUBE MONO", "Saw=.6 Pulse=.2 Sub=.8 Sub_Mode=-1_OCT Cutoff=500 Env_Amount=.3 Decay=.3",
      "PIANO", "Hardness=.45 Tone=.5 Ring_Time=5",
      "Layers=SPLIT Split_Point=57 Reverb_Mix=.2")
layer("Voices", "Voice Strings", ("Strings that talk", "Vowel voice over chorus strings"),
      "VOCO", "Mode=FORMANT Source=SPEECH Carrier=SAW Vowel=1.5 Vowel_LFO=.3 Vowel_Depth=.6 Detune=.25 Attack=.3 Release=.6",
      "CHORUS POLY", "Saw=.8 Pulse=.4 Cutoff=2200 Attack=.5 Release=.8 Chorus=I+II",
      "Layers=STACK A_Level=.6 B_Level=.65 Reverb_Mix=.35 Echo_Mix=.25")
layer("Arps", "Pocket And Keys", ("Two arp voices", "FM pluck and soft keys arpeggio together"),
      "POCKET", "Engine=FM Macro_1=.45 Macro_2=.4 Decay=.4 Sustain=0 Release=.3",
      "ANALOG KEYS", "Wave=.5 Twin_Detune=.25 Cutoff=3500 Decay=.4 Sustain=.1 Release=.3",
      "Layers=STACK B_Level=.5 Arp_Mode=UP Arp_Rate=1/16 Arp_Octaves=3 Arp_Gate=45 Echo_Mix=.35 Echo_Sync=1/8. Echo_Feedback=.55 Reverb_Mix=.2")
layer("Drums", "Two Kits", ("Both kits played together", "Both drum kits layered for thick hits"),
      "BOOM", "Kick_Tune=46 Kick_Decay=.8 Snare_Decay=.25",
      "SNAP", "Kick_Tune=58 Kick_Decay=.4 Snare_Snap=.7",
      "Layers=STACK B_Level=.5 Reverb_Mix=.1")
layer("Bass", "Sub And Saw", ("Sub plus growl", "Mono sub layered with a harsh saw"),
      "LADDER MONO", "Range=32' Osc1_Wave=SQR Osc2_Wave=TRI Osc1_Level=.8 Osc2_Level=.6 Osc3_Level=0 Cutoff=300 Env_Amount=.2 Decay=.3",
      "SCREAMER", "VCO1_Wave=SAW VCO1_Range=16' VCO2_Wave=SAW VCO2_Level=.5 LP_Cutoff=900 LP_Peak=.3 Scream=.6 Decay=.25 Sustain=.4",
      "Layers=STACK B_Level=.4 Pump_Source=KICK Pump_Depth=.5")
layer("Pads", "Voice Pad", ("Choir above the wash", "Vowel choir layered with a phase pad"),
      "PAD POLY", "A_Wave=PULSE B_Wave=TRI B_Level=.5 Cutoff=1800 Attack=1 Release=1.5",
      "VOCO", "Mode=FORMANT Source=SPEECH Carrier=SAW Vowel=2 Vowel_LFO=.2 Vowel_Depth=.7 Breath=.2 Attack=.8 Release=1.2",
      "Layers=STACK B_Level=.55 Reverb_Mix=.4 Reverb_Size=.9")

# ================================ extra arps ================================
add("Arps", "Chord Hits", "CHORUS POLY", ("Chord stabs on the beat", "Arp in chord mode for steady stabs"),
    "Saw=.7 Pulse=.5 Cutoff=2400 Env_Amount=.4 Decay=.2 Sustain=0 Release=.2 Chorus=II",
    "Arp_Mode=CHORD Arp_Rate=1/8 Arp_Gate=35 Pump_Source=CLOCK Pump_Depth=.5 Reverb_Mix=.15")
add("Arps", "Random Pearls", "POCKET", ("Random plucked pearls", "Random arp of bell tones"),
    "Engine=FM Macro_1=.6 Macro_2=.5 Decay=.6 Sustain=0 Release=.5",
    "Arp_Mode=RANDOM Arp_Rate=1/16 Arp_Octaves=3 Arp_Gate=40 Echo_Mix=.4 Echo_Sync=1/8. Echo_Feedback=.55 Reverb_Mix=.25")
add("Arps", "Swing Steps", "LADDER MONO", ("Swinging stair", "Swung arp for a shuffle feel"),
    "Range=8' Osc1_Wave=PULSE Osc2_Wave=SAW Osc1_Level=.8 Osc2_Level=.4 Cutoff=1800 Resonance=.3 Env_Amount=.55 Decay=.15 Sustain=0",
    "Arp_Mode=UP Arp_Rate=1/16 Arp_Octaves=2 Arp_Swing=30 Arp_Gate=50 Echo_Mix=.25 Echo_Sync=1/8.")
add("Arps", "Down Cascade", "ANALOG KEYS", ("Falling cascade", "Descending sparkling arp"),
    "Wave=.7 Digital=.6 Cutoff=7000 Decay=.5 Sustain=0 Release=.5",
    "Arp_Mode=DOWN Arp_Rate=1/16 Arp_Octaves=3 Arp_Gate=60 Echo_Mix=.35 Echo_Sync=1/8. Reverb_Mix=.3")
add("Textures", "Tape Wobble Keys", "PIANO", ("Warped broken tape", "Heavily wobbling tape piano"),
    "Hardness=.3 Tone=.4 Ring_Time=7",
    "Echo_Mix=.55 Echo_Sync=1/8. Echo_Feedback=.7 Echo_Wow=.9 Echo_Drive=.6 Echo_Heads=1+2+3 Reverb_Mix=.2")
add("Textures", "Sweep Wash", "CHORUS POLY", ("Filter sweep wash", "Pad with the master sweep pulled down"),
    "Saw=.8 Pulse=.6 Cutoff=4000 Attack=.8 Release=1.2 Chorus=I+II",
    "Sweep=-.5 Sweep_Res=.45 Reverb_Mix=.35 Pump_Source=CLOCK Pump_Depth=.5")

# =================================== output ==================================
TRIM = {}
tf = os.environ.get("PM_TRIM_FILE")
if tf and os.path.exists(tf):
    for line in open(tf):
        p = line.rstrip("\n").split("\t")
        if len(p) == 3:
            TRIM[p[0]] = (float(p[1]), float(p[2]))
for p in PRESETS:
    if p["name"] in TRIM:
        master, peak = TRIM[p["name"]]
        if peak > 1e-4:
            p["values"]["Master"] = master  # the test already proposes the next master
            if master >= 0.99 and peak < 0.45:  # out of master headroom: raise the layer levels too
                p["values"]["A Level"] = 1.0
                p["values"]["B Level"] = min(1.0, p["values"].get("B Level", DEFS["B Level"]) * 1.3)
names = [p["name"] for p in PRESETS]
assert len(names) == len(set(names)), "duplicate preset names"
init = {d["label"]: d["def"] for d in T["defs"]}
for p in PRESETS:
    for k in p["values"]:
        assert k in init, "unknown control %s in %s" % (k, p["name"])
    p["values"] = {k: round(v, 5) for k, v in p["values"].items()}
cats = []
for p in PRESETS:
    if p["category"] not in cats:
        cats.append(p["category"])
bank = {"app": "pomplemouse", "categories": cats,
        "init": {k: round(v, 5) for k, v in init.items()}, "presets": PRESETS}
json.dump(bank, open(OUT, "w"), indent=1)
print("wrote %s: %d presets" % (OUT, len(PRESETS)))
