//! Patch files and the native preset source of Circuits (milestone M7).
//!
//! A patch file is one JSON object, versioned (`"v": 1`), that holds everything a patch is: the blocks with their knob
//! positions, the cables, the eight role pins, a wrapped BENCH board's parts, and, optionally, the unit (AGE, TEMP,
//! WARM-UP, SERIAL, CHAOS) and the per-part wear overrides. It never holds DRAMA, the quality level or the loudness.
//! Reading is strict: a file with an unknown block, a cable to a jack that is not there, a board past the complexity
//! limit, a number out of range or a size past `MAX_JSON` is refused with a sentence and never panics.
//!
//! The preset sheet gets one list in this order: the factory patches (`assets/presets/circuits_patches.json`, made by
//! `factory()` and checked against the file by a test), the unit presets of the generic bank (Fresh, Aged, Climate)
//! and the player's own files in `saves/presets/circuits/`.
use super::blocks::*;
use super::collections;
use super::discrete::{Comp, Netlist, ELS, MAX_NL, MAX_NODES, MAX_PARTS};
use super::graph::{compile, Cable, Patch, MAX_BLOCKS, MAX_CABLES, PART_SLOTS, VOICE_BUDGET};
use super::params::{index_of, N_PINS, P_COLL, P_LEVEL, P_PIN, SERIAL_MAX, TEMP_MAX, TEMP_MIN};
use super::CircuitsApp;
use crate::app::{PresetEntry, PresetSource};
use crate::presets::bank::Bank;
use crate::presets::{slug, Rng};
use serde_json::{json, Map, Value};
use std::path::PathBuf;

/// The version of the patch file this build writes; a file with a larger one is refused.
pub const SCHEMA: u64 = 1;
/// A patch file is at most this many bytes.
pub const MAX_JSON: usize = 256 * 1024;
pub const MAX_NAME: usize = 24;
/// The environment controls a patch file may carry (never quality, loudness, collection or the role controls).
pub const UNIT_LABELS: [&str; 5] = ["Age", "Temp", "Warm-up", "Serial", "Chaos"];
/// The factory categories, in the order of the chips.
pub const CATEGORIES: [&str; 9] = ["LEADS", "BASS", "PADS", "KEYS", "FX", "DRONE", "PERC", "LAB", "BENCH"];
const UNIT_CATEGORIES: [&str; 3] = ["Fresh", "Aged", "Climate"];

/// One patch preset.
#[derive(Clone, Debug)]
pub struct PatchFile {
    pub name: String,
    pub category: String,
    pub character: String,
    pub purpose: String,
    pub patch: Patch,
    /// (label, 0..1) of `UNIT_LABELS`
    pub unit: Vec<(String, f32)>,
    /// (block, part slot, wear 0..1); block `MAX_BLOCKS` is the supply
    pub wear: Vec<(usize, usize, f32)>,
}

pub fn kind_of(name: &str) -> Option<Kind> {
    KINDS.iter().copied().chain(std::iter::once(Kind::Board)).find(|k| spec(*k).name == name)
}

fn board_value(n: &Netlist) -> Value {
    let comps: Vec<Value> = n.comps.iter().map(|c| json!({ "el": c.el.name(), "n": c.n.to_vec(), "v": c.value, "p": c.pos })).collect();
    json!({ "name": n.name, "comps": comps })
}

pub fn to_value(f: &PatchFile) -> Value {
    let nodes: Vec<Value> = f
        .patch
        .nodes
        .iter()
        .map(|n| {
            let s = spec(n.kind);
            let mut o = Map::new();
            o.insert("kind".into(), json!(s.name));
            o.insert("knob".into(), Value::from(n.knob[..s.knobs.len()].to_vec()));
            if let Some(b) = super::graph::node_net(n).filter(|_| n.kind == Kind::Board) {
                o.insert("board".into(), board_value(&b));
            }
            Value::Object(o)
        })
        .collect();
    let cables: Vec<Value> = f.patch.cables.iter().map(|c| json!([c.from, c.out, c.to, c.inp])).collect();
    let pins: Vec<Value> = f.patch.pins.iter().map(|p| p.map_or(Value::Null, |(b, k)| json!([b, k]))).collect();
    let mut unit = Map::new();
    for (l, v) in &f.unit {
        unit.insert(l.clone(), json!(*v));
    }
    let wear: Vec<Value> = f.wear.iter().map(|(b, p, w)| json!([b, p, w])).collect();
    json!({
        "v": SCHEMA, "name": f.name, "category": f.category, "character": f.character, "purpose": f.purpose,
        "mono": f.patch.mono, "nodes": nodes, "cables": cables, "pins": pins, "unit": Value::Object(unit), "wear": wear,
    })
}

