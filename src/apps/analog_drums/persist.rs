//! Saving and loading a whole drum bank (kit, dials, patterns, song) to
//! `<saves>/analog_drums/bank-N.json`. `PORTAMAX_SAVES_DIR` moves the folder
//! (the same convention as every other app's saves), so tests and renders
//! never touch the player's own files. Writes are atomic (temp file, rename).

use super::engine::{Shared, LANES, LOCKS, MAXSTEPS, NO_CHANCE, PATTERNS, RATES, SONG_MAX};
use super::kits::VOICES;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::atomic::Ordering::Relaxed;

pub const SLOTS: usize = 8;
const VERSION: u32 = 1;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct SavedPattern {
    pub index: u8,
    pub len: u8,
    pub lanes: Vec<Vec<u8>>,
    /// Parameter locks, `[voice][step][tune, decay, level]` flattened (older files have none).
    #[serde(default)]
    pub locks: Vec<u8>,
    /// Chance per `[voice][step]`, percent (older files have none: always).
    #[serde(default)]
    pub chance: Vec<u8>,
}

/// The acid bass line: its knobs, the transpose, and a 16-step line per pattern slot (older files have none).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct SavedBass {
    pub params: Vec<f32>,
    pub transpose: i32,
    pub mute: bool,
    /// (pattern index, length, the sixteen step words)
    pub lines: Vec<(u8, u8, Vec<u16>)>,
    pub fill: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Saved {
    #[serde(default)]
    pub bass: SavedBass,
    pub version: u32,
    pub kit: u8,
    pub dials: Vec<f32>,
    pub pan: Vec<f32>,
    pub mute: Vec<bool>,
    pub solo: Vec<bool>,
    pub accent: f32,
    pub swing: f32,
    pub drift: f32,
    /// Where the bass line plays ("Own sound", or the instrument it is sent to), saved with the patterns; empty in
    /// older saves, which leave the route alone.
    #[serde(default)]
    pub bass_route: String,
    /// Flam grace level and gap (0..1); older saves have neither and keep the defaults.
    #[serde(default = "flam_level_default")]
    pub flam_level: f32,
    #[serde(default = "flam_gap_default")]
    pub flam_gap: f32,
    pub drive: f32,
    pub filter: f32,
    pub comp: f32,
    pub bpm: f32,
    /// The step rate (index into `RATES`).
    #[serde(default)]
    pub rate: u8,
    pub patterns: Vec<SavedPattern>,
    pub song: Vec<u8>,
    pub song_on: bool,
}

pub fn capture(sh: &Shared, bpm: f32) -> Saved {
    let mut patterns = Vec::new();
    for p in 0..PATTERNS {
        if sh.pattern_used(p) || sh.plen(p) != 16 {
            let lanes = (0..LANES).map(|l| (0..MAXSTEPS).map(|s| sh.step(p, l, s)).collect()).collect();
            let locks = (0..VOICES).flat_map(|v| (0..MAXSTEPS).flat_map(move |s| (0..LOCKS).map(move |k| (v, s, k)))).map(|(v, s, k)| sh.lock_raw(p, v, s, k)).collect();
            let chance = (0..VOICES).flat_map(|v| (0..MAXSTEPS).map(move |s| (v, s))).map(|(v, s)| sh.chance(p, v, s)).collect();
            patterns.push(SavedPattern { index: p as u8, len: sh.plen(p) as u8, lanes, locks, chance });
        }
    }
    let b = &sh.bass;
    let bass = SavedBass {
        params: (0..super::bass::NP).map(|i| b.param(i)).collect(),
        transpose: b.transpose(),
        mute: b.mute.load(Relaxed),
        lines: (0..PATTERNS).filter(|p| b.used(*p) || b.plen(*p) != 16).map(|p| (p as u8, b.plen(p) as u8, (0..super::bass::BASS_STEPS).map(|s| b.step(p, s)).collect())).collect(),
        fill: sh.fill.load(Relaxed),
    };
    Saved {
        bass,
        version: VERSION,
        kit: sh.kit.load(Relaxed),
        dials: (0..VOICES).flat_map(|v| (0..5).map(move |i| (v, i))).map(|(v, i)| sh.dial(v, i)).collect(),
        pan: sh.pan.iter().map(|p| p.get()).collect(),
        mute: sh.mute.iter().map(|m| m.load(Relaxed)).collect(),
        solo: sh.solo.iter().map(|m| m.load(Relaxed)).collect(),
        accent: sh.accent.get(),
        swing: sh.swing.get(),
        drift: sh.drift.get(),
        bass_route: String::new(),
        flam_level: sh.flam_level.get(),
        flam_gap: sh.flam_gap.get(),
        drive: sh.drive.get(),
        filter: sh.filter.get(),
        comp: sh.comp.get(),
        bpm,
        rate: sh.rate.load(Relaxed),
        patterns,
        song: (0..sh.song_len.load(Relaxed) as usize).map(|i| sh.song(i)).collect(),
        song_on: sh.song_on.load(Relaxed),
    }
}

