//! The shared preset system (docs/PRESETS.md).
//!
//! One browser (the shell's preset sheet, `examples/slint_common/preset_sheet.slint`) works for every app that has
//! presets, whatever its look. An app gets presets in one of two ways:
//!
//! * **Generic:** the app already saves its parameters as `App::instance_params` / `restore_params` (a label and a
//!   position 0..1 each). A factory bank in `assets/presets/<app>.json` (see `bank.rs`, `factory_data.rs`) then needs no
//!   Rust in the app at all. The user's own presets and favourites are kept by the shell (`store.rs`).
//! * **Native:** the app keeps its own preset store (Hydra, Tessera, Prophet ...) and answers `App::presets` with a
//!   `PresetSource` that wraps it.
//!
//! Every preset carries a category, a character tag and a one-line purpose; `bank::Bank::parse` refuses a bank where
//! one is missing, and `features.rs` has the acceptance harness every bank must pass.

pub mod bank;
pub mod browser;
pub mod factory_data;
pub mod features;
pub mod generic;
pub mod keys;
pub mod sheet;
pub mod store;

use crate::app::App;

pub use crate::app::{PresetEntry as Entry, PresetSource};

/// The id a bank is filed under for a shell name: "Black Hole 2" -> "black_hole".
pub fn base_id(shell_name: &str) -> String {
    let mut s = shell_name.trim().to_lowercase();
    if let Some(p) = s.rfind(' ') {
        if !s[p + 1..].is_empty() && s[p + 1..].chars().all(|c| c.is_ascii_digit()) {
            s.truncate(p);
        }
    }
    s.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect()
}

/// A file-system safe name: "Black Hole 2" -> "black-hole-2".
pub fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.trim().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_matches('-').to_string()
}

/// "User 1", "User 2" ...: the first name no entry of the player's own already has (in any category).
pub fn next_user_name(entries: &[Entry]) -> String {
    (1..).map(|n| format!("User {n}")).find(|name| !entries.iter().any(|e| e.user && e.name == *name)).unwrap_or_else(|| "User".into())
}

/// A small deterministic generator for RANDOM / MUTATE (no allocation, no clock).
#[derive(Clone, Copy)]
pub struct Rng(pub u64);
impl Rng {
    pub fn next(&mut self) -> u64 {
        let mut x = self.0.max(1);
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    /// 0..1
    pub fn unit(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1u64 << 24) as f32
    }
}

/// Where the sheet's data for a copy of an app lives.
pub fn state_dir(shell_name: &str) -> std::path::PathBuf {
    crate::util::saves_dir().join("presets").join(slug(shell_name))
}

enum Backend {
    Native,
    Generic(generic::Generic),
}

/// The preset sheet's view of one app: native or generic, plus favourites and recents kept by the shell.
pub struct Session {
    pub shell_name: String,
    backend: Backend,
    store: store::Store,
    favs: std::collections::BTreeSet<String>,
}

impl Session {
    /// A session for the app, or `None` when it has no presets.
    pub fn open(shell_name: &str, app: &mut dyn App) -> Option<Session> {
        Self::open_in(shell_name, app, store::Store::new(state_dir(shell_name)))
    }

    pub fn open_in(shell_name: &str, app: &mut dyn App, store: store::Store) -> Option<Session> {
        let backend = if app.presets().is_some() {
            Backend::Native
        } else {
            let bank = bank::Bank::for_app(&base_id(shell_name))?;
            Backend::Generic(generic::Generic::new(bank, &store, app))
        };
        let favs = store.favourites();
        Some(Session { shell_name: shell_name.to_string(), backend, store, favs })
    }

