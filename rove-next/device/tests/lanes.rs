//! The modulation timeline and track effects: lanes drawn on a track,
//! clip lanes that play only with their clip, effects after the clips, and
//! effects a clip switches on or off while it plays.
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
        std::env::temp_dir().join(format!("rove-lanes-test-{name}-{}", std::process::id()));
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

fn render(worker: &mut Worker, blocks: usize) {
    let (mut l, mut r) = ([0.0f32; BLOCK], [0.0f32; BLOCK]);
    for _ in 0..blocks {
        worker.render(&mut l, &mut r);
    }
}

fn analog(snap: &Snapshot) -> u64 {
    snap.modules
        .iter()
        .find(|m| m.title == "Analog")
        .expect("analog")
        .id
}

fn first_macro(snap: &Snapshot, id: u64) -> (String, f32) {
    let m = snap.modules.iter().find(|m| m.id == id).expect("module");
    (m.macros[0].key.clone(), m.macros[0].normalized)
}

#[test]
fn a_drawn_ramp_moves_the_control_along_it_every_loop() {
    let mut w = worker("ramp");
    let snap = w.snapshot();
    let source = analog(&snap);
    let (key, _) = first_macro(&snap, source);
    ok(&mut w, Command::Bars(1));
    let snap = ok(
        &mut w,
        Command::AddLane {
            source,
            clip: None,
            app: source,
            key,
        },
    );
    let lane = snap.studio.lanes[0].id;
    assert_eq!(snap.studio.lanes[0].bars, 1);
    ok(
        &mut w,
        Command::DrawLane {
            lane,
            from: (0.0, 0.0),
            to: (1.0, 1.0),
        },
    );
    // Wherever the lane is, the control follows the ramp to that place.
    for _ in 0..3 {
        // The control was set at the start of the last block: a block behind.
        render(&mut w, BAR_BLOCKS / 4);
        let snap = w.snapshot();
        let at = snap.studio.lanes[0]
            .position
            .expect("a track lane always plays");
        let (_, value) = first_macro(&snap, source);
        assert!(
            (value - at).abs() < 0.03,
            "the ramp at {at} sets {at}, got {value}"
        );
    }
    // Erase it: the control stays where the lane left it.
    ok(
        &mut w,
        Command::EraseLane {
            lane,
            from: 0.0,
            to: 1.0,
        },
    );
    let held = first_macro(&w.snapshot(), source).1;
    render(&mut w, BAR_BLOCKS / 2);
    assert_eq!(first_macro(&w.snapshot(), source).1, held);
    let snap = ok(&mut w, Command::LaneBars { lane, bars: 4 });
    assert_eq!(
        snap.studio.lanes[0].points.len(),
        4 * rove_device::lanes::STEPS_PER_BAR
    );
    w.apply(Command::LaneBars { lane, bars: 3 });
    assert!(w.snapshot().error.is_some(), "3 bars is not offered");
    let snap = ok(&mut w, Command::RemoveLane(lane));
    assert!(snap.studio.lanes.is_empty());
}

#[test]
fn a_move_written_while_a_clip_plays_belongs_to_that_clip_and_plays_only_with_it() {
    let mut w = worker("clip-lane");
    let snap = w.snapshot();
    let source = analog(&snap);
    let (_, start) = first_macro(&snap, source);
    ok(&mut w, Command::Bars(1));
    ok(
        &mut w,
        Command::Clip {
            source,
            clip: 0,
            action: ClipAction::Press,
        },
    );
    // Record one bar, then it plays.
    render(&mut w, BAR_BLOCKS * 2 + 2);
    ok(
        &mut w,
        Command::Clip {
            source,
            clip: 0,
            action: ClipAction::Press,
        },
    );
    render(&mut w, BAR_BLOCKS + 2);
    // Pressing a playing clip overdubs; press again to play.
    let snap = w.snapshot();
    if snap.studio.rows[0].clips[0].status != 2.0 {
        ok(
            &mut w,
            Command::Clip {
                source,
                clip: 0,
                action: ClipAction::Press,
            },
        );
        render(&mut w, BAR_BLOCKS + 2);
    }
    assert_eq!(w.snapshot().studio.rows[0].clips[0].status, 2.0, "playing");
    ok(
        &mut w,
        Command::Write {
            app: source,
            on: true,
        },
    );
    let moved = if start > 0.5 { 0.1 } else { 0.9 };
    ok(
        &mut w,
        Command::Macro {
            id: source,
            index: 0,
            value: moved,
        },
    );
    render(&mut w, 30);
    let snap = ok(
        &mut w,
        Command::Write {
            app: source,
            on: false,
        },
    );
    let lane = &snap.studio.lanes[0];
    assert_eq!(
        lane.owner,
        rove_device::lanes::Owner::Clip { source, clip: 0 },
        "written into the playing clip"
    );
    assert_eq!(lane.bars, 1, "as long as the clip");
    // Stop the clip and turn the control back: nothing moves it.
    ok(
        &mut w,
        Command::Clip {
            source,
            clip: 0,
            action: ClipAction::Stop,
        },
    );
    render(&mut w, BAR_BLOCKS + 2);
    ok(
        &mut w,
        Command::Macro {
            id: source,
            index: 0,
            value: start,
        },
    );
    render(&mut w, BAR_BLOCKS * 2);
    let snap = w.snapshot();
    assert!(snap.studio.lanes[0].position.is_none(), "not playing");
    assert!((first_macro(&snap, source).1 - start).abs() < 0.02);
    // Play the clip again: its move comes back with it.
    ok(
        &mut w,
        Command::Clip {
            source,
            clip: 0,
            action: ClipAction::Press,
        },
    );
    render(&mut w, BAR_BLOCKS * 2 + 2);
    let now = first_macro(&w.snapshot(), source).1;
    assert!(
        (now - moved).abs() < 0.02,
        "the clip's {moved} came back, got {now}"
    );
}

