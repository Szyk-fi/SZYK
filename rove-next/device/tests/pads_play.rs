//! What the pads play: the app you open alone, or clips in the studio
//! (a 4x4 window on the clip grid), and when clip commands land.
use rove_device::{
    catalog,
    messages::LaunchPads,
    studio::Clock,
    worker::{Command, Options, Snapshot, Worker},
    BLOCK,
};
use std::path::PathBuf;

fn worker(name: &str, apps: &[&str]) -> Worker {
    let store: PathBuf =
        std::env::temp_dir().join(format!("rove-pads-test-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&store);
    let _ = std::fs::remove_dir_all(rove_device::sets::dir(&store));
    Worker::new(&Options {
        store,
        seed_from: Some(catalog::bundled_dir()),
        start_apps: apps.iter().map(|a| ((*a).to_string(), 1)).collect(),
    })
    .expect("worker")
}

fn ok(worker: &mut Worker, command: Command) -> Snapshot {
    worker.apply(command);
    let snap = worker.snapshot();
    assert!(snap.error.is_none(), "{:?}", snap.error);
    snap
}

fn sounds(snap: &Snapshot) -> Vec<u64> {
    snap.modules
        .iter()
        .filter(|m| m.kind == "sound")
        .map(|m| m.id)
        .collect()
}

fn players(snap: &Snapshot) -> Vec<u64> {
    snap.modules
        .iter()
        .filter(|m| m.pads)
        .map(|m| m.id)
        .collect()
}

#[test]
fn playing_an_app_gives_it_the_pads_alone() {
    let mut w = worker("only", &["rove_analog", "rove_analog"]);
    let snap = w.snapshot();
    let ids = sounds(&snap);
    assert_eq!(ids.len(), 2);
    for &id in &ids {
        let snap = ok(&mut w, Command::PlayPads(id));
        assert_eq!(players(&snap), [id], "the pads play {id} and nothing else");
    }
    // A note held when the pads move is let go on the old instrument.
    ok(
        &mut w,
        Command::NoteOn {
            key: 60,
            velocity: 100,
        },
    );
    let snap = ok(&mut w, Command::PlayPads(ids[0]));
    assert!(snap.held.is_empty(), "{:?}", snap.held);
}

#[test]
fn launch_pads_start_the_clip_under_them() {
    let mut w = worker("launch", &["rove_analog"]);
    let source = sounds(&w.snapshot())[0];
    let base = 48;
    // The window's top-left is clip 5 (index 4) of the first instrument.
    ok(
        &mut w,
        Command::LaunchPads(Some(LaunchPads {
            base,
            row: 0,
            clip: 4,
        })),
    );
    // Pads are laid out from the bottom-left: the top-left pad is base + 12;
    // the one to its right starts the next clip.
    let snap = ok(
        &mut w,
        Command::NoteOn {
            key: 61,
            velocity: 100,
        },
    );
    let row = snap
        .studio
        .rows
        .iter()
        .find(|r| r.source == source)
        .expect("row");
    assert!(row.recorder.is_some(), "a recorder was added");
    let waiting: Vec<usize> = (0..row.clips.len())
        .filter(|&c| row.clips[c].queued || row.clips[c].status >= 3.0)
        .collect();
    assert_eq!(waiting, [5]);
    // While pads launch clips they play no notes, and the pad lights.
    assert!(snap.launch_pads.is_some());
    // Back to playing: the pads play notes again.
    let snap = ok(&mut w, Command::LaunchPads(None));
    assert!(snap.launch_pads.is_none());
}

#[test]
fn clip_commands_land_on_the_bar_the_beat_or_at_once() {
    let mut clock = Clock::default();
    let (mut l, mut r) = ([0.0f32; BLOCK], [0.0f32; BLOCK]);
    for _ in 0..100 {
        clock.advance(&mut l, &mut r);
    }
    let bar = clock.bar_frames();
    let beat = bar / 4;
    clock.launch = 0;
    let to_bar = clock.to_launch();
    assert_eq!((clock.frame() + to_bar) % bar, 0);
    clock.launch = 1;
    let to_beat = clock.to_launch();
    assert!(to_beat < beat && (clock.frame() + to_beat) % beat == 0);
    clock.launch = 2;
    assert_eq!(clock.to_launch(), 0);
    let mut w = worker("when", &["rove_analog"]);
    w.apply(Command::Launch(3));
    assert!(w.snapshot().error.is_some());
    let snap = ok(&mut w, Command::Launch(1));
    assert_eq!(snap.studio.launch, 1);
}
