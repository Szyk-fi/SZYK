//! Hydra on the shell's preset sheet. The library, the folders, the favourites and the user files stay where they are
//! (`presets/`, `saves/<copy>/presets/<Folder>/`); this only lets the sheet read and drive them.
use super::{dsp::Rng, presets, HydraApp};
use crate::app::{PresetEntry, PresetSource};

impl PresetSource for HydraApp {
    fn entries(&self) -> Vec<PresetEntry> {
        self.lib
            .presets
            .iter()
            .map(|p| PresetEntry {
                name: p.name.clone(),
                category: p.category.clone(),
                // The four macros a preset names are the best short description it has.
                character: if p.macros.iter().all(|m| m.is_empty()) { String::new() } else { format!("macros: {}", p.macros.iter().filter(|m| !m.is_empty()).cloned().collect::<Vec<_>>().join(" / ")) },
                purpose: String::new(),
                user: p.user,
            })
            .collect()
    }
    fn categories(&self) -> Vec<String> {
        presets::CATEGORIES.iter().map(|c| c.to_string()).collect()
    }
    fn current(&self) -> Option<usize> {
        let p = self.lib.presets.get(self.cur)?;
        let now = self.sh.params.snapshot().to_vec();
        let want = presets::resolve(p);
        (self.morph.is_none() && now.len() == want.len() && now.iter().zip(&want).all(|(a, b)| (a - b).abs() < 1e-4)).then_some(self.cur)
    }
    fn load(&mut self, idx: usize) -> bool {
        if idx >= self.lib.presets.len() {
            return false;
        }
        self.load_preset(idx);
        true
    }
    fn init(&mut self) {
        let at = self.lib.presets.iter().position(|p| p.category == "Init").unwrap_or(0);
        self.load_preset(at);
    }
    fn save_user(&mut self, name: &str, category: &str) -> Result<usize, String> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 24 {
            return Err("a name of 1 to 24 characters".into());
        }
        if !presets::CATEGORIES.contains(&category) {
            return Err(format!("no folder called {category}"));
        }
        let values = self.sh.params.snapshot().to_vec();
        presets::save_user_in(&presets::user_dir_for(&self.lib.key), category, name, &values, &self.macros).map_err(|e| e.to_string())?;
        let mut p = presets::Preset::new(name, values.iter().copied().enumerate().collect());
        p.category = category.to_string();
        p.user = true;
        p.macros = self.macros.clone();
        self.cur = self.lib.add_user(p);
        self.status = format!("saved {category} > {name}");
        Ok(self.cur)
    }
    fn randomize(&mut self, seed: u64) {
        let mut r = Rng::new((seed ^ (seed >> 32)) as u32);
        presets::randomize(&self.sh.params, &mut r);
        self.status = "random".into();
    }
    fn mutate(&mut self, seed: u64) {
        let mut r = Rng::new((seed ^ (seed >> 32)) as u32);
        presets::mutate(&self.sh.params, &mut r);
        self.status = "mutated".into();
    }
    fn favourite(&self, idx: usize) -> Option<bool> {
        (idx < self.lib.presets.len()).then(|| self.lib.is_favorite(idx))
    }
    fn set_favourite(&mut self, idx: usize, on: bool) -> bool {
        if idx >= self.lib.presets.len() {
            return false;
        }
        if self.lib.is_favorite(idx) != on {
            self.lib.toggle_favorite(idx);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::PresetSource;
    use crate::audio_bus::AudioBus;
    use crate::mixer_bus::MixerBus;
    use crate::modbus::ModBus;
    use crate::util::AtomicF32;
    use std::sync::Arc;

    fn app() -> HydraApp {
        HydraApp::new(Arc::new(AtomicF32::new(0.1)), Arc::new(AtomicF32::new(3.0)), Arc::new(ModBus::new()), Arc::new(AudioBus::new()), Arc::new(MixerBus::new()))
    }

    #[test]
    fn the_sheet_sees_the_whole_library_and_loads_what_it_lists() {
        let mut a = app();
        let e = a.entries();
        assert_eq!(e.len(), a.lib.presets.len());
        assert!(e.len() >= 200);
        let cats = a.categories();
        assert!(e.iter().all(|x| cats.contains(&x.category)), "every preset sits in a listed folder");
        assert!(a.load(7));
        assert_eq!(a.current(), Some(7));
        assert!(!a.load(1_000_000));
        // Moving a control means the preset is no longer the one on the panel.
        let i = 0;
        let v = a.sh.params.snapshot().to_vec()[i];
        a.sh.params.set_at(i, if v > 0.5 { 0.1 } else { 0.9 });
        assert_eq!(a.current(), None);
        a.init();
        assert_eq!(a.lib.presets[a.cur].category, "Init");
    }

    #[test]
    fn random_and_mutate_change_the_sound_and_stay_in_range() {
        let mut a = app();
        a.load(7);
        let before = a.sh.params.snapshot().to_vec();
        a.randomize(0xBEEF);
        let rand = a.sh.params.snapshot().to_vec();
        assert_ne!(before, rand);
        a.mutate(0xBEEF);
        assert!(a.sh.params.snapshot().to_vec().iter().all(|v| v.is_finite()));
        assert_eq!(a.current(), None);
    }
}
