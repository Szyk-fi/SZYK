//! DREAD's own view of its preset bank, for the preset bar and the full-screen browser: which preset is on the panel
//! (found by comparing the controls with every preset, so a preset loaded from the shell's sheet is recognised too),
//! whether it was changed since it loaded, the category filter, favourites, and stepping. It only reads the bank and
//! writes `Param`s; the app applies them.
//!
//! Favourites and the last loaded preset live in the shell's preset store (`saves/presets/dread/favorites.json` and
//! `recent.json`), the same files the shell's preset sheet uses, so a star set here shows there and the other way round.
use super::engine::Shared;
use super::params::*;
use crate::app::Param;
use crate::presets::bank::Bank;
use crate::presets::store::{key, Store};
use std::collections::BTreeSet;

pub const ALL: usize = 0;
pub const FAVS: usize = 1;

pub struct Browse {
    bank: Option<Bank>,
    /// per preset: the controls it sets (the bank's init under its own values), as (control, position)
    named: Vec<Vec<(usize, f32)>>,
    init: Vec<(usize, f32)>,
    hints: Vec<(f32, f32)>,
    /// 0 = ALL, 1 = FAVOURITES, 2.. = the bank's categories in order
    pub cat: usize,
    list: Vec<usize>,
    /// bumped whenever the filtered list changes
    pub ver: u32,
    /// the preset whose values are on the panel now
    cur: Option<usize>,
    /// the preset last loaded (the name stays on the bar, with a dot, once the sound is changed)
    loaded: Option<usize>,
    hash: u64,
    favs: BTreeSet<String>,
    store: Option<Store>,
    rng: u64,
    /// the AUDITION setting: a preset loaded by hand plays a short chord (default off), kept in `settings.json` of the store
    audition: bool,
    /// the theme of the wide picture the player chose (None: follow the system), kept in the same file
    dark: Option<bool>,
}

fn idx_values(v: &[(String, f32)]) -> Vec<(usize, f32)> {
    v.iter().filter_map(|(l, n)| index_of(l).map(|i| (i, *n))).collect()
}

impl Browse {
    pub fn new(store: Option<Store>) -> Browse {
        let bank = Bank::for_app("dread");
        let (mut named, mut init, mut hints) = (Vec::new(), Vec::new(), Vec::new());
        if let Some(b) = &bank {
            init = idx_values(&b.init);
            for p in &b.presets {
                let mut v = init.clone();
                for (i, n) in idx_values(&p.values) {
                    match v.iter_mut().find(|(j, _)| *j == i) {
                        Some(e) => e.1 = n,
                        None => v.push((i, n)),
                    }
                }
                let get = |pp: P| v.iter().find(|(j, _)| *j == ix(pp)).map(|(_, n)| *n).unwrap_or(defs()[ix(pp)].def);
                hints.push((get(P::Cutoff), get(P::Level)));
                named.push(v);
            }
        }
        let favs = store.as_ref().map(|s| s.favourites()).unwrap_or_default();
        let mut b = Browse { bank, named, init, hints, cat: ALL, list: Vec::new(), ver: 0, cur: None, loaded: None, hash: 0, favs, store, rng: 0x9E37_79B9_7F4A_7C15, audition: false, dark: None };
        (b.audition, b.dark) = b.read_settings();
        if let Some(r) = b.store.as_ref().and_then(|s| s.recents().into_iter().next()) {
            b.loaded = b.find_key(&r);
        }
        b.rebuild();
        b
    }

