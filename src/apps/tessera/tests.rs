//! App-level tests for Tessera: the glue over the engine (presets through the real audio path,
//! pitch, MIDI, save/load, navigation, controls). DSP details are tested next to the DSP.
use super::*;
use crate::app::{App, Input};

fn app() -> TesseraApp {
    let m = Arc::new(ModBus::new());
    TesseraApp::new(Arc::new(AtomicF32::new(0.1)), Arc::new(AtomicF32::new(1.0)), m, Arc::new(AudioBus::new()), Arc::new(MixerBus::new()))
}

fn render(p: &mut Box<dyn AudioProcessor>, blocks: usize) -> Vec<f32> {
    let mut all = Vec::new();
    let mut buf = vec![0.0f32; 512 * 2];
    for _ in 0..blocks {
        p.process(&mut buf, 2, 48_000.0);
        for v in &buf {
            assert!(v.is_finite());
        }
        all.extend(buf.iter().step_by(2));
    }
    all
}

fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
}

fn hz(x: &[f32]) -> f32 {
    let n = 4096.min(x.len() / 2);
    let (mut best, mut lag_b) = (f32::MIN, 0);
    for lag in 40..1200 {
        let r: f32 = (0..n).map(|i| x[i] * x[i + lag]).sum();
        if r > best {
            best = r;
            lag_b = lag;
        }
    }
    48_000.0 / lag_b as f32
}

fn key(note: usize, vel: u8) -> Input {
    let mut i = Input::default();
    i.midi_keys.0[note] = vel;
    i
}

#[test]
fn silent_until_played_and_every_preset_sounds_through_the_app() {
    for i in 0..presets().len() {
        let mut a = app();
        a.load_item(Item::Factory(i));
        let mut p = a.audio_processor().unwrap();
        let before = rms(&render(&mut p, 3));
        assert!(before < 1e-3, "{}: quiet before a note ({before})", presets()[i].name);
        a.tick(&key(60, 100));
        let out = render(&mut p, 200);
        assert!(rms(&out) > 0.002, "{}: sounds ({})", presets()[i].name, rms(&out));
        assert!(out.iter().all(|v| v.abs() <= 1.2), "{}: bounded", presets()[i].name);
    }
}

/// Every factory program through the real audio path: a held note sits in a sane level band, is finite,
/// dies after the key is released, and costs a bounded share of the audio thread. Worst and mean are printed.
#[test]
fn every_factory_program_is_loud_enough_finite_ends_on_release_and_cheap() {
    let n = presets().len();
    let (mut worst, mut sum) = ((0.0f64, 0usize), 0.0f64);
    let mut bad: Vec<String> = Vec::new();
    for i in 0..n {
        let e = &presets()[i];
        let note = if e.cat == presets::BASS { 36 } else { 60 };
        let mut a = app();
        a.load_item(Item::Factory(i));
        let mut p = a.audio_processor().unwrap();
        render(&mut p, 2);
        a.tick(&key(note, 100));
        let t0 = std::time::Instant::now();
        let mut peak = 0.0f32;
        let mut stereo = vec![0.0f32; 512 * 2];
        for _ in 0..375 {
            p.process(&mut stereo, 2, 48_000.0); // 4 s of 512-frame blocks
            peak = stereo.iter().fold(peak, |m, v| m.max(v.abs()));
        }
        a.tick(&Input::default());
        let tail = render(&mut p, 660); // 7 s of release
        let cost = t0.elapsed().as_secs_f64() / 11.0;
        sum += cost;
        if cost > worst.0 {
            worst = (cost, i);
        }
        if !(peak > 0.25 && peak < 0.9) {
            bad.push(format!("{} peak {peak:.2}", e.name));
        }
        let end = rms(&tail[tail.len() - 4800..]);
        if end > 0.002 {
            bad.push(format!("{} still sounding after release ({end:.4})", e.name));
        }
        if cost > 0.25 {
            bad.push(format!("{} costs {:.0}% of real time", e.name, cost * 100.0));
        }
    }
    println!("tessera: {n} programs, single-note CPU worst {:.1}% ({}), mean {:.1}%", worst.0 * 100.0, presets()[worst.1].name, sum / n as f64 * 100.0);
    assert!(bad.is_empty(), "{} programs out of range:\n{}", bad.len(), bad.join("\n"));
}

