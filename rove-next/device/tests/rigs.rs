//! Rigs: named groups of apps on Home, any number of them, each a chain or a
//! patch, with mute and solo for the whole rig and for every app in it.
use rove_device::{
    catalog,
    worker::{Command, Options, Snapshot, Worker},
    BLOCK,
};
use std::path::PathBuf;

fn worker(name: &str) -> Worker {
    let store: PathBuf =
        std::env::temp_dir().join(format!("rove-rigs-test-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&store);
    let _ = std::fs::remove_dir_all(rove_device::sets::dir(&store));
    Worker::new(&Options {
        store,
        seed_from: Some(catalog::bundled_dir()),
        start_apps: vec![("rove_analog".into(), 1)],
    })
    .expect("worker")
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

fn peak(worker: &mut Worker, blocks: usize) -> f32 {
    let (mut l, mut r) = ([0.0f32; BLOCK], [0.0f32; BLOCK]);
    let mut peak = 0.0f32;
    for _ in 0..blocks {
        worker.render(&mut l, &mut r);
        peak = l.iter().chain(&r).fold(peak, |p, s| p.max(s.abs()));
    }
    peak
}

fn rig_named<'a>(snap: &'a Snapshot, name: &str) -> &'a rove_device::messages::RigView {
    snap.rigs.iter().find(|r| r.name == name).expect(name)
}

#[test]
fn an_app_opened_on_its_own_gets_a_rig_of_its_own() {
    let mut w = worker("alone");
    let snap = w.snapshot();
    assert_eq!(snap.rigs.len(), 1);
    let analog = &snap.rigs[0];
    assert!(analog.single, "a lone app is its own one-app rig");
    assert_eq!(analog.name, "Analog");
    let snap = ok(
        &mut w,
        Command::AddAlone {
            id: "rove_fm_keys".into(),
            release: 1,
        },
    );
    assert_eq!(snap.rigs.len(), 2);
    assert!(snap.rigs.iter().all(|r| r.single && r.apps.len() == 1));
    assert_eq!(
        snap.current_rig, None,
        "opening an app alone stays out of any rig"
    );
}

#[test]
fn apps_added_inside_a_rig_join_it_and_there_is_no_limit_on_rigs() {
    let mut w = worker("many");
    let snap = ok(
        &mut w,
        Command::NewRig {
            name: "Bass Lab".into(),
            patch: false,
        },
    );
    let bass = rig_named(&snap, "Bass Lab").id;
    assert_eq!(snap.current_rig, Some(bass), "a new rig opens");
    let keys = add(&mut w, "rove_fm_keys");
    let delay = add(&mut w, "stereo_delay");
    let snap = w.snapshot();
    assert_eq!(rig_named(&snap, "Bass Lab").apps, vec![keys, delay]);
    ok(&mut w, Command::EnterRig(None));
    for n in 0..40 {
        ok(
            &mut w,
            Command::NewRig {
                name: format!("Rig {n}"),
                patch: n % 2 == 0,
            },
        );
    }
    let snap = ok(&mut w, Command::EnterRig(None));
    assert_eq!(snap.rigs.len(), 42, "Analog, Bass Lab and 40 more");
    assert!(rig_named(&snap, "Rig 0").patch && !rig_named(&snap, "Rig 1").patch);
    let snap = ok(
        &mut w,
        Command::EditRig {
            rig: bass,
            name: Some("Low End".into()),
            patch: Some(true),
        },
    );
    assert!(
        rig_named(&snap, "Low End").patch,
        "a chain rig can turn into a patch"
    );
    let snap = ok(&mut w, Command::RemoveRig(bass));
    assert!(snap.modules.iter().all(|m| m.id != keys && m.id != delay));
    assert_eq!(snap.rigs.len(), 41);
}

#[test]
fn solo_on_one_app_silences_the_rest_and_rig_mute_mutes_all_of_it() {
    let mut w = worker("solo");
    let snap = w.snapshot();
    let analog = snap.modules[0].id;
    let keys = add(&mut w, "rove_fm_keys");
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
    assert!(both > 0.0);
    ok(
        &mut w,
        Command::Mix {
            id: keys,
            level: 1.0,
            mute: false,
            solo: true,
        },
    );
    // Keys holds the note too, so soloing it must not go silent; soloing a
    // sound that is not playing must.
    let keys_only = peak(&mut w, 40);
    assert!(keys_only > 0.0 && keys_only < both, "{keys_only} vs {both}");
    ok(
        &mut w,
        Command::Pads {
            id: keys,
            on: false,
        },
    );
    ok(&mut w, Command::AllNotesOff);
    peak(&mut w, 400);
    ok(
        &mut w,
        Command::NoteOn {
            key: 60,
            velocity: 110,
        },
    );
    assert!(
        peak(&mut w, 40) < 1e-4,
        "only the soloed app, which is silent, is heard"
    );
    let snap = ok(
        &mut w,
        Command::Mix {
            id: keys,
            level: 1.0,
            mute: false,
            solo: false,
        },
    );
    assert!(peak(&mut w, 40) > 0.0);
    let rig = snap
        .rigs
        .iter()
        .find(|r| r.apps.contains(&analog))
        .expect("rig")
        .id;
    let snap = ok(
        &mut w,
        Command::MixRig {
            rig,
            mute: true,
            solo: false,
        },
    );
    assert!(snap.rigs.iter().find(|r| r.id == rig).expect("rig").mute);
    assert!(peak(&mut w, 400) < 1e-4);
}

#[test]
fn a_saved_set_brings_its_rigs_back() {
    let mut w = worker("save");
    ok(
        &mut w,
        Command::NewRig {
            name: "Ambient".into(),
            patch: true,
        },
    );
    let clouds = add(&mut w, "stereo_delay");
    ok(
        &mut w,
        Command::Mix {
            id: clouds,
            level: 0.8,
            mute: false,
            solo: true,
        },
    );
    ok(&mut w, Command::EnterRig(None));
    ok(&mut w, Command::SaveSet("Rigs".into()));
    ok(&mut w, Command::NewSet);
    let snap = ok(&mut w, Command::LoadSet("Rigs".into()));
    let ambient = rig_named(&snap, "Ambient");
    assert!(ambient.patch && !ambient.single);
    assert_eq!(ambient.apps.len(), 1);
    let delay = snap
        .modules
        .iter()
        .find(|m| m.title == "Stereo Delay")
        .expect("delay");
    assert!(delay.solo);
    assert_eq!(delay.rig, ambient.id);
    assert!(rig_named(&snap, "Analog").single);
    assert_eq!(snap.current_rig, None);
}
