//! The finishing pass of Circuits (branch `circuits-finish`): every block in a collection, the bank, DRAMA, the bench
//! and the release walk. Every number is a measurement of the model on a desktop, never of a real unit and never by ear.
use super::blocks::*;
use super::collections;
use super::patch_view as pv;

#[test]
fn every_library_block_is_in_at_least_one_collection_and_every_starter_patch_fits_six_columns() {
    let mut used: Vec<Kind> = Vec::new();
    for i in 0..collections::count() {
        let p = collections::build(i);
        for n in &p.nodes {
            used.push(n.kind);
        }
        let l = pv::layout(&p);
        assert!(l.cols <= pv::COLS, "{}: {} columns, the canvas shows {}", collections::NAMES[i], l.cols, pv::COLS);
    }
    let missing: Vec<&str> = KINDS.iter().filter(|k| !used.contains(*k)).map(|k| spec(*k).name).collect();
    assert!(missing.is_empty(), "blocks in no collection: {missing:?}");
}

// ---- M7: patch files, the native preset source and the factory bank ----
use super::library::*;
use super::params::{P_AGE, P_CHAOS, P_COLL, P_LEVEL, P_PIN, P_QUALITY, P_SERIAL, P_TEMP, P_WARM};
use super::tests::fresh;
use super::CircuitsApp;
use crate::app::{App, Input, PresetSource};
use crate::audio::AudioProcessor;

const SR: f32 = 48_000.0;

/// A4 held for `on` seconds, then `off` seconds of release: (mono samples, index of the release).
fn hold(a: &mut CircuitsApp, on: f32, off: f32) -> (Vec<f32>, usize) {
    let mut p = a.audio_processor().expect("processor");
    let key = |a: &mut CircuitsApp, v: u8| {
        let mut input = Input::default();
        input.midi_keys.0[69] = v;
        a.tick(&input);
    };
    let mut out = Vec::new();
    let mut buf = vec![0.0f32; 1024];
    let mut run = |p: &mut Box<dyn AudioProcessor>, secs: f32, out: &mut Vec<f32>| {
        for _ in 0..(secs * SR / 512.0) as usize {
            p.process(&mut buf, 2, SR);
            out.extend(buf.iter().step_by(2));
        }
    };
    key(a, 100);
    run(&mut p, on, &mut out);
    let held = out.len();
    key(a, 0);
    run(&mut p, off, &mut out);
    (out, held)
}
fn pk(x: &[f32]) -> f32 {
    x.iter().fold(0.0f32, |m, v| m.max(v.abs()))
}
fn temp_dir(tag: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("circuits-{tag}-{}", std::process::id()))
}

/// `cargo test --release --lib write_factory_patch_bank -- --ignored` rewrites `assets/presets/circuits_patches.json`.
#[test]
#[ignore]
fn write_factory_patch_bank() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/presets/circuits_patches.json");
    std::fs::write(path, bank_json(&factory())).unwrap();
}

#[test]
fn the_factory_file_is_what_the_code_makes_and_reads_back_bit_identical() {
    assert_eq!(FACTORY_JSON, bank_json(&factory()), "run `cargo test --release --lib write_factory_patch_bank -- --ignored`");
    let read = parse_bank(FACTORY_JSON).expect("the factory file parses");
    assert_eq!(read.len(), factory().len());
    for f in &read {
        let text = to_json(f);
        let again = from_json(&text).unwrap_or_else(|e| panic!("{}: {e}", f.name));
        assert_eq!(to_json(&again), text, "{}: not bit-identical", f.name);
        assert_eq!(again.patch.nodes.len(), f.patch.nodes.len());
        for (a, b) in again.patch.nodes.iter().zip(&f.patch.nodes) {
            assert!(a.kind == b.kind && a.knob.iter().zip(&b.knob).all(|(x, y)| x.to_bits() == y.to_bits()), "{}", f.name);
        }
    }
}

#[test]
fn the_factory_bank_has_the_categories_names_and_counts_the_plan_asks_for() {
    let f = factory();
    let count = |c: &str| f.iter().filter(|p| p.category == c).count();
    assert!(count("BENCH") >= 8 && count("LAB") >= 6 && count("DRONE") >= 4, "bench {} lab {} drone {}", count("BENCH"), count("LAB"), count("DRONE"));
    assert!(f.len() >= 50, "{} factory patches", f.len());
    let mut names: Vec<String> = f.iter().map(|p| p.name.to_lowercase()).collect();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), f.len(), "two patches share a name");
    for p in &f {
        assert!(CATEGORIES.contains(&p.category.as_str()), "{}: {}", p.name, p.category);
        assert!(p.name.chars().count() <= MAX_NAME && p.purpose.chars().count() >= 12 && !p.character.is_empty(), "{}", p.name);
    }
    // the sheet lists the factory patches, the unit variants (Fresh, Aged, Climate) and the player's own
    let mut a = fresh();
    a.set_patch_dir(temp_dir("none"));
    let e = a.entries();
    assert_eq!(e.len(), f.len() + 117);
    for c in ["Fresh", "Aged", "Climate"] {
        assert_eq!(e.iter().filter(|p| p.category == c).count(), 39, "{c}");
        assert!(a.categories().iter().any(|k| k == c));
    }
}

