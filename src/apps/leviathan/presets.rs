//! The factory sounds. Each is written as the settings it changes (in their own units); `full` completes it from the
//! defaults at compile time, so a preset is always a whole sound and loading one never leaves the last one's settings
//! behind. Output and Platter are the player's and no preset touches them.

use super::params::*;

pub struct LevPreset {
    pub name: &'static str,
    pub category: &'static str,
    pub character: &'static str,
    pub purpose: &'static str,
    pub vals: &'static [(usize, f32); SOUND],
}

/// The settings a preset sets: all but Output and Platter (the last two).
pub const SOUND: usize = COUNT - 2;

/// Setting `i` at `v` in its own units, as 0..1.
const fn n(i: usize, v: f32) -> (usize, f32) {
    let d = &TABLE[i];
    (i, (v - d.lo) / (d.hi - d.lo))
}

const fn full(over: &[(usize, f32)]) -> [(usize, f32); SOUND] {
    let mut a = [(0usize, 0.0f32); SOUND];
    let mut i = 0;
    while i < SOUND {
        a[i] = (i, default_norm(i));
        i += 1;
    }
    let mut j = 0;
    while j < over.len() {
        a[over[j].0].1 = over[j].1;
        j += 1;
    }
    a
}

macro_rules! sound {
    ($id:ident, [$(($i:expr, $v:expr)),* $(,)?]) => {
        pub static $id: [(usize, f32); SOUND] = full(&[$(n($i, $v)),*]);
    };
}

sound!(BRAAM, [(SIZE, 55.0), (IMPACT, 60.0), (BODY, 80.0), (VOICES, 11.0), (SPREAD, 20.0), (CUTOFF, 26.0), (OPEN, 1.6), (ENV_AMT, 66.0), (BARK, 60.0), (VOWEL, 10.0)]);
sound!(SUB_DROP, [(SUB, 100.0), (SUB_FALL, 2.0), (FALL_TIME, 4.0), (BODY, 16.0), (GRIT, 20.0), (HIT, 76.0), (THUMP, 40.0), (REVERB, 20.0), (DROP, 2.0), (RELEASE, 4.0)]);
sound!(RISER_HIT, [(RISE, 90.0), (RISE_LEN, 4.0), (HIT, 90.0), (CRACK, 70.0), (IMPACT, 80.0), (BODY, 60.0), (AIR, 40.0), (OPEN, 0.3), (REVERB, 45.0)]);
sound!(DRONE_BED, [(SIZE, 90.0), (DREAD, 40.0), (ATTACK, 3.0), (OPEN, 6.0), (SWELL, 5.0), (REVERB, 70.0), (DECAY, 14.0), (HIT, 0.0), (CRACK, 0.0), (RELEASE, 8.0), (IMPACT, 10.0), (BARK, 25.0), (WIDTH, 85.0)]);
sound!(BOOM_808, [(BOOM, 90.0), (SUB, 100.0), (BODY, 16.0), (GRIT, 50.0), (DRIVE, 60.0), (HIT, 40.0), (REVERB, 12.0), (SIZE, 20.0), (RELEASE, 1.5)]);
sound!(DREAD_SCORE, [(SCORE, 1.0), (PROG, 0.0), (STEP, 6.0), (CHORD, 2.0), (DREAD, 70.0), (SIZE, 70.0), (RISE, 60.0), (REVERB, 50.0)]);
sound!(HORN_STAB, [(ATTACK, 0.02), (OPEN, 0.15), (BARK, 90.0), (VOWEL, 0.0), (CUTOFF, 45.0), (RELEASE, 1.0), (IMPACT, 60.0), (SIZE, 30.0), (VOICES, 14.0)]);
sound!(ABYSS, [(DREAD, 100.0), (VOWEL, 100.0), (CUTOFF, 10.0), (SUB, 90.0), (REVERB, 50.0), (DECAY, 12.0), (SIZE, 80.0), (HIT, 20.0), (RELEASE, 6.0)]);
sound!(TITAN_MARCH, [(SCORE, 1.0), (PROG, 1.0), (CHORD, 1.0), (STEP, 4.0), (IMPACT, 80.0), (HIT, 80.0), (RISE, 30.0)]);
sound!(PHRYGIAN, [(SCORE, 1.0), (PROG, 3.0), (CHORD, 0.0), (STEP, 8.0), (DREAD, 80.0), (SUB_FALL, 0.5), (FALL_TIME, 6.0)]);
sound!(GRIT_WALL, [(GRIT, 90.0), (DRIVE, 80.0), (FOLD, 70.0), (GRIT_HP, 500.0), (BODY, 60.0), (SUB, 70.0)]);
sound!(STORM_SWELL, [(AIR, 90.0), (SWELL, 6.0), (AIR_TONE, 3000.0), (RISE, 70.0), (REVERB, 60.0), (SIZE, 75.0), (ATTACK, 2.0)]);

