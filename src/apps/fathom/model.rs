//! Fathom's settings (one table of whole numbers every thread can read), its names, and the scenes (the long arcs).
//!
//! Lengths are kept in units of half a millisecond (2000 to a second). A 1/16 s grid step is 125 units, one
//! millisecond is 2 units, and one unit is exactly 16 samples of the 32 kHz tape, so every loop is a whole number
//! of tape samples and the horizon (the least common multiple of the loops) is exact integer arithmetic.

use crate::apps::voice_kit::Def;

pub const NV: usize = 6;
pub const NCELL: usize = 8;
pub const SLOTS: usize = 16;
pub const LANES: usize = 4;
pub const NODES: usize = 8;
pub const EVENTS: usize = 16;
/// Units of a length per second.
pub const UNIT_HZ: f64 = 2000.0;
/// The tape's own sample rate. The tape is mono, 16 bit and a little dark on purpose.
pub const TAPE_RATE: f64 = 32_000.0;
/// Tape samples per length unit.
pub const TAPE_PER_UNIT: usize = 16;
/// A phrase is at most this long, seconds.
pub const MAX_PHRASE_S: f32 = 16.0;
pub const MAX_PHRASE: usize = (MAX_PHRASE_S as usize) * TAPE_RATE as usize;
/// The silence kept after a phrase in its loop, seconds.
pub const MIN_GAP_S: f32 = 1.5;
pub const GRID_UNITS: i32 = 125;
pub const MIN_LEN: i32 = 8_000;
pub const MAX_LEN: i32 = 180_000;

pub const SOURCE_NAMES: [&str; 5] = ["SYNTH", "BOWED", "CHOIR", "PIANO", "SAMPLE"];
pub const PASS_NAMES: [&str; 2] = ["FROZEN", "RE-ROLL"];
pub const PLATTER_NAMES: [&str; 4] = ["RIDE", "DRAG", "SCRUB", "HOLD"];
pub const PITCH_NAMES: [&str; 2] = ["VARISPEED", "STRETCH LOCK"];
pub const TAIL_NAMES: [&str; 4] = ["RISE", "WASH", "HALL", "VOID"];
pub const END_NAMES: [&str; 3] = ["FADE 90 S", "HOLD", "LOOP"];
pub const TAKE_NAMES: [&str; 4] = ["OFF", "MASTER", "DRY TAPES", "BOTH"];
pub const LANE_NAMES: [&str; LANES] = ["WEATHER", "DEPTH", "LIGHT", "DENSITY"];
pub const EVENT_NAMES: [&str; 7] = ["MODE", "HIT", "BREATH", "RISE", "WASH", "HALL", "VOID"];
pub const WEATHER_WORDS: [&str; 3] = ["CALM", "HAZE", "SQUALL"];

// ---- global settings (indices)
pub const G_SCENE: usize = 0;
pub const G_LEN: usize = 1;
pub const G_END: usize = 2;
pub const G_RUNS: usize = 3;
pub const G_VOICES: usize = 4;
pub const G_KEY: usize = 5;
pub const G_MODE: usize = 6;
pub const G_HARM: usize = 7;
pub const G_WEATHER: usize = 8;
pub const G_DRIFT: usize = 9;
pub const G_LDRIFT: usize = 10;
pub const G_SEED: usize = 11;
pub const G_SPEED: usize = 12;
pub const G_PLATTER: usize = 13;
pub const G_PITCH: usize = 14;
pub const G_SCRUB: usize = 15;
pub const G_LEVEL: usize = 16;
pub const G_SIZE: usize = 17;
pub const G_DECAY: usize = 18;
pub const G_PRE: usize = 19;
pub const G_DAMP: usize = 20;
pub const G_SWELL: usize = 21;
pub const G_SHIMMER: usize = 22;
pub const G_FREEZE: usize = 23;
pub const G_RMIX: usize = 24;
pub const G_TAIL: usize = 25;
pub const G_E1T: usize = 26;
pub const G_E1F: usize = 27;
pub const G_E2T: usize = 28;
pub const G_E2F: usize = 29;
pub const G_E3T: usize = 30;
pub const G_E3F: usize = 31;
pub const G_EMIX: usize = 32;
pub const G_ECROSS: usize = 33;
pub const G_LHAND: usize = 34;
pub const G_RHAND: usize = 35;
pub const G_SLEW: usize = 36;
pub const G_RETURN: usize = 37;
pub const G_LLAG: usize = 38;
pub const G_LAMT: usize = 39;
pub const G_WSIZE: usize = 40;
pub const G_WDECAY: usize = 41;
pub const G_WTONE: usize = 42;
pub const G_WBED: usize = 43;
pub const G_WWOB: usize = 44;
pub const G_WDENS: usize = 45;
pub const G_TAKE: usize = 46;
pub const G_GRID: usize = 47;
pub const G_COUNT: usize = 48;