#[test]
fn track_effects_go_after_the_clips_and_a_clip_can_switch_one_off() {
    let mut w = worker("track-fx");
    let source = analog(&w.snapshot());
    let snap = ok(
        &mut w,
        Command::AddTrackFx {
            source,
            id: "stereo_delay".into(),
            release: 1,
        },
    );
    let row = &snap.studio.rows[0];
    let recorder = row.recorder.expect("the recorder is made first");
    assert_eq!(row.fx.len(), 1);
    let fx = row.fx[0];
    assert!(
        snap.cables.iter().any(|c| c.from == recorder && c.to == fx),
        "the effect takes the clips' output"
    );
    // Only effects can be track effects.
    w.apply(Command::AddTrackFx {
        source,
        id: "rove_fm_keys".into(),
        release: 1,
    });
    assert!(w.snapshot().error.is_some());
    // Clip 0 plays with the delay off.
    ok(&mut w, Command::Bars(1));
    ok(
        &mut w,
        Command::ClipFx {
            source,
            clip: 0,
            fx,
            on: Some(false),
        },
    );
    ok(
        &mut w,
        Command::Clip {
            source,
            clip: 0,
            action: ClipAction::Press,
        },
    );
    render(&mut w, BAR_BLOCKS * 2 + 2);
    let bypassed = |s: &Snapshot| s.modules.iter().find(|m| m.id == fx).expect("fx").bypass;
    let snap = w.snapshot();
    assert_eq!(snap.studio.rows[0].clips[0].status, 2.0, "playing");
    assert!(bypassed(&snap), "clip 0 switched the delay off");
    assert_eq!(snap.studio.clip_fx.len(), 1);
    // While it plays, switching it on applies at once.
    let snap = ok(
        &mut w,
        Command::ClipFx {
            source,
            clip: 0,
            fx,
            on: Some(true),
        },
    );
    assert!(!bypassed(&snap));
    let snap = ok(
        &mut w,
        Command::ClipFx {
            source,
            clip: 0,
            fx,
            on: None,
        },
    );
    assert!(snap.studio.clip_fx.is_empty());
}

#[test]
fn a_modulator_added_on_a_track_moves_a_control_of_it() {
    let mut w = worker("track-mod");
    let snap = w.snapshot();
    let source = analog(&snap);
    let (key, _) = first_macro(&snap, source);
    let modulator = snap
        .catalog
        .iter()
        .find(|t| t.kind == "modulator")
        .expect("a modulator")
        .id
        .clone();
    let snap = ok(
        &mut w,
        Command::AddTrackMod {
            source,
            id: modulator,
            release: 1,
            to: source,
            control: key.clone(),
        },
    );
    assert!(snap
        .cables
        .iter()
        .any(|c| c.kind == "mod" && c.to == source && c.control == key));
    let rig = snap
        .modules
        .iter()
        .find(|m| m.id == source)
        .expect("src")
        .rig;
    assert!(snap
        .modules
        .iter()
        .any(|m| m.kind == "modulator" && m.rig == rig));
    w.apply(Command::AddTrackMod {
        source,
        id: "stereo_delay".into(),
        release: 1,
        to: source,
        control: key,
    });
    assert!(w.snapshot().error.is_some(), "an effect is not a modulator");
}

#[test]
fn lanes_and_clip_switches_come_back_with_the_set() {
    let mut w = worker("lane-save");
    let snap = w.snapshot();
    let source = analog(&snap);
    let (key, _) = first_macro(&snap, source);
    let snap = ok(
        &mut w,
        Command::AddTrackFx {
            source,
            id: "stereo_delay".into(),
            release: 1,
        },
    );
    let fx = snap.studio.rows[0].fx[0];
    ok(
        &mut w,
        Command::ClipFx {
            source,
            clip: 2,
            fx,
            on: Some(false),
        },
    );
    for clip in [None, Some(2)] {
        ok(
            &mut w,
            Command::AddLane {
                source,
                clip,
                app: source,
                key: key.clone(),
            },
        );
    }
    let lane = w.snapshot().studio.lanes[0].id;
    ok(
        &mut w,
        Command::DrawLane {
            lane,
            from: (0.0, 0.2),
            to: (0.5, 0.8),
        },
    );
    let before = w.snapshot().studio;
    ok(&mut w, Command::SaveSet("Lanes".into()));
    ok(&mut w, Command::NewSet);
    assert!(w.snapshot().studio.lanes.is_empty());
    let snap = ok(&mut w, Command::LoadSet("Lanes".into()));
    let source = analog(&snap);
    assert_eq!(snap.studio.lanes.len(), 2);
    let track = snap
        .studio
        .lanes
        .iter()
        .find(|l| l.owner == rove_device::lanes::Owner::Track(source))
        .expect("track lane");
    let old = before
        .lanes
        .iter()
        .find(|l| matches!(l.owner, rove_device::lanes::Owner::Track(_)))
        .expect("old lane");
    assert_eq!(track.points.len(), old.points.len());
    for (a, b) in track.points.iter().zip(&old.points) {
        assert_eq!(a.is_some(), b.is_some());
        if let (Some(a), Some(b)) = (a, b) {
            assert!((a - b).abs() < 1e-3);
        }
    }
    assert!(snap
        .studio
        .lanes
        .iter()
        .any(|l| l.owner == rove_device::lanes::Owner::Clip { source, clip: 2 }));
    assert_eq!(snap.studio.clip_fx.len(), 1);
    assert_eq!(snap.studio.clip_fx[0].clip, 2);
    assert!(!snap.studio.clip_fx[0].on);
}