/// Puts a saved bank into the live state. Returns the saved tempo.
pub fn apply(sh: &Shared, s: &Saved) -> f32 {
    sh.kit.store(s.kit.min(5), Relaxed);
    for (k, d) in s.dials.iter().take(VOICES * 5).enumerate() {
        sh.set_dial(k / 5, k % 5, if d.is_finite() { *d } else { 0.5 });
    }
    for (k, p) in s.pan.iter().take(VOICES).enumerate() {
        sh.pan[k].set(p.clamp(-1.0, 1.0));
    }
    for (k, m) in s.mute.iter().take(VOICES).enumerate() {
        sh.mute[k].store(*m, Relaxed);
    }
    for (k, m) in s.solo.iter().take(VOICES).enumerate() {
        sh.solo[k].store(*m, Relaxed);
    }
    sh.accent.set(s.accent.clamp(0.0, 1.0));
    sh.swing.set(s.swing.clamp(0.0, 0.4));
    sh.drift.set(s.drift.clamp(0.0, 1.0));
    sh.flam_level.set(s.flam_level.clamp(0.0, 1.0));
    sh.flam_gap.set(s.flam_gap.clamp(0.0, 1.0));
    sh.drive.set(s.drive.clamp(0.0, 1.0));
    sh.filter.set(s.filter.clamp(0.0, 1.0));
    sh.comp.set(s.comp.clamp(0.0, 1.0));
    sh.rate.store(s.rate.min(RATES.len() as u8 - 1), Relaxed);
    for p in 0..PATTERNS {
        sh.clear_pattern(p);
        sh.set_plen(p, 16);
    }
    for sp in &s.patterns {
        let p = sp.index as usize;
        if p >= PATTERNS {
            continue;
        }
        sh.set_plen(p, sp.len as usize);
        for (l, lane) in sp.lanes.iter().take(LANES).enumerate() {
            for (st, b) in lane.iter().take(MAXSTEPS).enumerate() {
                sh.set_step(p, l, st, *b);
            }
        }
        for (i, b) in sp.locks.iter().take(VOICES * MAXSTEPS * LOCKS).enumerate() {
            let (v, rest) = (i / (MAXSTEPS * LOCKS), i % (MAXSTEPS * LOCKS));
            sh.set_lock_raw(p, v, rest / LOCKS, rest % LOCKS, *b);
        }
        for (i, c) in sp.chance.iter().take(VOICES * MAXSTEPS).enumerate() {
            sh.set_chance(p, i / MAXSTEPS, i % MAXSTEPS, if *c > 100 { NO_CHANCE } else { *c });
        }
    }
    // the bass line (a bank saved before it existed leaves the defaults and an empty line)
    let b = &sh.bass;
    b.reset_params();
    for (i, x) in s.bass.params.iter().take(super::bass::NP).enumerate() {
        b.set_param(i, *x);
    }
    b.set_transpose(s.bass.transpose);
    b.mute.store(s.bass.mute, Relaxed);
    sh.fill.store(s.bass.fill, Relaxed);
    for p in 0..PATTERNS {
        b.clear(p);
    }
    for (p, len, steps) in &s.bass.lines {
        let p = *p as usize;
        if p >= PATTERNS {
            continue;
        }
        b.set_plen(p, *len as usize);
        for (i, w) in steps.iter().take(super::bass::BASS_STEPS).enumerate() {
            b.set_step(p, i, *w & 0x3FF);
        }
    }
    let n = s.song.len().min(SONG_MAX);
    for i in 0..SONG_MAX {
        sh.set_song(i, if i < n { s.song[i].min(PATTERNS as u8 - 1) } else { 255 });
    }
    sh.song_len.store(n as u8, Relaxed);
    sh.song_on.store(s.song_on && n > 0, Relaxed);
    s.bpm
}

pub fn dir() -> PathBuf {
    dir_for("analog_drums")
}

/// The bank folder of the original (`analog_drums`) or of copy N (`analog_drums-N`).
pub fn dir_for(key: &str) -> PathBuf {
    let root = std::env::var_os("PORTAMAX_SAVES_DIR").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/saves")));
    root.join(key)
}

pub fn path(slot: usize) -> PathBuf {
    path_in(&dir(), slot)
}

pub fn path_in(dir: &std::path::Path, slot: usize) -> PathBuf {
    dir.join(format!("bank-{}.json", slot.clamp(1, SLOTS)))
}

pub fn exists(slot: usize) -> bool {
    path(slot).is_file()
}


pub fn save_to(dir: &std::path::Path, slot: usize, s: &Saved) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let text = serde_json::to_string(s).map_err(|e| e.to_string())?;
    let tmp = dir.join(format!("bank-{slot}.json.tmp"));
    std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, dir.join(format!("bank-{}.json", slot.clamp(1, SLOTS)))).map_err(|e| e.to_string())
}

pub fn load_from(dir: &std::path::Path, slot: usize) -> Result<Saved, String> {
    let text = std::fs::read_to_string(dir.join(format!("bank-{}.json", slot.clamp(1, SLOTS)))).map_err(|_| "nothing saved there".to_string())?;
    let s: Saved = serde_json::from_str(&text).map_err(|e| format!("unreadable: {e}"))?;
    if s.version > VERSION {
        return Err("saved by a newer version".into());
    }
    Ok(s)
}

fn flam_level_default() -> f32 { 0.5 }
fn flam_gap_default() -> f32 { 0.2 }