pub const CATEGORIES: [&str; 5] = ["Braam", "Sub", "Riser", "Bed", "Score"];

pub static ALL: [LevPreset; 12] = [
    LevPreset { name: "BRAAM", category: "Braam", character: "brassy", purpose: "The trailer horn stack: a slow-opening wall of saws with the vowel bark on top.", vals: &BRAAM },
    LevPreset { name: "SUB DROP", category: "Sub", character: "falling", purpose: "A sine sub that falls two octaves over four seconds after a thump.", vals: &SUB_DROP },
    LevPreset { name: "RISER HIT", category: "Riser", character: "explosive", purpose: "Click the stick for a four second riser that lands on a hard hit.", vals: &RISER_HIT },
    LevPreset { name: "DRONE BED", category: "Bed", character: "vast", purpose: "A slow, wide bed that swells for seconds and rings in a long room.", vals: &DRONE_BED },
    LevPreset { name: "808 BOOM", category: "Sub", character: "punchy", purpose: "The decaying, pitch-kicked sub of a drum machine kick, saturated.", vals: &BOOM_808 },
    LevPreset { name: "DREAD SCORE", category: "Score", character: "dark", purpose: "Hold one pad: i VI III VII in triads, six seconds a chord, risers between.", vals: &DREAD_SCORE },
    LevPreset { name: "HORN STAB", category: "Braam", character: "barking", purpose: "A short, bright brass bark with a fast filter and a quick release.", vals: &HORN_STAB },
    LevPreset { name: "ABYSS", category: "Bed", character: "ominous", purpose: "As dark as it goes: closed filter, U vowel and a beating sub twin.", vals: &ABYSS },
    LevPreset { name: "TITAN MARCH", category: "Score", character: "heroic", purpose: "Hold one pad: i iv VI V as power chords, four seconds each, hard hits.", vals: &TITAN_MARCH },
    LevPreset { name: "PHRYGIAN", category: "Score", character: "menacing", purpose: "Hold one pad: the root and the flat second, eight seconds each.", vals: &PHRYGIAN },
    LevPreset { name: "GRIT WALL", category: "Braam", character: "distorted", purpose: "Folded, high-passed grit so the bass is heard on small speakers.", vals: &GRIT_WALL },
    LevPreset { name: "STORM SWELL", category: "Riser", character: "airy", purpose: "A noise swell over a slow stack, made for a riser before a hit.", vals: &STORM_SWELL },
];

/// The bank in the shell's format (`assets/presets/leviathan.json`): labels and positions 0..1.
pub fn bank_json() -> String {
    let label = |i: usize| DEFS[i].label;
    let vals = |v: &[(usize, f32)]| -> serde_json::Value {
        let mut m = serde_json::Map::new();
        for (i, x) in v {
            m.insert(label(*i).to_string(), serde_json::json!((*x as f64 * 1e6).round() / 1e6));
        }
        serde_json::Value::Object(m)
    };
    let init: Vec<(usize, f32)> = (0..SOUND).map(|i| (i, default_norm(i))).collect();
    let presets: Vec<serde_json::Value> = ALL.iter().map(|p| serde_json::json!({ "name": p.name, "category": p.category, "character": p.character, "purpose": p.purpose, "values": vals(p.vals) })).collect();
    let j = serde_json::json!({ "app": "leviathan", "categories": CATEGORIES, "init": vals(&init), "presets": presets });
    serde_json::to_string_pretty(&j).unwrap_or_default() + "\n"
}
