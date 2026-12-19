//! The open set: apps, cables, pads, modulation, and saving and loading.
use rove_device::{
    catalog,
    worker::{Command, Options, Snapshot, Worker},
    BLOCK,
};
use std::path::PathBuf;

fn worker(name: &str) -> Worker {
    let store: PathBuf =
        std::env::temp_dir().join(format!("rove-space-test-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&store);
    let _ = std::fs::remove_dir_all(rove_device::sets::dir(&store));
    Worker::new(&Options {
        store,
        seed_from: Some(catalog::bundled_dir()),
        start_apps: vec![("rove_analog".into(), 1)],
    })
    .expect("worker")
}

fn peak(worker: &mut Worker, blocks: usize) -> f32 {
    let (mut l, mut r) = ([0.0f32; BLOCK], [0.0f32; BLOCK]);
    let mut peak = 0.0f32;
    for _ in 0..blocks {
        worker.render(&mut l, &mut r);
        for s in l.iter().chain(&r) {
            assert!(s.is_finite());
            peak = peak.max(s.abs());
        }
    }
    peak
}

fn ok(worker: &mut Worker, command: Command) -> Snapshot {
    worker.apply(command);
    let snap = worker.snapshot();
    assert!(snap.error.is_none(), "{:?}", snap.error);
    snap
}

fn add(worker: &mut Worker, id: &str) -> u64 {
    let snap = ok(
        worker,
        Command::Add {
            id: id.into(),
            release: 1,
        },
    );
    snap.modules
        .iter()
        .find(|m| m.selected)
        .expect("selected")
        .id
}

fn id_of(snap: &Snapshot, title: &str) -> u64 {
    snap.modules
        .iter()
        .find(|m| m.title == title)
        .unwrap_or_else(|| panic!("no {title}"))
        .id
}

#[test]
fn a_new_sound_takes_the_pads_and_layering_plays_both() {
    let mut w = worker("pads");
    let analog = id_of(&w.snapshot(), "Analog");
    let keys = add(&mut w, "rove_fm_keys");
    let snap = w.snapshot();
    let pads: Vec<u64> = snap
        .modules
        .iter()
        .filter(|m| m.pads)
        .map(|m| m.id)
        .collect();
    assert_eq!(pads, vec![keys], "the newest sound owns the pads");
    ok(
        &mut w,
        Command::Pads {
            id: analog,
            on: true,
        },
    );
    ok(
        &mut w,
        Command::NoteOn {
            key: 60,
            velocity: 110,
        },
    );
    let both = peak(&mut w, 40);
    ok(&mut w, Command::AllNotesOff);
    peak(&mut w, 400);
    ok(
        &mut w,
        Command::Pads {
            id: analog,
            on: false,
        },
    );
    ok(
        &mut w,
        Command::NoteOn {
            key: 60,
            velocity: 110,
        },
    );
    let one = peak(&mut w, 40);
    assert!(both > 0.0 && one > 0.0);
    assert!(
        both > one,
        "layered {both} should be louder than one sound {one}"
    );
}

#[test]
fn an_audio_cable_sends_a_sound_through_an_effect_and_back() {
    let mut w = worker("cable");
    let analog = id_of(&w.snapshot(), "Analog");
    let delay = add(&mut w, "stereo_delay");
    let snap = ok(
        &mut w,
        Command::Link {
            from: analog,
            to: delay,
            control: None,
            output: None,
        },
    );
    assert_eq!(snap.cables.len(), 1);
    assert_eq!(snap.cables[0].kind, "audio");
    // The effect never takes the pads, the synth keeps them.
    assert!(snap.modules.iter().any(|m| m.id == analog && m.pads));
    ok(
        &mut w,
        Command::NoteOn {
            key: 60,
            velocity: 110,
        },
    );
    assert!(peak(&mut w, 60) > 0.0, "heard through the delay");
    ok(
        &mut w,
        Command::UnlinkAudio {
            from: analog,
            to: delay,
        },
    );
    assert!(w.snapshot().cables.is_empty());
    assert!(peak(&mut w, 20) > 0.0, "heard directly again");
}

#[test]
fn removing_an_effect_drops_its_cables_and_the_sound_is_heard_directly() {
    let mut w = worker("remove");
    let analog = id_of(&w.snapshot(), "Analog");
    let delay = add(&mut w, "stereo_delay");
    ok(
        &mut w,
        Command::Link {
            from: analog,
            to: delay,
            control: None,
            output: None,
        },
    );
    let snap = ok(&mut w, Command::Remove(delay));
    assert!(snap.cables.is_empty());
    assert_eq!(snap.modules.len(), 1);
    ok(
        &mut w,
        Command::NoteOn {
            key: 60,
            velocity: 110,
        },
    );
    assert!(peak(&mut w, 20) > 0.0);
}

#[test]
fn a_modulator_cable_drives_a_control_of_another_app() {
    let mut w = worker("mod");
    let analog = id_of(&w.snapshot(), "Analog");
    let lfo = add(&mut w, "rove_dual_motion");
    let snap = w.snapshot();
    let module = snap.modules.iter().find(|m| m.id == lfo).expect("lfo");
    assert_eq!(module.kind, "modulator");
    let target = snap
        .modules
        .iter()
        .find(|m| m.id == analog)
        .and_then(|m| m.targets.first().cloned())
        .expect("Analog has a modulatable control");
    let snap = ok(
        &mut w,
        Command::Link {
            from: lfo,
            to: analog,
            control: Some(target.0.clone()),
            output: None,
        },
    );
    let cable = snap
        .cables
        .iter()
        .find(|c| c.kind == "mod")
        .expect("mod cable");
    assert_eq!((cable.from, cable.to), (lfo, analog));
    assert_eq!(cable.label, target.1);
    let snap = ok(
        &mut w,
        Command::Depth {
            to: analog,
            control: target.0.clone(),
            depth: -0.25,
        },
    );
    assert!((snap.cables[0].depth + 0.25).abs() < 1e-6);
    ok(
        &mut w,
        Command::NoteOn {
            key: 60,
            velocity: 110,
        },
    );
    assert!(peak(&mut w, 40) > 0.0);
    let snap = ok(
        &mut w,
        Command::UnlinkMod {
            to: analog,
            control: target.0,
        },
    );
    assert!(snap.cables.is_empty());
}

#[test]
fn a_saved_set_comes_back_with_its_apps_places_settings_and_cables() {
    let mut w = worker("save");
    let analog = id_of(&w.snapshot(), "Analog");
    let delay = add(&mut w, "stereo_delay");
    ok(
        &mut w,
        Command::Link {
            from: analog,
            to: delay,
            control: None,
            output: None,
        },
    );
    ok(
        &mut w,
        Command::Move {
            id: delay,
            x: 900.0,
            y: 260.0,
        },
    );
    ok(
        &mut w,
        Command::Macro {
            id: analog,
            index: 0,
            value: 0.9,
        },
    );
    let before = ok(&mut w, Command::SaveSet("Night Drive".into()));
    assert_eq!(before.sets, vec!["Night Drive".to_string()]);
    assert_eq!(before.set_name, "Night Drive");
    let empty = ok(&mut w, Command::NewSet);
    assert!(empty.modules.is_empty() && empty.cables.is_empty());
    let after = ok(&mut w, Command::LoadSet("Night Drive".into()));
    assert_eq!(after.modules.len(), 2);
    assert_eq!(after.cables.len(), 1);
    let d = after
        .modules
        .iter()
        .find(|m| m.title == "Stereo Delay")
        .expect("delay");
    assert_eq!((d.x, d.y), (900.0, 260.0));
    let a = after
        .modules
        .iter()
        .find(|m| m.title == "Analog")
        .expect("analog");
    assert!(
        (a.macros[0].normalized - 0.9).abs() < 0.01,
        "{}",
        a.macros[0].normalized
    );
    assert!(a.pads, "the pads come back to the synth, not the effect");
}

#[test]
fn a_set_file_that_is_not_a_set_is_refused() {
    assert!(rove_device::sets::decode("hello").is_err());
    assert!(rove_device::sets::decode("ROVE-SET 1\nmodule x").is_err());
}

#[test]
fn the_chains_view_follows_audio_cables_and_keeps_modulators_apart() {
    let mut w = worker("chains");
    let snap = w.snapshot();
    let analog = id_of(&snap, "Analog");
    let delay = ok(
        &mut w,
        Command::AddAfter {
            id: "stereo_delay".into(),
            release: 1,
            after: analog,
        },
    );
    let delay = id_of(&delay, "Stereo Delay");
    let fm = add(&mut w, "rove_fm_keys");
    let env = add(&mut w, "adsr");
    let snap = w.snapshot();
    assert_eq!(snap.chains, vec![vec![analog, delay], vec![fm]]);
    assert!(!snap.chains.iter().flatten().any(|id| *id == env));
    let kind = |id| {
        snap.modules
            .iter()
            .find(|m| m.id == id)
            .map(|m| m.kind.clone())
    };
    assert_eq!(kind(env).as_deref(), Some("modulator"));
    assert_eq!(kind(delay).as_deref(), Some("effect"));
}

#[test]
fn an_app_built_from_blocks_shows_the_patchs_macro_names_and_plays() {
    let mut w = worker("blocks");
    let id = add(&mut w, "rove_analog_blocks");
    let snap = w.snapshot();
    let module = snap.modules.iter().find(|m| m.id == id).expect("module");
    assert_eq!(module.title, "Analog Blocks");
    let labels: Vec<&str> = module.macros.iter().map(|m| m.label.as_str()).collect();
    assert_eq!(labels, ["Harmonics", "Timbre", "Morph", "Gain"]);
    w.apply(Command::NoteOn {
        key: 60,
        velocity: 110,
    });
    assert!(peak(&mut w, 40) > 0.01);
}

#[test]
fn the_catalog_sorts_apps_into_sounds_effects_and_modulators() {
    let snap = worker("kinds").snapshot();
    let kind = |id: &str| {
        snap.catalog
            .iter()
            .find(|t| t.id == id)
            .map(|t| t.kind.clone())
    };
    assert_eq!(kind("rove_analog").as_deref(), Some("synth"));
    assert_eq!(kind("stereo_delay").as_deref(), Some("effect"));
    assert_eq!(kind("adsr").as_deref(), Some("modulator"));
}

#[test]
fn the_catalog_lists_each_app_once_by_function_in_named_groups() {
    let snap = worker("groups").snapshot();
    let sounds: Vec<_> = snap.catalog.iter().filter(|t| t.kind == "synth").collect();
    assert!(snap.catalog.iter().all(|t| !t.title.starts_with("ROVE")));
    assert!(
        sounds.iter().all(|t| t.category != "Other"),
        "ungrouped sound"
    );
    let modal = sounds.iter().filter(|t| t.id == "rove_modal").count();
    assert_eq!(modal, 1, "only the newest release is listed");
    let group = |id: &str| {
        snap.catalog
            .iter()
            .find(|t| t.id == id)
            .map(|t| t.category.clone())
    };
    assert_eq!(group("rove_bass_drum").as_deref(), Some("Drums"));
    assert_eq!(group("classic_sub").as_deref(), Some("Block patches"));
    assert_eq!(group("stereo_delay").as_deref(), Some("Delay & Space"));
}

#[test]
fn every_bundled_app_says_what_it_is_for() {
    let snap = worker("about").snapshot();
    let missing: Vec<_> = snap
        .catalog
        .iter()
        .filter(|t| t.about.is_empty())
        .map(|t| t.id.clone())
        .collect();
    assert!(missing.is_empty(), "no description: {missing:?}");
}

#[test]
fn the_pads_take_the_colour_of_the_app_they_play_and_light_held_notes() {
    use rove_device::pads::{grid, DARK};
    let mut w = worker("pad-lights");
    let analog = grid(&w.snapshot(), 48);
    // Analog is orange: red leads, blue trails; the root C is brighter.
    let c = analog[12];
    assert_eq!(c.note, Some(48));
    assert!(c.rgb[0] > c.rgb[2] && !c.held);
    assert!(analog[12].rgb[0] > analog[13].rgb[0], "root pad stands out");

    w.apply(Command::NoteOn {
        key: 50,
        velocity: 100,
    });
    let lit = grid(&w.snapshot(), 48);
    assert!(lit[14].held, "D3 is the third pad on the bottom row");
    assert!(
        lit[14].rgb.iter().all(|v| *v > 150),
        "held pads flash bright"
    );
    w.apply(Command::NoteOff { key: 50 });
    assert!(!grid(&w.snapshot(), 48)[14].held);

    // Move the pads to a drum kit: each pad gets its own colour.
    let drums = add(&mut w, "rove_bass_drum");
    let snap = w.snapshot();
    assert!(snap
        .modules
        .iter()
        .find(|m| m.id == drums)
        .is_some_and(|m| m.pads));
    let kit = grid(&snap, 48);
    assert_ne!(kit[0].rgb, kit[1].rgb);
    assert_ne!(kit[0].rgb, analog[0].rgb);

    // Nothing on the pads: they go dark.
    ok(
        &mut w,
        Command::Pads {
            id: drums,
            on: false,
        },
    );
    assert!(grid(&w.snapshot(), 48).iter().all(|p| p.rgb == DARK));
}