#[test]
fn the_factory_bank_has_hundreds_of_programs_in_populated_categories() {
    assert!(presets().len() >= 300, "{} programs", presets().len());
    let mut counts = vec![0usize; CATEGORIES.len()];
    for e in presets() {
        counts[e.cat] += 1;
    }
    for (c, n) in counts.iter().enumerate() {
        println!("tessera category {:<18} {n}", CATEGORIES[c]);
        assert!(*n >= 6, "{} has only {n}", CATEGORIES[c]);
    }
    let mut names: Vec<String> = presets().iter().map(|e| e.name.to_ascii_lowercase()).collect();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), presets().len(), "names are unique");
}

#[test]
fn a_played_note_has_the_right_pitch() {
    let mut a = app();
    a.do_edit(C_INIT, 1);
    let mut p = a.audio_processor().unwrap();
    a.tick(&key(69, 100));
    render(&mut p, 20);
    let f = hz(&render(&mut p, 40));
    assert!((f - 440.0).abs() < 8.0, "A4 = {f}");
}

#[test]
fn midi_velocity_scales_the_level_and_release_ends_the_sound() {
    let mut a = app();
    a.do_edit(C_INIT, 1);
    let mut p = a.audio_processor().unwrap();
    a.tick(&key(60, 30));
    render(&mut p, 10);
    let soft = rms(&render(&mut p, 10));
    a.tick(&Input::default());
    render(&mut p, 200);
    a.tick(&key(60, 127));
    render(&mut p, 10);
    let loud = rms(&render(&mut p, 10));
    assert!(loud > soft * 1.1, "velocity: {soft} vs {loud}");
    a.tick(&Input::default());
    let tail = render(&mut p, 300);
    assert!(rms(&tail[tail.len() - 4800..]) < loud * 0.05, "released note dies");
}

#[test]
fn a_matrix_route_changes_the_sound_from_the_app() {
    let lay = layout();
    let mut a = app();
    a.do_edit(C_INIT, 1);
    let mut p = a.audio_processor().unwrap();
    a.tick(&key(60, 100));
    render(&mut p, 10);
    let plain = render(&mut p, 10);
    let l = &lay.l;
    // velocity-independent check: send LFO 1 to pitch hard through slot 1
    let src = lay.specs[lay.id(0, l.slot[0][0])].steps();
    assert!(src > 4);
    a.set_id_norm(lay.id(0, l.slot[0][0]), 1.0 / (src - 1) as f32 * (S_LFO0 as f32));
    let dst = lay.specs[lay.id(0, l.slot[0][1])].steps();
    a.set_id_norm(lay.id(0, l.slot[0][1]), 1.0 / (dst - 1) as f32 * (D_PITCH as f32));
    a.set_id_norm(lay.id(0, l.slot[0][2]), 1.0);
    render(&mut p, 10);
    let moved = render(&mut p, 10);
    let d: f32 = plain.iter().zip(&moved).map(|(x, y)| (x - y).abs()).sum();
    assert!(d > 1.0, "a modulated patch differs ({d})");
}

#[test]
fn user_slots_store_and_recall_and_snapshot_round_trips() {
    let mut a = app();
    a.load_item(Item::Factory(5));
    let lay = layout();
    a.set_id_norm(lay.g.master, 0.33);
    a.user_slot = 3;
    a.store_user();
    assert_eq!(a.cur, Item::User(3));
    let snap = a.kit_snapshot();
    let mut b = app();
    b.kit_recall(&snap);
    for i in 0..a.p.vals.len() {
        assert!((a.p.get(i) - b.p.get(i)).abs() < 1e-5, "value {i}");
    }
    let saved = a.instance_params();
    let mut c = app();
    c.restore_params(&saved);
    for i in 0..a.p.vals.len() {
        assert!((a.p.get(i) - c.p.get(i)).abs() < 1e-4, "restored {i}");
    }
    a.load_item(Item::Factory(0));
    a.load_item(Item::User(3));
    assert!((a.p.get(lay.g.master) - 0.33).abs() < 0.02);
}

#[test]
fn navigation_keeps_the_dial_bank_the_same_shape() {
    let mut a = app();
    let n = a.kit_control_count();
    for page in 0..PAGES {
        a.page = page;
        for unit in 0..units_of(page) {
            a.unit = unit;
            for bank in 0..a.banks() {
                a.bank = bank;
                assert_eq!(a.kit_control_count(), n);
                for i in 0..n {
                    let _ = (a.kit_label(i), a.kit_value(i), a.kit_norm(i));
                }
            }
        }
    }
}

#[test]
fn every_control_survives_edits_resets_and_normalised_sets() {
    let mut a = app();
    for i in 0..a.kit_control_count() {
        for d in [1, -1, 5, -5] {
            a.kit_edit(i, d);
        }
        for v in [0.0, 0.3, 1.0] {
            a.kit_set_norm(i, v);
        }
        a.kit_reset(i);
        if let Some(n) = a.kit_norm(i) {
            assert!((0.0..=1.0).contains(&n), "{}: {n}", a.kit_label(i));
        }
    }
    let mut p = a.audio_processor().unwrap();
    let _ = render(&mut p, 4);
}

