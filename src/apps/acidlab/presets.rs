//! ACID LAB's presets for the shell's preset sheet. A preset is a whole session: the tempo, every knob, the patterns
//! of both basses and the drums, and the song. The factory bank (`assets/presets/acidlab.json`) is written by
//! `tools/gen_acidlab.py`; the player's own are kept per copy of the app in `presets_user.json`.
//! The same pieces carry the app's state through the patch file (`snapshot_params` / `restore_params`).

use super::engine::*;
use super::params::*;
use super::pattern::*;
use crate::app::{Param, PresetEntry, PresetSource};
use crate::presets::Rng;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::Arc;

const BANK: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/presets/acidlab.json"));
const USER_FILE: &str = "presets_user.json";

#[derive(Clone, Debug)]
pub struct Item {
    pub entry: PresetEntry,
    pub tempo: f32,
    pub song_mode: bool,
    pub start: usize,
    pub cur: [usize; 3],
    pub values: Vec<(usize, f32)>,
    pub text: String,
}

fn index_of(label: &str) -> Option<usize> {
    defs().iter().position(|d| d.label == label)
}

/// Puts a preset on the panel: defaults first (a preset never inherits the last one), then what it names.
pub fn apply(sh: &Shared, it: &Item) -> Result<(), String> {
    parse_into(&it.text, &sh.pats, &sh.song)?;
    for (i, d) in defs().iter().enumerate() {
        sh.set(i, d.def);
    }
    for (i, n) in &it.values {
        sh.set(*i, *n);
    }
    sh.set_tempo(it.tempo);
    sh.song_mode.store(it.song_mode as u32, Relaxed);
    sh.start_sec.store(it.start as u32, Relaxed);
    for p in 0..3 {
        sh.cur[p].store(it.cur[p].min(N_PAT - 1) as u32, Relaxed);
    }
    Ok(())
}

pub fn capture(sh: &Shared, name: &str, category: &str, purpose: &str, user: bool) -> Item {
    Item {
        entry: PresetEntry { name: name.into(), category: category.into(), character: if user { "user".into() } else { String::new() }, purpose: purpose.into(), user },
        tempo: sh.tempo(),
        song_mode: sh.is_song(),
        start: sh.start_sec.load(Relaxed) as usize,
        cur: [0, 1, 2].map(|p| sh.cur_pat(p)),
        values: (0..N_PARAMS).map(|i| (i, sh.n(i))).collect(),
        text: to_text(&sh.pats, &sh.song),
    }
}

fn item_of(e: &Value) -> Option<Item> {
    let s = |k: &str| e.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
    let mut values = Vec::new();
    if let Some(Value::Object(m)) = e.get("values") {
        for (k, v) in m {
            values.push((index_of(k)?, v.as_f64()? as f32));
        }
    }
    let cur_v = e.get("cur").and_then(|c| c.as_array());
    let mut cur = [0usize; 3];
    if let Some(a) = cur_v {
        for (i, x) in a.iter().take(3).enumerate() {
            cur[i] = x.as_u64()? as usize;
        }
    }
    Some(Item {
        entry: PresetEntry { name: s("name").chars().take(28).collect(), category: s("category"), character: s("character"), purpose: s("purpose"), user: e.get("user").and_then(|u| u.as_bool()).unwrap_or(false) },
        tempo: e.get("tempo").and_then(|t| t.as_f64()).unwrap_or(120.0) as f32,
        song_mode: e.get("song_mode").and_then(|t| t.as_bool()).unwrap_or(false),
        start: e.get("start").and_then(|t| t.as_u64()).unwrap_or(0) as usize,
        cur,
        values,
        text: s("text"),
    })
}

/// The factory sessions in bank order. A bank entry with an unknown control name is dropped here and caught by a test.
pub fn factory_items() -> Vec<Item> {
    let Ok(Value::Object(root)) = serde_json::from_str::<Value>(BANK) else { return Vec::new() };
    let Some(list) = root.get("presets").and_then(|p| p.as_array()) else { return Vec::new() };
    list.iter().filter_map(item_of).collect()
}

