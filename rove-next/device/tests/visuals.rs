//! What each module draws comes from its real signal.
use rove_device::{
    catalog,
    worker::{Command, Options, Snapshot, Worker},
    BLOCK,
};
use std::path::PathBuf;

fn worker(name: &str) -> Worker {
    let store: PathBuf =
        std::env::temp_dir().join(format!("rove-visual-test-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&store);
    let _ = std::fs::remove_dir_all(rove_device::sets::dir(&store));
    Worker::new(&Options {
        store,
        seed_from: Some(catalog::bundled_dir()),
        start_apps: vec![("rove_analog".into(), 1)],
    })
    .expect("worker")
}

fn peak(worker: &mut Worker, blocks: usize) -> f32 {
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

fn id_of(snap: &Snapshot, title: &str) -> u64 {
    snap.modules
        .iter()
        .find(|m| m.title == title)
        .unwrap_or_else(|| panic!("no {title}"))
        .id
}

fn module(snap: &Snapshot, id: u64) -> &rove_device::messages::ModuleView {
    snap.modules.iter().find(|m| m.id == id).expect("module")
}

fn note_on(w: &mut Worker) {
    ok(
        w,
        Command::NoteOn {
            key: 48,
            velocity: 110,
        },
    );
}

#[test]
fn a_sound_draws_its_waveform_and_silence_draws_flat() {
    let mut w = worker("wave");
    let analog = id_of(&w.snapshot(), "Analog");
    peak(&mut w, 20);
    let snap = w.snapshot();
    let m = module(&snap, analog);
    assert_eq!(m.visual, "wave");
    assert_eq!(m.wave.len(), rove_device::visual::WAVE_POINTS);
    assert!(m.wave.iter().all(|v| v.abs() < 1e-3), "silent: flat");
    note_on(&mut w);
    peak(&mut w, 40);
    let snap = w.snapshot();
    let wave = &module(&snap, analog).wave;
    let (lo, hi) = wave
        .iter()
        .fold((0.0f32, 0.0f32), |(l, h), &v| (l.min(v), h.max(v)));
    assert!(
        lo < -0.2 && hi > 0.5,
        "a held note swings both ways: {lo}..{hi}"
    );
    // Triggered on a rising edge, a held note stands still: a few blocks
    // later the picture is the same.
    let first = wave.clone();
    peak(&mut w, 7);
    let snap = w.snapshot();
    let later = &module(&snap, analog).wave;
    let drift = first
        .iter()
        .zip(later)
        .map(|(a, b)| (a - b).abs())
        .sum::<f32>()
        / first.len() as f32;
    assert!(drift < 0.1, "the waveform stands still: {drift}");
}

#[test]
fn an_effect_draws_what_goes_in_and_what_comes_out() {
    let mut w = worker("levels");
    let analog = id_of(&w.snapshot(), "Analog");
    let delay = add(&mut w, "stereo_delay");
    ok(
        &mut w,
        Command::Link {
            from: analog,
            to: delay,
            control: None,
            output: None,
        },
    );
    note_on(&mut w);
    peak(&mut w, 8 * 30);
    let snap = w.snapshot();
    let m = module(&snap, delay);
    assert_eq!(m.visual, "levels");
    assert!(m.levels.len() >= 29, "{}", m.levels.len());
    let (i, o) = *m.levels.last().expect("levels");
    assert!(
        i > 0.01 && o > 0.01,
        "the note goes in and comes out: {i} {o}"
    );
    let cable = snap
        .cables
        .iter()
        .find(|c| c.kind == "audio")
        .expect("cable");
    assert!(cable.signal > 0.01, "the audio cable carries the level");
}

#[test]
fn a_filter_draws_its_spectrum_and_where_its_cutoff_is() {
    let mut w = worker("filter");
    let analog = id_of(&w.snapshot(), "Analog");
    let ladder = add(&mut w, "rove_ladder_lab");
    ok(
        &mut w,
        Command::Link {
            from: analog,
            to: ladder,
            control: None,
            output: None,
        },
    );
    note_on(&mut w);
    peak(&mut w, 40);
    let snap = w.snapshot();
    let m = module(&snap, ladder);
    assert_eq!(m.visual, "filter");
    let (pos, hz) = m.cutoff.expect("cutoff");
    assert!((hz - 2000.0).abs() < 1.0, "the cartridge's 2 kHz: {hz}");
    assert!((pos - rove_device::visual::position(2000.0)).abs() < 1e-4);
    assert_eq!(m.spectrum.len(), rove_device::visual::BANDS);
    // Energy below the cutoff, much less an octave and more above it.
    let band =
        |hz: f32| (rove_device::visual::position(hz) * rove_device::visual::BANDS as f32) as usize;
    let below = m.spectrum[band(300.0)..band(1500.0)]
        .iter()
        .copied()
        .fold(0.0, f32::max);
    let above = m.spectrum[band(8000.0)..band(15000.0)]
        .iter()
        .copied()
        .fold(0.0, f32::max);
    assert!(
        below > above + 0.1,
        "the ladder cuts the highs: {below} vs {above}"
    );
}

#[test]
fn a_modulated_control_shows_the_span_the_cable_can_reach() {
    let mut w = worker("range");
    let analog = id_of(&w.snapshot(), "Analog");
    let lfo = add(&mut w, "rove_quad_slope");
    let snap = w.snapshot();
    let a = module(&snap, analog);
    let (key, label) = a
        .targets
        .iter()
        .find(|(_, l)| a.macros.iter().any(|m| &m.label == l))
        .cloned()
        .expect("quick control target");
    ok(
        &mut w,
        Command::Link {
            from: lfo,
            to: analog,
            control: Some(key.clone()),
            output: None,
        },
    );
    ok(
        &mut w,
        Command::Depth {
            to: analog,
            control: key,
            depth: -0.2,
        },
    );
    let snap = w.snapshot();
    let c = module(&snap, analog)
        .macros
        .iter()
        .find(|c| c.label == label)
        .cloned()
        .expect("control");
    let (lo, hi) = c.range.expect("range");
    assert!((lo - (c.normalized - 0.2).max(0.0)).abs() < 1e-4);
    assert!((hi - (c.normalized + 0.2).min(1.0)).abs() < 1e-4);
}

#[test]
fn a_looper_draws_its_four_loops() {
    let mut w = worker("loops");
    let looper = add(&mut w, "looper");
    let snap = w.snapshot();
    let m = module(&snap, looper);
    assert_eq!(m.visual, "loops");
    assert_eq!(m.loops.len(), 4);
    assert!(m.loops.iter().all(|(s, _)| s == "empty"));
}
