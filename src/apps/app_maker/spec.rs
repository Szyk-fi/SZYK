//! The App Maker's checklist and the generator behind it.
//!
//! A `Spec` is the checklist: every item is either ticked (the player, or Ollama, chose a value) or left
//! on AUTO, and every AUTO item is filled at random when the app is made. The fill is mood-weighted, not
//! uniform: a "Dark" pad leans to low-pass filters and halls, a "Playful" app to plucks and echoes, so a
//! one-press random app still hangs together. Nothing here is a stand-in: `build_patch` writes a real
//! synthesis-platform patch (src/synthesis, the same JSON format Atlas presets use) whose graph is the
//! signal chain the checklist names, and `engine::compile` validates it before it is ever offered.
//!
//! What a made app can be is bounded by what a data-only cartridge is: an Atlas patch plus a manifest.
//! So every made app is an instrument (Atlas cartridges have no audio input), its screen is Atlas's
//! play view, and the "Controls" item decides how many dials it gets, not where they sit.

use crate::synthesis::blocks::PLAITS_ENGINES;
use crate::synthesis::evolve::Rng;
use crate::synthesis::patch::{ExprSrc, Kind, MacroSpec, MacroTarget, NodeSpec, OutSpec, ParamMap, ParamSpec, Patch, State, CURRENT_VERSION};
use serde_json::Value;
use std::collections::BTreeMap;

/// One checklist item: a key (also the JSON field Ollama fills), the label on screen, and its choices.
pub struct Item {
    pub key: &'static str,
    pub label: &'static str,
    pub options: &'static [&'static str],
    /// One plain line for the help text and the model's prompt.
    pub doc: &'static str,
}

pub const ROOTS: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];

// Indices into ITEMS, so the builder reads by name.
pub const MOOD: usize = 0;
pub const TYPE: usize = 1;
pub const ENGINE: usize = 2;
pub const TABLE: usize = 3;
pub const PLAITS: usize = 4;
pub const FILTER: usize = 5;
pub const CHARACTER: usize = 6;
pub const MOVEMENT: usize = 7;
pub const MODFX: usize = 8;
pub const SPACE: usize = 9;
pub const PADS: usize = 10;
pub const ENVELOPE: usize = 11;
pub const SCALE: usize = 12;
pub const ROOT: usize = 13;
pub const CONTROLS: usize = 14;
pub const VISUAL: usize = 15;
pub const MORPH: usize = 16;
pub const N_ITEMS: usize = 17;

const SCALE_NAMES: [&str; 13] = ["Chromatic", "Major", "Minor", "Dorian", "Phrygian", "Lydian", "Mixolydian", "Harm Minor", "Pent Major", "Pent Minor", "Blues", "Whole Tone", "Hirajoshi"];

pub const ITEMS: [Item; N_ITEMS] = [
    Item { key: "mood", label: "Mood", options: &["Dark", "Bright", "Warm", "Cold", "Dreamy", "Aggressive", "Playful", "Eerie"], doc: "the overall feeling; it steers every choice left on auto" },
    Item { key: "type", label: "App type", options: &["Keys", "Bass", "Lead", "Pad", "Pluck", "Bell", "Percussion", "Drone"], doc: "what the instrument is for" },
    Item { key: "engine", label: "Sound engine", options: &["Analog", "Supersaw", "FM", "Wavetable", "Plaits", "Physical", "String", "Noise"], doc: "the sound source of each voice" },
    Item { key: "table", label: "Wavetable", options: &["Analog", "Vocal", "Glass", "Metal", "Digital"], doc: "which table, when the engine is Wavetable" },
    Item { key: "plaits", label: "Plaits model", options: &PLAITS_ENGINES, doc: "which Plaits model, when the engine is Plaits" },
    Item { key: "filter", label: "Filter", options: &["Off", "Low-pass", "Ladder", "High-pass", "Band-pass"], doc: "the voice filter" },
    Item { key: "character", label: "Character", options: &["Clean", "Drive", "Tube", "Fold", "Bitcrush", "Tape"], doc: "dirt and colour on the voice" },
    Item { key: "movement", label: "Movement", options: &["Still", "Drift", "Wobble", "Steps", "Chaos"], doc: "what moves the tone while a note holds" },
    Item { key: "modfx", label: "Modulation FX", options: &["None", "Chorus", "Phaser", "Rotary"], doc: "a moving effect after the voices" },
    Item { key: "space", label: "Space", options: &["Dry", "Room", "Hall", "Plateau", "Spring", "Echo", "Cloud", "Shimmer"], doc: "reverb, echo or a granular cloud" },
    Item { key: "pads", label: "Pad behaviour", options: &["Poly", "Mono", "Glide"], doc: "chords, one note, or one note that slides" },
    Item { key: "envelope", label: "Envelope", options: &["Pluck", "Short", "Medium", "Swell", "Hold"], doc: "how a note starts and ends" },
    Item { key: "scale", label: "Pad scale", options: &SCALE_NAMES, doc: "the scale the 16 pads play" },
    Item { key: "root", label: "Root note", options: &ROOTS, doc: "the bottom-left pad's note" },
    Item { key: "controls", label: "Controls", options: &["Simple", "Standard", "Deep"], doc: "how many dials the app shows: about 4, 8 or 16" },
    Item { key: "visual", label: "Visual", options: &["Scope", "Spectrum", "Graph"], doc: "what the app's screen draws" },
    Item { key: "morph", label: "Morph", options: &["None", "Subtle", "Wild"], doc: "how far the MORPH slider takes the sound" },
];

/// Fine detail: numbers the player can pin. Unset ones follow the choices above.
pub struct Detail {
    pub key: &'static str,
    pub label: &'static str,
    pub min: f32,
    pub max: f32,
    pub step: f32,
    pub unit: &'static str,
    /// The value a detail starts at when it is first ticked.
    pub start: f32,
}

pub const BRIGHT: usize = 0;
pub const RESO: usize = 1;
pub const ATTACK: usize = 2;
pub const RELEASE: usize = 3;
pub const SPACE_AMT: usize = 4;
pub const MOVE_DEPTH: usize = 5;
pub const MOVE_RATE: usize = 6;
pub const DRIVE: usize = 7;
pub const VOICES: usize = 8;
pub const GLIDE: usize = 9;
pub const N_DETAILS: usize = 10;

pub const DETAILS: [Detail; N_DETAILS] = [
    Detail { key: "brightness", label: "Brightness", min: 0.0, max: 1.0, step: 0.05, unit: "", start: 0.5 },
    Detail { key: "resonance", label: "Resonance", min: 0.0, max: 0.95, step: 0.05, unit: "", start: 0.3 },
    Detail { key: "attack", label: "Attack", min: 0.001, max: 4.0, step: 0.01, unit: "s", start: 0.01 },
    Detail { key: "release", label: "Release", min: 0.02, max: 8.0, step: 0.05, unit: "s", start: 0.4 },
    Detail { key: "space_amount", label: "Space amount", min: 0.0, max: 1.0, step: 0.05, unit: "", start: 0.3 },
    Detail { key: "movement_depth", label: "Move depth", min: 0.0, max: 1.0, step: 0.05, unit: "", start: 0.3 },
    Detail { key: "movement_rate", label: "Move rate", min: 0.02, max: 12.0, step: 0.05, unit: "Hz", start: 0.5 },
    Detail { key: "drive", label: "Drive", min: 0.0, max: 1.0, step: 0.05, unit: "", start: 0.3 },
    Detail { key: "voices", label: "Voices", min: 1.0, max: 16.0, step: 1.0, unit: "", start: 6.0 },
    Detail { key: "glide", label: "Glide time", min: 0.0, max: 1.0, step: 0.01, unit: "s", start: 0.08 },
];