    /// The sheet's list model as it opens: it starts on MINE when the loaded entry is one of the player's own.
    pub fn open_browser(&mut self, app: &mut dyn App) -> browser::Browser {
        let entries = self.entries(app);
        let cats = self.categories(app);
        let favs = entries.iter().enumerate().map(|(i, e)| self.is_favourite(app, i, e)).collect();
        let cur = self.current(app);
        let mut b = browser::Browser::new(entries, cats, favs, cur, self.recents());
        b.set_noun(self.noun(app));
        let p = self.problems(app);
        b.set_problems(p);
        b
    }
    /// After a save, a rename, a delete or a load: the list model follows the app's store.
    pub fn refresh(&mut self, app: &mut dyn App, b: &mut browser::Browser) {
        let entries = self.entries(app);
        let cats = self.categories(app);
        let favs = entries.iter().enumerate().map(|(i, e)| self.is_favourite(app, i, e)).collect();
        let cur = self.current(app);
        b.replace(entries, cats, favs, cur);
        b.set_noun(self.noun(app));
        let p = self.problems(app);
        b.set_problems(p);
    }

    /// SAVE on the sheet: the sound on the panel becomes one of the player's own entries, named "User 1", "User 2" ... (the
    /// first number no entry of theirs uses, so a delete never makes the next save replace another board). It is filed in the
    /// category being browsed; with none chosen, in the app's own place for them, else the loaded entry's category.
    /// Returns (index, name, category).
    pub fn save_from_sheet(&mut self, app: &mut dyn App, b: &browser::Browser) -> Result<(usize, String, String), String> {
        let entries = self.entries(app);
        let cat = match b.category_chip() {
            Some(c) => c.to_string(),
            None => self
                .user_category(app)
                .or_else(|| b.current().and_then(|c| entries.get(c)).map(|e| e.category.clone()))
                .or_else(|| self.categories(app).first().cloned())
                .unwrap_or_else(|| "User".into()),
        };
        let name = next_user_name(&entries);
        let idx = self.save_user(app, &name, &cat)?;
        Ok((idx, name, cat))
    }

    pub fn has_presets(shell_name: &str, app: &mut dyn App) -> bool {
        app.presets().is_some() || factory_data::json(&base_id(shell_name)).is_some()
    }

