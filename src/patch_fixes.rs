//! Regression tests for the patch-model fixes: dormant cables for missing apps, freed audio sources,
//! Warps' two inputs, Pads fan-out, two writers on one dial, and the saved settings of installed apps.

use crate::audio_bus::{cycle_live, AudioBus, NO_SOURCE};
use crate::modbus::{CableOut, ModBus};
use crate::note_bus::NoteFan;
use crate::patch::{Link, Patch};
use crate::patch_stress::Rig;

#[test]
fn cables_of_a_missing_app_wait_are_saved_and_come_back() {
    let mut rig = Rig::new(Some(&["plaits", "marbles"]));
    let mut p = Patch::new("Ghosts");
    for a in ["Plaits", "Marbles", "Ghost App"] { p.add(a); }
    p.links = vec![
        Link::Mod { source: "Ghost App: Out".into(), target: "Plaits: Harmonics".into(), depth: 0.5, lane: 0, invert: false },
        Link::Audio { from: "Plaits".into(), to: "Ghost App".into(), port: 0, out: 0 },
    ];
    let problems = p.apply(&mut rig.apps, &rig.roles, &rig.w);
    assert!(problems.iter().any(|s| s.contains("Ghost App") && s.contains("not installed")), "{problems:?}");
    assert_eq!(p.missing_apps(&rig.apps, &rig.w), vec!["Ghost App".to_string()]);
    assert_eq!(p.links.len(), 2, "dormant cables are kept");
    let mut q: Patch = serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
    q.sanitize();
    assert_eq!(q.links.len(), 2, "and survive a save and load");
    assert!(q.boxes.iter().any(|b| b.app == "Ghost App"));
}

#[test]
fn a_freed_audio_source_is_none_and_its_slot_is_never_reused() {
    let bus = AudioBus::new();
    bus.declare("A", "A");
    bus.declare("B", "B");
    bus.declare("C", "C");
    assert_eq!(bus.release_owner("B", "B"), 1);
    assert!(!bus.is_live(1));
    assert_eq!(bus.source_name(1), "none");
    bus.declare("D", "D");
    assert!(!bus.is_live(1), "a new source must not take the freed slot");
    assert!(bus.is_live(3));
    assert_eq!(bus.cycle(0, 1), 2, "the picker steps over it");
}

#[test]
fn a_freed_mod_source_is_none_its_slot_is_never_reused_and_the_picker_skips_it() {
    let bus = ModBus::new();
    let a = bus.declare_source("A", "A: Out").unwrap();
    let b = bus.declare_source("B", "B: Out").unwrap();
    let c = bus.declare_source("C", "C: Out").unwrap();
    assert_eq!((a, b, c), (0, 1, 2));
    bus.set_source(b, 0.75);
    bus.release_owner("B");
    assert!(!bus.is_source_live(b));
    assert_eq!(bus.source_label(b), "");
    assert_eq!(bus.peek_source(b), 0.0, "a freed source reads flat");
    let d = bus.declare_source("D", "D: Out").unwrap();
    assert_eq!(d, 3, "a new source must not take the freed slot");
    // Even the last slot, which used to be dropped and handed out again.
    bus.release_owner("D");
    let e = bus.declare_source("E", "E: Out").unwrap();
    assert_eq!(e, 4, "a freed LAST slot is not reused either");
    assert_eq!(bus.source_len(), 5);
    assert_eq!(bus.cycle_source(0, 1), 2, "the picker steps over a freed slot");
    assert_eq!(bus.cycle_source(2, -1), 0);
    assert_eq!(bus.cycle_source(1, 1), 2, "a pick sitting on a freed slot steps off it");
    assert_eq!(bus.cycle_source(NO_SOURCE, -1), 4, "backwards from none reaches the last live source, not 3");
    assert_eq!(bus.cycle_source(4, 1), NO_SOURCE);
}

