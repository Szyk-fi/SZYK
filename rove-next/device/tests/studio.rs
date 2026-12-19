//! The studio: clips recorded per instrument on the bar grid, scenes, the
//! tempo lock, and control moves written into looping lanes.
use rove_device::{
    catalog,
    studio::ClipAction,
    worker::{Command, Options, Snapshot, Worker},
    BLOCK,
};
use std::path::PathBuf;

const BAR_BLOCKS: usize = 96_000 / BLOCK;

fn worker(name: &str) -> Worker {
    let store: PathBuf =
        std::env::temp_dir().join(format!("rove-studio-test-{name}-{}", std::process::id()));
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

/// Render `blocks` blocks; the loudest sample.
fn peak(worker: &mut Worker, blocks: usize) -> f32 {
    let (mut l, mut r) = ([0.0f32; BLOCK], [0.0f32; BLOCK]);
    let mut peak = 0.0f32;
    for _ in 0..blocks {
        worker.render(&mut l, &mut r);
        peak = l.iter().chain(&r).fold(peak, |p, s| p.max(s.abs()));
    }
    peak
}

fn analog(snap: &Snapshot) -> u64 {
    snap.modules
        .iter()
        .find(|m| m.title == "Analog")
        .expect("analog")
        .id
}

#[test]
fn a_clip_records_one_bar_from_the_next_bar_line_and_plays_on_with_the_live_part_muted() {
    let mut w = worker("clip");
    let source = analog(&w.snapshot());
    ok(&mut w, Command::Bars(1));
    // Somewhere in the middle of a bar, as a player would press.
    peak(&mut w, 100);
    ok(
        &mut w,
        Command::NoteOn {
            key: 48,
            velocity: 120,
        },
    );
    let snap = ok(
        &mut w,
        Command::Clip {
            source,
            clip: 0,
            action: ClipAction::Press,
        },
    );
    let row = snap
        .studio
        .rows
        .iter()
        .find(|r| r.source == source)
        .expect("row");
    let recorder = row
        .recorder
        .expect("a recorder is put after the instrument");
    assert!(row.clips[0].queued, "the take waits for the bar line");
    assert!(
        snap.cables
            .iter()
            .any(|c| c.from == source && c.to == recorder),
        "it records what the instrument sends out"
    );
    // Up to the bar line nothing is recorded yet.
    peak(&mut w, BAR_BLOCKS - 100 - 1);
    assert_eq!(w.snapshot().studio.rows[0].clips[0].status, 0.0);
    peak(&mut w, 2);
    assert_eq!(
        w.snapshot().studio.rows[0].clips[0].status,
        3.0,
        "recording"
    );
    peak(&mut w, BAR_BLOCKS);
    let snap = w.snapshot();
    assert_eq!(
        snap.studio.rows[0].clips[0].status, 2.0,
        "playing after one bar"
    );
    assert!(snap.studio.tempo_locked);
    // Mute the live synth: the clip keeps playing.
    ok(&mut w, Command::AllNotesOff);
    ok(
        &mut w,
        Command::Mix {
            id: source,
            level: 1.0,
            mute: true,
            solo: false,
        },
    );
    peak(&mut w, 200);
    assert!(
        peak(&mut w, 200) > 0.01,
        "the loop is heard with the synth muted"
    );
    // Stop waits for the bar line too, then it is quiet.
    ok(
        &mut w,
        Command::Clip {
            source,
            clip: 0,
            action: ClipAction::Stop,
        },
    );
    peak(&mut w, BAR_BLOCKS + 1);
    assert!(peak(&mut w, 100) < 1e-4);
    assert_eq!(w.snapshot().studio.rows[0].clips[0].status, 1.0, "stopped");
}

#[test]
fn the_recorder_goes_after_the_instruments_effects_and_tempo_locks_while_clips_hold_audio() {
    let mut w = worker("chain");
    let source = analog(&w.snapshot());
    let snap = ok(
        &mut w,
        Command::AddAfter {
            id: "stereo_delay".into(),
            release: 1,
            after: source,
        },
    );
    let delay = snap
        .modules
        .iter()
        .find(|m| m.title == "Stereo Delay")
        .expect("delay")
        .id;
    // Before anything is recorded the tempo can move; after, it cannot.
    let snap = ok(&mut w, Command::Tempo(100.0));
    assert!((snap.studio.bpm - 100.0).abs() < 0.01);
    peak(&mut w, 10);
    let snap = ok(
        &mut w,
        Command::Clip {
            source,
            clip: 1,
            action: ClipAction::Press,
        },
    );
    let recorder = snap.studio.rows[0].recorder.expect("recorder");
    assert!(snap
        .cables
        .iter()
        .any(|c| c.from == delay && c.to == recorder));
    assert_eq!(
        snap.modules
            .iter()
            .find(|m| m.id == recorder)
            .map(|m| m.rig),
        snap.modules.iter().find(|m| m.id == source).map(|m| m.rig),
        "in the instrument's rig"
    );
    w.apply(Command::Tempo(140.0));
    assert!(
        w.snapshot().error.is_some(),
        "a queued take holds the tempo"
    );
    peak(&mut w, 2 * 115_200 / BLOCK + 2);
    w.apply(Command::Tempo(140.0));
    assert!(w.snapshot().error.is_some());
    w.apply(Command::Bars(3));
    assert!(w.snapshot().error.is_some(), "only 1, 2, 4 or 8 bars");
    // A second press on the same instrument reuses its recorder.
    let snap = ok(
        &mut w,
        Command::Clip {
            source,
            clip: 2,
            action: ClipAction::Press,
        },
    );
    assert_eq!(snap.modules.iter().filter(|m| m.app == "clips").count(), 1);
}

#[test]
fn a_scene_plays_one_clip_on_every_instrument_and_stops_the_rest() {
    let mut w = worker("scene");
    let source = analog(&w.snapshot());
    ok(&mut w, Command::Bars(1));
    ok(
        &mut w,
        Command::NoteOn {
            key: 48,
            velocity: 120,
        },
    );
    for clip in [0, 1] {
        ok(
            &mut w,
            Command::Clip {
                source,
                clip,
                action: ClipAction::Press,
            },
        );
        peak(&mut w, 2 * BAR_BLOCKS + 2);
    }
    let snap = w.snapshot();
    assert_eq!(snap.studio.rows[0].clips[0].status, 2.0);
    assert_eq!(snap.studio.rows[0].clips[1].status, 2.0);
    ok(&mut w, Command::Scene(Some(1)));
    peak(&mut w, BAR_BLOCKS + 1);
    let snap = w.snapshot();
    assert_eq!(snap.studio.rows[0].clips[0].status, 1.0, "clip 1 stopped");
    assert_eq!(snap.studio.rows[0].clips[1].status, 2.0);
    ok(&mut w, Command::Scene(None));
    peak(&mut w, BAR_BLOCKS + 1);
    assert_eq!(w.snapshot().studio.rows[0].clips[1].status, 1.0);
}

#[test]
fn written_control_moves_come_back_every_loop() {
    let mut w = worker("write");
    let source = analog(&w.snapshot());
    ok(&mut w, Command::Bars(1));
    ok(
        &mut w,
        Command::Write {
            app: source,
            on: true,
        },
    );
    let start = w.snapshot().modules[0].macros[0].normalized;
    let moved = if start > 0.5 { 0.1 } else { 0.9 };
    ok(
        &mut w,
        Command::Macro {
            id: source,
            index: 0,
            value: moved,
        },
    );
    peak(&mut w, 40);
    let snap = ok(
        &mut w,
        Command::Write {
            app: source,
            on: false,
        },
    );
    assert_eq!(snap.studio.rows[0].lanes, 1);
    // Turn it back by hand, let go, and wait for the loop to come round.
    ok(
        &mut w,
        Command::Macro {
            id: source,
            index: 0,
            value: start,
        },
    );
    peak(&mut w, BAR_BLOCKS);
    let now = w.snapshot().modules[0].macros[0].normalized;
    assert!(
        (now - moved).abs() < 0.02,
        "the written {moved} came back, got {now}"
    );
    let snap = ok(&mut w, Command::ClearWrite(source));
    assert_eq!(snap.studio.rows[0].lanes, 0);
}
