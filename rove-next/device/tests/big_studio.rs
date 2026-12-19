//! What the studio window relies on: the app view stays on the track you
//! picked while clips record, and the instrument list holds instruments.
use rove_device::{
    catalog,
    studio::ClipAction,
    worker::{Command, Options, Snapshot, Worker},
};
use std::path::PathBuf;

fn worker(name: &str) -> Worker {
    let store: PathBuf =
        std::env::temp_dir().join(format!("rove-big-test-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&store);
    let _ = std::fs::remove_dir_all(rove_device::sets::dir(&store));
    Worker::new(&Options {
        store,
        seed_from: Some(catalog::bundled_dir()),
        start_apps: vec![("rove_analog".into(), 1), ("rove_fold".into(), 1)],
    })
    .expect("worker")
}

fn ok(worker: &mut Worker, command: Command) -> Snapshot {
    worker.apply(command);
    let snap = worker.snapshot();
    assert!(snap.error.is_none(), "{:?}", snap.error);
    snap
}

#[test]
fn recording_a_clip_keeps_the_controls_on_the_track_you_picked() {
    let mut w = worker("view");
    let analog = w.snapshot().modules[0].id;
    let snap = ok(&mut w, Command::Select(analog));
    assert_eq!(snap.app.map(|a| a.title).as_deref(), Some("Analog"));
    let snap = ok(
        &mut w,
        Command::Clip {
            source: analog,
            clip: 0,
            action: ClipAction::Press,
        },
    );
    assert!(
        snap.modules.iter().any(|m| m.app == "clips"),
        "a recorder was added"
    );
    assert_eq!(snap.app.map(|a| a.title).as_deref(), Some("Analog"));
}

#[test]
fn an_engine_that_takes_audio_and_no_notes_is_listed_as_an_effect() {
    let w = worker("kinds");
    let mut w = w;
    let snap = w.snapshot();
    let ladder = snap
        .catalog
        .iter()
        .find(|t| t.id == "rove_ladder_lab")
        .expect("ladder lab");
    assert_eq!(ladder.kind, "effect");
    // Every app listed as a synth really lands as an instrument.
    let synths: Vec<_> = snap
        .catalog
        .iter()
        .filter(|t| t.kind == "synth")
        .take(6)
        .cloned()
        .collect();
    for t in synths {
        let snap = ok(
            &mut w,
            Command::AddAlone {
                id: t.id.clone(),
                release: t.release,
            },
        );
        let added = snap
            .modules
            .iter()
            .rev()
            .find(|m| m.title == t.title)
            .expect("added");
        assert_eq!(added.kind, "sound", "{}", t.title);
    }
}