pub fn to_json(f: &PatchFile) -> String {
    serde_json::to_string(&to_value(f)).unwrap_or_default()
}

fn num(v: &Value) -> Option<f32> {
    v.as_f64().filter(|x| x.is_finite()).map(|x| x as f32)
}
fn index(v: &Value, below: usize) -> Option<usize> {
    v.as_u64().filter(|x| (*x as usize) < below).map(|x| x as usize)
}
fn text(o: &Map<String, Value>, key: &str, max: usize, need: bool) -> Result<String, String> {
    match o.get(key) {
        Some(Value::String(s)) => {
            let t = s.trim();
            if t.chars().count() > max || (need && t.is_empty()) {
                Err(format!("'{key}' must be {}..{max} characters", u8::from(need)))
            } else {
                Ok(t.to_string())
            }
        }
        None if !need => Ok(String::new()),
        _ => Err(format!("'{key}' is missing or not text")),
    }
}

fn board_from(v: &Value) -> Result<Netlist, String> {
    let o = v.as_object().ok_or("a board is not an object")?;
    let name = text(o, "name", 24, false)?;
    let comps = o.get("comps").and_then(Value::as_array).ok_or("a board has no parts list")?;
    if comps.len() > MAX_PARTS {
        return Err(format!("a board has {} parts, at most {MAX_PARTS}", comps.len()));
    }
    let mut net = Netlist::named(&name);
    for c in comps {
        let co = c.as_object().ok_or("a part is not an object")?;
        let el_name = co.get("el").and_then(Value::as_str).ok_or("a part has no kind")?;
        let el = ELS.iter().copied().find(|e| e.name() == el_name).ok_or_else(|| format!("unknown part '{}'", el_name.chars().take(20).collect::<String>()))?;
        let pins = co.get("n").and_then(Value::as_array).ok_or("a part has no pins")?;
        if pins.len() != 4 {
            return Err("a part has four pin slots".into());
        }
        let mut n = [0u8; 4];
        for (i, p) in pins.iter().enumerate() {
            n[i] = index(p, MAX_NODES).ok_or("a pin is on a node that does not exist")? as u8;
        }
        let (def, lo, hi, _) = el.value();
        let value = match co.get("v") {
            None => def,
            Some(x) => num(x).ok_or("a part value is not a number")?,
        };
        let value = if hi > 0.0 { value.clamp(lo, hi) } else { 0.0 };
        let pos = match co.get("p") {
            None => 0.5,
            Some(x) => num(x).filter(|p| (0.0..=1.0).contains(p)).ok_or("a pot position is outside 0..1")?,
        };
        net.add(Comp { el, n, value, pos });
    }
    if net.nonlinear() > MAX_NL {
        return Err(format!("a board has {} devices, at most {MAX_NL}", net.nonlinear()));
    }
    Ok(net)
}