/// The checklist. `None` = AUTO (filled at random when the app is made).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Spec {
    pub name: Option<String>,
    pub choice: [Option<usize>; N_ITEMS],
    pub detail: [Option<f32>; N_DETAILS],
}

/// A checklist with every item decided: what `build_patch` turns into an app.
#[derive(Clone, Debug, PartialEq)]
pub struct Resolved {
    pub name: String,
    pub choice: [usize; N_ITEMS],
    pub detail: [f32; N_DETAILS],
}

impl Resolved {
    pub fn label(&self, item: usize) -> &'static str {
        ITEMS[item].options[self.choice[item]]
    }
    fn is(&self, item: usize, label: &str) -> bool {
        self.label(item) == label
    }
}

impl Spec {
    pub fn ticked(&self) -> usize {
        self.choice.iter().filter(|c| c.is_some()).count() + self.detail.iter().filter(|d| d.is_some()).count() + self.name.is_some() as usize
    }
}

pub fn option_index(item: usize, value: &str) -> Option<usize> {
    let v = value.trim();
    ITEMS[item].options.iter().position(|o| o.eq_ignore_ascii_case(v))
}

/// How strongly the mood and the type pull one option, 1.0 = neutral. These are taste, written down so
/// they can be argued with: each line says which combination sounds like the word.
fn weight(item: usize, opt: &str, mood: &str, kind: &str, engine: &str) -> f32 {
    let mut w = 1.0f32;
    let mut pull = |cond: bool, by: f32| {
        if cond {
            w *= by;
        }
    };
    match item {
        TYPE => {
            pull(mood == "Dreamy" && matches!(opt, "Pad" | "Drone"), 3.0);
            pull(mood == "Eerie" && matches!(opt, "Drone" | "Bell" | "Pad"), 2.5);
            pull(mood == "Playful" && matches!(opt, "Pluck" | "Bell" | "Keys" | "Percussion"), 2.5);
            pull(mood == "Aggressive" && matches!(opt, "Bass" | "Lead"), 3.0);
            pull(mood == "Dark" && matches!(opt, "Bass" | "Drone" | "Pad"), 2.0);
            pull(mood == "Warm" && matches!(opt, "Keys" | "Pad" | "Bass"), 2.0);
        }
        ENGINE => {
            pull(kind == "Bell" && matches!(opt, "FM" | "Physical" | "Wavetable"), 4.0);
            pull(kind == "Percussion" && matches!(opt, "Physical" | "Noise" | "Plaits" | "FM"), 4.0);
            pull(kind == "Percussion" && matches!(opt, "Supersaw" | "Analog"), 0.2);
            pull(kind == "Pluck" && matches!(opt, "String" | "Physical" | "Plaits"), 3.0);
            pull(kind == "Bass" && matches!(opt, "Analog" | "FM" | "Wavetable"), 2.5);
            pull(kind == "Pad" && matches!(opt, "Supersaw" | "Wavetable" | "Analog"), 2.5);
            pull(kind == "Drone" && matches!(opt, "Wavetable" | "Noise" | "Supersaw"), 2.5);
            pull(mood == "Warm" && opt == "Analog", 2.0);
            pull(mood == "Cold" && matches!(opt, "FM" | "Wavetable"), 2.0);
            pull(mood == "Eerie" && matches!(opt, "Noise" | "Physical"), 2.0);
            pull(mood == "Aggressive" && opt == "Supersaw", 2.0);
        }
        TABLE => {
            pull(mood == "Cold" && matches!(opt, "Digital" | "Metal" | "Glass"), 3.0);
            pull(mood == "Bright" && opt == "Glass", 3.0);
            pull(mood == "Warm" && matches!(opt, "Analog" | "Vocal"), 3.0);
            pull(mood == "Eerie" && matches!(opt, "Vocal" | "Metal"), 3.0);
            pull(mood == "Aggressive" && matches!(opt, "Metal" | "Digital"), 3.0);
        }
        PLAITS => {
            let drum = matches!(opt, "bass_drum" | "snare_drum" | "hi_hat");
            pull(kind == "Percussion" && (drum || matches!(opt, "modal" | "particle" | "noise")), 6.0);
            pull(kind != "Percussion" && drum, 0.1);
            pull(kind == "Pad" && matches!(opt, "string_machine" | "chord" | "swarm" | "additive"), 4.0);
            pull(kind == "Pluck" && matches!(opt, "string" | "modal" | "fm"), 4.0);
            pull(kind == "Bass" && matches!(opt, "va" | "va_vcf" | "phase_dist" | "waveshaper"), 4.0);
            pull(opt == "speech", 0.5);
        }
        FILTER => {
            pull(engine == "Plaits" && opt == "Off", 2.0);
            pull(matches!(mood, "Dark" | "Warm") && matches!(opt, "Low-pass" | "Ladder"), 3.0);
            pull(mood == "Bright" && matches!(opt, "High-pass" | "Off"), 2.0);
            pull(mood == "Eerie" && opt == "Band-pass", 2.5);
            pull(kind == "Bass" && opt == "Ladder", 3.0);
            pull(kind == "Bass" && opt == "High-pass", 0.1);
        }
        CHARACTER => {
            pull(mood == "Aggressive" && matches!(opt, "Drive" | "Fold" | "Bitcrush"), 3.0);
            pull(mood == "Warm" && matches!(opt, "Tube" | "Tape"), 3.0);
            pull(mood == "Cold" && opt == "Bitcrush", 2.0);
            pull(matches!(mood, "Dreamy" | "Bright") && opt == "Clean", 3.0);
            pull(mood == "Dark" && opt == "Tape", 2.0);
        }
        MOVEMENT => {
            pull(matches!(kind, "Pad" | "Drone") && matches!(opt, "Drift" | "Wobble"), 3.0);
            pull(matches!(kind, "Pluck" | "Percussion" | "Bell") && opt == "Still", 3.0);
            pull(mood == "Eerie" && matches!(opt, "Chaos" | "Steps"), 3.0);
            pull(mood == "Aggressive" && matches!(opt, "Wobble" | "Steps"), 2.0);
            pull(mood == "Dreamy" && opt == "Drift", 2.0);
        }
        MODFX => {
            pull(matches!(mood, "Dreamy" | "Warm") && opt == "Chorus", 3.0);
            pull(mood == "Playful" && opt == "Phaser", 2.0);
            pull(kind == "Keys" && opt == "Rotary", 3.0);
            pull(kind == "Bass" && opt == "None", 4.0);
        }
        SPACE => {
            pull(matches!(mood, "Dreamy" | "Eerie") && matches!(opt, "Hall" | "Plateau" | "Cloud" | "Shimmer"), 3.0);
            pull(mood == "Playful" && matches!(opt, "Echo" | "Spring" | "Room"), 2.5);
            pull(mood == "Aggressive" && matches!(opt, "Dry" | "Room"), 2.5);
            pull(mood == "Dark" && matches!(opt, "Hall" | "Cloud"), 2.0);
            pull(kind == "Bass" && matches!(opt, "Dry" | "Room"), 4.0);
            pull(kind == "Drone" && matches!(opt, "Cloud" | "Shimmer" | "Plateau"), 2.5);
        }
        PADS => {
            pull(matches!(kind, "Bass" | "Lead") && matches!(opt, "Mono" | "Glide"), 6.0);
            pull(matches!(kind, "Pad" | "Keys" | "Bell" | "Pluck" | "Percussion" | "Drone") && opt == "Poly", 6.0);
        }
        ENVELOPE => {
            pull(matches!(kind, "Pluck" | "Percussion") && matches!(opt, "Pluck" | "Short"), 8.0);
            pull(kind == "Bell" && matches!(opt, "Pluck" | "Medium"), 5.0);
            pull(kind == "Pad" && matches!(opt, "Swell" | "Medium"), 5.0);
            pull(kind == "Drone" && matches!(opt, "Hold" | "Swell"), 6.0);
            pull(matches!(kind, "Bass" | "Lead" | "Keys") && matches!(opt, "Short" | "Medium"), 4.0);
            // A struck source (a hit body, a plucked string, Plaits' gate) speaks at once; a slow swell
            // mostly hides it, so it is rare unless ticked (then the builder bows instead of striking).
            pull(matches!(engine, "Physical" | "String" | "Plaits") && matches!(opt, "Swell" | "Hold"), 0.15);
        }
        SCALE => {
            pull(matches!(mood, "Dark" | "Eerie") && matches!(opt, "Minor" | "Phrygian" | "Harm Minor" | "Hirajoshi"), 4.0);
            pull(matches!(mood, "Bright" | "Playful") && matches!(opt, "Major" | "Lydian" | "Pent Major"), 4.0);
            pull(matches!(mood, "Warm" | "Dreamy") && matches!(opt, "Dorian" | "Mixolydian" | "Pent Minor" | "Lydian"), 3.0);
            pull(mood == "Aggressive" && matches!(opt, "Pent Minor" | "Blues" | "Phrygian"), 3.0);
            pull(opt == "Chromatic", 0.3);
        }
        CONTROLS => pull(opt == "Standard", 2.0),
        VISUAL => pull(matches!(kind, "Pad" | "Drone") && opt == "Spectrum", 2.0),
        MORPH => pull(opt == "None", 0.4),
        _ => {}
    }
    w
}

