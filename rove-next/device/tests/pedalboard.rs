//! The pedalboard: the input through a row of effects, each with a footswitch.
use rove_device::{
    catalog,
    worker::{Command, Options, Snapshot, Worker},
    BLOCK,
};
use std::path::PathBuf;

fn worker(name: &str) -> Worker {
    let store: PathBuf =
        std::env::temp_dir().join(format!("rove-pedal-test-{name}-{}", std::process::id()));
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

fn pedal(w: &mut Worker, id: &str) -> Snapshot {
    ok(
        w,
        Command::AddPedal {
            id: id.into(),
            release: 1,
        },
    )
}

/// A guitar-like 196 Hz tone at -12 dB into the input for `blocks` blocks.
fn play(w: &mut Worker, blocks: usize) -> f32 {
    let (mut l, mut r) = ([0.0f32; BLOCK], [0.0f32; BLOCK]);
    let mut peak = 0.0f32;
    for b in 0..blocks {
        let tone: [f32; BLOCK] = std::array::from_fn(|i| {
            let t = (b * BLOCK + i) as f32 / rove_device::SAMPLE_RATE as f32;
            0.25 * (std::f32::consts::TAU * 196.0 * t).sin()
        });
        w.render_input(&mut l, &mut r, Some((&tone, &tone)));
        peak = l.iter().chain(&r).fold(peak, |p, s| {
            assert!(s.is_finite());
            p.max(s.abs())
        });
    }
    peak
}

#[test]
fn pedals_line_up_from_the_input_and_the_guitar_is_heard() {
    let mut w = worker("row");
    assert!(play(&mut w, 20) < 1e-6, "an empty board makes no sound");
    let snap = pedal(&mut w, "stereo_delay");
    let delay = snap.pedals[0];
    assert!(snap.modules.iter().any(|m| m.id == delay && m.live_input));
    let snap = pedal(&mut w, "stereo_reverb");
    assert_eq!(snap.pedals.len(), 2);
    let reverb = snap.pedals[1];
    assert!(snap
        .cables
        .iter()
        .any(|c| c.from == delay && c.to == reverb && c.kind == "audio"));
    assert!(play(&mut w, 60) > 0.02, "input -> delay -> reverb -> out");
    assert!(w.snapshot().input_peak > 0.1, "the input meter moves");
}

#[test]
fn a_footswitch_bypasses_one_pedal_and_the_rest_still_play() {
    let mut w = worker("switch");
    let delay = pedal(&mut w, "stereo_delay").pedals[0];
    pedal(&mut w, "stereo_reverb");
    let snap = ok(
        &mut w,
        Command::Bypass {
            id: delay,
            on: true,
        },
    );
    assert!(snap.modules.iter().any(|m| m.id == delay && m.bypass));
    assert!(play(&mut w, 60) > 0.02, "the reverb still gets the guitar");
}

#[test]
fn a_sound_cannot_be_a_pedal() {
    let mut w = worker("refuse");
    w.apply(Command::AddPedal {
        id: "rove_analog".into(),
        release: 1,
    });
    let snap = w.snapshot();
    assert!(snap.error.is_some());
    assert!(
        snap.modules.is_empty(),
        "the refused app is not left behind"
    );
}

#[test]
fn a_saved_board_comes_back_with_its_input_and_switches() {
    let mut w = worker("save");
    let delay = pedal(&mut w, "stereo_delay").pedals[0];
    pedal(&mut w, "stereo_reverb");
    ok(
        &mut w,
        Command::Bypass {
            id: delay,
            on: true,
        },
    );
    ok(&mut w, Command::SaveSet("Gig".into()));
    ok(&mut w, Command::NewSet);
    assert!(w.snapshot().pedals.is_empty());
    let snap = ok(&mut w, Command::LoadSet("Gig".into()));
    assert_eq!(snap.pedals.len(), 2);
    let first = snap
        .modules
        .iter()
        .find(|m| m.id == snap.pedals[0])
        .expect("pedal");
    assert!(first.live_input && first.bypass);
    assert!(play(&mut w, 60) > 0.02);
}

#[test]
fn removing_a_middle_pedal_closes_the_gap() {
    let mut w = worker("gap");
    let a = pedal(&mut w, "stereo_delay").pedals[0];
    let b = pedal(&mut w, "stereo_memory").pedals[1];
    let c = pedal(&mut w, "stereo_reverb").pedals[2];
    let snap = ok(&mut w, Command::RemovePedal(b));
    assert_eq!(snap.pedals, vec![a, c]);
    let snap = ok(&mut w, Command::RemovePedal(a));
    assert_eq!(snap.pedals, vec![c], "the next pedal takes the input");
    assert!(play(&mut w, 60) > 0.02);
}