/// Reads one patch file. Every failure is a sentence; nothing here panics.
pub fn from_json(src: &str) -> Result<PatchFile, String> {
    if src.len() > MAX_JSON {
        return Err(format!("the file is {} bytes, at most {MAX_JSON}", src.len()));
    }
    let v: Value = serde_json::from_str(src).map_err(|e| format!("not a patch file: {e}"))?;
    let o = v.as_object().ok_or("a patch file is one JSON object")?;
    let ver = o.get("v").and_then(Value::as_u64).ok_or("no version")?;
    if ver == 0 || ver > SCHEMA {
        return Err(format!("made by a newer version of Circuits (file version {ver}, this one reads {SCHEMA})"));
    }
    let name = text(o, "name", MAX_NAME, true)?;
    let category = text(o, "category", 12, true)?;
    let character = text(o, "character", 24, false)?;
    let purpose = text(o, "purpose", 160, false)?;
    let nodes = o.get("nodes").and_then(Value::as_array).ok_or("no blocks")?;
    if nodes.is_empty() || nodes.len() > MAX_BLOCKS {
        return Err(format!("{} blocks, between 1 and {MAX_BLOCKS}", nodes.len()));
    }
    let mut patch = Patch { mono: o.get("mono").and_then(Value::as_bool).unwrap_or(false), ..Patch::default() };
    for n in nodes {
        let no = n.as_object().ok_or("a block is not an object")?;
        let kn = no.get("kind").and_then(Value::as_str).ok_or("a block has no kind")?;
        let kind = kind_of(kn).ok_or_else(|| format!("unknown block '{}'", kn.chars().take(20).collect::<String>()))?;
        let i = patch.add(kind);
        if let Some(k) = no.get("knob") {
            let k = k.as_array().ok_or("a block's knobs are not a list")?;
            if k.len() > spec(kind).knobs.len() {
                return Err(format!("{} has {} knobs, not {}", spec(kind).name, spec(kind).knobs.len(), k.len()));
            }
            for (j, x) in k.iter().enumerate() {
                patch.nodes[i].knob[j] = num(x).filter(|p| (0.0..=1.0).contains(p)).ok_or("a knob is outside 0..1")?;
            }
        }
        match (kind, no.get("board")) {
            (Kind::Board, Some(b)) => patch.nodes[i].board = Some(std::sync::Arc::new(board_from(b)?)),
            (Kind::Board, None) => {}
            (_, Some(_)) => return Err("only a BOARD block carries a board".into()),
            _ => {}
        }
    }
    let nb = patch.nodes.len();
    let cables = o.get("cables").and_then(Value::as_array).ok_or("no cables list")?;
    if cables.len() > MAX_CABLES {
        return Err(format!("{} cables, at most {MAX_CABLES}", cables.len()));
    }
    for c in cables {
        let a = c.as_array().filter(|a| a.len() == 4).ok_or("a cable is four numbers")?;
        let (from, to) = (index(&a[0], nb).ok_or("a cable starts at a block that does not exist")?, index(&a[2], nb).ok_or("a cable ends at a block that does not exist")?);
        let out = index(&a[1], spec(patch.nodes[from].kind).outs.len()).ok_or("a cable leaves a jack that does not exist")?;
        let inp = index(&a[3], spec(patch.nodes[to].kind).ins.len()).ok_or("a cable enters a jack that does not exist")?;
        patch.cables.push(Cable { from, out, to, inp });
    }
    if let Some(p) = o.get("pins") {
        let p = p.as_array().filter(|p| p.len() <= N_PINS).ok_or("pins are a list of eight")?;
        for (r, x) in p.iter().enumerate() {
            if x.is_null() {
                continue;
            }
            let a = x.as_array().filter(|a| a.len() == 2).ok_or("a pin is [block, knob]")?;
            let b = index(&a[0], nb).ok_or("a pin points at a block that does not exist")?;
            let k = index(&a[1], spec(patch.nodes[b].kind).knobs.len()).ok_or("a pin points at a knob that does not exist")?;
            patch.pins[r] = Some((b, k));
        }
    }
    let mut unit = Vec::new();
    if let Some(u) = o.get("unit") {
        for (l, x) in u.as_object().ok_or("the unit is not an object")? {
            if !UNIT_LABELS.contains(&l.as_str()) {
                return Err(format!("'{}' is not a part of a unit", l.chars().take(20).collect::<String>()));
            }
            unit.push((l.clone(), num(x).filter(|p| (0.0..=1.0).contains(p)).ok_or("a unit value is outside 0..1")?));
        }
    }
    let mut wear = Vec::new();
    if let Some(w) = o.get("wear") {
        let w = w.as_array().filter(|w| w.len() <= (MAX_BLOCKS + 1) * PART_SLOTS).ok_or("wear is a list")?;
        for x in w {
            let a = x.as_array().filter(|a| a.len() == 3).ok_or("a wear entry is [block, part, wear]")?;
            let b = index(&a[0], MAX_BLOCKS + 1).filter(|b| *b < nb || *b == MAX_BLOCKS).ok_or("a wear entry names a block that does not exist")?;
            let p = index(&a[1], PART_SLOTS).ok_or("a wear entry names a part that does not exist")?;
            wear.push((b, p, num(&a[2]).filter(|p| (0.0..=1.0).contains(p)).ok_or("a wear value is outside 0..1")?));
        }
    }
    compile(&patch, 1, VOICE_BUDGET)?;
    Ok(PatchFile { name, category, character, purpose, patch, unit, wear })
}