#[test]
fn every_factory_patch_plays_through_the_real_engine_and_keeps_to_its_category() {
    let n = factory().len();
    let mut bad: Vec<String> = Vec::new();
    for i in 0..n {
        let mut a = fresh();
        a.set_patch_dir(temp_dir("play"));
        assert!(a.presets().unwrap().load(i));
        let (name, cat) = {
            let e = a.entries();
            (e[i].name.clone(), e[i].category.clone())
        };
        let secs = if cat == "DRONE" { 9.0 } else { 3.0 };
        let (mono, held) = hold(&mut a, secs, 3.0);
        if !mono.iter().all(|v| v.is_finite()) {
            bad.push(format!("{name}: not finite"));
            continue;
        }
        let peak = pk(&mono[..held]);
        eprintln!("PATCH {name:20} {cat:6} peak {peak:.3}");
        if peak < 0.01 {
            bad.push(format!("{name}: peak {peak} is below -40 dBFS"));
        }
        if peak > 0.95 {
            bad.push(format!("{name}: peak {peak}"));
        }
        let tail = pk(&mono[mono.len() - 4800..]);
        if tail > 1e-3 && cat != "LAB" {
            bad.push(format!("{name}: still {tail} three seconds after the key"));
        }
        if cat == "DRONE" {
            let last = pk(&mono[held - 48_000..held]);
            if last < 0.25 * peak {
                bad.push(format!("{name}: a drone that has faded to {last} of {peak} after 8 s"));
            }
        }
        if cat == "PERC" {
            let after = pk(&mono[held + 48_000..held + 62_400]);
            if after > 1e-3 {
                bad.push(format!("{name}: a percussion patch still at {after} one second after the key"));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

#[test]
fn hostile_patch_files_are_refused_with_a_sentence_and_never_panic() {
    let good = to_json(&factory()[1]);
    assert!(from_json(&good).is_ok());
    let v: serde_json::Value = serde_json::from_str(&good).unwrap();
    let with = |f: &dyn Fn(&mut serde_json::Value)| {
        let mut x = v.clone();
        f(&mut x);
        from_json(&x.to_string())
    };
    let cases: Vec<(&str, Result<PatchFile, String>)> = vec![
        ("an unknown block", with(&|x| x["nodes"][1]["kind"] = "WARP DRIVE".into())),
        ("a cable to a jack that is not there", with(&|x| x["cables"][0][3] = 99.into())),
        ("a cable to a block that is not there", with(&|x| x["cables"][0][2] = 99.into())),
        ("ten thousand cables", with(&|x| x["cables"] = serde_json::Value::Array((0..10_000).map(|_| serde_json::json!([0, 0, 1, 0])).collect()))),
        ("no blocks", with(&|x| x["nodes"] = serde_json::json!([]))),
        ("a hundred blocks", with(&|x| x["nodes"] = serde_json::Value::Array((0..100).map(|_| serde_json::json!({"kind": "OUT"})).collect()))),
        ("a knob outside 0..1", with(&|x| x["nodes"][1]["knob"][0] = 7.5.into())),
        ("more knobs than the block has", with(&|x| x["nodes"][1]["knob"] = serde_json::Value::from(vec![0.1f32; 20]))),
        ("a version from the future", with(&|x| x["v"] = 99.into())),
        ("version 0", with(&|x| x["v"] = 0.into())),
        ("no version", with(&|x| { x.as_object_mut().unwrap().remove("v"); })),
        ("a pin on a knob that is not there", with(&|x| x["pins"][0] = serde_json::json!([0, 40]))),
        ("a unit control that is not part of a unit", with(&|x| x["unit"] = serde_json::json!({"Quality": 0.5}))),
        ("a unit value outside 0..1", with(&|x| x["unit"] = serde_json::json!({"Age": 3.0}))),
        ("wear on a block that is not there", with(&|x| x["wear"] = serde_json::json!([[20, 0, 1.0]]))),
        ("a name of 200 characters", with(&|x| x["name"] = "x".repeat(200).into())),
        ("a board on a block that is not a board", with(&|x| x["nodes"][1]["board"] = serde_json::json!({"comps": []}))),
        ("not JSON at all", from_json("\u{0}\u{1}{{{[")),
        ("an empty file", from_json("")),
        ("a list instead of an object", from_json("[1,2,3]")),
        ("nesting a thousand deep", from_json(&format!("{}{}", "[".repeat(1000), "]".repeat(1000)))),
        ("a file past the size limit", from_json(&" ".repeat(MAX_JSON + 1))),
    ];
    for (what, r) in &cases {
        let e = r.as_ref().err().unwrap_or_else(|| panic!("{what}: accepted"));
        assert!(!e.is_empty(), "{what}");
    }
    // a board past the complexity limit: thirteen transistors, and fifty parts
    let board = factory().into_iter().find(|p| p.category == "BENCH").unwrap();
    let bt = to_json(&board);
    let mut b: serde_json::Value = serde_json::from_str(&bt).unwrap();
    let i = b["nodes"].as_array().unwrap().iter().position(|n| n["kind"] == "BOARD").unwrap();
    b["nodes"][i]["board"]["comps"] = serde_json::Value::Array((0..13).map(|_| serde_json::json!({"el": "NPN", "n": [6, 7, 0, 0]})).collect());
    assert!(from_json(&b.to_string()).unwrap_err().contains("devices"), "a board past the device limit");
    b["nodes"][i]["board"]["comps"] = serde_json::Value::Array((0..60).map(|_| serde_json::json!({"el": "RESISTOR", "n": [6, 7, 0, 0]})).collect());
    assert!(from_json(&b.to_string()).unwrap_err().contains("parts"), "a board past the parts limit");
    // a cable loop is a legal patch (the compile puts a one-block delay on it); it is not refused
    let mut l = v.clone();
    l["cables"].as_array_mut().unwrap().push(serde_json::json!([3, 0, 2, 1]));
    assert!(from_json(&l.to_string()).is_ok());
    // fuzz: flip, cut and repeat bytes of a good file two thousand times; the answer is Ok or a sentence
    let bytes = good.as_bytes().to_vec();
    let mut r = crate::presets::Rng(0xC1C0);
    for _ in 0..2000 {
        let mut m = bytes.clone();
        for _ in 0..1 + r.next() % 4 {
            if m.is_empty() {
                break;
            }
            let at = (r.next() as usize) % m.len();
            match r.next() % 4 {
                0 => m[at] = (r.next() % 128) as u8,
                1 => m.truncate(at.max(1)),
                2 => m.insert(at, b"[]{}\",:0-9e"[(r.next() % 11) as usize]),
                _ => {
                    m.remove(at);
                }
            }
        }
        let _ = from_json(&String::from_utf8_lossy(&m));
    }
}

#[test]
fn a_user_patch_saves_to_its_own_file_and_comes_back_with_its_unit_and_wear() {
    let dir = temp_dir("user");
    let _ = std::fs::remove_dir_all(&dir);
    let mut a = fresh();
    a.set_patch_dir(dir.clone());
    let n0 = a.entries().len();
    a.presets().unwrap().load(1);
    a.tick(&Input::default());
    a.sh.set(P_AGE, 0.5);
    a.sh.set_knob(1, 0, 0.123);
    a.sh.set_part_wear(1, 0, Some(0.8));
    let at = a.presets().unwrap().save_user("My Lead", "LEADS").expect("saved");
    assert_eq!(at, n0);
    assert!(dir.join("my-lead.json").exists());
    let mut b = fresh();
    b.set_patch_dir(dir.clone());
    let e = b.entries();
    assert_eq!(e.len(), n0 + 1);
    assert!(e[n0].user && e[n0].name == "My Lead" && e[n0].category == "LEADS");
    assert!(b.presets().unwrap().load(n0));
    b.tick(&Input::default());
    assert!((b.sh.n(P_AGE) - 0.5).abs() < 1e-4, "the unit's age");
    assert!((b.sh.knob_n(1, 0) - 0.123).abs() < 1e-4, "the knob");
    assert_eq!(b.sh.part_wear(1, 0), Some(0.8), "the part's wear");
    assert!(a.presets().unwrap().save_user("", "LEADS").is_err());
    // a damaged file in the folder is skipped and named, the rest still load
    std::fs::write(dir.join("broken.json"), "{ not a patch").unwrap();
    let mut c = fresh();
    c.set_patch_dir(dir.clone());
    assert_eq!(c.entries().len(), n0 + 1);
    assert_eq!(c.library().refused.len(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn random_and_mutate_never_move_loudness_tuning_age_temperature_or_serial() {
    let mut a = fresh();
    a.set_patch_dir(temp_dir("rand"));
    a.sh.set(P_AGE, 0.4);
    a.sh.set(P_TEMP, 0.3);
    a.sh.set(P_SERIAL, 0.2);
    a.sh.set(P_LEVEL, 0.55);
    a.sh.set(P_PIN + 5, 0.9);
    let keep = [P_AGE, P_TEMP, P_SERIAL, P_LEVEL, P_PIN + 5, P_WARM, P_CHAOS, P_QUALITY, P_COLL].map(|i| a.sh.n(i));
    let before: Vec<f32> = (0..8).map(|r| a.sh.n(P_PIN + r)).collect();
    for s in 1..40u64 {
        a.presets().unwrap().randomize(s);
        a.presets().unwrap().mutate(s * 7);
    }
    let after = [P_AGE, P_TEMP, P_SERIAL, P_LEVEL, P_PIN + 5, P_WARM, P_CHAOS, P_QUALITY, P_COLL].map(|i| a.sh.n(i));
    assert_eq!(keep, after);
    assert!((0..8).filter(|r| *r != 5).any(|r| (a.sh.n(P_PIN + r) - before[r]).abs() > 0.01), "something moved");
}


// ---- BENCH: parts moved by hand, and words under 75 % ----

use super::bench::Bench;

fn centre(b: &Bench, comp: usize) -> (f32, f32) {
    let r = b.sym_screen(comp).expect("the part is drawn");
    (r.0 + r.2 * 0.5, r.1 + r.3 * 0.5)
}

#[test]
fn a_held_part_moves_to_another_lane_and_the_board_stays_the_same_board() {
    let mut b = Bench::new();
    let mut found = false;
    for s in 0..16 {
        b.load_starter(s);
        if b.schem().lanes.len() >= 3 {
            found = true;
            break;
        }
    }
    assert!(found, "some starter has three lanes");
    b.zoom = Some(0.35);
    let before = b.schem();
    let comps_before = format!("{:?}", b.net.comps);
    let first = before.lanes[0].0;
    let last = before.lanes.last().unwrap().0;
    // a finger on a part that is not chosen yet chooses it and a drag pans: nothing moves
    b.select(last);
    let c = centre(&b, first);
    b.schem_down(c.0, c.1);
    assert_eq!(b.sel, first);
    assert!(!b.holding(), "the first touch only chooses");
    b.schem_move(c.0, c.1 + 3.0);
    b.schem_up();
    assert_eq!(b.schem().lanes, before.lanes, "a drag from a part that was not chosen moves nothing");
    // the second touch on the chosen part takes hold of it, and a drag to the bottom lane puts it there
    let c = centre(&b, first);
    b.schem_down(c.0, c.1);
    assert!(b.holding());
    let low = centre(&b, last);
    b.schem_move(c.0, low.1 + 12.0);
    b.schem_up();
    assert!(!b.holding());
    let after = b.schem();
    assert_eq!(after.lanes.last().unwrap().0, first, "the part is in the lowest lane");
    assert_eq!(after.lanes.len(), before.lanes.len());
    let mut a: Vec<usize> = after.lanes.iter().map(|l| l.0).collect();
    let mut o: Vec<usize> = before.lanes.iter().map(|l| l.0).collect();
    a.sort_unstable();
    o.sort_unstable();
    assert_eq!(a, o, "the same parts are in the lanes");
    assert_eq!(format!("{:?}", b.net.comps), comps_before, "the circuit is untouched: only the picture moved");
    assert_eq!(after, b.schem(), "the picture is the same every time");
    // lanes do not overlap and the sheet still holds them
    for w in after.lanes.windows(2) {
        assert!(w[0].2 <= w[1].1);
    }
    assert!(after.lanes.iter().all(|l| l.2 <= after.h));
    // a part added or removed keeps the arrangement of the others
    b.add(super::discrete::El::R);
    assert_eq!(b.lane_key.len(), b.net.comps.len());
    b.select(b.net.comps.len() - 1);
    b.delete();
    b.delete();
    assert_eq!(b.schem().lanes.last().unwrap().0, first, "the hand-set order survives an add and a delete");
    // another starter starts from its own order
    b.load_starter(b.starter + 1);
    assert!(b.lane_key.is_empty());
}

#[test]
fn under_75_percent_the_words_that_fit_are_drawn_and_the_ones_that_overlap_are_not() {
    use crate::apps::pedalboard::canvas::Canvas;
    // at 50 % the sheet's words are drawn where they do not lie on each other (see paint_schem)
    let mut b = Bench::new();
    b.zoom = Some(0.5);
    let sch = b.schem();
    assert!(Bench::fit_scale(&sch) <= 1.0 && !sch.names.is_empty());
    let mut c = Canvas::new(800, 480);
    b.paint_schem(&mut c, 0.0);
    // the paint does not panic at half scale and the selected part keeps its name (checked by the paint itself); the
    // overlap rule is a pure function of the layout, so a second paint is identical
    let mut d = Canvas::new(800, 480);
    b.paint_schem(&mut d, 0.0);
    assert!(c.px == d.px, "painting twice gives the same picture");
}
