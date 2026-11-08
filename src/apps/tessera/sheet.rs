//! Tessera on the shell's preset sheet. The factory list, the 16 user slots, the favourites and the recent list stay
//! in `tessera.json` as they were; the sheet only reads and drives them.
use super::*;
use crate::app::{PresetEntry, PresetSource};

const USER: &str = "User";

/// A control the sheet's MUTATE and RANDOM never move: loudness, panning and tuning are the player's.
fn kept(key: &str) -> bool {
    let k = key.to_lowercase();
    ["level", "volume", "master", "gain", "trim", "pan", "tune", "transpose", "bend", "wheel", "macro"].iter().any(|w| k.contains(w))
}

struct Rng(u64);
impl Rng {
    fn unit(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }
}

impl TesseraApp {
    fn filled_slots(&self) -> Vec<usize> {
        (0..USER_SLOTS).filter(|&s| self.disk.user.get(s).is_some_and(|u| u.is_some())).collect()
    }
    fn index_of(&self, it: Item) -> usize {
        match it {
            Item::Factory(i) => i,
            Item::User(s) => presets().len() + self.filled_slots().iter().position(|&x| x == s).unwrap_or(0),
        }
    }
    fn item_at(&self, idx: usize) -> Option<Item> {
        let n = presets().len();
        if idx < n {
            Some(Item::Factory(idx))
        } else {
            self.filled_slots().get(idx - n).map(|&s| Item::User(s))
        }
    }
    pub(super) fn edited(&self) -> bool {
        self.base.iter().enumerate().any(|(i, b)| (self.p.get(i) - b).abs() > 1e-6)
    }
    /// Moves the controls a program already uses by up to `amount` of their range.
    fn jitter(&mut self, seed: u64, amount: f32) {
        let lay = layout();
        let defaults = lay.defaults();
        let mut r = Rng(seed | 1);
        for (i, spec) in lay.specs.iter().enumerate() {
            let v = self.p.get(i);
            if spec.steps() == 0 && !kept(&spec.key) && !kept(&spec.name) && (v - defaults[i]).abs() > 1e-6 {
                self.p.vals[i].set((v + (r.unit() * 2.0 - 1.0) * amount).clamp(0.0, 1.0));
            }
        }
        self.p.version.fetch_add(1, Ordering::Release);
        self.dirty = true;
    }
}

