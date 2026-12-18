//! The device slice end to end without a sound card: bundled cartridges are
//! installed, the default synth plays from pad notes through the render
//! worker and the ring, and releases go quiet again.
use rove_device::{
    catalog,
    null_output::NullOutput,
    worker::{Command, DeviceCounters, Options, Worker},
    BLOCK, RING_SAMPLES,
};
use std::{
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

fn store(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rove-device-test-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn options(name: &str) -> Options {
    Options {
        store: store(name),
        seed_from: Some(catalog::bundled_dir()),
        start_apps: vec![("rove_analog".into(), 1)],
    }
}

fn peak_of(worker: &mut Worker, blocks: usize) -> f32 {
    let (mut l, mut r) = ([0.0f32; BLOCK], [0.0f32; BLOCK]);
    let mut peak = 0.0f32;
    for _ in 0..blocks {
        worker.render(&mut l, &mut r);
        for s in l.iter().chain(&r) {
            assert!(s.is_finite());
            peak = peak.max(s.abs());
        }
    }
    peak
}

#[test]
fn first_start_installs_every_bundled_cartridge_once() {
    let opts = options("seed");
    let mut worker = Worker::new(&opts).expect("worker");
    let snap = worker.snapshot();
    // Every bundled cartridge is installed and offered; a cartridge shipped
    // in two releases is listed once, as its newest.
    let mut bundled: Vec<String> = std::fs::read_dir(catalog::bundled_dir())
        .expect("bundled")
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "roveapp"))
        .filter_map(|p| std::fs::read_to_string(p).ok())
        .filter_map(|text| {
            text.lines()
                .find_map(|l| l.strip_prefix("id ").map(str::to_string))
        })
        .collect();
    bundled.sort();
    bundled.dedup();
    let mut listed: Vec<String> = snap.catalog.iter().map(|t| t.id.clone()).collect();
    listed.sort();
    assert_eq!(listed, bundled);
    assert!(snap.error.is_none(), "{:?}", snap.error);
    // A second start finds everything already installed and changes nothing.
    drop(worker);
    let again = Worker::new(&opts).expect("worker").snapshot();
    assert_eq!(again.catalog, snap.catalog);
}

#[test]
fn the_default_synth_opens_focused_and_its_controls_are_on_screen() {
    let mut worker = Worker::new(&options("focus")).expect("worker");
    let snap = worker.snapshot();
    let app = snap.app.expect("rove_analog should be focused at start");
    assert_eq!(app.title, "Analog");
    assert!(!app.controls.is_empty() && app.controls.len() <= 8);
    assert_eq!(snap.modules.len(), 1);
    assert!(snap.modules[0].selected && snap.modules[0].pads);
    assert_eq!(snap.modules[0].macros.len(), 4);
}

#[test]
fn a_pad_plays_the_synth_and_releasing_it_goes_quiet() {
    let mut worker = Worker::new(&options("pad")).expect("worker");
    assert!(peak_of(&mut worker, 20) < 1e-4, "silent before any note");
    worker.apply(Command::NoteOn {
        key: 60,
        velocity: 110,
    });
    let held = peak_of(&mut worker, 40);
    assert!(held > 0.01, "held pad should sound, peak {held}");
    worker.apply(Command::NoteOff { key: 60 });
    // Two seconds of release is far longer than the default envelope.
    peak_of(&mut worker, 750);
    let after = peak_of(&mut worker, 20);
    assert!(
        after < held * 0.05,
        "released pad should decay: {after} vs {held}"
    );
}

#[test]
fn a_released_pad_reaches_the_app_that_started_the_note() {
    let mut worker = Worker::new(&options("owner")).expect("worker");
    worker.apply(Command::NoteOn {
        key: 64,
        velocity: 100,
    });
    let held = peak_of(&mut worker, 40);
    assert!(held > 0.01);
    // Add a second sound while the pad is down; selection and pads move to it.
    worker.apply(Command::Add {
        id: "rove_fm_keys".into(),
        release: 1,
    });
    let snap = worker.snapshot();
    assert_eq!(snap.modules.len(), 2, "{:?}", snap.error);
    worker.apply(Command::NoteOff { key: 64 });
    peak_of(&mut worker, 750);
    assert!(
        peak_of(&mut worker, 20) < held * 0.05,
        "the first app must get the release"
    );
}

#[test]
fn an_encoder_moves_the_focused_apps_control() {
    let mut worker = Worker::new(&options("encoder")).expect("worker");
    let before = worker.snapshot().app.expect("app").controls[0].normalized;
    let target = if before > 0.5 { 0.1 } else { 0.9 };
    worker.apply(Command::Control {
        slot: 0,
        value: target,
    });
    let after = worker.snapshot().app.expect("app").controls[0].normalized;
    assert!((after - target).abs() < 0.02, "{before} -> {after}");
    assert!(worker.snapshot().error.is_none());
}

#[test]
fn the_worker_thread_feeds_a_real_time_consumer_without_underruns_once_running() {
    let (producer, consumer) = rtrb::RingBuffer::new(RING_SAMPLES);
    let counters = Arc::new(DeviceCounters::default());
    let handle =
        Worker::spawn(options("ring"), producer, None, Arc::clone(&counters)).expect("spawn");
    let output = NullOutput::start(consumer, Arc::clone(&counters));
    // Let it settle, then measure underruns and sound over a held note.
    std::thread::sleep(Duration::from_millis(200));
    output.reset_peak();
    let underruns = counters
        .underruns
        .load(std::sync::atomic::Ordering::Relaxed);
    handle.send(Command::NoteOn {
        key: 57,
        velocity: 120,
    });
    let start = Instant::now();
    while output.peak() < 0.01 && start.elapsed() < Duration::from_secs(2) {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(output.peak() > 0.01, "note never reached the output");
    std::thread::sleep(Duration::from_millis(300));
    let snap = handle.snapshot();
    assert!(snap.blocks > 100);
    let new_underruns = counters
        .underruns
        .load(std::sync::atomic::Ordering::Relaxed)
        - underruns;
    // Debug builds on a loaded CI box can miss a block; a steady stream of
    // misses would mean the worker cannot keep up at all.
    assert!(new_underruns < 10, "{new_underruns} underruns in 0.5 s");
    handle.stop();
}