#[test]
fn favourites_categories_and_search_filter_the_list() {
    let mut a = app();
    let all = a.visible().len();
    assert_eq!(all, presets().len());
    a.cat = 1;
    a.keep_visible();
    let some = a.visible().len();
    assert!(some > 0 && some < all);
    a.cat = 0;
    a.letter = 1;
    let b: Vec<_> = a.visible();
    assert!(b.iter().all(|&i| a.item_name(i).to_ascii_uppercase().starts_with('A')));
    a.letter = 0;
    a.load_item(Item::Factory(2));
    a.toggle_fav();
    a.cat = CATEGORIES.len() + 1;
    assert_eq!(a.visible(), vec![Item::Factory(2)]);
}

#[test]
fn it_registers_its_mod_inputs_and_output() {
    let m = Arc::new(ModBus::new());
    let bus = Arc::new(AudioBus::new());
    let _a = TesseraApp::new(Arc::new(AtomicF32::new(0.1)), Arc::new(AtomicF32::new(1.0)), Arc::clone(&m), bus, Arc::new(MixerBus::new()));
    assert!(m.names().iter().any(|n| n.contains("Tessera: Macro 1")));
}

#[test]
fn the_browser_pages_searches_remembers_and_survives_old_saves() {
    let mut a = app();
    let all = a.visible().len();
    // Jump moves ten programs at a time and wraps
    a.load_item(Item::Factory(0));
    a.do_edit(C_JUMP, 1);
    assert_eq!(a.cur, Item::Factory(10));
    a.do_edit(C_JUMP, -1);
    assert_eq!(a.cur, Item::Factory(0));
    a.do_edit(C_JUMP, -1);
    assert_eq!(a.cur, Item::Factory(all - 10));
    // every category chip lists only its own programs, and together they cover the bank
    let mut seen = 0;
    for c in 1..=CATEGORIES.len() {
        a.cat = c;
        let v = a.visible();
        assert!(v.iter().all(|&i| matches!(i, Item::Factory(f) if presets()[f].cat == c - 1)));
        seen += v.len();
    }
    assert_eq!(seen, all);
    // search narrows to names containing the word, and resets
    a.cat = 0;
    a.search = 1;
    let w = search_words()[0].clone();
    assert!(a.visible().iter().all(|&i| a.item_name(i).to_ascii_lowercase().split_whitespace().any(|x| x == w)));
    assert!(a.visible().len() >= 3);
    a.kit_reset(C_SEARCH);
    assert_eq!(a.visible().len(), all);
    // recent: loads are remembered newest first and the Recent chip lists them
    a.load_item(Item::Factory(40));
    a.load_item(Item::Factory(41));
    assert_eq!(a.disk.recent[..2], [41, 40]);
    a.cat = CATEGORIES.len() + 3;
    assert!(a.visible().contains(&Item::Factory(40)));
    a.do_edit(C_RECENT, 1);
    assert_eq!(a.cur, Item::Factory(40));
    assert_eq!(a.disk.recent[0], 41, "stepping through Recent does not reorder it");
    // an older save without the new fields still loads, and old program numbers still point at the same programs
    let old: Disk = serde_json::from_str("{\"fav\":[3],\"user\":[null]}").unwrap();
    assert_eq!(old.fav, vec![3]);
    assert!(old.recent.is_empty() && old.last.is_none());
    assert_eq!(presets()[0].name, presets::LEGACY[0].name);
}

#[test]
fn programs_saved_before_the_trim_control_existed_still_load_at_zero_trim() {
    // an old user slot is a sparse (index, value) list that never mentions the last parameter
    let lay = layout();
    let mut a = app();
    a.disk.user = vec![Some(vec![(lay.g.master, 0.5)])];
    a.load_item(Item::User(0));
    let mut patch = Patch::default();
    let mut ap = ArpP::default();
    let vals: Vec<f32> = a.p.vals.iter().map(|v| v.get()).collect();
    decode(&vals, lay, &mut patch, &mut ap);
    assert!(patch.trim.abs() < 1e-3, "trim {}", patch.trim);
    assert!((patch.master - 0.5).abs() < 1e-3);
    // and an old favourites / recent-less save file parses
    let old: Disk = serde_json::from_str(r#"{"fav":[1,2],"user":[null,[[3,0.25]]]}"#).unwrap();
    assert_eq!(old.fav, vec![1, 2]);
    assert!(old.recent.is_empty());
}