// ---- per-voice settings (offsets inside a voice's block)
pub const V_ON: usize = 0;
pub const V_SOURCE: usize = 1;
pub const V_LEN: usize = 2;
pub const V_PHRASE: usize = 3;
pub const V_OFFSET: usize = 4;
pub const V_LEVEL: usize = 5;
pub const V_PAN: usize = 6;
pub const V_OCT: usize = 7;
pub const V_PASS: usize = 8;
pub const V_SHIFT: usize = 9;
pub const V_AGE: usize = 10;
pub const V_REST: usize = 11;
pub const V_SAMPLE: usize = 12;
pub const V_DEG: usize = 13;
pub const V_PROB: usize = V_DEG + NCELL;
pub const V_COUNT: usize = V_PROB + NCELL;

pub const NP: usize = G_COUNT + NV * V_COUNT;

/// The setting `k` of voice `v`.
pub const fn vp(v: usize, k: usize) -> usize {
    G_COUNT + v * V_COUNT + k
}

const fn d(label: &'static str, min: i32, max: i32, default: i32, step: i32, wrap: bool) -> Def {
    Def { label, min, max, default, step, wrap }
}

const GLOBAL: [Def; G_COUNT] = [
    d("Scene", 0, SLOTS as i32 - 1, 2, 1, true),
    d("Scene length", 10, 60, 40, 1, false),
    d("Scene end", 0, 2, 0, 1, true),
    d("Scene runs", 0, 1, 1, 1, true),
    d("Voices", 1, NV as i32, 5, 1, false),
    d("Key", 0, 11, 2, 1, true),
    d("Mode", 0, 15, 3, 1, true),
    d("Harmony", 0, 100, 50, 5, false),
    d("Weather", 0, 100, 30, 1, false),
    d("Drift", 0, 100, 40, 5, false),
    d("Length drift", 0, 50, 10, 1, false),
    d("Drift seed", 0, 999, 0, 1, false),
    d("Tape speed", 25, 200, 100, 5, false),
    d("Platter mode", 0, 3, 0, 1, true),
    d("Pitch", 0, 1, 0, 1, true),
    d("Scrub turn", 2, 30, 8, 1, false),
    d("Level", 0, 100, 80, 1, false),
    d("Size", 20, 200, 72, 1, false),
    d("Decay", 1, 120, 38, 1, false),
    d("Pre-delay", 0, 1000, 120, 10, false),
    d("Damp", 0, 100, 35, 1, false),
    d("Swell", 0, 20, 6, 1, false),
    d("Shimmer", 0, 100, 30, 1, false),
    d("Freeze tail", 0, 1, 0, 1, true),
    d("Reverb mix", 0, 100, 45, 1, false),
    d("Tail type", 0, 3, 1, 1, true),
    d("Echo 1 time", 500, 12_000, 3700, 100, false),
    d("Echo 1 feedback", 0, 95, 55, 1, false),
    d("Echo 2 time", 500, 12_000, 5300, 100, false),
    d("Echo 2 feedback", 0, 95, 48, 1, false),
    d("Echo 3 time", 500, 12_000, 8900, 100, false),
    d("Echo 3 feedback", 0, 95, 40, 1, false),
    d("Echo mix", 0, 100, 35, 1, false),
    d("Echo cross-feed", 0, 100, 0, 1, false),
    d("Left hand", 0, 100, 50, 1, false),
    d("Right hand", 0, 100, 50, 1, false),
    d("Hand slew", 20, 500, 150, 10, false),
    d("Hand return", 1, 40, 8, 1, false),
    d("Light lag", 5, 120, 20, 1, false),
    d("Light amount", 0, 100, 30, 1, false),
    d("Weather size", 0, 100, 100, 5, false),
    d("Weather decay", 0, 100, 100, 5, false),
    d("Weather tone", 0, 100, 100, 5, false),
    d("Weather bed", 0, 100, 100, 5, false),
    d("Weather wobble", 0, 100, 100, 5, false),
    d("Weather density", 0, 100, 100, 5, false),
    d("Long take", 0, 3, 0, 1, true),
    d("Length grid", 0, 1, 0, 1, true),
];

