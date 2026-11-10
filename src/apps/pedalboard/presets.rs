//! The Pedalboard's preset store for the shell's preset sheet: the factory chains (`assets/presets/pedalboard.json`,
//! written by `tools/gen_pedalboard.py`) and the player's own boards, kept per copy of the app next to its scenes.
//! A preset is a whole board: which pedals, in what order, with which controls. Loading one is `Scene::apply`, the same
//! call the eight scene slots use, so nothing here touches the audio thread.

use super::defs::*;
use super::engine::*;
use super::model::{Scene, SlotSnap};
use crate::app::{PresetEntry, PresetSource};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::Arc;

const BANK: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/presets/pedalboard.json"));
const USER_FILE: &str = "presets_user.json";

#[derive(Clone)]
pub struct Item {
    pub entry: PresetEntry,
    pub scene: Scene,
}

pub struct PedPresets {
    sh: Arc<Shared>,
    dir: PathBuf,
    factory: Vec<Item>,
    user: Vec<Item>,
    cats: Vec<String>,
    cur: Option<usize>,
}

fn snap(id: &str, on: bool, set: &serde_json::Map<String, Value>) -> Option<SlotSnap> {
    let k = by_id(id)?;
    let def = all()[k];
    let mut v = def.defaults();
    for (name, x) in set {
        let Some(j) = def.ctls.iter().position(|c| c.name == name.as_str()) else { return None };
        let x = x.as_f64()? as f32;
        v[j] = match def.ctls[j].kind {
            Kind::Sw(lab) => x.round().clamp(0.0, (lab.len() - 1) as f32) / (lab.len() - 1) as f32,
            Kind::Knob(_) => x.clamp(0.0, 1.0),
        };
    }
    v[RAMP] = 0.4;
    Some(SlotSnap { id: id.to_string(), bypass: !on, aux: false, lane: 0, bounce: false, top: true, tap: false, v, src: [0; MAXP], fall: [false; MAXP], toe: [-1.0; MAXP], cap: None })
}

/// The factory board for one bank entry (`None` when a pedal or control name is not the app's).
fn scene_of(e: &Value) -> Option<Scene> {
    let name: String = e.get("name")?.as_str()?.chars().take(16).collect();
    let mut slots: Vec<Option<SlotSnap>> = vec![None; SLOTS];
    for (i, l) in e.get("chain")?.as_array()?.iter().enumerate() {
        if i >= SLOTS {
            return None;
        }
        slots[i] = Some(snap(l.get("pedal")?.as_str()?, l.get("on").and_then(|x| x.as_bool()).unwrap_or(true), l.get("set")?.as_object()?)?);
    }
    let f = |k: &str, d: f32| e.get(k).and_then(|x| x.as_f64()).map_or(d, |x| x as f32);
    Some(Scene {
        name, parallel: false, bal: 0.5, input: 0.5, output: f("output", 0.7).clamp(0.0, 1.0), bpm: f("bpm", 100.0).clamp(30.0, 300.0), order: std::array::from_fn(|i| i), slots,
        out_mode: e.get("out_mode").and_then(|x| x.as_u64()).map_or(1, |x| (x as u8).min(2)), width: f("width", 0.5).clamp(0.0, 1.0), pan: 0.5, split: false,
    })
}

/// The factory items, in bank order. Panics in tests (not at run time) when a name does not resolve: see `preset_tests`.
pub fn factory_items() -> Vec<Item> {
    let Ok(Value::Object(root)) = serde_json::from_str::<Value>(BANK) else { return Vec::new() };
    let Some(list) = root.get("presets").and_then(|p| p.as_array()) else { return Vec::new() };
    list.iter()
        .filter_map(|e| {
            let s = |k: &str| e.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
            Some(Item {
                entry: PresetEntry { name: s("name"), category: s("category"), character: s("character"), purpose: s("purpose"), user: false },
                scene: scene_of(e)?,
            })
        })
        .collect()
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn unit(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1u64 << 24) as f32
    }
}

impl PedPresets {
    pub fn new(sh: Arc<Shared>, dir: PathBuf) -> Self {
        let factory = factory_items();
        let mut cats: Vec<String> = Vec::new();
        for it in &factory {
            if !cats.contains(&it.entry.category) {
                cats.push(it.entry.category.clone());
            }
        }
        let mut p = PedPresets { sh, dir, factory, user: Vec::new(), cats, cur: None };
        p.user = p.read_user();
        p
    }

    fn read_user(&self) -> Vec<Item> {
        let Ok(text) = std::fs::read_to_string(self.dir.join(USER_FILE)) else { return Vec::new() };
        let Ok(Value::Array(a)) = serde_json::from_str::<Value>(&text) else { return Vec::new() };
        a.iter()
            .filter_map(|v| {
                let name = v.get("name")?.as_str()?.chars().take(24).collect::<String>();
                let category = v.get("category").and_then(|c| c.as_str()).unwrap_or("User").to_string();
                let scene = Scene::from_json(v.get("scene")?)?;
                Some(Item { entry: PresetEntry { name, category, character: "user".into(), purpose: "Saved from the board.".into(), user: true }, scene })
            })
            .collect()
    }