    pub fn entries(&mut self, app: &mut dyn App) -> Vec<Entry> {
        match &self.backend {
            Backend::Native => app.presets().map(|s| s.entries()).unwrap_or_default(),
            Backend::Generic(g) => g.entries(),
        }
    }
    pub fn categories(&mut self, app: &mut dyn App) -> Vec<String> {
        match &self.backend {
            Backend::Native => app.presets().map(|s| s.categories()).unwrap_or_default(),
            Backend::Generic(g) => g.categories(),
        }
    }
    pub fn current(&mut self, app: &mut dyn App) -> Option<usize> {
        match &self.backend {
            Backend::Native => app.presets().and_then(|s| s.current()),
            Backend::Generic(g) => g.current(),
        }
    }
    pub fn load(&mut self, app: &mut dyn App, idx: usize) -> bool {
        let entries = self.entries(app);
        let ok = match &mut self.backend {
            Backend::Native => app.presets().is_some_and(|s| s.load(idx)),
            Backend::Generic(g) => g.load(app, idx),
        };
        if ok {
            if let Some(e) = entries.get(idx) {
                self.store.push_recent(&store::key(&e.category, &e.name));
            }
        }
        ok
    }
    pub fn init(&mut self, app: &mut dyn App) {
        match &mut self.backend {
            Backend::Native => {
                if let Some(s) = app.presets() {
                    s.init();
                }
            }
            Backend::Generic(g) => g.init(app),
        }
    }
    pub fn save_user(&mut self, app: &mut dyn App, name: &str, category: &str) -> Result<usize, String> {
        match &mut self.backend {
            Backend::Native => app.presets().ok_or("no presets")?.save_user(name, category),
            Backend::Generic(g) => g.save_user(app, &self.store, name, category),
        }
    }
    /// Per entry: why it cannot be loaded (`None`: it can). Only an app's own store can hold a board that fails to read.
    pub fn problems(&mut self, app: &mut dyn App) -> Vec<Option<String>> {
        match &self.backend {
            Backend::Native => match app.presets() {
                Some(s) => (0..s.entries().len()).map(|i| s.unreadable(i)).collect(),
                None => Vec::new(),
            },
            Backend::Generic(g) => vec![None; g.entries().len()],
        }
    }
    /// What the entries are called in the plural.
    pub fn noun(&mut self, app: &mut dyn App) -> &'static str {
        match &self.backend {
            Backend::Native => app.presets().map_or("presets", |s| s.noun()),
            Backend::Generic(_) => "presets",
        }
    }
    /// The category SAVE files under when none is being browsed (the app's own choice, if it has one).
    pub fn user_category(&mut self, app: &mut dyn App) -> Option<String> {
        match &self.backend {
            Backend::Native => app.presets().and_then(|s| s.user_category()),
            Backend::Generic(_) => None,
        }
    }
    /// Whether the sheet offers RENAME and DELETE for the player's own entries.
    pub fn manages_user(&mut self, app: &mut dyn App) -> bool {
        match &self.backend {
            Backend::Native => app.presets().is_some_and(|s| s.manages_user()),
            Backend::Generic(_) => true,
        }
    }
    pub fn rename_user(&mut self, app: &mut dyn App, idx: usize, name: &str) -> Result<usize, String> {
        match &mut self.backend {
            Backend::Native => app.presets().ok_or("no presets")?.rename_user(idx, name),
            Backend::Generic(g) => g.rename_user(&self.store, idx, name),
        }
    }
    pub fn delete_user(&mut self, app: &mut dyn App, idx: usize) -> Result<(), String> {
        let key = self.entries(app).get(idx).map(|e| store::key(&e.category, &e.name));
        let r = match &mut self.backend {
            Backend::Native => app.presets().ok_or("no presets")?.delete_user(idx),
            Backend::Generic(g) => g.delete_user(&self.store, idx),
        };
        // A deleted entry must not stay a favourite: its index will be reused by the next one saved.
        if r.is_ok() {
            if let Some(k) = key {
                if self.favs.remove(&k) {
                    self.store.set_favourite(&k, false);
                }
            }
        }
        r
    }
    pub fn randomize(&mut self, app: &mut dyn App, seed: u64) {
        match &mut self.backend {
            Backend::Native => {
                if let Some(s) = app.presets() {
                    s.randomize(seed);
                }
            }
            Backend::Generic(g) => g.randomize(app, seed),
        }
    }
    pub fn mutate(&mut self, app: &mut dyn App, seed: u64) {
        match &mut self.backend {
            Backend::Native => {
                if let Some(s) = app.presets() {
                    s.mutate(seed);
                }
            }
            Backend::Generic(g) => g.mutate(app, seed),
        }
    }
    /// Favourite state of an entry (the app's own when it keeps favourites, else the shell's).
    pub fn is_favourite(&mut self, app: &mut dyn App, idx: usize, e: &Entry) -> bool {
        if let Backend::Native = self.backend {
            if let Some(f) = app.presets().and_then(|s| s.favourite(idx)) {
                return f;
            }
        }
        self.favs.contains(&store::key(&e.category, &e.name))
    }
    pub fn toggle_favourite(&mut self, app: &mut dyn App, idx: usize) -> bool {
        let entries = self.entries(app);
        let Some(e) = entries.get(idx) else { return false };
        let now = !self.is_favourite(app, idx, e);
        if let Backend::Native = self.backend {
            if app.presets().is_some_and(|s| s.set_favourite(idx, now)) {
                return now;
            }
        }
        let k = store::key(&e.category, &e.name);
        if now {
            self.favs.insert(k.clone());
        } else {
            self.favs.remove(&k);
        }
        self.store.set_favourite(&k, now);
        now
    }
    pub fn recents(&self) -> Vec<String> {
        self.store.recents()
    }
}

#[cfg(test)]
pub mod export;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod wave1a_tests;
#[cfg(test)]
pub mod granular_harness;
#[cfg(test)]
mod boards_tests;
