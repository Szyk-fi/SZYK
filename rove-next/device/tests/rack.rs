//! The Rack: slots, macros, effects in series, engine swaps and layering.
use rove_device::{
    catalog,
    worker::{Command, Options, Snapshot, Worker},
    BLOCK,
};
use std::path::PathBuf;

fn worker(name: &str) -> Worker {
    let store: PathBuf =
        std::env::temp_dir().join(format!("rove-rack-test-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&store);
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
        peak = l.iter().chain(&r).fold(peak, |p, s| p.max(s.abs()));
    }
    peak
}

fn ok(worker: &mut Worker, command: Command) -> Snapshot {
    worker.apply(command);
    let snap = worker.snapshot();
    assert!(snap.error.is_none(), "{:?}", snap.error);
    snap
}

fn add(worker: &mut Worker, id: &str) -> Snapshot {
    ok(
        worker,
        Command::AddSlot {
            id: id.into(),
            release: 1,
        },
    )
}

#[test]
fn the_catalog_sorts_cartridges_into_sounds_and_effects() {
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
fn a_macro_on_the_rack_moves_that_slots_control_not_the_selected_one() {
    let mut w = worker("macro");
    add(&mut w, "rove_fm_keys");
    let before = w.snapshot().slots[0].macros[0].normalized;
    let target = if before > 0.5 { 0.1 } else { 0.9 };
    let snap = ok(
        &mut w,
        Command::Macro {
            slot: 0,
            index: 0,
            value: target,
        },
    );
    assert!(snap.slots[1].selected);
    assert!((snap.slots[0].macros[0].normalized - target).abs() < 0.02);
}

#[test]
fn an_effect_sits_in_series_and_removing_it_restores_the_dry_path() {
    let mut w = worker("insert");
    let snap = ok(
        &mut w,
        Command::AddInsert {
            slot: 0,
            id: "stereo_delay".into(),
            release: 1,
        },
    );
    assert_eq!(snap.slots[0].inserts.len(), 1);
    assert_eq!(snap.slots[0].inserts[0].title, "Stereo Delay");
    // The app screen stays on the slot's source, not the new effect.
    assert_eq!(snap.app.as_ref().map(|a| a.title.as_str()), Some("Analog"));
    w.apply(Command::NoteOn {
        key: 60,
        velocity: 110,
    });
    assert!(peak(&mut w, 40) > 0.01, "the synth plays through the delay");
    // Muting the slot mutes the end of its chain, so nothing leaks around it.
    ok(
        &mut w,
        Command::SlotMix {
            slot: 0,
            level: 1.0,
            mute: true,
        },
    );
    peak(&mut w, 4);
    assert!(peak(&mut w, 20) < 1e-4, "a muted slot is silent");
    ok(
        &mut w,
        Command::SlotMix {
            slot: 0,
            level: 1.0,
            mute: false,
        },
    );
    let snap = ok(
        &mut w,
        Command::RemoveInsert {
            slot: 0,
            position: 0,
        },
    );
    assert!(snap.slots[0].inserts.is_empty());
    assert!(peak(&mut w, 40) > 0.01, "dry path is back");
}

#[test]
fn a_sound_is_refused_as_an_effect_and_the_rack_stays_as_it_was() {
    let mut w = worker("refuse");
    w.apply(Command::AddInsert {
        slot: 0,
        id: "rove_fm_keys".into(),
        release: 1,
    });
    let snap = w.snapshot();
    assert!(snap.error.is_some());
    assert!(snap.slots[0].inserts.is_empty());
    assert_eq!(snap.slots.len(), 1);
}

#[test]
fn changing_the_engine_keeps_the_slots_effects_and_mix() {
    let mut w = worker("swap");
    ok(
        &mut w,
        Command::AddInsert {
            slot: 0,
            id: "stereo_reverb".into(),
            release: 1,
        },
    );
    ok(
        &mut w,
        Command::SlotMix {
            slot: 0,
            level: 0.7,
            mute: false,
        },
    );
    let snap = ok(
        &mut w,
        Command::Swap {
            slot: 0,
            id: "rove_fm_keys".into(),
            release: 1,
        },
    );
    let slot = &snap.slots[0];
    assert_ne!(slot.title, "Analog");
    assert_eq!(slot.inserts.len(), 1);
    assert!((slot.level - 0.7).abs() < 1e-6);
    w.apply(Command::NoteOn {
        key: 60,
        velocity: 110,
    });
    assert!(
        peak(&mut w, 40) > 0.01,
        "the new engine plays through the reverb"
    );
}

#[test]
fn linked_slots_play_together_from_the_pads() {
    let mut w = worker("link");
    add(&mut w, "rove_fm_keys");
    // Only the selected slot (the new one) plays: mute it and hear nothing.
    ok(
        &mut w,
        Command::SlotMix {
            slot: 1,
            level: 1.0,
            mute: true,
        },
    );
    w.apply(Command::NoteOn {
        key: 62,
        velocity: 110,
    });
    assert!(peak(&mut w, 40) < 1e-4, "unlinked slot 1 stays quiet");
    w.apply(Command::NoteOff { key: 62 });
    peak(&mut w, 750);
    // Link slot 1 and the same pad now plays it under the selected slot.
    ok(
        &mut w,
        Command::Link {
            slot: 0,
            linked: true,
        },
    );
    w.apply(Command::NoteOn {
        key: 62,
        velocity: 110,
    });
    let held = peak(&mut w, 40);
    assert!(held > 0.01, "linked slot plays along");
    w.apply(Command::NoteOff { key: 62 });
    peak(&mut w, 750);
    assert!(peak(&mut w, 20) < held * 0.05, "both slots get the release");
}

#[test]
fn removing_a_slot_releases_its_notes_and_keeps_a_selection() {
    let mut w = worker("remove");
    add(&mut w, "rove_fm_keys");
    w.apply(Command::NoteOn {
        key: 60,
        velocity: 100,
    });
    let snap = ok(&mut w, Command::RemoveSlot(1));
    assert_eq!(snap.slots.len(), 1);
    assert!(snap.slots[0].selected);
    assert_eq!(snap.app.map(|a| a.title), Some("Analog".into()));
    let snap = ok(&mut w, Command::RemoveSlot(0));
    assert!(snap.slots.is_empty() && snap.app.is_none());
}

#[test]
fn the_rack_holds_eight_slots() {
    let mut w = worker("full");
    for _ in 1..rove_device::rack::SLOTS {
        add(&mut w, "rove_analog");
    }
    w.apply(Command::AddSlot {
        id: "rove_analog".into(),
        release: 1,
    });
    let snap = w.snapshot();
    assert_eq!(snap.slots.len(), rove_device::rack::SLOTS);
    assert!(snap.error.is_some());
}

#[test]
fn a_slot_built_from_blocks_plays_and_shows_the_patchs_macro_names() {
    let mut w = worker("blocks");
    let snap = add(&mut w, "rove_analog_blocks");
    let slot = &snap.slots[1];
    assert_eq!(slot.title, "Analog Blocks");
    let labels: Vec<&str> = slot.macros.iter().map(|m| m.label.as_str()).collect();
    assert_eq!(labels, ["Harmonics", "Timbre", "Morph", "Gain"]);
    w.apply(Command::NoteOn {
        key: 60,
        velocity: 110,
    });
    assert!(peak(&mut w, 40) > 0.01);
}

#[test]
fn the_picker_lists_each_sound_once_by_function_in_named_groups() {
    let snap = worker("groups").snapshot();
    let sounds: Vec<_> = snap.catalog.iter().filter(|t| t.kind == "synth").collect();
    assert!(sounds.iter().all(|t| !t.title.starts_with("ROVE")));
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
    let ranks: Vec<_> = sounds
        .iter()
        .map(|t| {
            rove_device::category::groups("synth")
                .iter()
                .position(|g| *g == t.category)
        })
        .collect();
    assert!(ranks.windows(2).all(|w| w[0] <= w[1]), "grouped in order");
}

#[test]
fn every_bundled_cartridge_says_what_it_is_for() {
    let snap = worker("about").snapshot();
    let missing: Vec<_> = snap
        .catalog
        .iter()
        .filter(|t| t.about.is_empty())
        .map(|t| t.id.clone())
        .collect();
    assert!(missing.is_empty(), "no description: {missing:?}");
}
