//! The player's own entries on the shared preset sheet: delete, rename and the names SAVE makes, on the generic backend.
//! (The Pedalboard's own store is tested in `apps/pedalboard/boards_tests.rs`.)
use super::*;
use crate::app::{App, Input, Param};

struct Fake {
    v: [f32; 2],
}
const LABELS: [&str; 2] = ["Cutoff", "Resonance"];
impl App for Fake {
    fn tick(&mut self, _input: &Input) {}
    fn draw(&mut self, _fb: &mut crate::display::FrameBuffer) {}
    fn instance_params(&self) -> Vec<Param> {
        (0..2).map(|i| Param { label: LABELS[i].into(), value: String::new(), norm: Some(self.v[i]) }).collect()
    }
    fn restore_params(&mut self, saved: &[Param]) {
        for p in saved {
            if let (Some(i), Some(n)) = (LABELS.iter().position(|l| *l == p.label), p.norm) {
                self.v[i] = n;
            }
        }
    }
}

const JSON: &str = r#"{ "app": "fake", "categories": ["Bass", "Lead"], "init": { "Cutoff": 0.5 },
  "presets": [
    { "name": "Low Drone", "category": "Bass", "character": "dark", "purpose": "a sub drone under a vocal", "values": { "Cutoff": 0.1 } },
    { "name": "Open Lead", "category": "Lead", "character": "bright", "purpose": "a lead that cuts through a mix", "values": { "Cutoff": 0.9 } } ] }"#;

fn setup(tag: &str) -> (Fake, store::Store, generic::Generic) {
    let d = std::env::temp_dir().join(format!("portamax-boards-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    let mut app = Fake { v: [0.3, 0.4] };
    let st = store::Store::new(d);
    let g = generic::Generic::new(bank::Bank::parse(JSON).unwrap(), &st, &mut app);
    (app, st, g)
}

#[test]
fn a_generic_users_own_entry_can_be_renamed_and_deleted_and_the_files_follow() {
    let (mut app, st, mut g) = setup("gen");
    let a = g.save_user(&mut app, &st, "Alpha", "Bass").unwrap();
    app.v = [0.7, 0.2];
    let b = g.save_user(&mut app, &st, "Beta", "Lead").unwrap();
    assert_eq!((a, b), (2, 3));
    // rename: the file moves, the sound stays
    assert_eq!(g.rename_user(&st, a, "Gamma").unwrap(), a);
    assert_eq!(g.entries()[a].name, "Gamma");
    let again = generic::Generic::new(bank::Bank::parse(JSON).unwrap(), &st, &mut app);
    let names: Vec<String> = again.entries().iter().filter(|e| e.user).map(|e| e.name.clone()).collect();
    assert!(names.contains(&"Gamma".to_string()) && !names.contains(&"Alpha".to_string()), "{names:?}");
    // a name already used in the category is refused, and nothing changes
    g.save_user(&mut app, &st, "Delta", "Lead").unwrap();
    assert!(g.rename_user(&st, 3, "Delta").is_err());
    assert_eq!(g.entries()[3].name, "Beta");
    assert!(g.rename_user(&st, 3, "  ").is_err(), "an empty name is refused");
    // the bank's own presets can be neither renamed nor deleted
    assert!(g.rename_user(&st, 0, "Mine now").is_err());
    assert!(g.delete_user(&st, 1).is_err());
    assert_eq!(g.entries().len(), 5);
    // delete: gone from the list and from disk; the loaded one is forgotten, a later one shifts down
    assert!(g.load(&mut app, 4));
    g.delete_user(&st, 2).unwrap();
    assert_eq!(g.current(), Some(3), "the loaded entry keeps its place in the shifted list");
    let after = generic::Generic::new(bank::Bank::parse(JSON).unwrap(), &st, &mut app);
    assert_eq!(after.entries().iter().filter(|e| e.user).count(), 2);
    g.delete_user(&st, 3).unwrap();
    assert_eq!(g.current(), None);
    assert_eq!(g.entries().iter().filter(|e| e.user).count(), 1);
}

#[test]
fn save_names_never_collide_after_a_delete() {
    let mk = |names: &[&str]| -> Vec<Entry> {
        names.iter().map(|n| Entry { name: n.to_string(), category: "User".into(), character: "user".into(), purpose: String::new(), user: true }).collect()
    };
    assert_eq!(next_user_name(&[]), "User 1");
    assert_eq!(next_user_name(&mk(&["User 1", "User 2"])), "User 3");
    assert_eq!(next_user_name(&mk(&["User 1", "User 3"])), "User 2", "the gap a delete left is reused, not User 3 again");
    // a factory preset that happens to be called "User 1" is not the player's
    let mut e = mk(&["User 1"]);
    e[0].user = false;
    assert_eq!(next_user_name(&e), "User 1");
}