fn pick(rng: &mut Rng, weights: &[f32]) -> usize {
    let total: f32 = weights.iter().sum();
    let mut r = rng.uni() * total;
    for (i, w) in weights.iter().enumerate() {
        if r < *w {
            return i;
        }
        r -= w;
    }
    weights.len() - 1
}

/// The AUTO filling order: mood and type first, because every later weight reads them.
const ORDER: [usize; N_ITEMS] = [MOOD, TYPE, ENGINE, TABLE, PLAITS, FILTER, CHARACTER, MOVEMENT, MODFX, SPACE, PADS, ENVELOPE, SCALE, ROOT, CONTROLS, VISUAL, MORPH];

/// A skill pack's checklist votes: per item, (option, votes), most voted first. Empty = no opinion.
pub type Votes = Vec<Vec<(usize, u32)>>;

/// Read a skill's `checklist_votes` (skills.py's `skill.json`) into per-item option votes.
pub fn votes_from_json(v: &Value) -> Votes {
    let mut out: Votes = vec![Vec::new(); N_ITEMS];
    for (i, item) in ITEMS.iter().enumerate() {
        if let Some(list) = v.get("checklist_votes").and_then(|c| c.get(item.key)).and_then(Value::as_array) {
            for e in list {
                let opt = e.get("option").and_then(Value::as_str).and_then(|o| option_index(i, o));
                let n = e.get("votes").and_then(Value::as_u64).unwrap_or(1) as u32;
                if let Some(o) = opt {
                    out[i].push((o, n.max(1)));
                }
            }
        }
    }
    out
}

/// Fill every AUTO item. Ticked items are kept exactly as they are.
pub fn resolve(spec: &Spec, rng: &mut Rng) -> Resolved {
    resolve_with(spec, rng, None)
}

/// As `resolve`, leaning on a skill: an AUTO item the skill voted on takes one of its voted options
/// (weighted by votes) seven times in ten, so a "granular synthesis" app is usually a cloud, but the
/// random fill still surprises.
pub fn resolve_with(spec: &Spec, rng: &mut Rng, votes: Option<&Votes>) -> Resolved {
    let mut choice = [0usize; N_ITEMS];
    for &item in ORDER.iter() {
        let voted = votes.and_then(|v| v.get(item)).filter(|v| !v.is_empty());
        choice[item] = match spec.choice[item] {
            Some(c) if c < ITEMS[item].options.len() => c,
            _ if voted.is_some() && rng.uni() < 0.7 => {
                let v = voted.unwrap();
                let w: Vec<f32> = v.iter().map(|(_, n)| *n as f32).collect();
                v[pick(rng, &w)].0
            }
            _ => {
                let (mood, kind, engine) = (ITEMS[MOOD].options[choice[MOOD]], ITEMS[TYPE].options[choice[TYPE]], ITEMS[ENGINE].options[choice[ENGINE]]);
                let w: Vec<f32> = ITEMS[item].options.iter().map(|o| weight(item, o, mood, kind, engine)).collect();
                pick(rng, &w)
            }
        };
    }
    let r = Resolved { name: String::new(), choice, detail: [0.0; N_DETAILS] };
    let mut detail = auto_details(&r, rng);
    for (d, v) in detail.iter_mut().zip(spec.detail.iter()) {
        if let Some(v) = v {
            *d = *v;
        }
    }
    for (d, spec) in detail.iter_mut().zip(DETAILS.iter()) {
        *d = d.clamp(spec.min, spec.max);
    }
    let name = match &spec.name {
        Some(n) if !clean_name(n).is_empty() => clean_name(n),
        _ => random_name(&r, rng),
    };
    Resolved { name, choice, detail }
}

/// Detail values that follow from the choices, with a little randomness so two Dark pads differ.
fn auto_details(r: &Resolved, rng: &mut Rng) -> [f32; N_DETAILS] {
    let bright = match r.label(MOOD) {
        "Dark" => 0.25,
        "Bright" | "Cold" => 0.75,
        "Aggressive" => 0.65,
        _ => 0.5,
    };
    let (attack, release) = match r.label(ENVELOPE) {
        "Pluck" => (0.002, 0.25),
        "Short" => (0.005, 0.15),
        "Medium" => (0.02, 0.6),
        "Swell" => (0.9, 2.5),
        _ => (0.05, 1.5),
    };
    let space = match r.label(SPACE) {
        "Dry" => 0.0,
        "Room" => 0.25,
        _ => 0.35,
    };
    let (depth, rate) = match r.label(MOVEMENT) {
        "Still" => (0.0, 0.3),
        "Drift" => (0.3, 0.12),
        "Wobble" => (0.45, 2.5),
        "Steps" => (0.4, 4.0),
        _ => (0.4, 3.0),
    };
    let drive = if r.is(CHARACTER, "Clean") { 0.0 } else { 0.4 };
    let voices = if r.is(PADS, "Poly") { 6.0 } else { 1.0 };
    let glide = if r.is(PADS, "Glide") { 0.09 } else { 0.0 };
    [
        bright + rng.bi() * 0.12,
        if r.is(MOOD, "Aggressive") { 0.5 } else { 0.25 } + rng.bi() * 0.1,
        attack * (1.0 + rng.bi() * 0.3),
        release * (1.0 + rng.bi() * 0.3),
        space + rng.bi() * 0.08,
        depth + rng.bi() * 0.08,
        rate * (1.0 + rng.bi() * 0.4),
        drive + rng.bi() * 0.1,
        voices,
        glide,
    ]
}

