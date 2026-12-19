//! The arpeggiator: note order per mode, octaves, steps on the clock grid,
//! the gate, HOLD, and the worker routing held pads through it.
use rove_device::{
    arp::{Arp, Out, Settings},
    catalog,
    worker::{Command, Options, Snapshot, Worker},
    BLOCK,
};
use std::path::PathBuf;

const BEAT: u64 = 1000;

fn settings(mode: u8, octaves: u8) -> Settings {
    Settings {
        on: true,
        rate: 2, // 1/16: four steps a beat, 250 frames here
        mode,
        octaves,
        gate: 0.5,
        hold: false,
    }
}

/// Every event over `frames` frames, block by block, with the frame of the
/// block it came in.
fn run(arp: &mut Arp, from: u64, frames: u64) -> Vec<(u64, Out)> {
    let mut all = Vec::new();
    let mut out = Vec::new();
    let mut at = from;
    while at < from + frames {
        out.clear();
        arp.block(at, BLOCK as u64, BEAT, &mut out);
        all.extend(out.iter().map(|o| (at, *o)));
        at += BLOCK as u64;
    }
    all
}

fn ons(events: &[(u64, Out)]) -> Vec<u8> {
    events
        .iter()
        .filter_map(|(_, o)| match o {
            Out::On { key, .. } => Some(*key),
            Out::Off { .. } => None,
        })
        .collect()
}

fn pressed(mode: u8, octaves: u8, keys: &[u8]) -> Arp {
    let mut arp = Arp::new(settings(mode, octaves));
    for &k in keys {
        arp.press(k, 100);
    }
    arp
}

#[test]
fn up_down_and_as_played_order_the_held_keys() {
    let keys = [52, 48, 55];
    let mut up = pressed(0, 1, &keys);
    assert_eq!(ons(&run(&mut up, 0, 1500))[..6], [48, 52, 55, 48, 52, 55]);
    let mut down = pressed(1, 1, &keys);
    assert_eq!(ons(&run(&mut down, 0, 1500))[..6], [55, 52, 48, 55, 52, 48]);
    let mut played = pressed(4, 1, &keys);
    assert_eq!(
        ons(&run(&mut played, 0, 1500))[..6],
        [52, 48, 55, 52, 48, 55]
    );
}

#[test]
fn octaves_stack_and_up_down_does_not_repeat_the_ends() {
    let mut arp = pressed(2, 2, &[48, 52]);
    // 48 52 60 64, then back down 60 52, then again from 48.
    assert_eq!(
        ons(&run(&mut arp, 0, 2000))[..8],
        [48, 52, 60, 64, 60, 52, 48, 52]
    );
}

#[test]
fn steps_fall_on_the_clock_grid_and_the_gate_closes_before_the_next_step() {
    let mut arp = Arp::new(Settings {
        gate: 0.25,
        ..settings(0, 1)
    });
    arp.press(60, 90);
    let events = run(&mut arp, 0, 1024);
    let on_blocks: Vec<u64> = events
        .iter()
        .filter(|(_, o)| matches!(o, Out::On { .. }))
        .map(|e| e.0)
        .collect();
    // Steps at 0, 250, 500, 750, 1000: each in the block that holds it.
    assert_eq!(on_blocks, [0, 128, 384, 640, 896]);
    for w in events.windows(2) {
        if let (Out::On { .. }, Out::On { .. }) = (w[0].1, w[1].1) {
            panic!("two notes on without an off between: {events:?}");
        }
    }
    assert!(events.iter().any(|(_, o)| *o
        == Out::On {
            key: 60,
            velocity: 90
        }));
    // Letting go stops new notes.
    arp.release(60);
    let after = run(&mut arp, 1024, 1000);
    assert!(ons(&after).is_empty(), "{after:?}");
}

#[test]
fn hold_keeps_cycling_after_letting_go_and_a_new_chord_replaces_it() {
    let mut arp = Arp::new(Settings {
        hold: true,
        ..settings(0, 1)
    });
    arp.press(48, 100);
    arp.press(55, 100);
    arp.release(48);
    arp.release(55);
    assert_eq!(ons(&run(&mut arp, 0, 1000))[..4], [48, 55, 48, 55]);
    arp.press(50, 100);
    assert_eq!(arp.keys().collect::<Vec<_>>(), [50]);
    // Switching HOLD off drops what no finger holds.
    arp.release(50);
    let mut off = arp.settings();
    off.hold = false;
    assert!(arp.set(off));
    assert_eq!(arp.keys().count(), 0);
}

#[test]
fn random_picks_only_held_notes_and_bad_settings_are_refused() {
    let mut arp = pressed(3, 2, &[48, 51]);
    let notes = ons(&run(&mut arp, 0, 20_000));
    assert!(notes.len() > 60);
    assert!(
        notes.iter().all(|k| [48, 51, 60, 63].contains(k)),
        "{notes:?}"
    );
    assert!(notes.iter().any(|&k| k != notes[0]));
    for bad in [
        Settings {
            rate: 4,
            ..settings(0, 1)
        },
        Settings {
            mode: 5,
            ..settings(0, 1)
        },
        Settings {
            octaves: 0,
            ..settings(0, 1)
        },
        Settings {
            octaves: 4,
            ..settings(0, 1)
        },
        Settings {
            gate: 0.0,
            ..settings(0, 1)
        },
        Settings {
            gate: f32::NAN,
            ..settings(0, 1)
        },
    ] {
        assert!(!arp.set(bad), "{bad:?}");
    }
}

fn worker(name: &str) -> Worker {
    let store: PathBuf =
        std::env::temp_dir().join(format!("rove-arp-test-{name}-{}", std::process::id()));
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
fn a_held_pad_plays_through_the_arpeggiator_and_hold_keeps_it_going() {
    let mut w = worker("route");
    let snap = w.snapshot();
    let synth = snap
        .modules
        .iter()
        .find(|m| m.kind == "sound")
        .expect("synth")
        .id;
    let arp = Settings {
        hold: true,
        ..settings(0, 2)
    };
    let snap = ok(
        &mut w,
        Command::Arp {
            app: synth,
            settings: arp,
        },
    );
    assert_eq!(snap.arps, [(synth, arp)]);
    assert!(peak(&mut w, 50) < 1e-4, "nothing held, nothing plays");
    ok(
        &mut w,
        Command::NoteOn {
            key: 48,
            velocity: 110,
        },
    );
    ok(&mut w, Command::NoteOff { key: 48 });
    // HOLD: the arpeggio runs on with no finger on the pad.
    assert!(peak(&mut w, 400) > 0.01);
    // Switching it off stops it; the synth's release dies away.
    ok(
        &mut w,
        Command::Arp {
            app: synth,
            settings: Settings { on: false, ..arp },
        },
    );
    peak(&mut w, 800);
    assert!(peak(&mut w, 100) < 1e-3);
    // Only instruments get one.
    w.apply(Command::Arp {
        app: 9999,
        settings: arp,
    });
    assert!(w.snapshot().error.is_some());
}