/// Reads a whole factory file: a JSON list of patch files.
pub fn parse_bank(src: &str) -> Result<Vec<PatchFile>, String> {
    let v: Value = serde_json::from_str(src).map_err(|e| format!("bad patch bank: {e}"))?;
    let list = v.as_array().ok_or("a patch bank is a list")?;
    list.iter().map(|p| from_json(&p.to_string()).map_err(|e| format!("{}: {e}", p.get("name").and_then(Value::as_str).unwrap_or("?")))).collect()
}

/// One line per patch, so a change of one preset is one line of the file.
pub fn bank_json(files: &[PatchFile]) -> String {
    let lines: Vec<String> = files.iter().map(|f| format!("  {}", to_json(f))).collect();
    format!("[\n{}\n]\n", lines.join(",\n"))
}

pub const FACTORY_JSON: &str = include_str!("../../../assets/presets/circuits_patches.json");

// ---- the factory bank, as code ----

/// (category, character, purpose) of each collection as a patch preset.
const SHELF: [(&str, &str, &str); 39] = [
    ("KEYS", "plain", "One sine core through a VCA: the part model on its own"),
    ("LEADS", "singing", "A saw through a ladder with two envelopes and a slow vibrato"),
    ("PADS", "wide", "Two cores into a state variable filter: the detune is the parts"),
    ("KEYS", "snappy", "A pulse and a snap envelope: wear changes the snap"),
    ("BASS", "round", "A saw and a ladder: the low end shows the supply sagging"),
    ("LEADS", "brassy", "Pulse and saw through a slow ladder: the swell is the recap"),
    ("PERC", "hissing", "Noise through a filter and a snap: hiss grows with age"),
    ("PADS", "bowed", "Two detuned saws, a filter and a slow vibrato"),
    ("LEADS", "echoing", "A lead into a bucket delay: a worn chip dulls and whines"),
    ("PADS", "lush", "Twin core, OTA filter and two bucket lines, one to each side"),
    ("KEYS", "bell", "A sine folded by its own envelope: the diode match sets the tone"),
    ("BENCH", "driven", "A bench board in the patch: an op-amp driven to its rails"),
    ("PERC", "rhythmic", "Hold a key: a clock plays five drum voices, each unit its own kit"),
    ("PADS", "string", "One master, dividers and three swept bucket lines: a string machine"),
    ("FX", "metallic", "A folded triangle through a lamp-and-cell gate into two springs"),
    ("KEYS", "pattern", "Hold a key: eight steps strike a lamp-and-cell gate, accents stack"),
    ("LEADS", "theremin", "Two hands set pitch and loudness through ASSIGN"),
    ("PERC", "rhythmic", "A clock, dividers and logic play a kick, a tom and a cowbell"),
    ("FX", "random", "Random voltages, a shift register and a comparator drive a filter"),
    ("FX", "swirling", "Thru-zero FM into a subharmonic mixer and a pole-mix filter"),
    ("KEYS", "organ", "A divider organ, a photocell vibrato and a cabinet whose speed ramps"),
    ("LEADS", "shifting", "A looping trapezoid sweeps a frequency shift under the key"),
    ("LEADS", "tube", "A saw with sliding copies through a tube stage and a swing amp"),
    ("LEADS", "expressive", "Ribbon for pitch, pressure for vibrato depth"),
    ("FX", "talking", "Noise talks through a vocoder, a resonant EQ and a fixed bank"),
    ("KEYS", "touch", "A touch plate dials a grit filter under the key's note"),
    ("FX", "resonant", "Two filters in a row: the multi-input, then the pole mix"),
    ("LEADS", "locked", "A saw through a phase-locked loop and a ladder high-pass"),
    ("PERC", "flam", "Two sweep drums, the second late by a gate delay"),
    ("FX", "stepping", "A switch steps the saw through a high-pass, a twin peak and a rectifier"),
    ("LEADS", "fuzzy", "A saw into a germanium fuzz, then an iron core"),
    ("PADS", "split", "A saw through a fixed filter bank and a width stage"),
    ("BASS", "gritty", "Two cores through a discrete mixer and a FET limiter"),
    ("FX", "inharmonic", "A sub-octave against a sine in a ring modulator: the diode match is the carrier leak"),
    ("BASS", "smooth", "A diode ladder beside a Sallen-Key and a soft clipper; the key's velocity opens the Sallen-Key"),
    ("PADS", "swirling", "A saw through a phaser and a flanger, panned by one slow LFO"),
    ("LEADS", "random", "Noise sampled on a clock and quantised plays the pitch"),
    ("LEADS", "gliding", "The key's pitch with a vibrato, slewed: the slew is the glide"),
    ("KEYS", "morphing", "A triangle and a saw crossfaded under an LFO into a four-quadrant VCA"),
];