/// Up to 24 characters of letters, digits and single spaces: it becomes a launcher entry, a mixer
/// channel and a folder name.
pub fn clean_name(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if (c == ' ' || c == '-' || c == '_') && !out.is_empty() && !out.ends_with(' ') {
            out.push(' ');
        }
        if out.len() >= 24 {
            break;
        }
    }
    out.trim().to_string()
}

fn random_name(r: &Resolved, rng: &mut Rng) -> String {
    let adjectives: &[&str] = match r.label(MOOD) {
        "Dark" => &["Midnight", "Obsidian", "Hollow", "Umber", "Low Tide", "Cellar"],
        "Bright" => &["Prism", "Sunlit", "Neon", "Crystal", "Daybreak", "Silver"],
        "Warm" => &["Velvet", "Amber", "Honey", "Ember", "Walnut", "Hearth"],
        "Cold" => &["Frost", "Glacier", "Chrome", "Arctic", "Polar", "Steel"],
        "Dreamy" => &["Cloud", "Drift", "Lucid", "Hazy", "Moonlit", "Slow"],
        "Aggressive" => &["Rust", "Riot", "Razor", "Brute", "Static", "Iron"],
        "Playful" => &["Bouncy", "Pop", "Candy", "Toy", "Pebble", "Fizz"],
        _ => &["Ghost", "Hex", "Wraith", "Fog", "Hollow", "Murmur"],
    };
    let nouns: &[&str] = match r.label(TYPE) {
        "Keys" => &["Keys", "Organ", "Piano", "Board"],
        "Bass" => &["Bass", "Sub", "Low End", "Bottom"],
        "Lead" => &["Lead", "Line", "Voice", "Solo"],
        "Pad" => &["Pad", "Choir", "Strings", "Bloom"],
        "Pluck" => &["Pluck", "Harp", "Pick", "Kalimba"],
        "Bell" => &["Bells", "Chime", "Gong", "Glass"],
        "Percussion" => &["Drums", "Hits", "Taps", "Kit"],
        _ => &["Drone", "Hum", "Field", "Tide"],
    };
    let a = adjectives[(rng.uni() * adjectives.len() as f32) as usize % adjectives.len()];
    let n = nouns[(rng.uni() * nouns.len() as f32) as usize % nouns.len()];
    clean_name(&format!("{a} {n}"))
}

/// A made app's whole checklist, in the same shape the Ollama schema asks for (`ollama::schema`): saved
/// beside the patch as `maker.json`, so the app can be loaded back, changed and made again.
pub fn checklist_json(r: &Resolved) -> Value {
    let mut m = serde_json::Map::new();
    m.insert("name".into(), Value::String(r.name.clone()));
    for (i, item) in ITEMS.iter().enumerate() {
        m.insert(item.key.into(), Value::String(item.options[r.choice[i]].into()));
    }
    for (i, d) in DETAILS.iter().enumerate() {
        m.insert(d.key.into(), serde_json::json!(r.detail[i]));
    }
    Value::Object(m)
}

/// The id a made app installs under: `made_` + the name in snake case (unique-ified by the installer).
pub fn slug(name: &str) -> String {
    let s: String = clean_name(name).to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    format!("made_{}", if s.is_empty() { "app".into() } else { s })
}

/// One sentence for the launcher: what the checklist made.
pub fn describe(r: &Resolved) -> String {
    let mut parts = vec![format!("{} {} {}", r.label(MOOD).to_lowercase(), r.label(ENGINE).to_lowercase(), r.label(TYPE).to_lowercase())];
    if !r.is(FILTER, "Off") {
        parts.push(format!("{} filter", r.label(FILTER).to_lowercase()));
    }
    if !r.is(MOVEMENT, "Still") {
        parts.push(format!("{} movement", r.label(MOVEMENT).to_lowercase()));
    }
    if !r.is(SPACE, "Dry") {
        parts.push(format!("{} space", r.label(SPACE).to_lowercase()));
    }
    format!("Made by App Maker: a {}.", parts.join(", "))
}

// ------------------------------------------------------------------ patch builder

/// Collects params; a param the chosen Controls level hides becomes a fixed number in the graph instead.
struct Builder {
    params: Vec<ParamSpec>,
    level: u8,
}

impl Builder {
    /// `rank` 0 = always a dial, 1 = Standard and Deep, 2 = Deep only. Returns what an expression uses.
    #[allow(clippy::too_many_arguments)]
    fn p(&mut self, rank: u8, id: &str, name: &str, min: f32, max: f32, default: f32, exp: bool, unit: &str, page: u8) -> String {
        let default = default.clamp(min, max);
        if rank > self.level {
            return num(default);
        }
        self.params.push(ParamSpec {
            id: id.into(),
            name: name.into(),
            min,
            max,
            default,
            curve: if exp { "exp".into() } else { "lin".into() },
            unit: unit.into(),
            page,
            options: Vec::new(),
            smooth: None,
        });
        id.into()
    }
    fn has(&self, id: &str) -> bool {
        self.params.iter().any(|p| p.id == id)
    }
}

fn num(v: f32) -> String {
    // Expressions read plain decimals; keep enough digits for Hz and seconds.
    let s = format!("{v:.4}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() || s == "-" {
        "0".into()
    } else {
        s.to_string()
    }
}

fn node(id: &str, kind: &str, opts: &[(&str, Value)], inputs: &[(&str, String)]) -> NodeSpec {
    NodeSpec {
        id: id.into(),
        kind: kind.into(),
        inputs: inputs.iter().map(|(k, v)| (k.to_string(), ExprSrc::Text(v.clone()))).collect(),
        opts: opts.iter().map(|(k, v)| (k.to_string(), v.clone())).collect(),
    }
}

fn s(v: &str) -> Value {
    Value::String(v.into())
}