macro_rules! voice_defs {
    ($t:literal, $on:expr, $src:expr, $len:expr, $phrase:expr, $off:expr, $lvl:expr, $pan:expr, $oct:expr, $degs:expr, $probs:expr) => {
        [
            d(concat!($t, " On"), 0, 1, $on, 1, true),
            d(concat!($t, " Source"), 0, 4, $src, 1, true),
            d(concat!($t, " Length"), MIN_LEN, MAX_LEN, $len, 1, false),
            d(concat!($t, " Phrase"), 1, 32, $phrase, 1, false),
            d(concat!($t, " Offset"), 0, 100, $off, 5, false),
            d(concat!($t, " Level"), 0, 100, $lvl, 1, false),
            d(concat!($t, " Pan"), -100, 100, $pan, 5, false),
            d(concat!($t, " Octave"), -2, 1, $oct, 1, false),
            d(concat!($t, " Pass"), 0, 1, 0, 1, true),
            d(concat!($t, " Shift"), 0, 7, 0, 1, false),
            d(concat!($t, " Age"), 0, 100, 30, 1, false),
            d(concat!($t, " Rest"), 0, 100, 35, 5, false),
            d(concat!($t, " Sample"), 0, 15, 0, 1, true),
            d(concat!($t, " Degree 1"), 0, 13, $degs[0], 1, false),
            d(concat!($t, " Degree 2"), 0, 13, $degs[1], 1, false),
            d(concat!($t, " Degree 3"), 0, 13, $degs[2], 1, false),
            d(concat!($t, " Degree 4"), 0, 13, $degs[3], 1, false),
            d(concat!($t, " Degree 5"), 0, 13, $degs[4], 1, false),
            d(concat!($t, " Degree 6"), 0, 13, $degs[5], 1, false),
            d(concat!($t, " Degree 7"), 0, 13, $degs[6], 1, false),
            d(concat!($t, " Degree 8"), 0, 13, $degs[7], 1, false),
            d(concat!($t, " Chance 1"), 0, 100, $probs[0], 5, false),
            d(concat!($t, " Chance 2"), 0, 100, $probs[1], 5, false),
            d(concat!($t, " Chance 3"), 0, 100, $probs[2], 5, false),
            d(concat!($t, " Chance 4"), 0, 100, $probs[3], 5, false),
            d(concat!($t, " Chance 5"), 0, 100, $probs[4], 5, false),
            d(concat!($t, " Chance 6"), 0, 100, $probs[5], 5, false),
            d(concat!($t, " Chance 7"), 0, 100, $probs[6], 5, false),
            d(concat!($t, " Chance 8"), 0, 100, $probs[7], 5, false),
        ]
    };
}

const PROBS: [i32; NCELL] = [100, 60, 40, 40, 25, 25, 10, 10];