fn title(s: &str) -> String {
    s.split(' ').map(|w| w.chars().next().into_iter().chain(w.chars().skip(1).flat_map(char::to_lowercase)).collect::<String>()).collect::<Vec<_>>().join(" ")
}

fn norm_age(years: f32) -> f32 {
    (1.0 + 9.0 * years / 60.0).log10()
}
fn norm_temp(c: f32) -> f32 {
    (c - TEMP_MIN) / (TEMP_MAX - TEMP_MIN)
}
fn norm_serial(n: u32) -> f32 {
    (n - 1) as f32 / (SERIAL_MAX - 1) as f32
}
fn r5(x: f32) -> f32 {
    (x * 1e5).round() / 1e5
}
fn unit(v: &[(&str, f32)]) -> Vec<(String, f32)> {
    v.iter().map(|(l, x)| (l.to_string(), r5(*x))).collect()
}
fn nth(p: &Patch, k: Kind, n: usize) -> usize {
    p.nodes.iter().enumerate().filter(|(_, b)| b.kind == k).nth(n).map(|(i, _)| i).unwrap_or(0)
}

fn file(name: &str, cat: &str, ch: &str, purpose: &str, patch: Patch) -> PatchFile {
    PatchFile { name: name.into(), category: cat.into(), character: ch.into(), purpose: purpose.into(), patch, unit: Vec::new(), wear: Vec::new() }
}

/// Every envelope of the patch slow and holding: a drone.
fn drone(mut p: Patch) -> Patch {
    for n in p.nodes.iter_mut().filter(|n| n.kind == Kind::Adsr) {
        n.knob[0] = 0.3;
        n.knob[2] = 1.0;
        n.knob[3] = 0.6;
    }
    p
}

/// A board between a saw and an amplifier: the BENCH starter `i` as a voice.
fn bench_voice(net: Netlist) -> Patch {
    let mut p = Patch { mono: true, ..Patch::default() };
    p.add(Kind::Keys);
    let o = p.add(Kind::CoreSaw);
    p.nodes[o].knob[..3].copy_from_slice(&[0.5, 0.5, 0.0]);
    let bd = p.add(Kind::Board);
    p.nodes[bd].board = Some(std::sync::Arc::new(net));
    let ea = p.add(Kind::Adsr);
    p.nodes[ea].knob[..4].copy_from_slice(&[0.02, 0.5, 0.8, 0.4]);
    let v = p.add(Kind::VcaLin);
    let out = p.add(Kind::Out);
    p.nodes[out].knob[0] = 0.1;
    p.wire(o, 0, bd, 0);
    p.wire(bd, 0, v, 0);
    p.wire(ea, 0, v, 1);
    p.wire(v, 0, out, 0);
    p.pins = [None, None, Some((ea, 0)), Some((ea, 3)), None, Some((o, 1)), None, None];
    p
}