/// The checklist, as a real patch. Every branch here is a signal chain the item's word promises.
pub fn build_patch(r: &Resolved, rng: &mut Rng) -> Patch {
    let level = match r.label(CONTROLS) {
        "Simple" => 0,
        "Standard" => 1,
        _ => 2,
    };
    let mut b = Builder { params: Vec::new(), level };
    let d = &r.detail;
    let mut voice: Vec<NodeSpec> = Vec::new();
    let mut global: Vec<NodeSpec> = Vec::new();
    let gain = b.p(0, "gain", "Level", 0.2, 1.5, 0.8, false, "", 1);

    // ---- movement: one LFO-like signal `mov` in -1..1, shared by whatever it modulates
    let moving = !r.is(MOVEMENT, "Still");
    let (mdepth, mrate) = if moving {
        (b.p(0, "movamt", "Movement", 0.0, 1.0, d[MOVE_DEPTH], false, "", 3), b.p(1, "movrate", "Move Rate", 0.02, 12.0, d[MOVE_RATE], true, "Hz", 3))
    } else {
        (String::new(), String::new())
    };
    if moving {
        match r.label(MOVEMENT) {
            "Drift" => voice.push(node("mov", "lfo", &[("shape", s("smooth"))], &[("rate", mrate.clone())])),
            "Wobble" => voice.push(node("mov", "lfo", &[("shape", s("sine")), ("retrig", s("true"))], &[("rate", mrate.clone())])),
            "Steps" => voice.push(node("mov", "lfo", &[("shape", s("random"))], &[("rate", mrate.clone())])),
            _ => voice.push(node("mov", "chaos", &[("map", s("lorenz"))], &[("rate", mrate.clone()), ("r", "0.7".into())])),
        }
    }
    let mv = |amount: f32| if moving { format!(" + mov * {mdepth} * {}", num(amount)) } else { String::new() };

    // ---- source
    let tone_default = d[BRIGHT];
    let sustained = matches!(r.label(ENVELOPE), "Swell" | "Hold");
    let src: String = match r.label(ENGINE) {
        "Analog" => {
            let det = b.p(1, "detune", "Detune", 0.0, 1.0, 0.25, false, "", 1);
            let pw = b.p(2, "pw", "Pulse Width", 0.1, 0.9, 0.4, false, "", 1);
            voice.push(node("o1", "osc", &[("wave", s("saw"))], &[("freq", "pitch".into())]));
            voice.push(node("o2", "osc", &[("wave", s("pulse"))], &[("freq", format!("pitch * (1 + {det} * 0.012)")), ("pw", format!("clamp({pw}{}, 0.05, 0.95)", mv(0.3)))]));
            "mix(o1, o2, 0.45)".into()
        }
        "Supersaw" => {
            let det = b.p(0, "detune", "Detune", 0.0, 1.0, 0.35, false, "", 1);
            let side = b.p(2, "side", "Side Saws", 0.0, 1.0, 0.7, false, "", 1);
            voice.push(node("ss", "supersaw", &[], &[("freq", "pitch".into()), ("detune", format!("clamp({det}{}, 0, 1)", mv(0.4))), ("mix", side)]));
            "ss".into()
        }
        "FM" => {
            // Integer ratios ring harmonic; the bell/eerie ones are classic inharmonic DX-style ratios.
            let ratios: &[f32] = if r.is(TYPE, "Bell") || r.is(MOOD, "Eerie") { &[3.5, 1.4, 2.76, 7.0] } else { &[1.0, 2.0, 3.0, 0.5] };
            let ratio = ratios[(rng.uni() * ratios.len() as f32) as usize % ratios.len()];
            let index = b.p(0, "fm", "FM Amount", 0.0, 6.0, 1.0 + tone_default * 3.0, false, "", 1);
            let rt = b.p(2, "ratio", "Ratio", 0.25, 8.0, ratio, false, "", 1);
            voice.push(node("fenvm", "ad", &[], &[("a", "0.002".into()), ("d", "0.6".into())]));
            voice.push(node("mod", "osc", &[("wave", s("sine"))], &[("freq", format!("pitch * {rt}"))]));
            voice.push(node("car", "osc", &[("wave", s("sine"))], &[("freq", "pitch".into()), ("pm", format!("mod * {index} * (0.35 + fenvm * 0.65){}", mv(0.5)))]));
            "car".into()
        }
        "Wavetable" => {
            let pos = b.p(0, "pos", "Table Position", 0.0, 1.0, tone_default, false, "", 1);
            let warp = b.p(2, "warp", "Warp", 0.0, 1.0, 0.1, false, "", 1);
            let table = r.label(TABLE).to_lowercase();
            voice.push(node("wt", "wavetable", &[("table", s(&table))], &[("freq", "pitch".into()), ("pos", format!("clamp({pos}{}, 0, 1)", mv(0.4))), ("warp", warp)]));
            "wt".into()
        }
        "Plaits" => {
            let harm = b.p(0, "harm", "Harmonics", 0.0, 1.0, 0.5, false, "", 1);
            let timbre = b.p(0, "timbre", "Timbre", 0.0, 1.0, tone_default, false, "", 1);
            let morph = b.p(1, "morph", "Morph", 0.0, 1.0, 0.5, false, "", 1);
            let decay = b.p(2, "pdecay", "Decay", 0.0, 1.0, if sustained { 0.9 } else { 0.5 }, false, "", 1);
            voice.push(node(
                "pl",
                "plaits",
                &[("engine", s(r.label(PLAITS)))],
                &[("freq", "pitch".into()), ("harm", harm), ("timbre", format!("clamp({timbre}{}, 0, 1)", mv(0.4))), ("morph", morph), ("decay", decay)],
            ));
            "pl".into()
        }
        "Physical" => {
            // A struck body: a short noise burst excites a modal resonator (string .. bar .. plate).
            let structure = b.p(0, "structure", "Body", 0.0, 1.0, if r.is(TYPE, "Bell") { 0.85 } else { 0.4 }, false, "", 1);
            let damp = b.p(1, "damp", "Damping", 0.0, 1.0, 0.4, false, "", 1);
            let bright = b.p(2, "ring", "Ring Brightness", 0.0, 1.0, tone_default, false, "", 1);
            // Held envelopes bow the body with steady noise instead (a blown/bowed resonator), so it sustains.
            let exciter = if sustained { "noise() * 0.04 * gate" } else { "noise() * hit * (0.5 + vel)" };
            voice.push(node("hit", "ad", &[], &[("a", "0.001".into()), ("d", "0.012".into())]));
            voice.push(node("body", "modal", &[], &[("in", exciter.into()), ("freq", "pitch".into()), ("structure", format!("clamp({structure}{}, 0, 1)", mv(0.3))), ("damp", damp), ("bright", bright)]));
            "body * 2".into()
        }
        "String" => {
            // Karplus-Strong: a noise burst into a tuned comb whose feedback sets how long it rings.
            let sustain = b.p(0, "ringing", "Ring Length", 0.8, 0.998, 0.99, false, "", 1);
            let damp = b.p(1, "sdamp", "Damping", 0.0, 1.0, 1.0 - tone_default, false, "", 1);
            voice.push(node("pick", "ad", &[], &[("a", "0.001".into()), ("d", "0.02".into())]));
            let exciter = if sustained { "noise() * 0.03 * gate" } else { "noise() * pick" };
            voice.push(node("str", "comb", &[], &[("in", exciter.into()), ("freq", "pitch".into()), ("fb", sustain), ("damp", format!("clamp({damp}{}, 0, 1)", mv(0.3)))]));
            "str".into()
        }
        _ => {
            // Pitched noise: coloured noise through a resonant band-pass that tracks the key.
            let q = b.p(0, "focus", "Pitch Focus", 0.3, 0.97, 0.85, false, "", 1);
            let color = if r.is(MOOD, "Dark") { "brown" } else if r.is(MOOD, "Bright") { "white" } else { "pink" };
            voice.push(node("nz", "noise", &[("color", s(color))], &[]));
            voice.push(node("tuned", "filter", &[("mode", s("bp"))], &[("in", "nz".into()), ("cutoff", format!("clamp(pitch * (1{}), 30, 16000)", mv(0.3))), ("res", q)]));
            "tuned * 3".into()
        }
    };

    // ---- character (per voice; Tape is a global stage below)
    let mut sig = src;
    let char_amt = if !r.is(CHARACTER, "Clean") && !r.is(CHARACTER, "Tape") { b.p(1, "drive", "Drive", 0.0, 1.0, d[DRIVE], false, "", 2) } else { String::new() };
    match r.label(CHARACTER) {
        "Drive" | "Tube" => {
            let mode = if r.is(CHARACTER, "Tube") { "tube" } else { "soft" };
            voice.push(node("dirt", "drive", &[("mode", s(mode))], &[("in", sig.clone()), ("gain", format!("1 + {char_amt} * 12")), ("tone", "0.6".into())]));
            sig = "dirt * 0.6".into();
        }
        "Fold" => {
            voice.push(node("dirt", "fold", &[], &[("in", format!("({sig}) * 0.8")), ("amount", format!("1 + {char_amt} * 5 * (0.6 + vel * 0.6)"))]));
            sig = "dirt".into();
        }
        "Bitcrush" => {
            voice.push(node("dirt", "crush", &[], &[("in", sig.clone()), ("bits", format!("16 - {char_amt} * 12")), ("rate", format!("clamp(22000 - {char_amt} * 19000, 1000, 48000)"))]));
            sig = "dirt".into();
        }
        _ => {}
    }

    // ---- filter, with its own envelope
    if !r.is(FILTER, "Off") {
        let (lo, hi): (f32, f32) = match r.label(FILTER) {
            "High-pass" => (20.0, 4000.0),
            // Below ~150 Hz a low-pass on anything above the bass register is just a mute.
            _ => (150.0, 16000.0),
        };
        let cut_default = lo * (hi / lo).powf(d[BRIGHT].clamp(0.05, 1.0));
        let cutoff = b.p(0, "cutoff", "Cutoff", lo, hi, cut_default, true, "Hz", 2);
        let res = b.p(0, "res", "Resonance", 0.0, if r.is(FILTER, "Ladder") { 1.0 } else { 0.95 }, d[RESO], false, "", 2);
        let envamt = b.p(1, "envamt", "Filter Env", 0.0, 4.0, if r.is(ENVELOPE, "Pluck") { 2.0 } else { 0.8 }, false, "", 2);
        voice.push(node("fenv", "adsr", &[], &[("a", num(d[ATTACK].min(1.0))), ("d", "0.4".into()), ("s", "0.3".into()), ("r", num(d[RELEASE]))]));
        let cut = format!("clamp({cutoff} * (1 + fenv * {envamt}{}), 20, 18000)", mv(0.6));
        let n = if r.is(FILTER, "Ladder") {
            node("filt", "ladder", &[], &[("in", sig.clone()), ("cutoff", cut), ("res", res)])
        } else {
            let mode = match r.label(FILTER) {
                "High-pass" => "hp",
                "Band-pass" => "bp",
                _ => "lp",
            };
            node("filt", "filter", &[("mode", s(mode))], &[("in", sig.clone()), ("cutoff", cut), ("res", res)])
        };
        voice.push(n);
        sig = "filt".into();
    }
    // Levels per engine keep a held chord near the same loudness whatever the checklist picked.
    let voice_out = format!("({sig}) * {gain} * {TRIM_MARK}");

    // ---- after the voices: tape, modulation fx, space
    let mut bus = "voices".to_string();
    if r.is(CHARACTER, "Tape") {
        let wow = b.p(1, "wow", "Wow", 0.0, 1.0, 0.3, false, "", 2);
        global.push(node("tp", "tape", &[], &[("in", bus.clone()), ("drive", "1.8".into()), ("wow", wow), ("flutter", "0.2".into())]));
        bus = "tp".into();
    }
    match r.label(MODFX) {
        "Chorus" => {
            let m = b.p(1, "chorus", "Chorus", 0.0, 1.0, 0.45, false, "", 4);
            global.push(node("mfx", "chorus", &[], &[("in", bus.clone()), ("rate", "0.35".into()), ("depth", "0.6".into()), ("mix", m)]));
            bus = "mfx".into();
        }
        "Phaser" => {
            let m = b.p(1, "phaser", "Phaser", 0.0, 1.0, 0.5, false, "", 4);
            global.push(node("mfx", "phaser", &[], &[("in", bus.clone()), ("rate", "0.25".into()), ("depth", "0.6".into()), ("mix", m)]));
            bus = "mfx".into();
        }
        "Rotary" => {
            let sp = b.p(1, "rotor", "Rotor Speed", 0.0, 1.0, 0.0, false, "", 4);
            global.push(node("mfx", "rotary", &[], &[("in", bus.clone()), ("speed", sp), ("depth", "0.7".into()), ("mix", "1".into())]));
            bus = "mfx".into();
        }
        _ => {}
    }
    let out = if r.is(SPACE, "Dry") {
        OutSpec::Mono(ExprSrc::Text(bus))
    } else {
        let amt = b.p(0, "space", "Space", 0.0, 1.0, d[SPACE_AMT], false, "", 4);
        let size = b.p(2, "size", "Size", 0.3, 0.97, if r.is(SPACE, "Room") { 0.5 } else { 0.85 }, false, "", 4);
        let (wet_l, wet_r) = match r.label(SPACE) {
            "Room" | "Hall" => {
                global.push(node("sp", "reverb", &[], &[("in", bus.clone()), ("size", size), ("damp", "0.4".into()), ("mod", "0.35".into())]));
                ("sp".to_string(), "sp".to_string())
            }
            "Plateau" => {
                global.push(node("sp", "plateau", &[], &[("in", bus.clone()), ("decay", size), ("damp", "0.3".into()), ("mod", "0.4".into())]));
                ("sp".into(), "sp".into())
            }
            "Spring" => {
                global.push(node("sp", "spring", &[], &[("in", bus.clone()), ("decay", size), ("tone", "0.5".into())]));
                ("sp".into(), "sp".into())
            }
            "Echo" => {
                let time = b.p(2, "dtime", "Echo Time", 0.05, 1.0, 0.375, false, "s", 4);
                global.push(node("sp", "delay", &[("max", Value::from(1.2))], &[("in", bus.clone()), ("time", time), ("fb", "0.45".into()), ("damp", "0.4".into())]));
                ("sp".into(), "sp * 0.9".into())
            }
            "Cloud" => {
                global.push(node("cl", "grain", &[], &[("in", bus.clone()), ("pos", "0.25".into()), ("size", "0.12".into()), ("density", "14".into()), ("pitch", "0".into()), ("spread", "0.35".into())]));
                global.push(node("sp", "reverb", &[], &[("in", format!("{bus} + cl")), ("size", size), ("damp", "0.4".into()), ("mod", "0.4".into())]));
                ("cl + sp".into(), "cl * 0.9 + sp".into())
            }
            _ => {
                // Shimmer: the reverb's own tail pitched up an octave and fed back in.
                global.push(node("sh", "shift", &[], &[("in", "sp".into()), ("semis", "12".into()), ("window", "0.08".into())]));
                global.push(node("sp", "reverb", &[], &[("in", format!("{bus} + sh * 0.35")), ("size", size), ("damp", "0.3".into()), ("mod", "0.4".into())]));
                ("sp".into(), "sp".into())
            }
        };
        OutSpec::Stereo { left: ExprSrc::Text(format!("{bus} + ({wet_l}) * {amt}")), right: ExprSrc::Text(format!("{bus} + ({wet_r}) * {amt} * 1.03")) }
    };

    // ---- macros: Atlas's fixed names, each pointed at whatever dials this app has
    let mut macros = Vec::new();
    let groups: [(&str, &[(&str, f32)]); 7] = [
        ("CHARACTER", &[("drive", 0.5), ("fm", 0.4), ("pos", 0.4), ("timbre", 0.4), ("structure", 0.3), ("detune", 0.3)]),
        ("COLOR", &[("cutoff", 0.5), ("res", 0.25), ("ring", 0.3), ("sdamp", -0.4)]),
        ("MOTION", &[("movamt", 0.6), ("movrate", 0.3)]),
        ("SPACE", &[("space", 0.5), ("size", 0.2), ("chorus", 0.3), ("phaser", 0.3)]),
        ("SHAPE", &[("envamt", 0.5), ("harm", 0.4), ("damp", -0.4), ("ringing", 0.3)]),
        ("ENERGY", &[("gain", 0.3), ("envamt", 0.3), ("drive", 0.3)]),
        ("TEXTURE", &[("detune", 0.5), ("side", 0.4), ("morph", 0.4), ("focus", -0.3), ("wow", 0.4)]),
    ];
    for (name, targets) in groups {
        let t: Vec<MacroTarget> = targets.iter().filter(|(p, _)| b.has(p)).map(|(p, a)| MacroTarget { param: p.to_string(), amount: *a }).collect();
        if !t.is_empty() {
            macros.push(MacroSpec { name: name.into(), targets: t });
        }
    }

    // ---- morph state B
    let mut states = Vec::new();
    let spread = match r.label(MORPH) {
        "Subtle" => 0.2,
        "Wild" => 0.7,
        _ => 0.0,
    };
    if spread > 0.0 {
        let mut moved = BTreeMap::new();
        for p in b.params.iter().filter(|p| p.id != "gain") {
            let m = ParamMap::from_spec(p);
            let n = (m.norm(p.default) + rng.bi() * spread).clamp(0.0, 1.0);
            moved.insert(p.id.clone(), m.value(n));
        }
        states = vec![State::default(), State { params: moved, macros: Vec::new() }];
    }

    // ---- player settings
    let mut settings = BTreeMap::new();
    let sustain = match r.label(ENVELOPE) {
        "Pluck" | "Short" => 0.0,
        "Medium" => 0.7,
        _ => 1.0,
    };
    let decay = match r.label(ENVELOPE) {
        "Pluck" => 0.35,
        "Short" => 0.18,
        _ => 0.5,
    };
    let octave = match r.label(TYPE) {
        "Bass" => 36,
        "Bell" | "Lead" => 60,
        _ => 48,
    };
    settings.insert("attack".to_string(), d[ATTACK]);
    settings.insert("decay".to_string(), decay);
    settings.insert("sustain".to_string(), sustain);
    settings.insert("release".to_string(), d[RELEASE]);
    settings.insert("glide".to_string(), d[GLIDE]);
    settings.insert("root".to_string(), (octave + r.choice[ROOT] as i32) as f32);
    settings.insert("scale".to_string(), r.choice[SCALE] as f32);

    let voices = if r.is(PADS, "Poly") { d[VOICES].round().clamp(2.0, 16.0) as u32 } else { 1 };
    let mut patch = Patch {
        version: CURRENT_VERSION,
        name: r.name.clone(),
        kind: Kind::Instrument,
        description: describe(r),
        voices,
        amp_env: true,
        params: b.params,
        macros,
        voice,
        global,
        voice_out: Some(ExprSrc::Text(voice_out)),
        out,
        state: None,
        category: match r.label(TYPE) {
            "Bell" => "Keys".into(),
            other => other.into(),
        },
        tags: vec!["app-maker".into(), r.label(MOOD).to_lowercase(), r.label(ENGINE).to_lowercase()],
        author: "App Maker".into(),
        page_names: vec!["Sound".into(), "Tone".into(), "Motion".into(), "Space".into()],
        states,
        visual: r.label(VISUAL).to_lowercase(),
        settings,
    };
    calibrate(&mut patch);
    patch
}

