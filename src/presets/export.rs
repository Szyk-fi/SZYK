//! Shared by the migration tests: an app's built-in presets turned into a bank file, and the proof that the bank loads
//! the very same sound as the built-in path did.
use super::{bank::Bank, generic::Generic, store::Store};
use crate::app::App;

pub struct Row {
    pub name: String,
    pub category: &'static str,
    pub character: &'static str,
    pub purpose: String,
}

/// The app's controls as the sheet sees them: label and position, without the transport row and without `skip`.
pub fn values(app: &dyn App, skip: &dyn Fn(&str) -> bool) -> Vec<(String, f32)> {
    app.instance_params().into_iter().filter(|p| p.label != crate::clock::TRANSPORT_LABEL && !skip(&p.label)).filter_map(|p| p.norm.map(|n| (p.label, n))).collect()
}

pub fn bank_path(id: &str) -> String {
    format!("{}/assets/presets/{id}.json", env!("CARGO_MANIFEST_DIR"))
}

/// Writes `assets/presets/<id>.json`: row 0 is the app's initial sound.
pub fn write_bank(id: &str, categories: &[&str], rows: &[Row], vals: &[Vec<(String, f32)>]) {
    let round = |v: f32| (v as f64 * 1e6).round() / 1e6;
    let map = |v: &Vec<(String, f32)>| {
        let mut m = serde_json::Map::new();
        for (l, x) in v {
            m.insert(l.clone(), serde_json::json!(round(*x)));
        }
        m
    };
    let presets: Vec<_> = rows
        .iter()
        .zip(vals)
        .map(|(r, v)| serde_json::json!({ "name": r.name, "category": r.category, "character": r.character, "purpose": r.purpose, "values": map(v) }))
        .collect();
    let doc = serde_json::json!({ "app": id, "categories": categories, "init": map(&vals[0]), "presets": presets });
    std::fs::write(bank_path(id), serde_json::to_string_pretty(&doc).unwrap()).unwrap();
}

/// Loads preset `i` of the bank file into `app` the way the sheet does.
pub fn load_from_bank(id: &str, app: &mut dyn App, i: usize) {
    let bank = Bank::parse(&std::fs::read_to_string(bank_path(id)).unwrap()).unwrap();
    let dir = std::env::temp_dir().join(format!("portamax-mig-{id}-{}", std::process::id()));
    let store = Store::new(dir.clone());
    let mut g = Generic::new(bank, &store, app);
    assert!(g.load(app, i), "{id}: preset {i} loads");
    let _ = std::fs::remove_dir_all(dir);
}

/// Every control of `a` equals the one of `b` to within what six decimals of a bank file can hold.
pub fn same_sound(a: &dyn App, b: &dyn App, skip: &dyn Fn(&str) -> bool) -> Result<(), String> {
    let (va, vb) = (values(a, skip), values(b, skip));
    if va.len() != vb.len() {
        return Err(format!("{} controls against {}", va.len(), vb.len()));
    }
    for ((la, xa), (lb, xb)) in va.iter().zip(&vb) {
        if la != lb || (xa - xb).abs() > 2e-6 {
            return Err(format!("{la}: {xa} against {xb}"));
        }
    }
    Ok(())
}
