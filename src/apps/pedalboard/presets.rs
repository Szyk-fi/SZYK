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

/// One of the player's boards as the file holds it. A board that does not read back is kept (listed greyed, with the
/// reason) and written back untouched, so nothing the player saved is ever dropped by a save, a rename or a delete.
struct UserBoard {
    entry: PresetEntry,
    /// `None` when the board does not read back (`problem` says why).
    scene: Option<Scene>,
    problem: Option<String>,
    /// The file's own text for this board, written back as it was (so a pedal this build does not know survives a save).
    /// `None` for a board made this session, and, with no scene, for the stand-in of a file that cannot be read at all.
    raw: Option<Value>,
}

impl UserBoard {
    fn to_json(&self) -> Option<Value> {
        match (&self.raw, &self.scene) {
            (Some(r), _) => Some(r.clone()),
            (None, Some(s)) => Some(json!({ "name": self.entry.name, "category": self.entry.category, "scene": s.to_json() })),
            (None, None) => None,
        }
    }
}

pub struct PedPresets {
    sh: Arc<Shared>,
    dir: PathBuf,
    factory: Vec<Item>,
    user: Vec<UserBoard>,
    cats: Vec<String>,
    cur: Option<usize>,
    /// The whole boards file could not be read: why. The next write keeps a copy of it first.
    damaged: Option<String>,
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

/// The name a board file entry is listed under: its own, else a numbered stand-in.
fn board_name(v: &Value, i: usize) -> String {
    v.get("name").and_then(|n| n.as_str()).map(|n| n.trim().chars().take(24).collect::<String>()).filter(|n| !n.is_empty()).unwrap_or_else(|| format!("Board {}", i + 1))
}

/// Pedal ids a saved board names that this build does not have (they are left out when the board loads).
fn unknown_pedals(scene: &Value) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for s in scene.get("slots").and_then(|a| a.as_array()).into_iter().flatten() {
        if let Some(id) = s.get("id").and_then(|x| x.as_str()) {
            if by_id(id).is_none() && !out.iter().any(|o| o == id) {
                out.push(id.to_string());
            }
        }
    }
    out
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
        let (user, damaged) = Self::read_user(&dir);
        PedPresets { sh, dir, factory, user, cats, cur: None, damaged }
    }

    fn ghost(reason: &str) -> UserBoard {
        UserBoard {
            entry: PresetEntry { name: USER_FILE.into(), category: "User".into(), character: "unreadable".into(), purpose: reason.into(), user: true },
            scene: None,
            problem: Some(reason.into()),
            raw: None,
        }
    }

    /// The player's boards from the file: every entry in it is listed, readable or not. A file that cannot be read at all
    /// gives one stand-in entry that says so (and the reason is kept to copy the file aside before the next write).
    fn read_user(dir: &std::path::Path) -> (Vec<UserBoard>, Option<String>) {
        let damaged = |why: String| {
            let reason = format!("{USER_FILE} {why}. The next SAVE keeps a copy of it as {USER_FILE}.unreadable");
            (vec![Self::ghost(&reason)], Some(reason))
        };
        let text = match std::fs::read_to_string(dir.join(USER_FILE)) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return (Vec::new(), None),
            Err(e) => return damaged(format!("cannot be read ({e})")),
        };
        let list = match serde_json::from_str::<Value>(&text) {
            Ok(Value::Array(a)) => a,
            Ok(_) => return damaged("is not a list of boards".into()),
            Err(e) => return damaged(format!("is damaged ({e})")),
        };
        let boards = list
            .into_iter()
            .enumerate()
            .map(|(i, v)| {
                let name = board_name(&v, i);
                let category = v.get("category").and_then(|c| c.as_str()).map(str::trim).filter(|c| !c.is_empty()).unwrap_or("User").to_string();
                let (scene, problem, purpose) = match v.get("scene") {
                    None => (None, Some("The file has no board data for this one".to_string()), String::new()),
                    Some(sv) => match Scene::from_json(sv) {
                        None => (None, Some("Its board data does not read back".to_string()), String::new()),
                        Some(sc) => {
                            let missing = unknown_pedals(sv);
                            let note = if missing.is_empty() { "Saved from the board.".to_string() } else { format!("Saved from the board. Left out, not in this version: {}", missing.join(", ")) };
                            (Some(sc), None, note)
                        }
                    },
                };
                let purpose = problem.clone().unwrap_or(purpose);
                let character = if problem.is_some() { "unreadable" } else { "user" }.to_string();
                UserBoard { entry: PresetEntry { name, category, character, purpose, user: true }, scene, problem, raw: Some(v) }
            })
            .collect();
        (boards, None)
    }

    /// Writes the boards file. A file that could not be read is copied aside first, never overwritten blind.
    fn write_user(&mut self) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.dir)?;
        let path = self.dir.join(USER_FILE);
        if self.damaged.is_some() && path.exists() {
            let mut bak = self.dir.join(format!("{USER_FILE}.unreadable"));
            let mut n = 1;
            while bak.exists() {
                n += 1;
                bak = self.dir.join(format!("{USER_FILE}.unreadable{n}"));
            }
            std::fs::copy(&path, &bak)?;
        }
        let a: Vec<Value> = self.user.iter().filter_map(|u| u.to_json()).collect();
        let tmp = self.dir.join(format!("{USER_FILE}.tmp"));
        std::fs::write(&tmp, serde_json::to_string_pretty(&Value::Array(a))?)?;
        std::fs::rename(tmp, path)?;
        self.damaged = None;
        self.user.retain(|u| u.scene.is_some() || u.raw.is_some());
        Ok(())
    }

    fn scene_at(&self, idx: usize) -> Option<&Scene> {
        if idx < self.factory.len() { self.factory.get(idx).map(|f| &f.scene) } else { self.user.get(idx - self.factory.len()).and_then(|u| u.scene.as_ref()) }
    }

    /// Index into `user` for an entry index, when it is one of the player's.
    fn user_at(&self, idx: usize) -> Option<usize> {
        idx.checked_sub(self.factory.len()).filter(|u| *u < self.user.len())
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
        self.factory.iter().map(|i| i.entry.clone()).chain(self.user.iter().map(|u| u.entry.clone())).collect()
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
        let panel = Scene::capture(&self.sh, "").slots;
        if let Some(i) = self.cur {
            if self.scene_at(i).is_some_and(|sc| sc.slots == panel) {
                return Some(i);
            }
        }
        // After a restart nothing was loaded in this run, but the board that was left on the panel may be one of the
        // player's own: find it (newest first), so the sheet opens on MINE with that board highlighted.
        (0..self.user.len()).rev().find(|&u| self.user[u].scene.as_ref().is_some_and(|sc| sc.slots == panel)).map(|u| self.factory.len() + u)
    }
    fn load(&mut self, idx: usize) -> bool {
        let Some(sc) = self.scene_at(idx).cloned() else { return false };
        sc.apply(&self.sh);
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
            return Err("Give the board a name".into());
        }
        let category = if category.trim().is_empty() { "User".to_string() } else { category.trim().to_string() };
        let scene = Scene::capture(&self.sh, &name);
        let entry = PresetEntry { name: name.clone(), category: category.clone(), character: "user".into(), purpose: "Saved from the board.".into(), user: true };
        // The same name in the same category is the same board: saving again replaces it, and it becomes the newest.
        self.user.retain(|u| !(u.entry.name == name && u.entry.category == category));
        self.user.push(UserBoard { entry, scene: Some(scene), problem: None, raw: None });
        self.write_user().map_err(|e| format!("Could not save: {e}"))?;
        let idx = self.factory.len() + self.user.len() - 1;
        self.cur = Some(idx);
        Ok(idx)
    }
    fn unreadable(&self, idx: usize) -> Option<String> {
        self.user_at(idx).and_then(|u| self.user[u].problem.clone())
    }
    fn noun(&self) -> &'static str {
        "boards"
    }
    fn user_category(&self) -> Option<String> {
        Some("User".into())
    }
    fn manages_user(&self) -> bool {
        true
    }
    fn rename_user(&mut self, idx: usize, name: &str) -> Result<usize, String> {
        let u = self.user_at(idx).ok_or("Only your own boards can be renamed")?;
        let name: String = name.trim().chars().take(24).collect();
        if name.is_empty() {
            return Err("Give the board a name".into());
        }
        let cat = self.user[u].entry.category.clone();
        if self.user.iter().enumerate().any(|(k, b)| k != u && b.entry.name == name && b.entry.category == cat) {
            return Err(format!("A board called {name} is already in {cat}"));
        }
        let before = (self.user[u].entry.name.clone(), self.user[u].raw.clone(), self.user[u].scene.as_ref().map(|s| s.name.clone()));
        let short: String = name.chars().take(16).collect();
        self.user[u].entry.name = name.clone();
        if let Some(r) = self.user[u].raw.as_mut() {
            r["name"] = json!(name);
            if let Some(s) = r.get_mut("scene").and_then(|s| s.as_object_mut()) {
                s.insert("name".into(), json!(short));
            }
        }
        if let Some(s) = self.user[u].scene.as_mut() {
            s.name = short;
        }
        if let Err(e) = self.write_user() {
            self.user[u].entry.name = before.0;
            self.user[u].raw = before.1;
            if let (Some(s), Some(n)) = (self.user[u].scene.as_mut(), before.2) {
                s.name = n;
            }
            return Err(format!("Could not rename: {e}"));
        }
        Ok(idx)
    }
    fn delete_user(&mut self, idx: usize) -> Result<(), String> {
        let u = self.user_at(idx).ok_or("Only your own boards can be deleted")?;
        let gone = self.user.remove(u);
        if let Err(e) = self.write_user() {
            self.user.insert(u, gone);
            return Err(format!("Could not delete: {e}"));
        }
        self.cur = match self.cur {
            Some(c) if c == idx => None,
            Some(c) if c > idx => Some(c - 1),
            c => c,
        };
        Ok(())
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
