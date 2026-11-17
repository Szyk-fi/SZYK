//! The generic backend: presets applied through `App::instance_params` / `restore_params`.
use super::bank::{Bank, GPreset};
use super::store::Store;
use super::{Entry, Rng};
use crate::app::{App, Param};

pub struct Generic {
    bank: Bank,
    user: Vec<GPreset>,
    current: Option<usize>,
    /// The panel as it was when the sheet first opened: what INIT goes back to when the bank has no `init`.
    start: Vec<Param>,
}

/// Controls RANDOM and MUTATE leave alone: loudness and the transport follow.
fn protected(label: &str) -> bool {
    let l = label.to_lowercase();
    l.contains("volume") || l.contains("level") || l.contains("master") || l == crate::clock::TRANSPORT_LABEL.to_lowercase()
}

/// `first` labels lead, in that order: restoring is sequential, so a control that renames others (Plaits' engine) goes first.
fn params_of(values: &[(String, f32)], first: &[String]) -> Vec<Param> {
    let mk = |(l, n): &(String, f32)| Param { label: l.clone(), value: String::new(), norm: Some(*n) };
    let mut out: Vec<Param> = first.iter().filter_map(|f| values.iter().find(|(l, _)| l == f)).map(mk).collect();
    out.extend(values.iter().filter(|(l, _)| !first.contains(l)).map(mk));
    out
}

impl Generic {
    pub fn new(bank: Bank, store: &Store, app: &mut dyn App) -> Self {
        let start = app.instance_params().into_iter().filter(|p| p.norm.is_some()).collect();
        Self { bank, user: store.load_user(), current: None, start }
    }
    fn get(&self, i: usize) -> Option<&GPreset> {
        let n = self.bank.presets.len();
        if i < n {
            self.bank.presets.get(i)
        } else {
            self.user.get(i - n)
        }
    }
    pub fn entries(&self) -> Vec<Entry> {
        self.bank
            .presets
            .iter()
            .chain(self.user.iter())
            .map(|p| Entry { name: p.name.clone(), category: p.category.clone(), character: p.character.clone(), purpose: p.purpose.clone(), user: p.user })
            .collect()
    }
    pub fn categories(&self) -> Vec<String> {
        let mut c = self.bank.categories.clone();
        for u in &self.user {
            if !c.contains(&u.category) {
                c.push(u.category.clone());
            }
        }
        c
    }
    pub fn current(&self) -> Option<usize> {
        self.current
    }
    pub fn load(&mut self, app: &mut dyn App, idx: usize) -> bool {
        let Some(p) = self.get(idx).cloned() else { return false };
        // A preset sets only what it names; start from the bank's init so a preset never inherits the last one.
        if !self.bank.init.is_empty() {
            app.restore_params(&params_of(&self.bank.init, &self.bank.first));
        }
        app.restore_params(&params_of(&p.values, &self.bank.first));
        self.current = Some(idx);
        true
    }
    pub fn init(&mut self, app: &mut dyn App) {
        if self.bank.init.is_empty() {
            app.restore_params(&self.start);
        } else {
            app.restore_params(&params_of(&self.bank.init, &self.bank.first));
        }
        self.current = None;
    }
    pub fn save_user(&mut self, app: &mut dyn App, store: &Store, name: &str, category: &str) -> Result<usize, String> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > super::bank::MAX_NAME {
            return Err("name must be 1..24 characters".into());
        }
        let values: Vec<(String, f32)> = app
            .instance_params()
            .into_iter()
            .filter(|p| p.label != crate::clock::TRANSPORT_LABEL)
            .filter_map(|p| p.norm.filter(|n| n.is_finite()).map(|n| (p.label, n.clamp(0.0, 1.0))))
            .collect();
        if values.is_empty() {
            return Err("this app has no positions to save".into());
        }
        let p = GPreset { name: name.into(), category: category.into(), character: "user".into(), purpose: "Saved from the panel.".into(), values, user: true };
        store.save_user(&p).map_err(|e| e.to_string())?;
        let at = self.user.iter().position(|u| u.name == p.name && u.category == p.category);
        let i = match at {
            Some(i) => {
                self.user[i] = p;
                i
            }
            None => {
                self.user.push(p);
                self.user.len() - 1
            }
        };
        let idx = self.bank.presets.len() + i;
        self.current = Some(idx);
        Ok(idx)
    }
    /// Deletes the player's own preset `idx` (an index into `entries`; the bank's own presets cannot go).
    pub fn delete_user(&mut self, store: &Store, idx: usize) -> Result<(), String> {
        let n = self.bank.presets.len();
        let i = idx.checked_sub(n).filter(|i| *i < self.user.len()).ok_or("Only your own presets can be deleted")?;
        store.delete_user(&self.user[i]).map_err(|e| format!("Could not delete: {e}"))?;
        self.user.remove(i);
        self.current = match self.current {
            Some(c) if c == idx => None,
            Some(c) if c > idx => Some(c - 1),
            c => c,
        };
        Ok(())
    }
    /// Renames the player's own preset `idx`; the saved file moves with it. Returns the new index.
    pub fn rename_user(&mut self, store: &Store, idx: usize, name: &str) -> Result<usize, String> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > super::bank::MAX_NAME {
            return Err("name must be 1..24 characters".into());
        }
        let n = self.bank.presets.len();
        let i = idx.checked_sub(n).filter(|i| *i < self.user.len()).ok_or("Only your own presets can be renamed")?;
        if self.user.iter().enumerate().any(|(k, u)| k != i && u.name == name && u.category == self.user[i].category) {
            return Err(format!("A preset called {name} is already there"));
        }
        let mut p = self.user[i].clone();
        p.name = name.into();
        store.save_user(&p).map_err(|e| format!("Could not rename: {e}"))?;
        if super::slug(&self.user[i].name) != super::slug(name) {
            store.delete_user(&self.user[i]).map_err(|e| format!("Could not rename: {e}"))?;
        }
        self.user[i] = p;
        Ok(idx)
    }
    pub fn randomize(&mut self, app: &mut dyn App, seed: u64) {
        let mut r = Rng(seed ^ 0x9e37_79b9_7f4a_7c15);
        let out: Vec<Param> = app
            .instance_params()
            .into_iter()
            .filter(|p| p.norm.is_some() && !protected(&p.label))
            .map(|p| Param { norm: Some(0.1 + 0.8 * r.unit()), ..p })
            .collect();
        app.restore_params(&out);
        self.current = None;
    }
    pub fn mutate(&mut self, app: &mut dyn App, seed: u64) {
        let mut r = Rng(seed ^ 0x5851_f42d_4c95_7f2d);
        let out: Vec<Param> = app
            .instance_params()
            .into_iter()
            .filter(|p| p.norm.is_some() && !protected(&p.label))
            .map(|p| {
                let n = p.norm.unwrap_or(0.5);
                Param { norm: Some((n + (r.unit() - 0.5) * 0.24).clamp(0.0, 1.0)), ..p }
            })
            .collect();
        app.restore_params(&out);
        self.current = None;
    }
}