    pub fn count(&self) -> usize {
        self.bank.as_ref().map(|b| b.presets.len()).unwrap_or(0)
    }
    pub fn categories(&self) -> Vec<String> {
        self.bank.as_ref().map(|b| b.categories.clone()).unwrap_or_default()
    }
    pub fn preset_name(&self, i: usize) -> &str {
        self.bank.as_ref().and_then(|b| b.presets.get(i)).map(|p| p.name.as_str()).unwrap_or("")
    }
    pub fn preset_category(&self, i: usize) -> &str {
        self.bank.as_ref().and_then(|b| b.presets.get(i)).map(|p| p.category.as_str()).unwrap_or("")
    }
    pub fn preset_key(&self, i: usize) -> String {
        key(self.preset_category(i), self.preset_name(i))
    }
    fn find_key(&self, k: &str) -> Option<usize> {
        (0..self.count()).find(|i| self.preset_key(*i) == k)
    }
    /// (brightness, level) of preset `i`: the cutoff and the level it sets.
    pub fn hint(&self, i: usize) -> (f32, f32) {
        self.hints.get(i).copied().unwrap_or((0.5, 0.5))
    }
    /// Whether loading a preset plays an audition chord.
    pub fn audition(&self) -> bool {
        self.audition
    }
    pub fn set_audition(&mut self, on: bool) {
        self.audition = on;
        self.write_settings();
    }
    /// The theme the player chose for the wide picture, if they chose one.
    pub fn dark(&self) -> Option<bool> {
        self.dark
    }
    pub fn set_dark(&mut self, dark: bool) {
        self.dark = Some(dark);
        self.write_settings();
    }
    fn write_settings(&self) {
        if let Some(s) = &self.store {
            let _ = std::fs::create_dir_all(s.root());
            let mut v = serde_json::json!({ "audition": self.audition });
            if let Some(d) = self.dark {
                v["dark"] = serde_json::json!(d);
            }
            let _ = std::fs::write(s.root().join("settings.json"), v.to_string());
        }
    }
    /// The flags from the store's `settings.json`; a missing or damaged file means off and follow the system.
    fn read_settings(&self) -> (bool, Option<bool>) {
        let v = self
            .store
            .as_ref()
            .and_then(|s| std::fs::read_to_string(s.root().join("settings.json")).ok())
            .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok());
        (v.as_ref().and_then(|v| v.get("audition").and_then(|a| a.as_bool())).unwrap_or(false), v.as_ref().and_then(|v| v.get("dark").and_then(|a| a.as_bool())))
    }
    pub fn is_fav(&self, i: usize) -> bool {
        self.favs.contains(&self.preset_key(i))
    }

    /// The preset the bar speaks of: the one on the panel, else the one last loaded.
    pub fn anchor(&self) -> Option<usize> {
        self.cur.or(self.loaded)
    }
    pub fn current(&self) -> Option<usize> {
        self.cur
    }
    pub fn loaded(&self) -> Option<usize> {
        self.loaded
    }
    pub fn name(&self) -> String {
        match self.anchor() {
            Some(i) => self.preset_name(i).to_string(),
            None => "INIT".to_string(),
        }
    }
    /// True when the panel no longer matches the preset on the bar.
    pub fn edited(&self) -> bool {
        self.cur.is_none() && self.loaded.is_some()
    }
    pub fn category_of_current(&self) -> String {
        self.anchor().map(|i| self.preset_category(i).to_string()).unwrap_or_default()
    }
    pub fn current_is_fav(&self) -> bool {
        self.anchor().map(|i| self.is_fav(i)).unwrap_or(false)
    }

    // ---- the category filter
    pub fn n_chips(&self) -> usize {
        2 + self.categories().len()
    }
    pub fn chip_label(&self, k: usize) -> String {
        match k {
            ALL => "ALL".into(),
            FAVS => "FAVS".into(),
            _ => self.categories().get(k - 2).cloned().unwrap_or_default(),
        }
    }
    pub fn cat_label(&self) -> String {
        match self.cat {
            ALL => "All".into(),
            FAVS => "Favourites".into(),
            k => self.chip_label(k),
        }
    }
    pub fn list(&self) -> &[usize] {
        &self.list
    }
    fn rebuild(&mut self) {
        let cats = self.categories();
        let l: Vec<usize> = (0..self.count())
            .filter(|i| match self.cat {
                ALL => true,
                FAVS => self.is_fav(*i),
                k => cats.get(k - 2).map(|c| c == self.preset_category(*i)).unwrap_or(false),
            })
            .collect();
        if l != self.list {
            self.list = l;
        }
        self.ver = self.ver.wrapping_add(1);
    }
    pub fn set_cat(&mut self, k: usize) {
        self.cat = k.min(self.n_chips().saturating_sub(1));
        self.rebuild();
    }
    pub fn step_cat(&mut self, d: i32) {
        let n = self.n_chips().max(1) as i32;
        self.set_cat((self.cat as i32 + d).rem_euclid(n) as usize);
    }
    /// "3/18": where the preset on the bar stands in the filtered list.
    pub fn position(&self) -> String {
        let at = self.anchor().and_then(|a| self.list.iter().position(|i| *i == a));
        match at {
            Some(p) => format!("{}/{}", p + 1, self.list.len()),
            None => format!("-/{}", self.list.len()),
        }
    }

    // ---- favourites
    pub fn toggle_fav(&mut self, i: usize) {
        let k = self.preset_key(i);
        let on = !self.favs.contains(&k);
        if on {
            self.favs.insert(k.clone());
        } else {
            self.favs.remove(&k);
        }
        if let Some(s) = &self.store {
            s.set_favourite(&k, on);
        }
        if self.cat == FAVS {
            self.rebuild();
        }
    }

    // ---- which preset is on the panel
    /// Compares the panel with every preset when any control has moved since the last call.
    pub fn refresh(&mut self, sh: &Shared) {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for i in 0..N_PARAMS {
            h = (h ^ sh.n(i).to_bits() as u64).wrapping_mul(0x100_0000_01b3);
        }
        if h == self.hash {
            return;
        }
        self.hash = h;
        let on_panel = |v: &Vec<(usize, f32)>| v.iter().all(|(i, n)| (sh.n(*i) - n).abs() < 0.002);
        // the last loaded one wins a tie
        let hit = match self.loaded.filter(|l| self.named.get(*l).map(on_panel).unwrap_or(false)) {
            Some(l) => Some(l),
            None => self.named.iter().position(on_panel),
        };
        self.cur = hit;
        if hit.is_some() {
            self.loaded = hit;
        }
    }

    // ---- stepping and loading
    /// The preset `d` places from the one on the bar, inside the chosen category, wrapping round at the ends.
    pub fn step(&self, d: i32) -> Option<usize> {
        let n = self.list.len() as i32;
        if n == 0 {
            return None;
        }
        let at = self.anchor().and_then(|a| self.list.iter().position(|i| *i == a));
        let to = match at {
            Some(p) => (p as i32 + d).rem_euclid(n),
            None => {
                if d >= 0 {
                    0
                } else {
                    n - 1
                }
            }
        };
        self.list.get(to as usize).copied()
    }
    pub fn random(&mut self) -> Option<usize> {
        let n = self.list.len();
        if n == 0 {
            return None;
        }
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        let mut k = (self.rng % n as u64) as usize;
        if n > 1 && Some(self.list[k]) == self.anchor() {
            k = (k + 1) % n;
        }
        self.list.get(k).copied()
    }
    pub fn seed(&mut self, s: u64) {
        self.rng ^= s.wrapping_mul(0x2545_F491_4F6C_DD1D) | 1;
    }
    /// The controls to set for preset `i` (the bank's init first, then the preset), and the browser's memory of it.
    pub fn load(&mut self, i: usize) -> Vec<Param> {
        self.loaded = Some(i);
        self.cur = Some(i);
        self.hash = 0;
        if let Some(s) = &self.store {
            s.push_recent(&self.preset_key(i));
        }
        let v = self.named.get(i).cloned().unwrap_or_default();
        v.into_iter().map(|(j, n)| Param { label: defs()[j].label.to_string(), value: String::new(), norm: Some(n) }).collect()
    }
    /// A blank patch: every control at its default.
    pub fn init_params(&mut self) -> Vec<Param> {
        self.loaded = None;
        self.cur = None;
        self.hash = 0;
        let mut v: Vec<f32> = (0..N_PARAMS).map(|j| defs()[j].def).collect();
        for (j, n) in &self.init {
            v[*j] = *n;
        }
        v.into_iter().enumerate().map(|(j, n)| Param { label: defs()[j].label.to_string(), value: String::new(), norm: Some(n) }).collect()
    }
}
