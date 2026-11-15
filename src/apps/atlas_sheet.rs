//! Atlas on the shell's preset sheet: the factory patches and the bank (`bank`), then the user's saved patch files.
use super::*;
use crate::app::{PresetEntry, PresetSource};

const USER: &str = "User";

/// The seven original factory patches use singular or older category names; the sheet shows them under the bank's.
fn folder(category: &str) -> String {
    match category {
        "Texture" => "Textures",
        "Pad" => "Pads",
        "Pluck" | "Acoustic" => "Plucks",
        "Drone" => "Drones",
        other => other,
    }
    .to_string()
}

impl PresetSource for AtlasApp {
    fn entries(&self) -> Vec<PresetEntry> {
        self.library
            .iter()
            .map(|e| {
                let user = matches!(e.source, Source::File(_));
                PresetEntry {
                    name: e.name.clone(),
                    category: if user { USER.into() } else { folder(&e.category) },
                    character: if user { "yours".into() } else { e.character.clone() },
                    purpose: if user { "Saved from the panel.".into() } else { e.purpose.clone() },
                    user,
                }
            })
            .collect()
    }
    fn categories(&self) -> Vec<String> {
        let mut v: Vec<String> = Vec::new();
        for e in self.library.iter().filter(|e| !matches!(e.source, Source::File(_))) {
            let c = folder(&e.category);
            if !v.contains(&c) {
                v.push(c);
            }
        }
        v.push(USER.into());
        v
    }
    fn current(&self) -> Option<usize> {
        let now = self.panel_values();
        (now.len() == self.loaded.len() && now.iter().zip(&self.loaded).all(|(a, b)| (a - b).abs() < 1e-4)).then_some(self.preset)
    }
    fn load(&mut self, idx: usize) -> bool {
        if idx >= self.library.len() {
            return false;
        }
        self.load(idx);
        self.status.is_empty() || self.status.starts_with("no dial")
    }
    fn init(&mut self) {
        if let Some(i) = self.library.iter().position(|e| e.name == "Init" && !matches!(e.source, Source::File(_))) {
            self.load(i);
        }
    }
    fn save_user(&mut self, name: &str, category: &str) -> Result<usize, String> {
        let (n, c) = (self.patch.name.clone(), self.patch.category.clone());
        self.patch.name = name.to_string();
        self.patch.category = category.to_string();
        self.save();
        let ok = self.status.starts_with("saved");
        if !ok {
            self.patch.name = n;
            self.patch.category = c;
            return Err(self.status.clone());
        }
        Ok(self.preset)
    }
    fn randomize(&mut self, seed: u64) {
        self.rng = Rng((seed as u32) | 1);
        let (k, locks) = (self.edit_state(), self.kept());
        let mut v: Vec<f32> = (0..self.n_params()).map(|p| self.s.states[k][p].get()).collect();
        evolve::randomize(&mut v, &locks, 0.35, &mut self.rng);
        for (p, x) in v.iter().enumerate() {
            self.s.states[k][p].set(*x);
        }
        self.status = format!("randomised state {}", STATE_NAMES[k]);
    }
    fn mutate(&mut self, seed: u64) {
        self.rng = Rng((seed as u32) | 1);
        let (k, locks) = (self.edit_state(), self.kept());
        let cur: Vec<f32> = (0..self.n_params()).map(|p| self.s.states[k][p].get()).collect();
        for (p, x) in evolve::mutate(&cur, &locks, 0.15, &mut self.rng).iter().enumerate() {
            self.s.states[k][p].set(*x);
        }
        self.status = format!("mutated state {}", STATE_NAMES[k]);
    }
}

impl AtlasApp {
    /// The parameters RANDOM and MUTATE leave alone: loudness, panning and tuning are the player's.
    fn kept(&self) -> Vec<bool> {
        self.patch
            .params
            .iter()
            .take(MAX_PARAMS)
            .map(|p| {
                let k = format!("{} {}", p.id, p.name).to_lowercase();
                ["level", "volume", "master", "gain", "trim", "pan", "tune", "transpose"].iter().any(|w| k.contains(w))
            })
            .collect()
    }
}