impl PresetSource for TesseraApp {
    fn entries(&self) -> Vec<PresetEntry> {
        let mut v: Vec<PresetEntry> = presets()
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let (character, purpose) = describe::of(i);
                PresetEntry { name: p.name.to_string(), category: CATEGORIES[p.cat].to_string(), character, purpose, user: false }
            })
            .collect();
        for s in self.filled_slots() {
            v.push(PresetEntry { name: format!("User {:02}", s + 1), category: USER.into(), character: "yours".into(), purpose: "Stored from the panel.".into(), user: true });
        }
        v
    }
    fn categories(&self) -> Vec<String> {
        let mut v: Vec<String> = CATEGORIES.iter().map(|c| c.to_string()).collect();
        v.push(USER.into());
        v
    }
    fn current(&self) -> Option<usize> {
        (!self.edited()).then(|| self.index_of(self.cur))
    }
    fn load(&mut self, idx: usize) -> bool {
        match self.item_at(idx) {
            Some(it) => {
                self.load_item(it);
                true
            }
            None => false,
        }
    }
    fn init(&mut self) {
        let vals = layout().defaults();
        for (i, v) in vals.iter().enumerate() {
            self.p.vals[i].set(*v);
        }
        self.base = vals;
        self.p.version.fetch_add(1, Ordering::Release);
        self.status = "Initial program".into();
        self.dirty = true;
    }
    /// Tessera keeps 16 numbered user slots; the name and folder the sheet offers do not apply, the slot number names it.
    fn save_user(&mut self, _name: &str, _category: &str) -> Result<usize, String> {
        let slot = match self.cur {
            Item::User(s) if self.edited() => s,
            _ => (0..USER_SLOTS).find(|&s| !self.disk.user.get(s).is_some_and(|u| u.is_some())).ok_or("all 16 user slots are in use: load one and save over it")?,
        };
        self.user_slot = slot;
        self.store_user();
        Ok(self.index_of(Item::User(slot)))
    }
    fn randomize(&mut self, seed: u64) {
        let n = presets().len();
        self.load_quiet(Item::Factory((seed % n as u64) as usize));
        self.jitter(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15), 0.35);
        self.status = "Random: a factory program, pushed".into();
    }
    fn mutate(&mut self, seed: u64) {
        self.jitter(seed, 0.12);
        self.status = "Mutated".into();
    }
    fn favourite(&self, idx: usize) -> Option<bool> {
        (idx < presets().len()).then(|| self.disk.fav.contains(&idx))
    }
    fn set_favourite(&mut self, idx: usize, on: bool) -> bool {
        if idx >= presets().len() {
            return false;
        }
        let at = self.disk.fav.iter().position(|&x| x == idx);
        match (at, on) {
            (None, true) => self.disk.fav.push(idx),
            (Some(p), false) => {
                self.disk.fav.remove(p);
            }
            _ => {}
        }
        self.save_disk();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> TesseraApp {
        TesseraApp::new(Arc::new(AtomicF32::new(0.1)), Arc::new(AtomicF32::new(1.0)), Arc::new(ModBus::new()), Arc::new(AudioBus::new()), Arc::new(MixerBus::new()))
    }

    #[test]
    fn the_sheet_lists_every_factory_program_and_loads_it() {
        let mut a = app();
        let e = a.entries();
        assert_eq!(e.len(), presets().len());
        let cats = a.categories();
        assert!(e.iter().all(|x| cats.contains(&x.category)));
        assert!(a.load(40));
        assert_eq!(a.current(), Some(40));
        a.p.vals[3].set(if a.p.get(3) > 0.5 { 0.1 } else { 0.9 });
        assert_eq!(a.current(), None, "an edit means it is no longer the program on the panel");
        assert!(!a.load(100_000));
        a.init();
        assert_eq!(a.base, layout().defaults());
    }

    #[test]
    fn user_slots_appear_after_the_factory_programs_and_favourites_are_the_apps_own() {
        let mut a = app();
        a.load(10);
        a.p.vals[5].set(0.77);
        let at = a.save_user("ignored", "User").unwrap();
        let e = a.entries();
        assert_eq!(at, presets().len());
        assert!(e[at].user && e[at].name == "User 01" && e[at].category == "User");
        assert!(a.load(at));
        assert_eq!(a.current(), Some(at));
        assert_eq!(a.favourite(at), None, "user programs have no star in Tessera");
        assert_eq!(a.favourite(4), Some(false));
        assert!(a.set_favourite(4, true));
        assert_eq!(a.favourite(4), Some(true));
        assert!(a.disk.fav.contains(&4));
        assert!(a.set_favourite(4, false));
        assert!(a.disk.fav.is_empty());
    }

    #[test]
    fn random_and_mutate_keep_loudness_and_move_the_sound() {
        let mut a = app();
        a.load(20);
        let base = a.base.clone();
        let lay = layout();
        a.mutate(7);
        let moved = (0..base.len()).filter(|&i| (a.p.get(i) - base[i]).abs() > 1e-6).count();
        assert!(moved > 0);
        assert!((0..base.len()).all(|i| (0.0..=1.0).contains(&a.p.get(i))));
        for (i, s) in lay.specs.iter().enumerate() {
            if kept(&s.key) || kept(&s.name) {
                assert!((a.p.get(i) - base[i]).abs() < 1e-6, "{} must not move", s.name);
            }
        }
        a.randomize(99);
        assert!((0..base.len()).all(|i| a.p.get(i).is_finite()));
    }
}