/// The factory patches, in the order of the sheet. `FACTORY_JSON` is this, written out.
pub fn factory() -> Vec<PatchFile> {
    let mut v = Vec::new();
    for (i, (cat, ch, purpose)) in SHELF.iter().enumerate() {
        v.push(file(&title(collections::NAMES[i]), cat, ch, purpose, collections::build(i)));
    }
    for (name, from, why) in [("Duo Drone", 2, "Two cores held under a slow envelope: a pad that does not fade"), ("Chorus Drone", 9, "The bucket chorus held open: the clock whine and the sway are the sound"), ("Ensemble Drone", 13, "A string machine that sustains: the three bucket lines beat"), ("String Drone", 7, "Two detuned saws held: the wear moves the beating")] {
        v.push(file(name, "DRONE", "sustained", why, drone(collections::build(from))));
    }
    // LAB: a unit that is deliberately worn, with the part that is wrong named in the purpose
    let mut lab = |name: &str, from: usize, why: &str, u: &[(&str, f32)], w: Vec<(usize, usize, f32)>| {
        let mut f = file(name, "LAB", "worn", why, collections::build(from));
        f.unit = unit(u);
        f.wear = w;
        v.push(f);
    };
    lab("Dead Reservoir", 1, "The supply capacitor is spent: ripple and sag ride under the note", &[("Age", 0.0)], vec![(MAX_BLOCKS, 0, 1.0)]);
    let d = collections::build(2);
    let (e0, e1) = (nth(&d, Kind::Adsr, 0), nth(&d, Kind::Adsr, 1));
    lab("Tired Pots", 2, "Every envelope pot is worn out: listen for the steps and the dropouts", &[("Age", norm_age(12.0))], vec![(e0, 1, 1.0), (e0, 2, 1.0), (e0, 3, 1.0), (e1, 1, 1.0), (e1, 2, 1.0), (e1, 3, 1.0)]);
    let pl = collections::build(3);
    lab("Leaky Timing", 3, "The snap envelope's timing capacitor leaks: the decay is not what the knob says", &[("Age", 0.0)], vec![(nth(&pl, Kind::Ad, 0), 0, 1.0)]);
    lab("Hot Room", 4, "A bass in a 45 C room, warming up: pitch and filter slide", &[("Temp", norm_temp(45.0)), ("Warm-up", 1.0), ("Serial", norm_serial(17))], vec![]);
    lab("Cold Morning", 7, "Strings at minus 10 C, warming up: the first minute is flat", &[("Temp", norm_temp(-10.0)), ("Warm-up", 1.0), ("Serial", norm_serial(8))], vec![]);
    lab("Thirty Years", 8, "A lead and its delay after thirty years: every part has drifted by its own amount", &[("Age", norm_age(30.0)), ("Serial", norm_serial(61))], vec![]);
    lab("Old Noise", 6, "A noise voice at the end of its life: the hiss has grown", &[("Age", 1.0), ("Serial", norm_serial(3))], vec![]);
    // BENCH: the six starter boards as a voice, and two chains
    use super::discrete::starters;
    let lessons = ["The corner of a first-order filter moves with its capacitor", "Two unlike diodes: each knee is its own part", "The tanh every transistor filter is made of", "Gain is a ratio of two resistors", "A gate opens the OTA cell", "Ground, rails, three inputs and nothing else"];
    // (the sixth starter is the empty bare board, which cannot run)
    for i in 0..5 {
        v.push(file(&title(starters::NAMES[i]), "BENCH", "discrete", lessons[i], bench_voice(starters::build(i))));
    }
    let mut chain = bench_voice(starters::build(1));
    let g = nth(&chain, Kind::Board, 0);
    let vca = nth(&chain, Kind::VcaLin, 0);
    let c = chain.add(Kind::Board);
    chain.nodes[c].board = Some(std::sync::Arc::new(starters::build(3)));
    chain.cables.retain(|k| !(k.from == g && k.to == vca));
    chain.wire(g, 0, c, 0);
    chain.wire(c, 0, vca, 0);
    let out = nth(&chain, Kind::Out, 0);
    chain.nodes[out].knob[0] = 0.06;
    v.push(file("Clip Then Gain", "BENCH", "discrete", "The clipper board into the gain stage: the knees are made loud", chain));
    let mut aged = file("Worn Clipper", "BENCH", "discrete", "The clipper board with every part at wear 1: the knees move", bench_voice(starters::build(1)));
    aged.unit = unit(&[("Age", 1.0)]);
    v.push(aged);
    let mut hot = file("Hot Tail Pair", "BENCH", "discrete", "The transistor pair in a 45 C room, warming up: the tanh moves with the heat", bench_voice(starters::build(2)));
    hot.unit = unit(&[("Temp", norm_temp(45.0)), ("Warm-up", 1.0)]);
    v.push(hot);
    v
}

