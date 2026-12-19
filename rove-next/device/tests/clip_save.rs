//! Clips are saved with the set and come back stopped, ready to launch.
use rove_device::{
    catalog,
    studio::ClipAction,
    worker::{Command, Options, Snapshot, Worker},
    BLOCK,
};
use std::path::PathBuf;

const BAR_BLOCKS: usize = 96_000 / BLOCK;

fn ok(worker: &mut Worker, command: Command) -> Snapshot {
    worker.apply(command);
    let snap = worker.snapshot();
    assert!(snap.error.is_none(), "{:?}", snap.error);
    snap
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

#[test]
fn a_recorded_clip_is_saved_with_the_set_and_plays_after_loading() {
    let store: PathBuf = std::env::temp_dir().join(format!("rove-clipsave-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&store);
    let _ = std::fs::remove_dir_all(rove_device::sets::dir(&store));
    let mut w = Worker::new(&Options {
        store: store.clone(),
        seed_from: Some(catalog::bundled_dir()),
        start_apps: vec![("rove_analog".into(), 1)],
    })
    .expect("worker");
    let source = w.snapshot().modules[0].id;
    ok(&mut w, Command::Bars(1));
    ok(&mut w, Command::Launch(2));
    ok(
        &mut w,
        Command::NoteOn {
            key: 48,
            velocity: 120,
        },
    );
    let press = Command::Clip {
        source,
        clip: 2,
        action: ClipAction::Press,
    };
    ok(&mut w, press);
    peak(&mut w, BAR_BLOCKS + 4);
    ok(&mut w, Command::NoteOff { key: 48 });
    ok(&mut w, Command::SaveSet("Clip test".into()));
    let folder = rove_device::clip_audio::folder(&store, "Clip test");
    let files: Vec<_> = std::fs::read_dir(&folder).expect("clips folder").collect();
    assert_eq!(files.len(), 1, "one clip saved");

    // A fresh worker on the same store loads it back.
    let mut w = Worker::new(&Options {
        store: store.clone(),
        seed_from: None,
        start_apps: Vec::new(),
    })
    .expect("worker");
    let snap = ok(&mut w, Command::LoadSet("Clip test".into()));
    let row = &snap.studio.rows[0];
    assert!(row.recorder.is_some());
    assert_eq!(row.clips[2].status, 1.0, "stopped, holding audio");
    assert!(snap.studio.tempo_locked, "the loaded clip locks the tempo");
    // Mute the instrument: only the clip can make sound.
    let source = row.source;
    let level = snap
        .modules
        .iter()
        .find(|m| m.id == source)
        .expect("synth")
        .level;
    ok(
        &mut w,
        Command::Mix {
            id: source,
            level,
            mute: true,
            solo: false,
        },
    );
    assert!(peak(&mut w, 20) < 1e-4);
    ok(&mut w, Command::Launch(2));
    ok(
        &mut w,
        Command::Clip {
            source,
            clip: 2,
            action: ClipAction::Press,
        },
    );
    assert!(peak(&mut w, BAR_BLOCKS) > 0.01, "the saved clip plays");
}
