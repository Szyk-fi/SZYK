//! The preset framework without any real app: a fake app with three controls.
use super::*;
use crate::app::{App, Input, Param};

struct Fake {
    v: [f32; 3],
}
const LABELS: [&str; 3] = ["Cutoff", "Resonance", "Output Level"];
impl App for Fake {
    fn tick(&mut self, _input: &Input) {}
    fn draw(&mut self, _fb: &mut crate::display::FrameBuffer) {}
    fn instance_params(&self) -> Vec<Param> {
        (0..3).map(|i| Param { label: LABELS[i].into(), value: format!("{:.2}", self.v[i]), norm: Some(self.v[i]) }).collect()
    }
    fn restore_params(&mut self, saved: &[Param]) {
        for p in saved {
            if let (Some(i), Some(n)) = (LABELS.iter().position(|l| *l == p.label), p.norm) {
                self.v[i] = n.clamp(0.0, 1.0);
            }
        }
    }
}

const JSON: &str = r#"{
  "app": "fake", "categories": ["Bass", "Lead", "Unused"],
  "init": { "Cutoff": 0.5, "Resonance": 0.1 },
  "presets": [
    { "name": "Low Drone", "category": "Bass", "character": "dark", "purpose": "a sub drone under a vocal", "values": { "Cutoff": 0.1 } },
    { "name": "Open Lead", "category": "Lead", "character": "bright", "purpose": "a lead that cuts through a mix", "values": { "Cutoff": 0.9, "Resonance": 0.6 } }
  ] }"#;

fn tmp(tag: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("portamax-presets-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

#[test]
fn a_bank_needs_a_purpose_a_character_a_known_category_and_unique_names() {
    assert!(bank::Bank::parse(JSON).is_ok());
    let bad = |from: &str, to: &str| bank::Bank::parse(&JSON.replace(from, to)).is_err();
    assert!(bad("a sub drone under a vocal", "short"), "a purpose line is required");
    assert!(bad("\"character\": \"dark\"", "\"character\": \"\""), "a character tag is required");
    assert!(bad("\"category\": \"Bass\"", "\"category\": \"Nope\""), "the category must be in the list");
    assert!(bad("Open Lead", "Low Drone"), "names are unique");
    assert!(bad("\"Cutoff\": 0.9", "\"Cutoff\": 1.5"), "values stay in 0..1");
    assert!(bad("{ \"Cutoff\": 0.1 }", "{ }"), "a preset sets something");
}

#[test]
fn loading_applies_the_bank_init_first_then_the_presets_values() {
    let mut app = Fake { v: [0.9, 0.9, 0.7] };
    let b = bank::Bank::parse(JSON).unwrap();
    let store = store::Store::new(tmp("load"));
    let mut g = generic::Generic::new(b, &store, &mut app);
    assert!(g.load(&mut app, 0));
    assert_eq!(app.v, [0.1, 0.1, 0.7], "init sets the unnamed control; the level is never touched");
    assert!(g.load(&mut app, 1));
    assert_eq!(app.v, [0.9, 0.6, 0.7]);
    assert!(!g.load(&mut app, 99));
    g.init(&mut app);
    assert_eq!(&app.v[..2], &[0.5, 0.1]);
}

#[test]
fn user_presets_survive_a_restart_and_leave_the_factory_ones_alone() {
    let root = tmp("user");
    let mut app = Fake { v: [0.3, 0.4, 0.5] };
    let store = store::Store::new(root.clone());
    let mut g = generic::Generic::new(bank::Bank::parse(JSON).unwrap(), &store, &mut app);
    let idx = g.save_user(&mut app, &store, "My Sound", "Lead").unwrap();
    assert_eq!(idx, 2, "user presets follow the factory ones");
    assert!(g.save_user(&mut app, &store, "", "Lead").is_err());
    let again = generic::Generic::new(bank::Bank::parse(JSON).unwrap(), &store::Store::new(root.clone()), &mut app);
    let e = again.entries();
    assert_eq!(e.len(), 3);
    assert!(e[2].user && e[2].name == "My Sound" && e[2].category == "Lead");
    // Saving the same name again replaces it.
    app.v = [0.8, 0.8, 0.8];
    assert_eq!(g.save_user(&mut app, &store, "My Sound", "Lead").unwrap(), 2);
    assert_eq!(g.entries().len(), 3);
    // A damaged file is ignored.
    std::fs::write(root.join("user").join("lead").join("broken.json"), "{ nope").unwrap();
    assert_eq!(store::Store::new(root.clone()).load_user().len(), 1);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn random_and_mutate_leave_loudness_alone_and_stay_in_range() {
    let mut app = Fake { v: [0.5, 0.5, 0.77] };
    let store = store::Store::new(tmp("rand"));
    let mut g = generic::Generic::new(bank::Bank::parse(JSON).unwrap(), &store, &mut app);
    for seed in 0..50 {
        g.randomize(&mut app, seed);
        assert!(app.v[..2].iter().all(|v| (0.1..=0.9).contains(v)));
        assert_eq!(app.v[2], 0.77);
        let before = app.v;
        g.mutate(&mut app, seed);
        assert!(app.v.iter().all(|v| (0.0..=1.0).contains(v)));
        assert!(app.v[..2].iter().zip(before.iter()).all(|(a, b)| (a - b).abs() <= 0.121), "mutate is a small step");
        assert_eq!(app.v[2], 0.77);
    }
}

#[test]
fn favourites_and_recents_are_kept_per_store_and_survive_damage() {
    let root = tmp("fav");
    let s = store::Store::new(root.clone());
    s.set_favourite("Bass/Low Drone", true);
    s.set_favourite("Lead/Open Lead", true);
    s.set_favourite("Bass/Low Drone", false);
    assert_eq!(s.favourites().into_iter().collect::<Vec<_>>(), vec!["Lead/Open Lead".to_string()]);
    for i in 0..40 {
        s.push_recent(&format!("Bass/P{i}"));
    }
    s.push_recent("Bass/P3");
    let r = s.recents();
    assert_eq!(r.len(), 16);
    assert_eq!(r[0], "Bass/P3");
    assert_eq!(r.iter().filter(|k| *k == "Bass/P3").count(), 1);
    std::fs::write(root.join("favorites.json"), "garbage").unwrap();
    assert!(s.favourites().is_empty());
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_session_without_a_bank_or_a_source_is_none_and_ids_map_to_banks() {
    let mut app = Fake { v: [0.0; 3] };
    assert!(Session::open_in("Nothing Here", &mut app, store::Store::new(tmp("none"))).is_none());
    assert_eq!(base_id("Black Hole 2"), "black_hole");
    assert_eq!(base_id("June60"), "june60");
    assert_eq!(slug("Black Hole 2"), "black-hole-2");
}

#[test]
fn every_factory_bank_parses_and_has_a_matching_id() {
    for id in factory_data::IDS {
        let b = bank::Bank::for_app(id).unwrap_or_else(|| panic!("{id}: bank missing or invalid"));
        assert_eq!(&b.app, id, "{id}: the bank names its own app");
        assert!(!b.presets.is_empty());
    }
}