#[test]
fn cycling_skips_freed_slots() {
    let live = [true, false, true];
    assert_eq!(cycle_live(0, 1, &live), 2);
    assert_eq!(cycle_live(2, -1, &live), 0);
    assert_eq!(cycle_live(1, 1, &live), 2, "a pick sitting on a freed slot steps off it");
    assert_eq!(cycle_live(2, 1, &live), NO_SOURCE);
    assert_eq!(cycle_live(NO_SOURCE, 1, &live), 0);
    assert_eq!(cycle_live(0, 1, &[false, false]), NO_SOURCE);
}

#[test]
fn warps_has_two_cabled_audio_inputs_that_save_and_load() {
    let mut rig = Rig::new(Some(&["warps", "elements", "braids"]));
    let mut p = Patch::new("Two");
    for a in ["Warps", "Elements", "Braids"] { p.add(a); }
    crate::patch_stress::plug(&mut p, Link::Audio { from: "Elements".into(), to: "Warps".into(), port: 0, out: 0 }, &mut rig).unwrap();
    crate::patch_stress::plug(&mut p, Link::Audio { from: "Braids".into(), to: "Warps".into(), port: 1, out: 0 }, &mut rig).unwrap();
    assert_eq!(p.links.iter().filter(|l| matches!(l, Link::Audio { to, .. } if to == "Warps")).count(), 2);
    let q: Patch = serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
    assert!(q.links.contains(&Link::Audio { from: "Braids".into(), to: "Warps".into(), port: 1, out: 0 }));
    // A file from before ports existed has none and means port 0.
    let old: Link = serde_json::from_str(r#"{"kind":"audio","from":"Elements","to":"Warps"}"#).unwrap();
    assert!(matches!(old, Link::Audio { port: 0, .. }));
}

#[test]
fn the_factory_patches_cable_both_warps_inputs() {
    for (file, want) in [("drift-cathedral", (1usize, "Braids")), ("orchestra-shredder", (1, "Slicer"))] {
        let text = std::fs::read_to_string(format!("{}/assets/factory_patches/{file}.json", env!("CARGO_MANIFEST_DIR"))).unwrap();
        let p: Patch = serde_json::from_str(&text).unwrap();
        assert!(p.links.iter().any(|l| matches!(l, Link::Audio { from, to, port, .. } if to.starts_with("Warps") && *port == want.0 && from.starts_with(want.1))), "{file}");
    }
}

#[test]
fn a_pads_fan_holds_several_instruments_and_lets_go() {
    let fan = NoteFan::new();
    assert!(fan.add(3) && fan.add(5) && fan.add(3));
    assert_eq!(fan.slots().len(), 2);
    fan.remove(3);
    assert!(!fan.has(3) && fan.has(5));
    for k in 0..crate::note_bus::FAN_MAX { let _ = fan.add(10 + k); }
    assert!(!fan.add(99), "a full fan says so");
    fan.clear();
    assert!(fan.slots().is_empty());
}

/// A note really arrives: Pads cabled to two instruments (the first is the route the shell plays, the second the
/// fan the Pads audio path feeds): a held key reaches the fan instrument's inbox, its release lets go, and taking
/// the cable off silences it.
#[test]
fn a_note_held_on_the_pads_reaches_both_devices_through_the_fan() {
    let mut rig = Rig::new(Some(&["pads", "plaits", "braids"]));
    let mut p = Patch::new("Fan");
    for a in ["Pads", "Plaits", "Braids"] { p.add(a); }
    crate::patch_stress::plug(&mut p, Link::Notes { from: "Pads".into(), to: "Plaits".into() }, &mut rig).unwrap();
    crate::patch_stress::plug(&mut p, Link::Notes { from: "Pads".into(), to: "Braids".into() }, &mut rig).unwrap();
    let fan = rig.w.notes.fan_of(crate::apps::pads::NAME).expect("the Pads fan");
    let braids = rig.w.notes.instrument_index("Braids").unwrap();
    assert_eq!(fan.slots(), vec![braids], "Plaits is the route, Braids the fan");
    let at = rig.apps.iter().position(|(n, _)| n == "Pads").unwrap();
    rig.apps[at].1.on_enter();
    let mut proc = rig.apps[at].1.audio_processor().unwrap();
    let hold = |rig: &Rig, key: Option<usize>| { let mut i = crate::app::Input::default(); if let Some(k) = key { i.midi_keys.0[k] = 100; } rig.player.publish(&i); };
    let run = |proc: &mut Box<dyn crate::audio::AudioProcessor>| { let mut b = [0.0f32; 1024]; for _ in 0..8 { proc.process(&mut b, 2, 48_000.0); } };
    let seen = |rig: &Rig, slot: usize| rig.w.notes.inbox(slot).unwrap().any_held();
    hold(&rig, Some(64));
    run(&mut proc);
    assert!(seen(&rig, braids), "the fan instrument hears the held note");
    hold(&rig, None);
    run(&mut proc);
    assert!(!seen(&rig, braids), "and the release");
    // Taking the second cable off silences the fan; the route is untouched.
    hold(&rig, Some(64));
    run(&mut proc);
    assert!(seen(&rig, braids));
    let i = p.links.iter().position(|l| matches!(l, Link::Notes { to, .. } if to == "Braids")).unwrap();
    p.unlink(i, &mut rig.apps, &rig.w);
    run(&mut proc);
    assert!(!seen(&rig, braids), "unplugged: the note is let go");
    assert!(fan.slots().is_empty());
}

#[test]
fn two_writers_on_one_dial_add_and_let_go() {
    let bus = ModBus::new();
    bus.declare("T", "T: Dial");
    let (mut a, mut b) = (CableOut::default(), CableOut::default());
    a.write(&bus, 1, 0.25);
    b.write(&bus, 1, 0.5);
    let v = bus.get(0).unwrap();
    assert!((v.get() - 0.75).abs() < 1e-4, "{}", v.get());
    a.release();
    assert!((v.get() - 0.5).abs() < 1e-4, "{}", v.get());
    b.write(&bus, 0, 0.9);
    assert!(v.get().abs() < 1e-4);
}

#[test]
fn installed_boxes_keep_their_saved_settings() {
    let mut p = Patch::new("S");
    p.add("Marbles");
    p.boxes[0].params = vec![crate::app::Param { label: "Jitter".into(), value: "55%".into(), norm: Some(7.0) }];
    p.sanitize();
    assert_eq!(p.boxes[0].params.len(), 1);
    assert_eq!(p.boxes[0].params[0].norm, Some(1.0), "clamped, not dropped");
    let mut rig = Rig::new(Some(&["marbles"]));
    p.boxes[0].params[0].norm = Some(0.55);
    p.apply_params(&mut rig.apps);
    let m = &rig.apps.iter().find(|(n, _)| n == "Marbles").unwrap().1;
    let j = m.instance_params().into_iter().find(|p| p.label == "Jitter").and_then(|p| p.norm);
    assert!(j.is_some_and(|n| (n - 0.55).abs() < 0.02), "{j:?}");
}

#[test]
fn the_factory_patches_carry_the_books_settings_for_installed_apps() {
    let read = |f: &str| -> Patch { serde_json::from_str(&std::fs::read_to_string(format!("{}/assets/factory_patches/{f}.json", env!("CARGO_MANIFEST_DIR"))).unwrap()).unwrap() };
    let g = read("garden");
    let m = g.boxes.iter().find(|b| b.app == "Marbles").unwrap();
    assert!(m.params.iter().any(|p| p.label == "Jitter" && p.norm.is_some_and(|n| (n - 0.55).abs() < 0.02)));
    let b = read("beat-factory");
    let pam = b.boxes.iter().find(|b| b.app == "Pam's Workout").unwrap();
    assert!(pam.params.iter().any(|p| p.label == "Clock" && p.value.contains("128")), "{:?}", pam.params.iter().map(|p| &p.value).collect::<Vec<_>>());
}

#[test]
fn gate_and_trigger_ports_are_declared_in_the_manifests_not_guessed_from_names() {
    let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/apps"));
    let manifests = crate::manifest::discover(dir);
    let mut declared = 0;
    for m in &manifests {
        for (port, kind) in &m.port_kinds {
            assert!(kind == "gate" || kind == "trig" || kind == "scale", "{}: {port} is {kind}", m.id);
            if kind == "scale" { assert!(m.mod_inputs.contains(port), "{}: {port} is declared a scaling input but is not a mod input", m.id); }
            assert!(m.mod_inputs.contains(port) || m.mod_outputs.contains(port), "{}: {port} is declared a {kind} but is not a port of the app", m.id);
            declared += 1;
        }
        // The lint: a port whose name says gate / trigger / clock must be declared (a new app that forgets would
        // otherwise draw its gates as a curve).
        for (list, input) in [(&m.mod_inputs, true), (&m.mod_outputs, false)] {
            for port in list {
                let label = crate::modbus::split_name(port).1;
                if crate::patch_map::is_gate(label, input) {
                    assert!(m.port_kinds.contains_key(port), "{}: {port} looks like a gate or trigger but the manifest does not declare it", m.id);
                }
            }
        }
    }
    assert!(declared > 100, "{declared}");
    let book = crate::patch_map::port_book(&manifests);
    assert!(book["Marbles"].is_gate_port("Marbles: T1") && !book["Marbles"].is_gate_port("Marbles: X1"));
    assert!(book["Chance"].is_gate_port("Chance: A 1") && !book["Chance"].is_gate_port("Chance: Prob 1"));
    assert!(book["Scale Snap"].is_gate_port("Scale Snap: Changed") && !book["Scale Snap"].is_gate_port("Scale Snap: Out"));
    // A port that no manifest declares is a CV, whatever its name says.
    let mut bare = book["Marbles"].clone();
    bare.kinds.clear();
    assert!(!bare.is_gate_port("Marbles: T1"));
    // A copy declares the same ports under its own name.
    let base = manifests.iter().find(|m| m.id == "marbles").unwrap();
    let copy = crate::instances::derive(base, 2);
    assert!(crate::patch_map::ports_of(&copy).is_gate_port("Marbles 2: T1"));
}

/// Pam's swing is per channel: the Beat Factory patch carries 54% (swing 0.08) for the four drum lanes, and
/// opening the patch really sets them (and no other channel).
#[test]
fn pams_swing_is_saved_per_channel_and_applied() {
    let read = |f: &str| -> Patch { serde_json::from_str(&std::fs::read_to_string(format!("{}/assets/factory_patches/{f}.json", env!("CARGO_MANIFEST_DIR"))).unwrap()).unwrap() };
    let mut b = read("beat-factory");
    let pam = b.boxes.iter().find(|x| x.app == "Pam's Workout").unwrap();
    for c in 1..=4 {
        let p = pam.params.iter().find(|p| p.label == format!("Ch {c} Swing")).unwrap_or_else(|| panic!("Ch {c} Swing is not saved"));
        assert_eq!(p.value, "0.08");
    }
    assert!(pam.params.iter().all(|p| p.label != "Ch 5 Swing"));
    let mut rig = Rig::new(Some(&["pams"]));
    b.apply_params(&mut rig.apps);
    let a = &rig.apps.iter().find(|(n, _)| n == "Pam's Workout").unwrap().1;
    let swing = |c: usize| a.instance_params().into_iter().find(|p| p.label == format!("Ch {c} Swing")).unwrap().value;
    assert_eq!((swing(1).as_str(), swing(4).as_str(), swing(5).as_str()), ("0.08", "0.08", "0.00"));
    // 0.08 is a 54 : 46 swing: the first step of a pair is (1 + s) / 2 of it.
    assert!(((1.0f32 + 0.08) / 2.0 - 0.54).abs() < 1e-6);
}

/// A cable leaves a NAMED output: `Link::Audio.out` is its place in the app's `audio_outputs`. Old files have no
/// number (output 0), the number survives a save, each output has its own cables on the node page, and connecting
/// from an app with several outputs asks which one.
#[test]
fn an_audio_cable_leaves_a_specific_named_output() {
    let mut rig = Rig::new(Some(&["veils", "clouds"]));
    let mut p = Patch::new("Outs");
    for a in ["Veils", "Clouds"] { p.add(a); }
    // Output 2 ("Veils: Out 2") resolves to its own bus source, distinct from the main one.
    let main = crate::rig::audio_source(&rig.w.audio, &rig.roles, "Veils", 0);
    let two = crate::rig::audio_source(&rig.w.audio, &rig.roles, "Veils", 2);
    for a in rig.apps.iter_mut().filter(|(n, _)| n == "Veils") { a.1.on_enter(); a.1.on_exit(); }
    let (main, two) = (crate::rig::audio_source(&rig.w.audio, &rig.roles, "Veils", 0).or(main), crate::rig::audio_source(&rig.w.audio, &rig.roles, "Veils", 2).or(two));
    assert!(main.is_some() && two.is_some() && main != two, "{main:?} {two:?}");
    assert_eq!(rig.w.audio.names()[two.unwrap()], "Veils: Out 2");
    assert!(crate::rig::audio_source(&rig.w.audio, &rig.roles, "Veils", 9).is_none(), "an output the app does not have");
    assert!(crate::patch_stress::plug(&mut p, Link::Audio { from: "Veils".into(), to: "Clouds".into(), port: 0, out: 9 }, &mut rig).is_err(), "no such output");
    crate::patch_stress::plug(&mut p, Link::Audio { from: "Veils".into(), to: "Clouds".into(), port: 0, out: 2 }, &mut rig).unwrap();
    // It is saved with its number; a file without one means output 0; a number of 0 is not written.
    let json = serde_json::to_string(&p).unwrap();
    assert!(json.contains("\"out\":2"), "{json}");
    let q: Patch = serde_json::from_str(&json).unwrap();
    assert!(q.links.iter().any(|l| matches!(l, Link::Audio { out: 2, .. })));
    let old: Link = serde_json::from_str(r#"{"kind":"audio","from":"Veils","to":"Clouds"}"#).unwrap();
    assert!(matches!(old, Link::Audio { out: 0, port: 0, .. }));
    assert!(!serde_json::to_string(&old).unwrap().contains("out"));
    // The node page: the cable is on the "Out 2" line, not on the main AUDIO line.
    let book = crate::patch_map::port_book(&rig.roles.manifests);
    let rows = crate::patch_map::zoom_rows("Veils", &book["Veils"], &p);
    let line = |label: &str| rows.iter().find(|r| !r.input && r.kind == crate::patch_map::Kind::Audio && r.label.eq_ignore_ascii_case(label)).unwrap_or_else(|| panic!("no {label} line"));
    assert!(line("Out 2").linked && line("Out 2").value.contains("Clouds") && line("Out 2").port == 2);
    assert!(!line("AUDIO").linked, "the main output has no cable");
    // Connecting from a multi-output app asks which output; a single-output app does not.
    assert!(matches!(crate::patch_map::plan(&book, 0, "Veils", "Clouds"), Ok(crate::patch_map::Plan::AudioOuts { ref outs, .. }) if outs.len() == 5));
    assert!(!matches!(crate::patch_map::plan(&book, 0, "Clouds", "Veils"), Ok(crate::patch_map::Plan::AudioOuts { .. })), "a one-output app does not ask");
    // The destination's input lists one candidate per output of the source.
    let into = crate::patch_map::zoom_rows("Clouds", &book["Clouds"], &p);
    let row = into.iter().find(|r| r.input && r.kind == crate::patch_map::Kind::Audio).unwrap();
    let c = crate::patch_map::candidates("Clouds", row, &p, &book);
    assert_eq!(c.iter().filter(|(_, l)| matches!(l, Link::Audio { from, .. } if from == "Veils")).count(), 5);
}