    fn write_user(&self) -> std::io::Result<()> {
        let a: Vec<Value> = self.user.iter().map(|u| json!({ "name": u.entry.name, "category": u.entry.category, "scene": u.scene.to_json() })).collect();
        std::fs::create_dir_all(&self.dir)?;
        let tmp = self.dir.join(format!("{USER_FILE}.tmp"));
        std::fs::write(&tmp, serde_json::to_string_pretty(&Value::Array(a))?)?;
        std::fs::rename(tmp, self.dir.join(USER_FILE))
    }

    fn item(&self, idx: usize) -> Option<&Item> {
        if idx < self.factory.len() { self.factory.get(idx) } else { self.user.get(idx - self.factory.len()) }
    }

    fn knob_nudge(&mut self, seed: u64, span: f32) {
        let mut sc = Scene::capture(&self.sh, "");
        let mut r = Rng(seed ^ 0xA5A5_1234);
        for s in sc.slots.iter_mut().flatten() {
            let Some(k) = by_id(&s.id) else { continue };
            for (j, c) in all()[k].ctls.iter().enumerate() {
                if matches!(c.kind, Kind::Knob(_)) && !c.hidden {
                    s.v[j] = (s.v[j] + (r.unit() - 0.5) * 2.0 * span).clamp(0.0, 1.0);
                }
            }
        }
        sc.apply(&self.sh);
        self.cur = None;
    }
}

impl PresetSource for PedPresets {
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
        (Scene::capture(&self.sh, "").slots == it.scene.slots).then_some(i)
    }
    fn load(&mut self, idx: usize) -> bool {
        let Some(it) = self.item(idx).cloned() else { return false };
        it.scene.apply(&self.sh);
        self.cur = Some(idx);
        true
    }
    fn init(&mut self) {
        // The initial sound of a board is no pedals at all: the input goes straight out.
        let mut sc = Scene::capture(&self.sh, "Init");
        sc.slots = vec![None; SLOTS];
        sc.order = std::array::from_fn(|i| i);
        sc.apply(&self.sh);
        self.cur = None;
    }
    fn save_user(&mut self, name: &str, category: &str) -> Result<usize, String> {
        let name: String = name.trim().chars().take(24).collect();
        if name.is_empty() {
            return Err("Give the preset a name".into());
        }
        let category = if category.trim().is_empty() { "User".to_string() } else { category.trim().to_string() };
        let scene = Scene::capture(&self.sh, &name);
        let item = Item { entry: PresetEntry { name: name.clone(), category: category.clone(), character: "user".into(), purpose: "Saved from the board.".into(), user: true }, scene };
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
        // A new board of 2..4 pedals from different families, every knob somewhere in the middle of its travel.
        let mut r = Rng(seed ^ 0x5EED_B0A2D);
        let n = 2 + (r.next() % 3) as usize;
        let mut slots: Vec<Option<SlotSnap>> = vec![None; SLOTS];
        let mut used_cat: Vec<Cat> = Vec::new();
        let pedals = all();
        let mut k = 0;
        let mut tries = 0;
        while k < n && tries < 60 {
            tries += 1;
            let d = pedals[(r.next() % pedals.len() as u64) as usize];
            // a random board must not depend on which files happen to be on the card
            if super::capture::is_capture(d) {
                continue;
            }
            if used_cat.contains(&d.cat) && tries < 40 {
                continue;
            }
            used_cat.push(d.cat);
            let mut v = d.defaults();
            for (j, c) in d.ctls.iter().enumerate() {
                if c.hidden {
                    continue;
                }
                v[j] = match c.kind {
                    Kind::Knob(_) => 0.2 + 0.6 * r.unit(),
                    Kind::Sw(l) => (r.next() % l.len() as u64) as f32 / (l.len() - 1).max(1) as f32,
                };
            }
            v[RAMP] = 0.4;
            slots[k] = Some(SlotSnap { id: d.id.to_string(), bypass: false, aux: false, lane: 0, bounce: false, top: true, tap: false, v, src: [0; MAXP], fall: [false; MAXP], toe: [-1.0; MAXP], cap: None });
            k += 1;
        }
        let mut sc = Scene::capture(&self.sh, "Random");
        sc.slots = slots;
        sc.order = std::array::from_fn(|i| i);
        sc.apply(&self.sh);
        self.cur = None;
    }
    fn mutate(&mut self, seed: u64) {
        self.knob_nudge(seed, 0.1);
    }
}