const VOICES: [[Def; V_COUNT]; NV] = [
    voice_defs!("V1", 1, 2, 47_000, 20, 5, 70, -40, 0, [0, 2, 4, 1, 5, 3, 6, 4], PROBS),
    voice_defs!("V2", 1, 3, 51_750, 24, 45, 70, 35, 0, [2, 4, 0, 6, 3, 1, 5, 2], PROBS),
    voice_defs!("V3", 1, 1, 59_875, 16, 20, 70, -15, -1, [4, 0, 2, 5, 1, 3, 6, 0], PROBS),
    voice_defs!("V4", 1, 0, 62_875, 12, 60, 60, 55, 0, [0, 4, 2, 6, 5, 1, 3, 4], PROBS),
    voice_defs!("V5", 1, 4, 74_125, 22, 30, 60, 10, 0, [0, 1, 2, 3, 4, 5, 6, 0], PROBS),
    voice_defs!("V6", 0, 2, 82_375, 16, 70, 60, -60, 1, [4, 2, 0, 5, 3, 6, 1, 4], PROBS),
];

const fn build() -> [Def; NP] {
    let mut out = [GLOBAL[0]; NP];
    let mut i = 0;
    while i < G_COUNT {
        out[i] = GLOBAL[i];
        i += 1;
    }
    let mut v = 0;
    while v < NV {
        let mut k = 0;
        while k < V_COUNT {
            out[G_COUNT + v * V_COUNT + k] = VOICES[v][k];
            k += 1;
        }
        v += 1;
    }
    out
}

pub static DEFS: [Def; NP] = build();

pub fn is_choice(i: usize) -> bool {
    let d = &DEFS[i];
    d.max - d.min < 2 && d.wrap
        || matches!(i, G_SCENE | G_END | G_MODE | G_KEY | G_PLATTER | G_TAIL | G_TAKE)
        || (i >= G_COUNT && matches!((i - G_COUNT) % V_COUNT, V_SOURCE | V_PASS | V_SAMPLE))
}

// ---------------------------------------------------------------------------------------------- loop lengths

/// Greatest common divisor.
pub fn gcd(a: u128, b: u128) -> u128 {
    let (mut a, mut b) = (a, b);
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

/// The least common multiple of the loop lengths (in units), or `None` where it does not fit 128 bits.
pub fn lcm_all(lens: &[i32]) -> Option<u128> {
    let mut l: u128 = 1;
    for &x in lens {
        let x = x.max(1) as u128;
        let g = gcd(l, x);
        l = (l / g).checked_mul(x)?;
    }
    Some(l)
}

/// What a length (units) reads as: seconds with up to four decimals, no trailing zeros.
pub fn secs_text(units: i32) -> String {
    let s = units as f64 / UNIT_HZ;
    let t = format!("{s:.4}");
    let t = t.trim_end_matches('0').trim_end_matches('.');
    format!("{t} s")
}

// ---------------------------------------------------------------------------------------------- scenes

/// An event on the timeline.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ev {
    Mode = 0,
    Hit = 1,
    Breath = 2,
    Rise = 3,
    Wash = 4,
    Hall = 5,
    Void = 6,
}

impl Ev {
    pub fn from_u8(k: u8) -> Ev {
        match k {
            0 => Ev::Mode,
            1 => Ev::Hit,
            2 => Ev::Breath,
            3 => Ev::Rise,
            4 => Ev::Wash,
            5 => Ev::Hall,
            _ => Ev::Void,
        }
    }
    pub fn name(self) -> &'static str {
        EVENT_NAMES[self as usize]
    }
}

/// A long arc: four macro lanes of nodes (time 0..1 across the arc, value 0..1) and a few events.
#[derive(Clone, PartialEq, Debug)]
pub struct Scene {
    pub name: String,
    pub lanes: [Vec<(f32, f32)>; LANES],
    /// (time 0..1, kind, argument: for MODE the scale index to change to).
    pub events: Vec<(f32, Ev, u8)>,
}

impl Scene {
    pub fn flat(name: &str) -> Scene {
        Scene { name: name.into(), lanes: [vec![(0.0, 0.3), (1.0, 0.3)], vec![(0.0, 0.5), (1.0, 0.5)], vec![(0.0, 0.5), (1.0, 0.5)], vec![(0.0, 0.5), (1.0, 0.5)]], events: Vec::new() }
    }

