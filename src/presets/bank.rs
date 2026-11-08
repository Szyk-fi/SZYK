//! A factory bank: `assets/presets/<app>.json`, validated when it is parsed.
//!
//! ```json
//! { "app": "june60", "categories": ["Bass", "Lead"],
//!   "init": { "Cutoff": 0.5 },
//!   "presets": [ { "name": "Low Drone", "category": "Bass", "character": "dark",
//!                  "purpose": "a sub drone to sit under a vocal", "values": { "Cutoff": 0.2 } } ] }
//! ```
//! `values` maps a control's label (as `App::instance_params` names it) to its position 0..1.
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq)]
pub struct GPreset {
    pub name: String,
    pub category: String,
    pub character: String,
    pub purpose: String,
    pub values: Vec<(String, f32)>,
    pub user: bool,
}

#[derive(Clone, Debug)]
pub struct Bank {
    pub app: String,
    pub categories: Vec<String>,
    pub init: Vec<(String, f32)>,
    /// Labels applied before the rest, in this order (a control whose choice renames other controls, like Plaits' engine).
    pub first: Vec<String>,
    pub presets: Vec<GPreset>,
}

#[derive(serde::Deserialize)]
struct RawPreset {
    name: String,
    category: String,
    #[serde(default)]
    character: String,
    #[serde(default)]
    purpose: String,
    #[serde(default)]
    values: BTreeMap<String, f32>,
}
#[derive(serde::Deserialize)]
struct RawBank {
    app: String,
    categories: Vec<String>,
    #[serde(default)]
    init: BTreeMap<String, f32>,
    #[serde(default)]
    first: Vec<String>,
    presets: Vec<RawPreset>,
}

/// Shortest purpose line a preset may carry.
pub const MIN_PURPOSE: usize = 12;
pub const MAX_NAME: usize = 24;

impl Bank {
    pub fn parse(json: &str) -> Result<Bank, String> {
        let raw: RawBank = serde_json::from_str(json).map_err(|e| format!("bad preset bank: {e}"))?;
        let mut seen = std::collections::BTreeSet::new();
        let mut presets = Vec::with_capacity(raw.presets.len());
        for p in raw.presets {
            let name = p.name.trim().to_string();
            if name.is_empty() || name.chars().count() > MAX_NAME {
                return Err(format!("preset name '{name}' must be 1..{MAX_NAME} characters"));
            }
            if !raw.categories.contains(&p.category) {
                return Err(format!("'{name}': category '{}' is not in the bank's category list", p.category));
            }
            if p.purpose.trim().chars().count() < MIN_PURPOSE {
                return Err(format!("'{name}': a preset needs a one-line purpose (at least {MIN_PURPOSE} characters)"));
            }
            if p.character.trim().is_empty() {
                return Err(format!("'{name}': a preset needs a character tag"));
            }
            if p.values.is_empty() {
                return Err(format!("'{name}': no values"));
            }
            if p.values.values().any(|v| !v.is_finite() || !(0.0..=1.0).contains(v)) {
                return Err(format!("'{name}': a value outside 0..1"));
            }
            if !seen.insert(name.to_lowercase()) {
                return Err(format!("duplicate preset name '{name}'"));
            }
            presets.push(GPreset { name, category: p.category, character: p.character.trim().to_string(), purpose: p.purpose.trim().to_string(), values: p.values.into_iter().collect(), user: false });
        }
        Ok(Bank { app: raw.app, categories: raw.categories, init: raw.init.into_iter().collect(), first: raw.first, presets })
    }

    /// The bank filed for an app id, parsed (a damaged bank is reported on stderr and skipped).
    pub fn for_app(id: &str) -> Option<Bank> {
        let json = super::factory_data::json(id)?;
        match Self::parse(json) {
            Ok(b) => Some(b),
            Err(e) => {
                eprintln!("presets/{id}.json: {e}");
                None
            }
        }
    }
}
