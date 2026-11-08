//! The Prophet's factory preset bank: `assets/presets/prophet.json`, validated when it is parsed.
//!
//! A preset is a list of edits on top of the Init program: parameter name (as `spec::PARAMS` names it, `B:` in front
//! for the second layer) and raw value. Every preset has a category, a character tag and a one-line purpose, and the
//! sounds are original, written from the app's own engine; none copies Sequential factory content.
use super::{patch::Patch, spec};
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub struct Preset {
    pub name: String,
    pub category: String,
    pub character: String,
    pub purpose: String,
    pub edits: Vec<(usize, u8)>,
    /// MIDI notes the acceptance test holds for this preset.
    pub play: Vec<u8>,
}

#[derive(Clone, Debug)]
pub struct Bank {
    pub categories: Vec<String>,
    pub presets: Vec<Preset>,
}

#[derive(serde::Deserialize)]
struct RawPreset {
    name: String,
    category: String,
    character: String,
    purpose: String,
    edits: BTreeMap<String, u32>,
    #[serde(default)]
    play: Vec<u8>,
}
#[derive(serde::Deserialize)]
struct Raw {
    categories: Vec<String>,
    presets: Vec<RawPreset>,
}

/// The program name field holds 20 characters.
pub const MAX_NAME: usize = 20;
pub const MIN_PURPOSE: usize = 12;

impl Preset {
    /// The full program: the Init program with this preset's edits, named.
    pub fn patch(&self) -> Patch {
        let mut p = Patch::default();
        for &(o, v) in &self.edits {
            p.data[o] = v;
        }
        p.set_name(0, &self.name);
        p.set_name(1, &self.name);
        p
    }
}

impl Bank {
    pub fn parse(json: &str) -> Result<Bank, String> {
        let raw: Raw = serde_json::from_str(json).map_err(|e| format!("bad Prophet bank: {e}"))?;
        let mut seen = std::collections::BTreeSet::new();
        let mut presets = Vec::new();
        for p in raw.presets {
            let name = p.name.trim().to_string();
            let err = |m: &str| format!("preset '{name}': {m}");
            if name.is_empty() || name.chars().count() > MAX_NAME || !name.is_ascii() {
                return Err(err("the name must be 1..=20 plain characters"));
            }
            if !seen.insert(name.to_lowercase()) {
                return Err(err("the name is used twice"));
            }
            if !raw.categories.contains(&p.category) {
                return Err(err("unknown category"));
            }
            if p.character.trim().is_empty() {
                return Err(err("a character tag is required"));
            }
            if p.purpose.trim().chars().count() < MIN_PURPOSE {
                return Err(err("a purpose line is required"));
            }
            if p.edits.is_empty() {
                return Err(err("a preset sets something"));
            }
            let mut edits = Vec::new();
            for (label, v) in &p.edits {
                let (layer, base) = match label.strip_prefix("B:") {
                    Some(b) => (1024, b),
                    None => (0, label.as_str()),
                };
                let Some(param) = spec::PARAMS.iter().find(|x| x.name == base) else {
                    return Err(err(&format!("no parameter called '{base}'")));
                };
                if *v > param.max as u32 {
                    return Err(err(&format!("{base} = {v} is above its maximum {}", param.max)));
                }
                edits.push((layer + param.offset, *v as u8));
            }
            if p.play.is_empty() || p.play.iter().any(|n| *n > 127) {
                return Err(err("play: needs the MIDI notes the preset is meant for"));
            }
            presets.push(Preset { name, category: p.category, character: p.character, purpose: p.purpose, edits, play: p.play });
        }
        Ok(Bank { categories: raw.categories, presets })
    }

    /// The factory bank, parsed once.
    pub fn factory() -> &'static Bank {
        static BANK: std::sync::OnceLock<Bank> = std::sync::OnceLock::new();
        BANK.get_or_init(|| Bank::parse(include_str!("../../../assets/presets/prophet.json")).expect("assets/presets/prophet.json"))
    }
}