    /// Puts every node and event in order and inside what the engine holds.
    pub fn sanitise(&mut self) {
        self.name = self.name.chars().filter(|c| c.is_ascii_graphic() || *c == ' ').take(8).collect::<String>().to_uppercase();
        for l in self.lanes.iter_mut() {
            for n in l.iter_mut() {
                n.0 = if n.0.is_finite() { n.0.clamp(0.0, 1.0) } else { 0.0 };
                n.1 = if n.1.is_finite() { n.1.clamp(0.0, 1.0) } else { 0.5 };
            }
            l.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
            l.truncate(NODES);
            if l.is_empty() {
                l.push((0.0, 0.5));
            }
            if l.len() < 2 {
                let v = l[0].1;
                l.push((1.0, v));
            }
        }
        for e in self.events.iter_mut() {
            e.0 = if e.0.is_finite() { e.0.clamp(0.0, 1.0) } else { 0.0 };
            if e.1 == Ev::Mode {
                e.2 = e.2.min(15);
            }
        }
        self.events.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        self.events.truncate(EVENTS);
    }

    /// The value of lane `l` at time `t` (0..1): a smooth ease between the nodes, flat before the first and after the last.
    pub fn lane_at(&self, l: usize, t: f32) -> f32 {
        lane_value(&self.lanes[l], t)
    }

    pub fn to_text(&self) -> String {
        let mut s = self.name.clone();
        for l in &self.lanes {
            s.push('|');
            let parts: Vec<String> = l.iter().map(|n| format!("{:.4},{:.4}", n.0, n.1)).collect();
            s.push_str(&parts.join(";"));
        }
        s.push('|');
        let ev: Vec<String> = self.events.iter().map(|e| format!("{:.4},{},{}", e.0, e.1 as u8, e.2)).collect();
        s.push_str(&ev.join(";"));
        s
    }

    pub fn from_text(t: &str) -> Option<Scene> {
        let parts: Vec<&str> = t.split('|').collect();
        if parts.len() != 2 + LANES {
            return None;
        }
        let mut sc = Scene::flat(parts[0]);
        for l in 0..LANES {
            let mut v = Vec::new();
            for n in parts[1 + l].split(';').filter(|x| !x.is_empty()) {
                let (a, b) = n.split_once(',')?;
                v.push((a.parse::<f32>().ok()?, b.parse::<f32>().ok()?));
            }
            sc.lanes[l] = v;
        }
        for e in parts[1 + LANES].split(';').filter(|x| !x.is_empty()) {
            let f: Vec<&str> = e.split(',').collect();
            if f.len() != 3 {
                return None;
            }
            sc.events.push((f[0].parse().ok()?, Ev::from_u8(f[1].parse().ok()?), f[2].parse().ok()?));
        }
        sc.sanitise();
        Some(sc)
    }
}

/// The ease between nodes: a half cosine, so a lane has no corners.
pub fn lane_value(nodes: &[(f32, f32)], t: f32) -> f32 {
    let t = if t.is_finite() { t.clamp(0.0, 1.0) } else { 0.0 };
    let Some(first) = nodes.first() else { return 0.5 };
    if t <= first.0 {
        return first.1;
    }
    for w in nodes.windows(2) {
        if t <= w[1].0 {
            let span = (w[1].0 - w[0].0).max(1e-6);
            let x = ((t - w[0].0) / span).clamp(0.0, 1.0);
            let e = 0.5 - 0.5 * (x * std::f32::consts::PI).cos();
            return w[0].1 + (w[1].1 - w[0].1) * e;
        }
    }
    nodes.last().map_or(0.5, |n| n.1)
}

fn sc(name: &str, w: &[(f32, f32)], dp: &[(f32, f32)], li: &[(f32, f32)], de: &[(f32, f32)], ev: &[(f32, Ev, u8)]) -> Scene {
    let mut s = Scene { name: name.into(), lanes: [w.to_vec(), dp.to_vec(), li.to_vec(), de.to_vec()], events: ev.to_vec() };
    s.sanitise();
    s
}