// ---- the native preset source ----

pub struct Library {
    pub factory: Vec<PatchFile>,
    pub units: Bank,
    pub user: Vec<PatchFile>,
    pub dir: PathBuf,
    pub cur: Option<usize>,
    /// files in the user folder that were refused, with the reason
    pub refused: Vec<(String, String)>,
}

impl Library {
    pub fn open(dir: PathBuf) -> Library {
        let factory = parse_bank(FACTORY_JSON).unwrap_or_else(|e| {
            eprintln!("circuits_patches.json: {e}");
            Vec::new()
        });
        let units = Bank::for_app("circuits").unwrap_or(Bank { app: "circuits".into(), categories: Vec::new(), init: Vec::new(), first: Vec::new(), presets: Vec::new() });
        let mut lib = Library { factory, units, user: Vec::new(), dir, cur: None, refused: Vec::new() };
        lib.scan();
        lib
    }
    pub fn scan(&mut self) {
        self.user.clear();
        self.refused.clear();
        let mut names: Vec<PathBuf> = std::fs::read_dir(&self.dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "json")).collect();
        names.sort();
        for p in names {
            let read = std::fs::metadata(&p).map_err(|e| e.to_string()).and_then(|m| if m.len() as usize > MAX_JSON { Err("too large".to_string()) } else { std::fs::read_to_string(&p).map_err(|e| e.to_string()) });
            match read.and_then(|s| from_json(&s)) {
                Ok(f) => self.user.push(f),
                Err(e) => self.refused.push((p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), e)),
            }
        }
    }
    fn count(&self) -> (usize, usize) {
        (self.factory.len(), self.units.presets.len())
    }
    pub fn all(&self) -> Vec<PresetEntry> {
        let mut out: Vec<PresetEntry> = self.factory.iter().map(|p| PresetEntry { name: p.name.clone(), category: p.category.clone(), character: p.character.clone(), purpose: p.purpose.clone(), user: false }).collect();
        out.extend(self.units.presets.iter().map(|p| PresetEntry { name: p.name.clone(), category: p.category.clone(), character: p.character.clone(), purpose: p.purpose.clone(), user: false }));
        out.extend(self.user.iter().map(|p| PresetEntry { name: p.name.clone(), category: p.category.clone(), character: p.character.clone(), purpose: p.purpose.clone(), user: true }));
        out
    }
}

/// Where this copy of the app keeps its patches: a copy of the app has a folder of its own.
fn patch_dir() -> PathBuf {
    crate::util::saves_dir().join("presets").join(crate::util::instance::save_key("circuits"))
}

/// The role controls RANDOM and MUTATE move: not Detune (it is the tuning) and nothing else of the panel.
const FREE_ROLES: [usize; 7] = [0, 1, 2, 3, 4, 6, 7];

impl CircuitsApp {
    pub(crate) fn library(&mut self) -> &mut Library {
        self.lib.get_or_insert_with(|| Library::open(patch_dir()))
    }
    /// The folder the player's patches are kept in (tests point it at a temporary one).
    pub fn set_patch_dir(&mut self, dir: PathBuf) {
        self.lib = Some(Library::open(dir));
    }
    fn apply_init(&mut self, with_level: bool) {
        let init: Vec<(String, f32)> = self.library().units.init.clone();
        for (l, v) in init {
            if let Some(i) = index_of(&l) {
                if (with_level || i != P_LEVEL) && i != P_COLL {
                    self.sh.set(i, v);
                }
            }
        }
    }
    fn apply_patch(&mut self, f: &PatchFile) {
        self.apply_init(false);
        for (l, v) in &f.unit {
            if let Some(i) = index_of(l) {
                self.sh.set(i, *v);
            }
        }
        self.ui.patch = f.patch.clone();
        self.ui.select(0);
        self.ui.dirty = true;
        // the collection control stays where it is; the patch on the canvas is the one just loaded
        self.coll = self.sh.pick(P_COLL).min(collections::count() - 1);
        self.pending_wear = f.wear.clone();
        self.keep_roles = None;
    }
    fn apply_unit(&mut self, values: &[(String, f32)]) {
        self.apply_init(true);
        for (l, v) in values {
            if let Some(i) = index_of(l) {
                self.sh.set(i, *v);
            }
        }
        // a different patch may be on the canvas (a patch preset, an edit): the collection is built again
        self.coll = usize::MAX;
        self.pending_wear.clear();
        self.keep_roles = None;
    }
    /// The patch on the canvas with its knobs, the unit and the wear overrides, as a preset.
    fn snapshot(&mut self, name: &str, category: &str) -> PatchFile {
        self.ui.pull_knobs(&self.sh);
        let unit: Vec<(String, f32)> = UNIT_LABELS.iter().filter_map(|l| index_of(l).map(|i| (l.to_string(), r5(self.sh.n(i))))).collect();
        let mut wear = Vec::new();
        for b in 0..=MAX_BLOCKS {
            for p in 0..PART_SLOTS {
                if let Some(w) = self.sh.part_wear(b, p) {
                    if b < self.ui.patch.nodes.len() || b == MAX_BLOCKS {
                        wear.push((b, p, r5(w)));
                    }
                }
            }
        }
        PatchFile { name: name.into(), category: category.into(), character: "own".into(), purpose: "A patch saved from the canvas.".into(), patch: self.ui.patch.clone(), unit, wear }
    }
}

