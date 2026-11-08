//! The Prophet on the shell's preset sheet: the 112 factory presets, the 16 starting points and imported programs,
//! and the user's own saves (one `.syx` per preset under `saves/<copy>-presets/<category>/`).
use super::{bank, patch, Patch, ProphetApp};
use crate::app::{PresetEntry, PresetSource};
use std::path::PathBuf;

pub(super) const STARTING: &str = "Starting Points";
pub(super) const SAVED: &str = "Saved & Imported";

fn slug(s: &str) -> String {
    let mut o = String::new();
    for c in s.chars() {
        if c.is_ascii_alphanumeric() {
            o.push(c.to_ascii_lowercase());
        } else if !o.ends_with('-') && !o.is_empty() {
            o.push('-');
        }
    }
    o.trim_end_matches('-').to_string()
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn unit(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1u64 << 24) as f32
    }
}

/// What RANDOM and MUTATE move: (offset, lowest, highest). Loudness (volume, amp envelope amount, VCA level), layers,
/// the arpeggiator and the clock stay as they are.
const MOVES: &[(usize, u8, u8)] = &[
    (0, 12, 36), (1, 12, 48), (3, 40, 60), (4, 1, 4), (5, 1, 4), (6, 10, 90), (7, 10, 90), (14, 0, 127), (15, 0, 70), (16, 0, 40),
    (22, 8, 90), (23, 0, 90), (24, 0, 64), (32, 87, 207), (41, 0, 90), (44, 40, 110), (47, 0, 127), (50, 40, 110),
    (42, 0, 70), (45, 40, 100), (48, 50, 127), (51, 40, 100), (53, 20, 110), (61, 0, 60), (117, 0, 80), (21, 0, 60),
];

impl ProphetApp {
    /// Directory of the user's presets: a sibling of the saves directory, so the program scan does not list them twice.
    fn user_dir(&self) -> PathBuf {
        let name = self.save_dir.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "prophet".into());
        self.save_dir.with_file_name(format!("{name}-presets"))
    }

    /// The user's presets: (category, program), sorted by category then name.
    fn user_presets(&self) -> Vec<(String, Patch)> {
        let cats = self.preset_categories();
        let mut out = Vec::new();
        let root = self.user_dir();
        let Ok(dirs) = std::fs::read_dir(&root) else { return out };
        let mut dirs: Vec<_> = dirs.filter_map(Result::ok).map(|e| e.path()).filter(|p| p.is_dir()).collect();
        dirs.sort();
        for d in dirs {
            let slug_dir = d.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            let category = cats.iter().find(|c| slug(c) == slug_dir).cloned().unwrap_or_else(|| SAVED.to_string());
            let Ok(files) = std::fs::read_dir(&d) else { continue };
            let mut files: Vec<_> = files.filter_map(Result::ok).map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "syx")).collect();
            files.sort();
            for f in files {
                if let Some(p) = std::fs::read(&f).ok().and_then(|b| patch::import(&b).ok()).and_then(|v| v.into_iter().next()) {
                    out.push((category.clone(), p));
                }
            }
        }
        out
    }

    fn preset_categories(&self) -> Vec<String> {
        let mut v = bank::Bank::factory().categories.clone();
        v.push(STARTING.into());
        v.push(SAVED.into());
        v
    }

    /// Puts a whole program on the panel, as loading one from the Programs page does.
    pub(super) fn apply_patch(&mut self, p: Patch) {
        self.state.patch = p;
        self.baseline = p;
        self.compare = None;
        self.state.generation = self.state.generation.wrapping_add(1);
        self.publish();
    }
}

impl PresetSource for ProphetApp {
    fn entries(&self) -> Vec<PresetEntry> {
        let b = bank::Bank::factory();
        let mut v: Vec<PresetEntry> = b
            .presets
            .iter()
            .map(|p| PresetEntry { name: p.name.clone(), category: p.category.clone(), character: p.character.clone(), purpose: p.purpose.clone(), user: false })
            .collect();
        for (i, p) in self.programs.iter().enumerate() {
            let starting = i < super::presets::factory().len();
            v.push(PresetEntry {
                name: p.patch.name(0),
                category: if starting { STARTING } else { SAVED }.into(),
                character: if starting { "starting point".into() } else { p.source.clone() },
                purpose: if starting { "A plain starting point to build a sound from.".into() } else { format!("A program from {}.", p.source) },
                user: false,
            });
        }
        for (category, p) in self.user_presets() {
            v.push(PresetEntry { name: p.name(0), category, character: "yours".into(), purpose: "Saved from the panel.".into(), user: true });
        }
        v
    }
    fn categories(&self) -> Vec<String> {
        self.preset_categories()
    }
    fn current(&self) -> Option<usize> {
        self.preset_loaded.as_ref().filter(|(_, p)| *p == self.state.patch).map(|(i, _)| *i)
    }
    fn load(&mut self, idx: usize) -> bool {
        let b = bank::Bank::factory();
        let n = b.presets.len();
        let p = if idx < n {
            b.presets[idx].patch()
        } else if let Some(prog) = self.programs.get(idx - n) {
            prog.patch
        } else if let Some((_, p)) = self.user_presets().into_iter().nth(idx - n - self.programs.len()) {
            p
        } else {
            return false;
        };
        self.apply_patch(p);
        self.preset_loaded = Some((idx, p));
        self.status = format!("Preset: {}", p.name(0));
        true
    }
    fn init(&mut self) {
        self.apply_patch(Patch::default());
        self.preset_loaded = None;
        self.status = "Preset: Init Rev2".into();
    }
    fn save_user(&mut self, name: &str, category: &str) -> Result<usize, String> {
        let name = name.trim();
        if name.is_empty() || !name.is_ascii() || name.chars().count() > bank::MAX_NAME {
            return Err("a name of 1 to 20 plain characters".into());
        }
        let dir = self.user_dir().join(slug(category));
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let mut p = self.state.patch;
        p.set_name(0, name);
        p.set_name(1, name);
        let bytes = p.export(Some((0, 0)))?;
        let path = dir.join(format!("{}.syx", slug(name)));
        let tmp = path.with_extension("syx.tmp");
        std::fs::write(&tmp, bytes).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, &path).map_err(|e| e.to_string())?;
        let at = self.entries().iter().position(|e| e.user && e.name == name && e.category == category).ok_or("saved, but not found again")?;
        self.preset_loaded = Some((at, self.state.patch));
        self.status = format!("Saved preset {name}");
        Ok(at)
    }
    fn randomize(&mut self, seed: u64) {
        let mut r = Rng(seed | 1);
        let mut p = self.state.patch;
        for &(o, lo, hi) in MOVES {
            p.data[o] = lo + ((hi - lo) as f32 * r.unit()).round() as u8;
        }
        p.set_name(0, "Random");
        p.set_name(1, "Random");
        self.apply_patch(p);
        self.preset_loaded = None;
    }
    fn mutate(&mut self, seed: u64) {
        let mut r = Rng(seed | 1);
        let mut p = self.state.patch;
        for &(o, lo, hi) in MOVES {
            let step = (hi - lo) as f32 * 0.12 * (r.unit() * 2.0 - 1.0);
            p.data[o] = (p.data[o] as f32 + step).round().clamp(lo as f32, hi as f32) as u8;
        }
        self.apply_patch(p);
        self.preset_loaded = None;
    }
}