/// The eight scenes the instrument starts with (the other eight slots are empty arcs to build on).
pub fn factory_scenes() -> Vec<Scene> {
    vec![
        sc("DAWN", &[(0.0, 0.12), (0.5, 0.22), (1.0, 0.4)], &[(0.0, 0.35), (0.6, 0.5), (1.0, 0.6)], &[(0.0, 0.0), (0.45, 0.4), (1.0, 1.0)], &[(0.0, 0.15), (0.4, 0.45), (1.0, 0.9)], &[(0.45, Ev::Wash, 0), (0.62, Ev::Rise, 0), (0.7, Ev::Breath, 0)]),
        sc("STORM", &[(0.0, 0.2), (0.35, 0.45), (0.7, 0.95), (0.85, 0.6), (1.0, 0.25)], &[(0.0, 0.4), (0.7, 0.75), (1.0, 0.5)], &[(0.0, 0.3), (0.7, 0.15), (1.0, 0.3)], &[(0.0, 0.3), (0.5, 0.7), (0.7, 0.95), (1.0, 0.3)], &[(0.38, Ev::Rise, 0), (0.45, Ev::Hit, 0), (0.7, Ev::Hit, 0), (0.78, Ev::Hall, 0)]),
        sc("ABYSS", &[(0.0, 0.1), (0.2, 0.25), (0.5, 0.45), (0.75, 0.6), (0.9, 0.5), (1.0, 0.2)], &[(0.0, 0.25), (0.3, 0.5), (0.62, 0.8), (1.0, 0.95)], &[(0.0, 0.6), (0.4, 0.35), (0.75, 0.2), (1.0, 0.1)], &[(0.0, 0.2), (0.25, 0.3), (0.55, 0.25), (0.75, 0.55), (1.0, 0.1)], &[(0.2, Ev::Mode, 9), (0.62, Ev::Hit, 0), (0.75, Ev::Breath, 0), (0.9, Ev::Void, 0)]),
        sc("EBB", &[(0.0, 0.6), (0.4, 0.3), (1.0, 0.04)], &[(0.0, 0.6), (1.0, 0.85)], &[(0.0, 0.7), (1.0, 0.1)], &[(0.0, 0.85), (0.5, 0.4), (1.0, 0.1)], &[(0.1, Ev::Hall, 0), (0.35, Ev::Wash, 0), (0.8, Ev::Void, 0)]),
        sc("VIGIL", &[(0.0, 0.2), (0.5, 0.18), (1.0, 0.2)], &[(0.0, 0.5), (1.0, 0.55)], &[(0.0, 0.1), (0.5, 0.05), (1.0, 0.1)], &[(0.0, 0.3), (0.25, 0.4), (0.5, 0.25), (0.75, 0.4), (1.0, 0.3)], &[(0.5, Ev::Breath, 0)]),
        sc("THAW", &[(0.0, 0.05), (0.6, 0.3), (1.0, 0.4)], &[(0.0, 0.7), (0.5, 0.5), (1.0, 0.4)], &[(0.0, 0.1), (1.0, 0.8)], &[(0.0, 0.1), (0.35, 0.2), (0.7, 0.6), (1.0, 0.8)], &[(0.05, Ev::Hall, 0), (0.5, Ev::Wash, 0)]),
        sc("HOLLOW", &[(0.0, 0.35), (0.5, 0.4), (1.0, 0.3)], &[(0.0, 0.9), (1.0, 0.95)], &[(0.0, 0.2), (1.0, 0.15)], &[(0.0, 0.2), (0.5, 0.15), (1.0, 0.2)], &[(0.02, Ev::Void, 0), (0.5, Ev::Hit, 0)]),
        sc("SOLSTICE", &[(0.0, 0.1), (0.5, 0.2), (1.0, 0.1)], &[(0.0, 0.45), (0.5, 0.65), (1.0, 0.45)], &[(0.0, 0.5), (0.5, 1.0), (1.0, 0.5)], &[(0.0, 0.3), (0.5, 0.7), (1.0, 0.3)], &[(0.33, Ev::Mode, 1), (0.5, Ev::Breath, 0), (0.66, Ev::Mode, 3)]),
    ]
}

