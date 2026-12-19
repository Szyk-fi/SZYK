//! Busker: the pedalboard into a four-loop looper, one button per loop.
use rove_device::{
    busker::LoopAction,
    catalog,
    worker::{Command, Options, Snapshot, Worker},
    BLOCK,
};
use std::path::PathBuf;

fn worker(name: &str) -> Worker {
    let store: PathBuf =
        std::env::temp_dir().join(format!("rove-busker-test-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&store);
    let _ = std::fs::remove_dir_all(rove_device::sets::dir(&store));
    Worker::new(&Options {
        store,
        seed_from: Some(catalog::bundled_dir()),
        start_apps: Vec::new(),
    })
    .expect("worker")
}

fn ok(w: &mut Worker, command: Command) -> Snapshot {
    w.apply(command);
    let snap = w.snapshot();
    assert!(snap.error.is_none(), "{:?}", snap.error);
    snap
}

fn press(w: &mut Worker, track: usize) -> Snapshot {
    ok(
        w,
        Command::Loop {
            track,
            action: LoopAction::Press,
        },
    )
}

/// `blocks` blocks of a 196 Hz tone (or silence) into the input; output peak.
fn play(w: &mut Worker, blocks: usize, tone: bool) -> f32 {
    let (mut l, mut r) = ([0.0f32; BLOCK], [0.0f32; BLOCK]);
    let mut peak = 0.0f32;
    for b in 0..blocks {
        let input: [f32; BLOCK] = std::array::from_fn(|i| {
            let t = (b * BLOCK + i) as f32 / rove_device::SAMPLE_RATE as f32;
            if tone {
                0.25 * (std::f32::consts::TAU * 196.0 * t).sin()
            } else {
                0.0
            }
        });
        w.render_input(&mut l, &mut r, Some((&input, &input)));
        peak = l.iter().chain(&r).fold(peak, |p, s| {
            assert!(s.is_finite());
            p.max(s.abs())
        });
    }
    peak
}

#[test]
fn one_button_records_then_plays_then_overdubs_and_undo_takes_it_back() {
    let mut w = worker("button");
    let snap = ok(&mut w, Command::OpenBusker);
    assert!(snap.looper.is_some());
    assert_eq!(snap.loops.len(), 4);
    assert!(snap.loops.iter().all(|l| l.status == "empty"));
    assert!(snap.pedals.is_empty(), "the looper is not a pedal");
    assert!(
        play(&mut w, 10, true) > 0.1,
        "the guitar passes straight through"
    );

    assert_eq!(press(&mut w, 0).loops[0].status, "recording");
    play(&mut w, 200, true);
    let snap = press(&mut w, 0);
    assert_eq!(snap.loops[0].status, "playing");
    assert!((snap.loops[0].seconds - 200.0 * BLOCK as f32 / 48_000.0).abs() < 1e-3);
    assert!(
        play(&mut w, 200, false) > 0.1,
        "the loop plays with the guitar quiet"
    );

    assert_eq!(press(&mut w, 0).loops[0].status, "overdubbing");
    play(&mut w, 50, true);
    let snap = press(&mut w, 0);
    assert_eq!(snap.loops[0].status, "playing");
    assert!(snap.loops[0].can_undo);
    let snap = ok(
        &mut w,
        Command::Loop {
            track: 0,
            action: LoopAction::Undo,
        },
    );
    assert!(!snap.loops[0].can_undo);

    ok(
        &mut w,
        Command::Loop {
            track: 0,
            action: LoopAction::Stop,
        },
    );
    play(&mut w, 4, false);
    assert!(play(&mut w, 50, false) < 1e-4, "a stopped loop is quiet");
    let snap = ok(
        &mut w,
        Command::Loop {
            track: 0,
            action: LoopAction::Clear,
        },
    );
    assert_eq!(snap.loops[0].status, "empty");
}

#[test]
fn pedals_go_in_front_of_the_looper_and_come_out_cleanly() {
    let mut w = worker("order");
    let looper = ok(&mut w, Command::OpenBusker).looper.expect("looper");
    let snap = ok(
        &mut w,
        Command::AddPedal {
            id: "stereo_delay".into(),
            release: 1,
        },
    );
    let delay = snap.pedals[0];
    assert_eq!(snap.pedals.len(), 1);
    assert!(snap
        .cables
        .iter()
        .any(|c| c.from == delay && c.to == looper));
    let m = |s: &Snapshot, id| s.modules.iter().find(|m| m.id == id).cloned().expect("m");
    assert!(m(&snap, delay).live_input && !m(&snap, looper).live_input);
    assert!(
        play(&mut w, 20, true) > 0.05,
        "guitar -> delay -> looper -> out"
    );

    let snap = ok(
        &mut w,
        Command::AddPedal {
            id: "stereo_reverb".into(),
            release: 1,
        },
    );
    let reverb = snap.pedals[1];
    assert!(snap
        .cables
        .iter()
        .any(|c| c.from == reverb && c.to == looper));
    assert!(!snap
        .cables
        .iter()
        .any(|c| c.from == delay && c.to == looper));

    let snap = ok(&mut w, Command::RemovePedal(reverb));
    assert!(snap
        .cables
        .iter()
        .any(|c| c.from == delay && c.to == looper));
    let snap = ok(&mut w, Command::RemovePedal(delay));
    assert!(snap.pedals.is_empty());
    assert!(
        m(&snap, looper).live_input,
        "the looper hears the guitar again"
    );
    // Opening Busker again keeps the one looper.
    let snap = ok(&mut w, Command::OpenBusker);
    assert_eq!(snap.looper, Some(looper));
    assert_eq!(snap.modules.len(), 1);
}

#[test]
fn a_board_built_first_gets_the_looper_at_its_end_and_saves() {
    let mut w = worker("save");
    let snap = ok(
        &mut w,
        Command::AddPedal {
            id: "stereo_delay".into(),
            release: 1,
        },
    );
    let delay = snap.pedals[0];
    let snap = ok(&mut w, Command::OpenBusker);
    let looper = snap.looper.expect("looper");
    assert!(snap
        .cables
        .iter()
        .any(|c| c.from == delay && c.to == looper));
    ok(
        &mut w,
        Command::LoopLevel {
            track: 2,
            level: 0.3,
        },
    );
    ok(&mut w, Command::SaveSet("Street".into()));
    ok(&mut w, Command::NewSet);
    let snap = ok(&mut w, Command::LoadSet("Street".into()));
    assert_eq!(snap.pedals.len(), 1);
    assert!(snap.looper.is_some());
    assert!((snap.loops[2].level - 0.3).abs() < 1e-3);
    assert!(
        snap.loops.iter().all(|l| l.status == "empty"),
        "loops start empty"
    );
}

#[test]
fn loop_commands_without_a_looper_are_errors_not_crashes() {
    let mut w = worker("none");
    w.apply(Command::Loop {
        track: 0,
        action: LoopAction::Press,
    });
    assert!(w.snapshot().error.is_some());
    ok(&mut w, Command::OpenBusker);
    w.apply(Command::Loop {
        track: 9,
        action: LoopAction::Press,
    });
    assert!(w.snapshot().error.is_some());
}

#[test]
fn the_screen_knows_the_base_loop_length() {
    let mut w = worker("base");
    assert_eq!(ok(&mut w, Command::OpenBusker).loop_base, 0.0);
    press(&mut w, 1);
    play(&mut w, 375, true);
    let snap = press(&mut w, 1);
    assert!((snap.loop_base - 1.0).abs() < 1e-3, "{}", snap.loop_base);
}

#[test]
fn footswitches_do_what_the_buttons_do() {
    use rove_device::footswitch::FootAction;
    let mut w = worker("feet");
    ok(&mut w, Command::OpenBusker);
    let delay = ok(
        &mut w,
        Command::AddPedal {
            id: "stereo_delay".into(),
            release: 1,
        },
    )
    .pedals[0];
    let snap = ok(&mut w, Command::Foot(FootAction::Pedal(0)));
    assert!(snap.modules.iter().any(|m| m.id == delay && m.bypass));
    let snap = ok(&mut w, Command::Foot(FootAction::Pedal(0)));
    assert!(snap.modules.iter().any(|m| m.id == delay && !m.bypass));

    assert_eq!(
        ok(&mut w, Command::Foot(FootAction::Loop(1))).loops[1].status,
        "recording"
    );
    play(&mut w, 100, true);
    ok(&mut w, Command::Foot(FootAction::Loop(1)));
    ok(&mut w, Command::Foot(FootAction::Loop(1)));
    play(&mut w, 20, true);
    let snap = ok(&mut w, Command::Foot(FootAction::Undo));
    assert_eq!(
        snap.loops[1].status, "playing",
        "undo hit the loop pressed last"
    );
    let snap = ok(&mut w, Command::Foot(FootAction::StopAll));
    assert_eq!(snap.loops[1].status, "stopped");

    w.apply(Command::Foot(FootAction::Pedal(3)));
    assert!(w.snapshot().error.is_some(), "no fourth pedal");
}