const TRIM_MARK: &str = "TRIM";

/// The engines and chains above differ by 40 dB or more (a bowed modal body against a folded supersaw),
/// so a fixed output scale would make some apps whisper and others clip. Instead the patch is played
/// once, offline, the way a player would (two pads held past the attack), and the voice output is
/// trimmed so that chord peaks near 0.3. A real measurement, not a guess per engine.
fn calibrate(patch: &mut Patch) {
    let set = |patch: &mut Patch, trim: f32| {
        if let Some(ExprSrc::Text(t)) = patch.voice_out.as_mut() {
            *t = t.replace(TRIM_MARK, &num(trim));
        }
    };
    let mut probe = patch.clone();
    set(&mut probe, 0.2);
    let attack = patch.settings.get("attack").copied().unwrap_or(0.01);
    let blocks = (((attack + 0.6).min(3.0) * 48_000.0) / 256.0) as usize;
    let (peak, _, finite) = audition(&probe, blocks, 0);
    let trim = if finite && peak > 1e-5 { (0.2 * 0.3 / peak).clamp(0.02, 8.0) } else { 0.2 };
    set(patch, trim);
}

/// The engine's controls for a patch as Atlas would load it: param defaults and the player settings.
pub fn controls_for(patch: &Patch) -> crate::synthesis::engine::Controls {
    let mut c = crate::synthesis::engine::Controls::default();
    for (i, p) in patch.params.iter().enumerate().take(c.norms.len()) {
        c.norms[i] = ParamMap::from_spec(p).norm(p.default);
    }
    let get = |k: &str, d: f32| patch.settings.get(k).copied().unwrap_or(d);
    c.attack = get("attack", c.attack);
    c.decay = get("decay", c.decay);
    c.sustain = get("sustain", c.sustain);
    c.release = get("release", c.release);
    c.glide = get("glide", c.glide);
    c.root = get("root", c.root as f32) as i32;
    c.scale = get("scale", c.scale as f32) as usize;
    c.voices_limit = patch.voices.max(1) as usize;
    c
}