pub fn initial_slots() -> Vec<Scene> {
    let mut v = factory_scenes();
    for k in v.len()..SLOTS {
        v.push(Scene::flat(&format!("NEW {}", k + 1 - 8)));
    }
    v
}

#[cfg(test)]
mod model_tests {
    use super::*;

    #[test]
    fn the_table_has_every_setting_once_with_stable_labels() {
        assert_eq!(DEFS.len(), NP);
        let mut seen = std::collections::HashSet::new();
        for d in DEFS.iter() {
            assert!(seen.insert(d.label), "{} appears twice", d.label);
            assert!(d.min <= d.default && d.default <= d.max, "{} default is in range", d.label);
        }
        assert_eq!(DEFS[vp(0, V_LEN)].label, "V1 Length");
        assert_eq!(DEFS[vp(5, V_PROB + 7)].label, "V6 Chance 8");
    }

    #[test]
    fn default_loops_are_on_the_sixteenth_grid_and_whole_tape_samples() {
        for v in 0..NV {
            let len = DEFS[vp(v, V_LEN)].default;
            assert_eq!(len % GRID_UNITS, 0, "V{} sits on the 1/16 s grid", v + 1);
            assert_eq!((len as usize * TAPE_PER_UNIT) as f64 / TAPE_RATE * UNIT_HZ, len as f64);
        }
    }

    #[test]
    fn the_horizon_of_music_for_airports_is_the_published_arithmetic() {
        // 23.5, 25.875 and 29.9375 s realign after 2,330,095.5 s.
        let l = lcm_all(&[47_000, 51_750, 59_875]).unwrap();
        assert_eq!(l as f64 / UNIT_HZ, 2_330_095.5);
    }

    #[test]
    fn the_horizon_saturates_instead_of_wrapping() {
        // the ten largest primes under 100000: their product is about 1e50
        let big = [99_991, 99_989, 99_971, 99_961, 99_929, 99_923, 99_907, 99_901, 99_881, 99_877];
        assert!(lcm_all(&big[..6]).is_some());
        assert!(lcm_all(&big).is_none(), "ten large coprime loops do not fit 128 bits");
        // the six loops the app can hold never overflow: 180000^6 is about 3.4e31
        assert!(lcm_all(&[MAX_LEN - 1, MAX_LEN - 3, MAX_LEN - 7, MAX_LEN - 9, MAX_LEN - 13, MAX_LEN - 19]).is_some());
    }

    #[test]
    fn scenes_survive_text_and_garbage() {
        for s in factory_scenes() {
            let back = Scene::from_text(&s.to_text()).unwrap();
            assert_eq!(back.name, s.name);
            for l in 0..LANES {
                assert_eq!(back.lanes[l].len(), s.lanes[l].len());
            }
            assert_eq!(back.events.len(), s.events.len());
        }
        assert!(Scene::from_text("nonsense").is_none());
        let mut s = Scene::flat("x");
        s.lanes[0] = vec![(f32::NAN, 9.0), (-3.0, f32::INFINITY)];
        s.sanitise();
        assert!(s.lanes[0].iter().all(|n| (0.0..=1.0).contains(&n.0) && (0.0..=1.0).contains(&n.1)));
    }

    #[test]
    fn lanes_ease_without_corners() {
        let l = [(0.0, 0.0), (0.5, 1.0), (1.0, 0.0)];
        assert_eq!(lane_value(&l, 0.0), 0.0);
        assert!((lane_value(&l, 0.5) - 1.0).abs() < 1e-6);
        assert!((lane_value(&l, 0.25) - 0.5).abs() < 1e-6);
        assert_eq!(lane_value(&l, f32::NAN), 0.0);
    }
}