impl PresetSource for CircuitsApp {
    fn entries(&self) -> Vec<PresetEntry> {
        match &self.lib {
            Some(l) => l.all(),
            None => Library::open(patch_dir()).all(),
        }
    }
    fn categories(&self) -> Vec<String> {
        let mut c: Vec<String> = CATEGORIES.iter().chain(UNIT_CATEGORIES.iter()).map(|s| s.to_string()).collect();
        if let Some(l) = &self.lib {
            for u in &l.user {
                if !c.contains(&u.category) {
                    c.push(u.category.clone());
                }
            }
        }
        c
    }
    fn current(&self) -> Option<usize> {
        self.lib.as_ref().and_then(|l| l.cur)
    }
    fn load(&mut self, idx: usize) -> bool {
        let (nf, nu) = self.library().count();
        let ok = if idx < nf {
            let f = self.library().factory[idx].clone();
            self.apply_patch(&f);
            true
        } else if idx < nf + nu {
            let v = self.library().units.presets[idx - nf].values.clone();
            self.apply_unit(&v);
            true
        } else if let Some(f) = self.library().user.get(idx - nf - nu).cloned() {
            self.apply_patch(&f);
            true
        } else {
            false
        };
        if ok {
            self.library().cur = Some(idx);
            self.sh.set_drama(false);
        }
        ok
    }
    fn init(&mut self) {
        let _ = self.library();
        self.apply_unit(&[]);
        self.sh.set_drama(false);
        self.library().cur = None;
    }
    fn save_user(&mut self, name: &str, category: &str) -> Result<usize, String> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > MAX_NAME {
            return Err(format!("a name of 1 to {MAX_NAME} characters"));
        }
        let cat = if category.trim().is_empty() { "KEYS" } else { category.trim() };
        let f = self.snapshot(name, &cat.chars().take(12).collect::<String>());
        let text = to_json(&f);
        let (nf, nu) = self.library().count();
        let dir = self.library().dir.clone();
        std::fs::create_dir_all(&dir).map_err(|e| format!("cannot save: {e}"))?;
        std::fs::write(dir.join(format!("{}.json", slug(name))), &text).map_err(|e| format!("cannot save: {e}"))?;
        let lib = self.library();
        lib.scan();
        let at = lib.user.iter().position(|u| u.name == name).unwrap_or(0);
        lib.cur = Some(nf + nu + at);
        Ok(nf + nu + at)
    }
    fn randomize(&mut self, seed: u64) {
        let mut r = Rng(seed ^ 0x9E37_79B9_7F4A_7C15);
        for &k in &FREE_ROLES {
            self.sh.set(P_PIN + k, r.unit());
        }
        self.library().cur = None;
    }
    fn mutate(&mut self, seed: u64) {
        let mut r = Rng(seed ^ 0xD1B5_4A32_D192_ED03);
        for &k in &FREE_ROLES {
            let v = self.sh.n(P_PIN + k) + (r.unit() - 0.5) * 0.3;
            self.sh.set(P_PIN + k, v.clamp(0.0, 1.0));
        }
        self.library().cur = None;
    }
}