/// Play a patch offline at 48 kHz with pads 0 and 5 held for `hold` blocks of 256, then released for
/// `quiet` blocks. Returns (peak while held, peak over the last 20 blocks, every sample finite).
pub fn audition(patch: &Patch, hold: usize, quiet: usize) -> (f32, f32, bool) {
    let Ok(mut e) = crate::synthesis::engine::compile(patch, 48_000.0) else { return (0.0, 0.0, false) };
    let mut ctl = controls_for(patch);
    let (mut l, mut r) = (vec![0.0f32; 256], vec![0.0f32; 256]);
    let (mut loud, mut tail, mut finite) = (0.0f32, 0.0f32, true);
    for b in 0..hold + quiet {
        ctl.held = [false; 16];
        if b < hold {
            ctl.held[0] = true;
            ctl.held[5] = true;
        }
        e.process(&ctl, &[], &mut l, &mut r, 48_000.0);
        let peak = l.iter().chain(r.iter()).fold(0.0f32, |m, x| {
            finite &= x.is_finite();
            m.max(x.abs())
        });
        if b < hold {
            loud = loud.max(peak);
        } else if b + 20 >= hold + quiet {
            tail = tail.max(peak);
        }
    }
    (loud, tail, finite)
}

/// The Studio SOURCE tag the made app files under.
pub fn studio_tag(r: &Resolved) -> &'static str {
    match r.label(TYPE) {
        "Bass" => "bass",
        "Percussion" => "drums",
        _ => "synth",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::synthesis::engine::SCALES;

    fn render(patch: &Patch, hold_blocks: usize, quiet_blocks: usize) -> (f32, f32, bool) {
        crate::synthesis::engine::compile(patch, 48_000.0).unwrap_or_else(|errs| panic!("{}: {errs:?}\n{}", patch.name, patch.to_json()));
        audition(patch, hold_blocks, quiet_blocks)
    }

    /// The point of the app: one press, nothing ticked, and what comes out is a real instrument. Many
    /// seeds, so every engine, filter, space and character branch is compiled and played.
    #[test]
    fn a_fully_random_app_always_compiles_and_plays() {
        let mut engines = std::collections::BTreeSet::new();
        for seed in 1..=120u32 {
            let mut rng = Rng(seed.wrapping_mul(2_654_435_761) | 1);
            let r = resolve(&Spec::default(), &mut rng);
            engines.insert(r.label(ENGINE));
            let patch = build_patch(&r, &mut rng);
            let (loud, _, finite) = render(&patch, 700, 0);
            assert!(finite, "{} made non-finite audio", patch.name);
            assert!(loud > 0.05, "seed {seed}: {} ({}) is silent with two pads held: {loud}", patch.name, describe(&r));
            assert!(loud < 1.5, "seed {seed}: {} is far too loud: {loud}", patch.name);
        }
        assert_eq!(engines.len(), ITEMS[ENGINE].options.len(), "every engine came up: {engines:?}");
    }

    /// Every option of every item, ticked on its own, still makes a working app (the random test could
    /// miss a rare one).
    #[test]
    fn every_single_choice_builds_a_working_patch() {
        for item in 0..N_ITEMS {
            for opt in 0..ITEMS[item].options.len() {
                let mut spec = Spec::default();
                spec.choice[item] = Some(opt);
                if item == TABLE {
                    spec.choice[ENGINE] = Some(3);
                }
                if item == PLAITS {
                    spec.choice[ENGINE] = Some(4);
                }
                let mut rng = Rng(7 + opt as u32 * 31 + item as u32);
                let r = resolve(&spec, &mut rng);
                assert_eq!(r.choice[item], opt, "a ticked item is kept");
                let patch = build_patch(&r, &mut rng);
                let (loud, _, finite) = render(&patch, 700, 0);
                assert!(finite && loud > 0.02, "{} = {}: {} silent or broken ({loud})", ITEMS[item].key, ITEMS[item].options[opt], patch.name);
            }
        }
    }

    /// Releasing the pads lets a plucked, dry app go quiet: the made app is played, not a drone stuck on.
    #[test]
    fn a_dry_pluck_goes_quiet_after_release() {
        let mut spec = Spec::default();
        spec.choice[TYPE] = Some(4);
        spec.choice[ENGINE] = Some(0);
        spec.choice[ENVELOPE] = Some(0);
        spec.choice[SPACE] = Some(0);
        spec.choice[MODFX] = Some(0);
        spec.choice[MOVEMENT] = Some(0);
        spec.choice[CHARACTER] = Some(0);
        let mut rng = Rng(99);
        let patch = build_patch(&resolve(&spec, &mut rng), &mut rng);
        let (loud, tail, _) = render(&patch, 60, 400);
        assert!(loud > 0.01, "{loud}");
        assert!(tail < loud * 0.01, "still sounding after release: {tail} vs {loud}");
    }

    #[test]
    fn the_scale_names_match_the_engine() {
        assert_eq!(SCALE_NAMES.len(), SCALES.len());
        for (a, (b, _)) in SCALE_NAMES.iter().zip(SCALES.iter()) {
            assert_eq!(a, b);
        }
    }

    #[test]
    fn controls_level_sets_how_many_dials() {
        let count = |level: usize| {
            let mut spec = Spec::default();
            spec.choice[CONTROLS] = Some(level);
            for (i, c) in [(MOOD, 0), (TYPE, 3), (ENGINE, 0), (FILTER, 2), (CHARACTER, 1), (MOVEMENT, 1), (MODFX, 1), (SPACE, 5)] {
                spec.choice[i] = Some(c);
            }
            let mut rng = Rng(5);
            build_patch(&resolve(&spec, &mut rng), &mut rng).params.len()
        };
        let (simple, standard, deep) = (count(0), count(1), count(2));
        assert!(simple <= 6 && simple < standard && standard < deep, "{simple} {standard} {deep}");
    }

    /// A skill's votes steer the random fill but never a ticked item.
    #[test]
    fn a_skill_leans_the_random_fill() {
        let v = votes_from_json(&serde_json::json!({"checklist_votes": {"space": [{"option": "Cloud", "votes": 5}], "engine": [{"option": "Nope", "votes": 9}]}}));
        assert_eq!(v[SPACE], vec![(option_index(SPACE, "Cloud").unwrap(), 5)]);
        assert!(v[ENGINE].is_empty(), "an unknown option is dropped");
        let mut clouds = 0;
        for seed in 1..=200u32 {
            let mut rng = Rng(seed.wrapping_mul(2_654_435_761) | 1);
            if resolve_with(&Spec::default(), &mut rng, Some(&v)).label(SPACE) == "Cloud" {
                clouds += 1;
            }
        }
        assert!(clouds > 140, "about 7 in 10 plus chance: {clouds}/200");
        let mut spec = Spec::default();
        spec.choice[SPACE] = Some(0);
        assert_eq!(resolve_with(&spec, &mut Rng(1), Some(&v)).label(SPACE), "Dry");
    }

    #[test]
    fn pinned_details_and_name_are_kept() {
        let mut spec = Spec::default();
        spec.name = Some("  My Glass!! Pad ".into());
        spec.detail[ATTACK] = Some(1.25);
        spec.detail[VOICES] = Some(3.0);
        spec.choice[PADS] = Some(0);
        let mut rng = Rng(3);
        let r = resolve(&spec, &mut rng);
        assert_eq!(r.name, "My Glass Pad");
        let p = build_patch(&r, &mut rng);
        assert_eq!(p.settings["attack"], 1.25);
        assert_eq!(p.voices, 3);
        assert_eq!(slug(&r.name), "made_my_glass_pad");
        // And it round-trips through the patch format a cartridge loads.
        let back = Patch::from_json(&p.to_json()).unwrap();
        assert_eq!(back.name, "My Glass Pad");
    }
}