pub fn bank_categories() -> Vec<String> {
    let Ok(Value::Object(root)) = serde_json::from_str::<Value>(BANK) else { return Vec::new() };
    root.get("categories").and_then(|c| c.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default()
}

pub struct AcidPresets {
    sh: Arc<Shared>,
    dir: PathBuf,
    factory: Vec<Item>,
    user: Vec<Item>,
    cats: Vec<String>,
    cur: Option<usize>,
}

impl AcidPresets {
    pub fn new(sh: Arc<Shared>, dir: PathBuf) -> Self {
        let mut p = AcidPresets { sh, dir, factory: factory_items(), user: Vec::new(), cats: bank_categories(), cur: None };
        p.user = p.read_user();
        p
    }

    fn read_user(&self) -> Vec<Item> {
        let Ok(text) = std::fs::read_to_string(self.dir.join(USER_FILE)) else { return Vec::new() };
        let Ok(Value::Array(a)) = serde_json::from_str::<Value>(&text) else { return Vec::new() };
        a.iter().filter_map(item_of).map(|mut i| {
            i.entry.user = true;
            i.entry.character = "user".into();
            i
        }).collect()
    }

    fn write_user(&self) -> std::io::Result<()> {
        let a: Vec<Value> = self
            .user
            .iter()
            .map(|u| {
                let values: serde_json::Map<String, Value> = u.values.iter().map(|(i, n)| (defs()[*i].label.clone(), json!(*n))).collect();
                json!({ "name": u.entry.name, "category": u.entry.category, "purpose": u.entry.purpose, "tempo": u.tempo, "song_mode": u.song_mode, "start": u.start, "cur": u.cur, "values": values, "text": u.text })
            })
            .collect();
        std::fs::create_dir_all(&self.dir)?;
        let tmp = self.dir.join(format!("{USER_FILE}.tmp"));
        std::fs::write(&tmp, serde_json::to_string(&Value::Array(a))?)?;
        std::fs::rename(tmp, self.dir.join(USER_FILE))
    }

    pub fn item(&self, idx: usize) -> Option<&Item> {
        if idx < self.factory.len() {
            self.factory.get(idx)
        } else {
            self.user.get(idx - self.factory.len())
        }
    }
    pub fn factory_len(&self) -> usize {
        self.factory.len()
    }
}

impl PresetSource for AcidPresets {
    fn entries(&self) -> Vec<PresetEntry> {
        self.factory.iter().chain(self.user.iter()).map(|i| i.entry.clone()).collect()
    }
    fn categories(&self) -> Vec<String> {
        let mut c = self.cats.clone();
        for u in &self.user {
            if !c.contains(&u.entry.category) {
                c.push(u.entry.category.clone());
            }
        }
        c
    }
    fn current(&self) -> Option<usize> {
        let i = self.cur?;
        let it = self.item(i)?;
        let now = capture(&self.sh, "", "", "", false);
        (now.text == it.text && (now.tempo - it.tempo).abs() < 0.5).then_some(i)
    }
    fn load(&mut self, idx: usize) -> bool {
        let Some(it) = self.item(idx).cloned() else { return false };
        if apply(&self.sh, &it).is_err() {
            return false;
        }
        self.cur = Some(idx);
        true
    }
    fn init(&mut self) {
        // the initial session: default knobs, empty patterns, one steady bass note and a kick so it can be heard
        self.sh.pats.clear_all();
        self.sh.song.clear();
        for (i, d) in defs().iter().enumerate() {
            self.sh.set(i, d.def);
        }
        self.sh.set_tempo(120.0);
        self.sh.song_mode.store(0, Relaxed);
        for p in 0..3 {
            self.sh.cur[p].store(0, Relaxed);
        }
        for s in [0usize, 4, 8, 12] {
            self.sh.pats.set_hit(0, s, 0, Hit { on: true, accent: s == 0, flam: false });
        }
        for s in [0usize, 3, 6, 10] {
            self.sh.pats.set_bass(0, 0, s, BassStep::note(36));
        }
        self.cur = None;
    }
    fn save_user(&mut self, name: &str, category: &str) -> Result<usize, String> {
        let name: String = name.trim().chars().take(24).collect();
        if name.is_empty() {
            return Err("Give the preset a name".into());
        }
        let category = if category.trim().is_empty() { "User".to_string() } else { category.trim().to_string() };
        let item = capture(&self.sh, &name, &category, "Saved from the session.", true);
        let at = match self.user.iter().position(|u| u.entry.name == name && u.entry.category == category) {
            Some(p) => {
                self.user[p] = item;
                p
            }
            None => {
                self.user.push(item);
                self.user.len() - 1
            }
        };
        self.write_user().map_err(|e| format!("Could not save: {e}"))?;
        let idx = self.factory.len() + at;
        self.cur = Some(idx);
        Ok(idx)
    }
    fn randomize(&mut self, seed: u64) {
        let sh = &self.sh;
        let mut r = Rng(seed ^ 0xAC1D);
        let roots = [33u8, 34, 36, 38, 40, 41, 43];
        let root = roots[(r.next() % roots.len() as u64) as usize];
        for p in 0..3 {
            sh.cur[p].store(0, Relaxed);
        }
        sh.song.clear();
        sh.song_mode.store(0, Relaxed);
        for b in 0..2 {
            sh.pats.set_len(b, 0, 16);
            sh.pats.randomise_bass(b, 0, r.next(), if b == 0 { root } else { root + 12 });
            if b == 1 {
                // the second bass answers with fewer notes
                for i in 0..16 {
                    if i % 2 == 1 {
                        sh.pats.set_bass(1, 0, i, BassStep::REST);
                    }
                }
            }
            for (off, lo, hi) in [(B_CUT, 0.18, 0.6), (B_RES, 0.3, 0.85), (B_ENV, 0.35, 0.9), (B_DEC, 0.2, 0.7), (B_ACC, 0.4, 0.9), (B_DIST, 0.0, 0.5)] {
                sh.set(bass_p(b, off), lo + (hi - lo) * r.unit());
            }
            sh.set(bass_p(b, B_WAVE), if r.unit() < 0.7 { 0.0 } else { 1.0 });
        }
        sh.pats.set_len(2, 0, 16);
        sh.pats.randomise_drums(0, r.next());
        sh.set(G_KIT, if r.unit() < 0.5 { 0.0 } else { 1.0 });
        sh.set_tempo(100.0 + 50.0 * r.unit());
        self.cur = None;
    }
    fn mutate(&mut self, seed: u64) {
        let sh = &self.sh;
        let mut r = Rng(seed ^ 0x3E3E);
        for p in 0..3 {
            sh.pats.mutate(p, sh.cur_pat(p), r.next());
        }
        for b in 0..2 {
            for off in [B_CUT, B_RES, B_ENV, B_DEC] {
                let i = bass_p(b, off);
                sh.set(i, (sh.n(i) + (r.unit() - 0.5) * 0.16).clamp(0.0, 1.0));
            }
        }
        self.cur = None;
    }
}

// ---------------------------------------------------------------- the patch file

pub const L_TEMPO: &str = "Tempo";
pub const L_MODE: &str = "Song Mode";
pub const L_SEL: [&str; 3] = ["Sel Bass 1", "Sel Bass 2", "Sel Drums"];
pub const L_DATA: &str = "Pattern Data";

pub fn snapshot_params(sh: &Shared) -> Vec<Param> {
    let mut v: Vec<Param> = (0..N_PARAMS).map(|i| Param { label: defs()[i].label.clone(), value: show(i, sh.n(i)), norm: Some(sh.n(i)) }).collect();
    v.push(Param { label: L_TEMPO.into(), value: format!("{:.1}", sh.tempo()), norm: Some(((sh.tempo() - 40.0) / 260.0).clamp(0.0, 1.0)) });
    v.push(Param { label: L_MODE.into(), value: if sh.is_song() { "SONG".into() } else { "PATTERN".into() }, norm: Some(sh.is_song() as u32 as f32) });
    for p in 0..3 {
        v.push(Param { label: L_SEL[p].into(), value: pat_name(sh.cur_pat(p)), norm: Some(sh.cur_pat(p) as f32 / (N_PAT - 1) as f32) });
    }
    v.push(Param { label: L_DATA.into(), value: to_text(&sh.pats, &sh.song), norm: None });
    v
}

pub fn restore_params(sh: &Shared, saved: &[Param]) {
    // the pattern data first, so the selection that follows points at patterns that exist
    if let Some(d) = saved.iter().find(|p| p.label == L_DATA) {
        let _ = parse_into(&d.value, &sh.pats, &sh.song);
    }
    for p in saved {
        let Some(n) = p.norm.filter(|n| n.is_finite()) else { continue };
        if let Some(i) = index_of(&p.label) {
            sh.set(i, n);
        } else if p.label == L_TEMPO {
            sh.set_tempo(40.0 + 260.0 * n.clamp(0.0, 1.0));
        } else if p.label == L_MODE {
            sh.song_mode.store((n > 0.5) as u32, Relaxed);
        } else if let Some(k) = L_SEL.iter().position(|l| *l == p.label) {
            sh.cur[k].store((n.clamp(0.0, 1.0) * (N_PAT - 1) as f32).round() as u32, Relaxed);
        }
    }
}
