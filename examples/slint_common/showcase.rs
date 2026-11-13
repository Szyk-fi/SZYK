//! The ROVE showcase film: a short piece of music played on the real apps, rendered offline.
//!
//! `cargo run --example slint_home_live -- --render-showcase OUTPUT_DIRECTORY` plays a scripted
//! performance on the real app engines (Pulsar drums, Voltage bass, Dexed electric piano, Plaits lead,
//! Anemone bells), mixes them with the real `MixBus`, and draws every video frame with the real
//! Slint console through the software renderer. Nothing is sampled or faked: it is the same code
//! the simulator runs, only clocked by the film instead of by a sound card and a window.
//!
//! Output: `showcase.wav` (the mix) and `showcase-silent.mp4` (the picture), muxed by the caller.
//! Set SHOWCASE_AUDIO_ONLY=1 to skip the picture while tuning the music.
use super::*;
use crate::apps::prism;
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Platform, PlatformError, WindowAdapter};
use slint::{PhysicalSize, Rgb8Pixel, SharedPixelBuffer};
use std::io::Write;

const SR: f32 = 48_000.0;
const BLOCK: usize = 400; // 120 Hz control rate

fn build_registry() -> (Registry, Arc<MixerBus>) {
    let mixer = Arc::new(MixerBus::new());
    let registry = Registry::new(registry::standard_context(
        Arc::new(AtomicF32::new(1000.0)),
        Arc::new(audio_devices::AudioDeviceState::new("Film".into())),
        Arc::new(AtomicF32::new(0.1)),
        Arc::new(AtomicF32::new(3.0)),
        Arc::new(ModBus::new()),
        Arc::new(AudioBus::new()),
        Arc::new(AtomicF32::new(1.0)),
        Arc::clone(&mixer),
        Arc::new(prism::PrismCcTargets::new()),
        Arc::new(std::sync::atomic::AtomicBool::new(false)),
        Arc::new(midi_map::MidiMap::new()),
        Arc::new(theme::ThemeColor::new(theme::ACCENT_DEFAULT_HUE, theme::ACCENT_DEFAULT_SAT, theme::ACCENT_DEFAULT_VAL)),
        Arc::new(theme::ThemeColor::new(theme::BG_DEFAULT_HUE, theme::BG_DEFAULT_SAT, theme::BG_DEFAULT_VAL)),
        Arc::new(note_bus::NoteBus::new()),
    ));
    (registry, mixer)
}

// ===================================================================================================
// Tracks: each song is a band (apps, their sounds and mixer levels) and a score (when each pad goes down).
// ===================================================================================================

#[derive(Clone, Debug)]
enum Ev {
    Splash(bool),
    Home(&'static str),
    Open(&'static str),
    PadOn(&'static str, &'static str),
    PadOff(&'static str, &'static str),
    RankOn(&'static str, usize),
    PadI(&'static str, usize),
    PadIOff(&'static str, usize),
    RankOff(&'static str, usize),
    Toggle(&'static str),
    Master(f32),
    End,
}

struct Film {
    beat: f64,
    t0: f64,
    events: Vec<(f64, Ev)>,
    caps: Vec<(f64, f64, String, String)>,
}

impl Film {
    fn new(bpm: f64) -> Self {
        Self { beat: 60.0 / bpm, t0: 8.4, events: Vec::new(), caps: Vec::new() }
    }
    fn at(&mut self, t: f64, e: Ev) {
        self.events.push((t, e));
    }
    fn bar_t(&self, n: usize) -> f64 {
        self.t0 + n as f64 * 4.0 * self.beat
    }
    /// A note by its pad label; `beat` counts from the downbeat of bar 0.
    fn note(&mut self, app: &'static str, label: &'static str, beat: f64, len: f64) {
        let t = self.t0 + beat * self.beat;
        self.at(t, Ev::PadOn(app, label));
        self.at(t + len * self.beat * 0.94, Ev::PadOff(app, label));
    }
    /// A note by the rank of its pad in pitch order (0 = lowest), for instruments whose labels follow a chosen scale.
    fn rank(&mut self, app: &'static str, rank: usize, beat: f64, len: f64) {
        let t = self.t0 + beat * self.beat;
        self.at(t, Ev::RankOn(app, rank));
        self.at(t + len * self.beat * 0.94, Ev::RankOff(app, rank));
    }
    /// A hit on pad `idx` (Chop's pads are samples, not notes). `beat` may be fractional for a loose, human feel.
    fn hit(&mut self, app: &'static str, idx: usize, beat: f64, len: f64) {
        let t = self.t0 + beat * self.beat;
        self.at(t, Ev::PadI(app, idx));
        self.at(t + len * self.beat, Ev::PadIOff(app, idx));
    }
    fn chord(&mut self, app: &'static str, labels: &[&'static str], beat: f64, len: f64) {
        for (i, l) in labels.iter().enumerate() {
            self.note(app, l, beat + i as f64 * 0.012, len); // a hair of strum
        }
    }
    fn intro(&mut self, first: &'static str) {
        self.at(0.0, Ev::Splash(true));
        self.at(2.0, Ev::Splash(false));
        self.at(4.0, Ev::Home(first));
        self.at(5.6, Ev::Open(first));
    }
    fn cut(&mut self, bar: usize, app: &'static str) {
        let t = self.bar_t(bar);
        self.at(t - 1.55, Ev::Home(app));
        self.at(t - 0.55, Ev::Open(app));
    }
    fn cap(&mut self, a: f64, b: f64, title: &str, line: &str) {
        self.caps.push((a, b, title.into(), line.into()));
    }
    fn fade(&mut self, from_bar: usize, secs: f64) {
        let t = self.bar_t(from_bar);
        for k in 0..40 {
            let x = k as f32 / 39.0;
            self.at(t + k as f64 * secs / 40.0, Ev::Master((1.0 - x).max(0.0).powf(1.6)));
        }
    }
    fn finish(&mut self, bar: usize) {
        let t = self.bar_t(bar);
        self.at(t + 1.0, Ev::End);
    }
}

#[derive(Clone)]
enum Op {
    Row(&'static str, i32),
    Press(&'static str),
    Open(&'static str),
    /// Turn a value row down to zero (detune rows): a showcase wants harmonious melodies.
    Zero(&'static str),
    /// Load these ROVE-pack samples onto Chop's first pads, in order.
    Kit(&'static [&'static str]),
    /// Turn a Hz-valued row down until it reads at or below this (a low-pass cutoff).
    Below(&'static str, f32),
}

struct Member {
    app: &'static str,
    ops: Vec<Op>,
    dials: Vec<(i32, i32)>,
    level: f32,
}

fn m(app: &'static str, level: f32, ops: Vec<Op>, dials: Vec<(i32, i32)>) -> Member {
    Member { app, ops, dials, level }
}

struct Track {
    slug: &'static str,
    members: Vec<Member>,
    film: Film,
}

fn plain(s: &str) -> &str {
    let t = s.trim();
    t.strip_prefix("> ").or_else(|| t.strip_prefix("v ")).unwrap_or(t).trim()
}

fn find_row(app: &dyn App, name: &str, group: bool) -> usize {
    app.slint_rows()
        .iter()
        .position(|r| plain(&r.0) == name && r.2 == group)
        .or_else(|| app.slint_rows().iter().position(|r| plain(&r.0) == name))
        .unwrap_or_else(|| panic!("no row {name}: {:?}", app.slint_rows().iter().map(|r| r.0.clone()).collect::<Vec<_>>()))
}

fn goto(app: &mut Box<dyn App>, row: usize) {
    let sel = app.slint_selected() as i32;
    app.tick(&Input { navigation_steps: row as i32 - sel, ..Default::default() });
}

fn apply(app: &mut Box<dyn App>, op: &Op) {
    match op {
        Op::Row(name, n) => {
            let r = find_row(app.as_ref(), name, false);
            goto(app, r);
            for _ in 0..n.abs() {
                app.tick(&Input { knob2: n.signum(), ..Default::default() });
                app.tick(&Input::default());
            }
        }
        Op::Press(name) => {
            let r = find_row(app.as_ref(), name, false);
            goto(app, r);
            app.tick(&Input { knob2_press: true, ..Default::default() });
        }
        Op::Zero(name) => {
            let Some(r) = app.slint_rows().iter().position(|r| plain(&r.0) == *name) else { return };
            goto(app, r);
            // The knob steps in multiples of an accelerating step (delta^1.6), so exact zero is rarely one step away:
            // probe one step, then greedily pick the turn that lands closest to zero.
            let val = |app: &Box<dyn App>| app.slint_rows()[r].1.split_whitespace().next().and_then(|t| t.trim_start_matches('+').parse::<f32>().ok()).unwrap_or(0.0);
            let turn = |app: &mut Box<dyn App>, d: i32| {
                app.tick(&Input { knob2: d, ..Default::default() });
                app.tick(&Input::default());
            };
            let v0 = val(app);
            if v0 != 0.0 {
                turn(app, -v0.signum() as i32);
                let unit = (val(app) - v0).abs().max(1e-4) / 1.0;
                // best sequence of up to four turns, by exhaustive search over the predicted steps
                let step = |d: i32| d.signum() as f32 * (d.unsigned_abs() as f32).powf(1.6) * unit;
                let ds: Vec<i32> = (-6..=6).filter(|d| *d != 0).collect();
                let v = val(app);
                let mut best: (f32, Vec<i32>) = (v.abs(), vec![]);
                for a in &ds {
                    for b in std::iter::once(&0).chain(ds.iter()) {
                        for c in std::iter::once(&0).chain(ds.iter()) {
                            let e = (v + step(*a) + if *b != 0 { step(*b) } else { 0.0 } + if *c != 0 { step(*c) } else { 0.0 }).abs();
                            if e < best.0 - 1e-6 {
                                best = (e, [*a, *b, *c].into_iter().filter(|d| *d != 0).collect());
                            }
                        }
                    }
                }
                for d in best.1 {
                    turn(app, d);
                }
            }
            println!("{name} -> {}", app.slint_rows()[r].1);
        }
        Op::Kit(_) => {}
        Op::Below(name, hz) => {
            let Some(r) = app.slint_rows().iter().position(|r| plain(&r.0) == *name) else { return };
            goto(app, r);
            let val = |app: &Box<dyn App>| app.slint_rows()[r].1.split_whitespace().next().and_then(|t| t.parse::<f32>().ok()).unwrap_or(0.0);
            for _ in 0..400 {
                if val(app) <= *hz {
                    break;
                }
                app.tick(&Input { knob2: -1, ..Default::default() });
                app.tick(&Input::default());
            }
            println!("{name} -> {}", app.slint_rows()[r].1);
        }
        Op::Open(name) => {
            let r = find_row(app.as_ref(), name, true);
            if app.slint_rows()[r].0.trim().starts_with('>') {
                goto(app, r);
                app.tick(&Input { knob1_press: true, ..Default::default() });
            }
        }
    }
}

/// Sets an instrument up the way a player would: a sound, a scale, a dial or two, then back to the play view.
fn dress_track(mem: &Member, app: &mut Box<dyn App>) {
    app.on_enter();
    if let Some(Op::Kit(names)) = mem.ops.iter().find(|o| matches!(o, Op::Kit(_))) {
        chop_kit_with(app, names);
        return;
    }
    app.tick(&Input { shoulder_press: [false, true], ..Default::default() }); // R1: menu
    for op in &mem.ops {
        apply(app, op);
    }
    goto(app, 0);
    app.tick(&Input { shoulder_press: [false, true], ..Default::default() }); // R1: back to play
    for (d, delta) in &mem.dials {
        edit_play_dial(app.as_mut(), *d, *delta);
    }
    if let Some(c) = app.play_column() {
        let mut ranked: Vec<(i32, String)> = c.pad_labels.iter().filter(|l| !l.is_empty()).map(|l| (note_midi(l), l.clone())).collect();
        ranked.sort();
        println!("{}: pads by pitch {:?}", mem.app, ranked.iter().map(|r| r.1.clone()).collect::<Vec<_>>());
    }
}

/// "A#3" -> MIDI note number (C-1 = 0); anything else sorts first.
fn note_midi(label: &str) -> i32 {
    let b = label.as_bytes();
    if b.is_empty() || !(b'A'..=b'G').contains(&b[0]) {
        return -1;
    }
    let base = match b[0] { b'C' => 0, b'D' => 2, b'E' => 4, b'F' => 5, b'G' => 7, b'A' => 9, _ => 11 };
    let (acc, rest) = if b.len() > 1 && b[1] == b'#' { (1, &label[2..]) } else { (0, &label[1..]) };
    rest.parse::<i32>().map(|o| (o + 1) * 12 + base + acc).unwrap_or(-1)
}

fn rank_pad(app: &dyn App, rank: usize) -> Option<usize> {
    let c = app.play_column()?;
    let mut ranked: Vec<(i32, usize)> = c.pad_labels.iter().enumerate().filter(|(_, l)| !l.is_empty()).map(|(i, l)| (note_midi(l), i)).collect();
    ranked.sort();
    ranked.get(rank).map(|r| r.1)
}

const GENERATE: &str = ">> GENERATE";

fn lofi() -> Track {
    let mut f = Film::new(82.0);
    f.intro("Pulsar");
    let bar = |n: usize| n as f64 * 4.0;
    f.at(f.t0, Ev::Toggle("Pulsar"));
    let chords: [&[&'static str]; 4] = [&["C3", "D#3", "G3", "A#3", "D4"], &["F3", "G#3", "C4", "D#4"], &["G#3", "A#3", "C4", "D#4"], &["G3", "A#3", "D4"]];
    let roots = ["C2", "F2", "G#2", "G2"];
    let leaps = ["G2", "C3", "D#3", "D3"];
    for cycle in 0..6 {
        for (i, notes) in chords.iter().enumerate() {
            let b = bar(2 + cycle * 4 + i);
            f.note("Voltage", roots[i], b, 1.3);
            f.note("Voltage", roots[i], b + 1.5, 0.45);
            f.note("Voltage", roots[i], b + 2.5, 0.7);
            f.note("Voltage", leaps[i], b + 3.5, 0.4);
            if cycle >= 1 {
                f.chord("Dexed", notes, b, 1.35);
                f.chord("Dexed", notes, b + 1.5, 0.45);
                f.chord("Dexed", notes, b + 3.0, 0.7);
            }
        }
    }
    let p1: [&[(&'static str, f64, f64)]; 4] = [
        &[("G4", 0.0, 1.0), ("A#4", 1.0, 0.5), ("C5", 1.5, 1.5), ("A#4", 3.5, 0.5)],
        &[("C5", 0.0, 1.0), ("D#5", 1.0, 0.5), ("C5", 1.5, 0.5), ("A#4", 2.0, 2.0)],
        &[("D#5", 0.0, 1.5), ("G5", 1.5, 0.5), ("F5", 2.0, 1.0), ("D#5", 3.0, 1.0)],
        &[("F5", 0.0, 1.0), ("G5", 1.0, 1.0), ("F5", 2.0, 0.5), ("C5", 3.0, 1.0)],
    ];
    let p2: [&[(&'static str, f64, f64)]; 4] = [
        &[("G5", 0.0, 1.0), ("A#5", 1.0, 0.5), ("G5", 1.5, 0.5), ("F5", 2.0, 1.0), ("D#5", 3.0, 1.0)],
        &[("C5", 0.0, 0.5), ("D#5", 0.5, 0.5), ("F5", 1.0, 1.5), ("G5", 2.5, 0.5), ("F5", 3.0, 1.0)],
        &[("G5", 0.0, 1.0), ("D#5", 1.0, 1.0), ("F5", 2.0, 0.5), ("D#5", 2.5, 0.5), ("C5", 3.0, 1.0)],
        &[("A#4", 0.0, 1.0), ("C5", 1.0, 1.0), ("F5", 2.0, 1.0), ("G5", 3.0, 1.5)],
    ];
    for (cycle, second) in [(2usize, false), (3, true), (4, false), (5, true)] {
        for i in 0..4 {
            let b = bar(2 + cycle * 4 + i);
            for (n, s, l) in if second { p2[i] } else { p1[i] } {
                f.note("Plaits", n, b + s, *l);
            }
        }
    }
    f.at(f.bar_t(14), Ev::Toggle("Anemone"));
    f.scenes(&[
        (0, "Pulsar", "Pulsar", "Generative drum machine · Lo-Fi, 82 BPM"),
        (2, "Voltage", "Voltage", "Analog synth · After Hours Sub, played from the pads"),
        (6, "Dexed", "Dexed", "Six-operator FM · Dream EP, a new ROVE factory voice"),
        (10, "Plaits", "Plaits", "The Plaits voice · String engine, scale-locked"),
        (14, "Anemone", "Anemone", "Generative orbits · C minor pentatonic, playing itself"),
        (18, "Mixer", "Mixer", "Five apps, one real-time engine"),
        (22, "Pulsar", "Everything together", "Every sound on this page is played on the real ROVE apps"),
    ], 25);
    f.fade(24, 2.0 * f.beat * 4.0);
    f.finish(26);
    Track {
        slug: "lofi",
        members: vec![
            m("Pulsar", 0.42, vec![Op::Row("Genre", 13), Op::Press(GENERATE)], vec![]),
            m("Voltage", 0.28, vec![Op::Row("Preset", 17)], vec![]),
            m("Dexed", 1.0, vec![Op::Row("Voice", 2)], vec![]),
            m("Plaits", 1.9, vec![Op::Open("Engine"), Op::Row("Engine", 11)], vec![(3, 10), (1, -2)]),
            m("Anemone", 2.4, vec![Op::Open("Shape 1"), Op::Row("Main scale", 1)], vec![]),
        ],
        film: f,
    }
}

impl Film {
    /// The picture and its captions: each scene is (first bar, app on screen, title, one line); a scene lasts until the
    /// next begins. The first is already on screen from the intro.
    fn scenes(&mut self, list: &[(usize, &'static str, &str, &str)], end_bar: usize) {
        for (i, (from, app, title, line)) in list.iter().enumerate() {
            if i > 0 {
                self.cut(*from, app);
            }
            let a = if i == 0 { 7.8 } else { self.bar_t(*from) - 0.45 };
            let last = i + 1 == list.len();
            let to = if last { end_bar } else { list[i + 1].0 };
            let b = self.bar_t(to) - if last { -0.3 } else { 1.7 };
            self.cap(a, b, title, line);
        }
        self.cap(4.2, 7.6, "ROVE", "One instrument for every idea");
        let t = self.bar_t(end_bar);
        self.at(t + 0.4, Ev::Splash(false));
        self.cap(t + 0.5, t + 3.9, "ROVE", "by SZYK");
    }
}

impl Film {
    /// A chord by pad ranks (semitones above the lowest C for chromatic keyboards), with a hair of strum.
    fn chord_r(&mut self, app: &'static str, ranks: &[usize], beat: f64, len: f64) {
        for (i, r) in ranks.iter().enumerate() {
            self.rank(app, *r, beat + i as f64 * 0.012, len);
        }
    }
    /// A tune: (rank, beat within the loop, length), repeated every `period` beats from `from_bar` for `bars` bars.
    fn tune(&mut self, app: &'static str, notes: &[(usize, f64, f64)], period: f64, from_bar: usize, bars: usize) {
        let mut b = from_bar as f64 * 4.0;
        let end = (from_bar + bars) as f64 * 4.0;
        while b + period <= end + 0.001 {
            for (r, s, l) in notes {
                self.rank(app, *r, b + s, *l);
            }
            b += period;
        }
    }
}

// ---- The showcase songs. Each one is a different set of voices; there are no bells, and detune is zeroed on every voice. ----

/// Voltage with its oscillator and unison detune at zero, then the given extras.
fn volt(preset: i32, extra: Vec<Op>) -> Vec<Op> {
    let mut v = vec![Op::Row("Preset", preset), Op::Open("Oscillators"), Op::Zero("Osc 2 Detune"), Op::Zero("Unison Detune")];
    v.extend(extra);
    v
}

// ---- Jungle: 165 BPM, F minor. Chopped breaks, a half-time sub, FM strings and a phase-distortion lead. ----
fn jungle() -> Track {
    let mut f = Film::new(165.0);
    f.intro("Pulsar");
    f.at(f.t0, Ev::Toggle("Pulsar"));
    // roots / fifths per bar of the 4-bar cycle: Fm Fm Db Eb (Voltage's sub range starts at C2)
    let roots = [5, 5, 1, 3];
    let fifths = [12, 12, 8, 10];
    let pads: [&[usize]; 4] = [&[5, 8, 12, 15], &[5, 8, 12, 15], &[1, 5, 8, 12], &[3, 7, 10, 14]];
    for bar in 4..44 {
        let b = bar as f64 * 4.0;
        let i = bar % 4;
        f.rank("Voltage", roots[i], b, 2.5);
        f.rank("Voltage", roots[i], b + 2.75, 0.5);
        f.rank("Voltage", fifths[i], b + 3.5, 0.45);
        if bar >= 8 {
            f.chord_r("Dexed", pads[i], b, 3.9);
        }
    }
    // Plaits' pads follow the key (F minor pentatonic from F3): rank 8 = C5, 9 = Eb5, 10 = F5, 11 = Ab5, 6 = Ab4
    let lead = [
        (8, 0.0, 1.0), (9, 1.0, 0.5), (10, 1.5, 1.5), (8, 3.5, 0.5), (9, 4.0, 1.0), (8, 5.0, 0.5), (6, 5.5, 2.5),
        (10, 8.0, 1.5), (11, 9.5, 0.5), (10, 10.0, 1.0), (9, 11.0, 1.0), (8, 12.0, 2.0), (6, 14.0, 1.0), (8, 15.0, 1.0),
    ];
    f.tune("Plaits", &lead, 16.0, 16, 28);
    f.scenes(&[
        (0, "Pulsar", "Pulsar", "Generative drum machine · Jungle, 165 BPM"),
        (4, "Voltage", "Voltage", "Analog synth · a half-time sub bass"),
        (8, "Dexed", "Dexed", "Six-operator FM · Strings, a new ROVE factory voice"),
        (16, "Plaits", "Plaits", "The Plaits voice · Phase Distortion engine, F minor"),
        (28, "Mixer", "Mixer", "Four apps, one real-time engine"),
        (34, "Pulsar", "Everything together", "Every sound on this page is played on the real ROVE apps"),
    ], 42);
    f.fade(39, 5.0);
    f.finish(43);
    Track {
        slug: "jungle",
        members: vec![
            m("Pulsar", 0.3, vec![Op::Row("Genre", 8), Op::Press(GENERATE)], vec![]),
            m("Voltage", 0.24, volt(17, vec![]), vec![]),
            m("Dexed", 0.18, vec![Op::Row("Voice", 22)], vec![]),
            m("Plaits", 0.21, vec![Op::Open("Engine"), Op::Row("Engine", -7), Op::Open("Piano Roll"), Op::Row("Root note", 5)], vec![(3, 8)]),
        ],
        film: f,
    }
}

// ---- Boom bap: 90 BPM, A minor. Chop plays a dusty drum kit and 808 bass from the ROVE pack, played loose like an MPC:
// snares a hair early, kicks a hair late, hats swung to about 62%. Wurlitzer-style keys, horn hits and a plucked line. ----
const BOOM_KIT: &[&str] = &[
    "Kick Dusty", "Kick Boom", "Snare Boom Bap", "Snare Dusty", "Hat Closed Dusty", "Hat Closed Loose", "Hat Open Dusty", "Clap Room",
    "Rim Click", "Shaker Short", "808 Bass A1", "808 Bass F1", "808 Bass G1", "808 Bass C1", "Cymbal Ride", "Tom Low",
];

/// Tiny deterministic jitter so the "human" timing is the same on every render.
fn jitter(i: usize, amount: f64) -> f64 {
    let x = (i as u64).wrapping_mul(2654435761).wrapping_add(97) >> 7;
    ((x % 1000) as f64 / 1000.0 - 0.5) * 2.0 * amount
}

fn boombap() -> Track {
    let mut f = Film::new(90.0);
    f.intro("Chop");
    // Am | F | G | Am as chromatic ranks above C3 (Dexed, Voltage); 808 pads A1 F1 G1 A1
    let chords: [&[usize]; 4] = [&[4, 7, 9, 11, 12], &[5, 9, 12, 14], &[5, 7, 11, 14], &[4, 7, 9, 11, 12]];
    let stabs: [&[usize]; 4] = [&[9, 12], &[9, 12], &[7, 11], &[9, 12]];
    let sub = [10usize, 11, 12, 10];
    for bar in 2..28 {
        let b = bar as f64 * 4.0;
        let i = (bar - 2) % 4;
        let n = bar * 16;
        f.hit("Chop", 0, b + 0.02, 0.4);
        f.hit("Chop", 1, b + 1.75 + jitter(n, 0.02), 0.4);
        f.hit("Chop", 0, b + 2.5 + jitter(n + 1, 0.02), 0.4);
        f.hit("Chop", 2, b + 1.0 - 0.035, 0.45);
        f.hit("Chop", 2, b + 3.0 - 0.03, 0.45);
        f.hit("Chop", 3, b + 3.75 + jitter(n + 2, 0.015), 0.25);
        if i == 3 {
            f.hit("Chop", 3, b + 2.19, 0.25);
        }
        for e in 0..8 {
            let t = b + e as f64 * 0.5;
            f.hit("Chop", 4, t + jitter(n + 3 + e, 0.012), 0.3);
            if e % 2 == 1 || e == 4 {
                f.hit("Chop", 5, t + 0.31 + jitter(n + 20 + e, 0.015), 0.25); // the swung off-16th
            }
        }
        if i % 2 == 1 {
            f.hit("Chop", 6, b + 3.5, 0.8);
        }
        if bar >= 4 {
            f.hit("Chop", sub[i], b + 0.02, 2.8);
            f.hit("Chop", sub[i], b + 3.25, 0.7);
        }
        if bar >= 6 {
            f.chord_r("Dexed", chords[i], b + 0.02, 1.5);
            f.chord_r("Dexed", chords[i], b + 2.58, 1.0); // a hair late, like a human on the swing
        }
        if bar >= 10 {
            f.chord_r("Voltage", stabs[i], b + 3.5, 0.3); // horn hit into the next bar
            if i % 2 == 0 {
                f.chord_r("Voltage", stabs[i], b + 1.5, 0.25);
            }
        }
    }
    // Plaits' pads follow the key (A minor pentatonic from A3): rank 5 = A4, 6 = C5, 7 = D5, 8 = E5, 4 = G4, 2 = D4, 3 = E4
    let lead = [
        (5, 0.0, 1.5), (6, 1.5, 0.5), (7, 2.0, 1.0), (8, 3.0, 1.0),
        (6, 4.0, 1.5), (5, 5.5, 0.5), (2, 6.0, 2.0),
        (7, 8.0, 1.0), (5, 9.0, 1.0), (4, 10.0, 1.0), (2, 11.0, 1.0),
        (3, 12.0, 1.5), (4, 13.5, 0.5), (6, 14.0, 2.0),
    ];
    f.tune("Plaits", &lead, 16.0, 14, 12);
    f.scenes(&[
        (0, "Chop", "Chop", "Sampler · a dusty kit from the ROVE pack, played loose like an MPC"),
        (4, "Chop", "808 bass", "The same sampler · 808 Bass pads under the beat"),
        (6, "Dexed", "Dexed", "Six-operator FM · Wurly, a new ROVE factory voice"),
        (10, "Voltage", "Voltage", "Analog synth · Chrome Brass, horn hits"),
        (14, "Plaits", "Plaits", "The Plaits voice · String engine, a plucked line in A minor"),
        (18, "Mixer", "Mixer", "Four apps, one real-time engine"),
        (22, "Chop", "Everything together", "Every sound on this page is played on the real ROVE apps"),
    ], 26);
    f.fade(25, 3.5);
    f.finish(27);
    Track {
        slug: "boombap",
        members: vec![
            m("Chop", 1.1, vec![Op::Kit(BOOM_KIT)], vec![]),
            m("Voltage", 0.78, volt(4, vec![]), vec![]),
            m("Dexed", 0.45, vec![Op::Row("Voice", 3)], vec![]),
            m("Plaits", 2.4, vec![Op::Open("Engine"), Op::Row("Engine", 11), Op::Open("Piano Roll"), Op::Row("Root note", 9)], vec![(3, 6)]),
        ],
        film: f,
    }
}

// ---- Funk: 100 BPM, E dorian vamp (Em7 / A7). Pulsar's Funk groove, a clavinet comping in sixteenths, a mono bass, synth horn hits. ----
fn funk() -> Track {
    let mut f = Film::new(100.0);
    f.intro("Pulsar");
    f.at(f.t0, Ev::Toggle("Pulsar"));
    // chords as ranks above C3 (Dexed clav); bass pads C2-based (E2 = rank 4, A2 = 9)
    let clav: [&[usize]; 2] = [&[4, 7, 11, 14], &[4, 7, 9, 13]];
    let bass: [&[(usize, f64, f64)]; 2] = [
        &[(4, 0.0, 0.5), (4, 0.75, 0.25), (7, 1.5, 0.25), (4, 2.0, 0.5), (9, 3.0, 0.25), (7, 3.5, 0.25)],
        &[(9, 0.0, 0.5), (9, 0.75, 0.25), (12, 1.5, 0.25), (9, 2.0, 0.5), (7, 3.0, 0.25), (9, 3.5, 0.25)],
    ];
    // Plaits pads follow E minor pentatonic from E3: rank 5 = E4, 8 = B4, 6 = G4, 7 = A4, 10 = D5
    let horns: [&[(&[usize], f64, f64)]; 2] = [
        &[(&[5, 8], 1.0, 0.3), (&[5, 8], 3.5, 0.3)],
        &[(&[7, 10], 1.0, 0.3), (&[7, 10], 2.5, 0.3), (&[7, 10], 3.5, 0.3)],
    ];
    for bar in 2..24 {
        let b = bar as f64 * 4.0;
        let i = (bar / 2) % 2;
        for (r, s, l) in bass[i] {
            f.rank("Voltage", *r, b + s, *l);
        }
        if bar >= 4 {
            for (s, l) in [(0.75, 0.2), (1.5, 0.2), (2.25, 0.2), (3.25, 0.2), (3.75, 0.2)] {
                f.chord_r("Dexed", clav[i], b + s, l);
            }
        }
        if bar >= 8 {
            for (rs, s, l) in horns[i] {
                f.chord_r("Plaits", rs, b + s, *l);
            }
        }
    }
    f.scenes(&[
        (0, "Pulsar", "Pulsar", "Generative drum machine · Funk, 100 BPM"),
        (2, "Voltage", "Voltage", "Analog synth · Night Drive Bass, a mono funk line"),
        (4, "Dexed", "Dexed", "Six-operator FM · Clav, comping in sixteenths"),
        (8, "Plaits", "Plaits", "The Plaits voice · Waveshaper engine, short horn hits"),
        (14, "Mixer", "Mixer", "Four apps, one real-time engine"),
        (18, "Pulsar", "Everything together", "Every sound on this page is played on the real ROVE apps"),
    ], 22);
    f.fade(21, 3.0);
    f.finish(23);
    Track {
        slug: "funk",
        members: vec![
            m("Pulsar", 0.4, vec![Op::Row("Genre", 20), Op::Press(GENERATE)], vec![]),
            m("Voltage", 0.38, volt(1, vec![]), vec![]),
            m("Dexed", 1.1, vec![Op::Row("Voice", 14)], vec![]),
            m("Plaits", 0.4, vec![Op::Open("Engine"), Op::Row("Engine", 1), Op::Open("Piano Roll"), Op::Row("Root note", 4)], vec![(3, -4)]),
        ],
        film: f,
    }
}

// ---- Synthpop: 128 BPM, D major. Electro drums, a pulsing FM bass, held chords arpeggiated through a low-pass, a hook. ----
fn synthpop() -> Track {
    let mut f = Film::new(128.0);
    f.intro("Pulsar");
    f.at(f.t0, Ev::Toggle("Pulsar"));
    // D | Bm | G | A. Dexed's bass plays an octave down (Octave -1); chords for Voltage's arpeggiator are held for the bar.
    let bass_roots = [2, 11, 7, 9];
    let bass_fifths = [9, 6, 14, 4];
    let arp: [&[usize]; 4] = [&[2, 6, 9, 14], &[6, 11, 14], &[7, 11, 14], &[4, 9, 13]];
    for bar in 2..34 {
        let b = bar as f64 * 4.0;
        let i = (bar - 2) % 4;
        for e in 0..8 {
            let r = if e == 7 { bass_fifths[i] } else { bass_roots[i] };
            f.rank("Dexed", r, b + e as f64 * 0.5, 0.42);
        }
        if bar >= 6 {
            f.chord_r("Voltage", arp[i], b, 3.9);
        }
    }
    let hook = [
        (12, 0.0, 1.0), (13, 1.0, 0.5), (12, 1.5, 0.5), (11, 2.0, 1.0), (10, 3.0, 1.0),
        (9, 4.0, 1.0), (10, 5.0, 0.5), (11, 5.5, 0.5), (10, 6.0, 2.0),
        (8, 8.0, 1.0), (10, 9.0, 1.0), (9, 10.0, 1.0), (10, 11.0, 1.0),
        (11, 12.0, 1.0), (12, 13.0, 0.5), (11, 13.5, 0.5), (10, 14.0, 1.0), (9, 15.0, 1.0),
    ];
    f.tune("Plaits", &hook, 16.0, 10, 20);
    f.scenes(&[
        (0, "Pulsar", "Pulsar", "Generative drum machine · Electro, 128 BPM"),
        (2, "Dexed", "Dexed", "Six-operator FM · FM Bass, a new ROVE factory voice"),
        (6, "Voltage", "Voltage", "Analog synth · Neon Arp through a low-pass filter, held chords"),
        (10, "Plaits", "Plaits", "The Plaits voice · Wavetable engine, D major"),
        (22, "Mixer", "Mixer", "Four apps, one real-time engine"),
        (26, "Pulsar", "Everything together", "Every sound on this page is played on the real ROVE apps"),
    ], 32);
    f.fade(30, 3.0);
    f.finish(33);
    Track {
        slug: "synthpop",
        members: vec![
            m("Pulsar", 0.36, vec![Op::Row("Genre", 19), Op::Press(GENERATE)], vec![]),
            m("Voltage", 0.28, volt(0, vec![Op::Open("Filter"), Op::Below("Cutoff", 650.0)]), vec![]),
            m("Dexed", 2.1, vec![Op::Row("Voice", 18), Op::Row("Octave", -1)], vec![]),
            m("Plaits", 0.56, vec![Op::Open("Engine"), Op::Row("Engine", 5), Op::Open("Piano Roll"), Op::Row("Root note", 2), Op::Row("Main scale", -1)], vec![]),
        ],
        film: f,
    }
}

// ---- Ambient: 60 BPM, C major. No drums: warm pad chords, a choir drone, a slow melody, and a bed of vinyl crackle on Chop. ----
fn ambient() -> Track {
    let mut f = Film::new(60.0);
    f.intro("Dexed");
    // Cmaj9 | Am9 | Fmaj7(add9) | G6/9, two bars (8 beats) each
    let chords: [&[usize]; 4] = [&[0, 4, 7, 11, 14], &[4, 7, 9, 11, 12], &[5, 7, 9, 12], &[7, 9, 11, 14]];
    let drone = [0, 9, 5, 7];
    for step in 0..10 {
        let b = step as f64 * 8.0;
        let i = step % 4;
        f.chord_r("Dexed", chords[i], b, 7.9);
        if step >= 2 {
            f.rank("Voltage", drone[i], b, 7.9);
        }
        for k in 0..2 {
            f.hit("Chop", 0, b + k as f64 * 4.0 + 0.01, 3.95);
        }
    }
    let line = [(12, 2.0, 3.0), (11, 6.0, 2.5), (10, 10.0, 3.0), (12, 13.0, 2.0), (14, 18.0, 3.0), (13, 22.0, 2.5), (11, 26.0, 3.0), (12, 29.0, 2.0)];
    f.tune("Plaits", &line, 32.0, 8, 12);
    f.scenes(&[
        (0, "Dexed", "Dexed", "Six-operator FM · Warm Pad, slow chords"),
        (4, "Voltage", "Voltage", "Analog synth · Tape Choir, a drone under the chords"),
        (8, "Plaits", "Plaits", "The Plaits voice · Wavetable engine, a slow melody"),
        (12, "Chop", "Chop", "Sampler · vinyl crackle from the ROVE pack, under everything"),
        (16, "Mixer", "Mixer", "Four apps, one real-time engine"),
    ], 19);
    f.fade(17, 8.0);
    f.finish(20);
    Track {
        slug: "ambient",
        members: vec![
            m("Dexed", 0.28, vec![Op::Row("Voice", 23)], vec![]),
            m("Voltage", 0.31, volt(13, vec![]), vec![]),
            m("Plaits", 0.84, vec![Op::Open("Engine"), Op::Row("Engine", 5), Op::Open("Piano Roll"), Op::Row("Main scale", -1)], vec![(3, 14)]),
            m("Chop", 1.0, vec![Op::Kit(&["Vinyl Crackle Loop A"])], vec![]),
        ],
        film: f,
    }
}

// ---- Deep house: 120 BPM, C minor. Off-beat brass stabs, a plucked bass and a waveshaped hook. ----
fn deephouse() -> Track {
    let mut f = Film::new(120.0);
    f.intro("Pulsar");
    f.at(f.t0, Ev::Toggle("Pulsar"));
    // Cm7 | Ab | Eb | Bb (ranks above C3)
    let stabs: [&[usize]; 4] = [&[0, 3, 7, 10], &[8, 12, 15], &[3, 7, 10], &[5, 10, 14]];
    let roots = [0, 8, 3, 10];
    for bar in 2..34 {
        let b = bar as f64 * 4.0;
        let i = (bar - 2) % 4;
        f.rank("Dexed", roots[i], b, 0.8);
        for (s, l) in [(1.5, 0.4), (2.5, 0.4), (3.5, 0.4)] {
            f.rank("Dexed", roots[i], b + s, l);
        }
        if bar >= 6 {
            for s in [0.5, 1.5, 2.5, 3.5] {
                f.chord_r("Voltage", stabs[i], b + s, 0.35);
            }
        }
    }
    let hook = [
        (10, 0.0, 0.75), (13, 1.0, 0.5), (11, 1.5, 0.5), (10, 2.0, 1.0), (9, 3.5, 0.5),
        (8, 4.0, 0.75), (10, 5.0, 0.5), (11, 5.5, 1.0), (10, 7.0, 1.0),
        (11, 8.0, 0.75), (13, 9.0, 0.5), (12, 9.5, 0.5), (11, 10.0, 1.0), (9, 11.5, 0.5),
        (10, 12.0, 0.75), (9, 13.0, 0.5), (8, 13.5, 0.5), (9, 14.0, 2.0),
    ];
    f.tune("Plaits", &hook, 16.0, 10, 20);
    f.scenes(&[
        (0, "Pulsar", "Pulsar", "Generative drum machine · Deep House, 120 BPM"),
        (2, "Dexed", "Dexed", "Six-operator FM · Pluck Bass, a new ROVE factory voice"),
        (6, "Voltage", "Voltage", "Analog synth · Chrome Brass, off-beat stabs"),
        (10, "Plaits", "Plaits", "The Plaits voice · Waveshaper engine, C minor"),
        (22, "Mixer", "Mixer", "Four apps, one real-time engine"),
        (26, "Pulsar", "Everything together", "Every sound on this page is played on the real ROVE apps"),
    ], 32);
    f.fade(30, 3.0);
    f.finish(33);
    Track {
        slug: "deephouse",
        members: vec![
            m("Pulsar", 0.36, vec![Op::Row("Genre", 1), Op::Press(GENERATE)], vec![]),
            m("Voltage", 0.72, volt(4, vec![]), vec![]),
            m("Dexed", 4.2, vec![Op::Row("Voice", 16)], vec![]),
            m("Plaits", 0.31, vec![Op::Open("Engine"), Op::Row("Engine", 1), Op::Open("Piano Roll")], vec![(3, 6)]),
        ],
        film: f,
    }
}

fn track_by_name(name: &str) -> Track {
    match name {
        "jungle" => jungle(),
        "boombap" => boombap(),
        "synthpop" => synthpop(),
        "ambient" => ambient(),
        "deephouse" => deephouse(),
        "funk" => funk(),
        _ => lofi(),
    }
}

struct Player {
    name: &'static str,
    app: Box<dyn App>,
    held: [bool; 16],
}

fn pad_of(app: &dyn App, label: &str) -> Option<usize> {
    app.play_column()?.pad_labels.iter().position(|l| l == label)
}

fn step(app: &mut Box<dyn App>, row: usize, steps: usize) {
    let sel = app.slint_selected() as i32;
    app.tick(&Input { navigation_steps: row as i32 - sel, ..Default::default() });
    for _ in 0..steps {
        app.tick(&Input { knob2: 1, ..Default::default() });
        app.tick(&Input::default());
    }
}

fn row_of(app: &dyn App, name: &str) -> usize {
    app.slint_rows().iter().position(|r| r.0.trim() == name).unwrap_or_else(|| panic!("no row {name}"))
}

/// Sets up each instrument the way a player would: a sound, then back to the play view.
fn dress(name: &'static str, app: &mut Box<dyn App>) {
    app.on_enter();
    app.tick(&Input { shoulder_press: [false, true], ..Default::default() }); // R1: menu
    match name {
        "Pulsar" => {
            step(app, row_of(app.as_ref(), "Genre"), 13); // Lo-Fi
            // the genre only picks the kit and tempo once GENERATE has run on it
            let g = app.slint_rows().iter().position(|r| r.0.trim().contains("GENERATE")).unwrap();
            app.tick(&Input { navigation_steps: g as i32 - app.slint_selected() as i32, ..Default::default() });
            app.tick(&Input { knob2_press: true, ..Default::default() });
            println!("Pulsar: {:?}", app.slint_rows().iter().filter(|r| r.0.contains("Groove") || r.0.contains("Genre")).collect::<Vec<_>>());
        }
        "Voltage" => step(app, row_of(app.as_ref(), "Preset"), 17), // After Hours Sub
        "Dexed" => step(app, row_of(app.as_ref(), "Voice"), 2), // Dream EP
        "Plaits" => {
            app.tick(&Input { knob1_press: true, ..Default::default() }); // open the Engine group
            let at = app.slint_rows().iter().position(|r| r.0 == "Engine").unwrap();
            step(app, at, 11); // Virtual Analog -> String
            println!("Plaits engine: {}", app.slint_rows()[at].1);
            app.tick(&Input { shoulder_press: [false, true], ..Default::default() });
            edit_play_dial(app.as_mut(), 3, 10); // Decay: let the plucks ring
            edit_play_dial(app.as_mut(), 1, -2); // Brightness: a little warmer
            app.tick(&Input { shoulder_press: [false, true], ..Default::default() });
        }
        "Anemone" => {
            app.tick(&Input { navigation_steps: 1, ..Default::default() });
            app.tick(&Input { knob1_press: true, ..Default::default() });
            let r = row_of(app.as_ref(), "Main scale");
            step(app, r, 1); // Major -> Minor pentatonic
            println!("Anemone scale: {}", app.slint_rows()[r].1);
            // park the cursor on the first row, so the play view shows the orbits and not the scale picker
            app.tick(&Input { navigation_steps: -(app.slint_selected() as i32), ..Default::default() });
        }
        _ => {}
    }
    app.tick(&Input { shoulder_press: [false, true], ..Default::default() }); // R1: back to play
    println!("{name}: dials {:?}", app.play_column().map(|c| c.dials.iter().map(|d| format!("{}={}", d.label, d.value)).collect::<Vec<_>>()));
}

fn show_app(ui: &LiveHomeScreen, name: &str, app: &mut Box<dyn App>, held: [bool; 16]) {
    ui.set_splash_active(false);
    ui.set_on_home(false);
    let (rows, selected, above, below) = app.slint_windowed_rows(VISIBLE_ROWS);
    ui.set_row_names(Rc::new(slint::VecModel::from(rows.iter().map(|r| r.0.clone().into()).collect::<Vec<slint::SharedString>>())).into());
    ui.set_row_values(Rc::new(slint::VecModel::from(rows.iter().map(|r| r.1.clone().into()).collect::<Vec<slint::SharedString>>())).into());
    ui.set_row_is_group(Rc::new(slint::VecModel::from(rows.iter().map(|r| r.2).collect::<Vec<bool>>())).into());
    ui.set_selected_row(selected as i32);
    ui.set_more_above(above);
    ui.set_more_below(below);
    ui.set_active_app_name(name.into());
    ui.set_grid_mode_label(app.grid_mode_label().unwrap_or("").into());
    ui.set_transport_action(app.transport_action().unwrap_or("").into());
    ui.set_hint_text(app.hint().into());
    ui.set_pad_lock_available(app.supports_pad_lock());
    let levels = app.slint_levels(VISIBLE_ROWS);
    ui.set_row_levels(Rc::new(slint::VecModel::from(levels.into_iter().map(|l| l.unwrap_or(-1.0)).collect::<Vec<_>>())).into());
    ui.set_transport_label(match app.running() { Some(true) => "RUNNING", Some(false) => "STOPPED", None => "" }.into());
    let (bg, ink, accent, _) = app_palette(name).unwrap_or((slint::Color::from_rgb_u8(20, 25, 31), slint::Color::from_rgb_u8(231, 237, 244), slint::Color::from_rgb_u8(165, 188, 233), slint::Color::from_rgb_u8(137, 148, 170)));
    ui.set_live_bg(bg);
    ui.set_live_ink(ink);
    ui.set_live_accent(accent);
    apply_scale_visual(ui, app.slint_scale_info());
    apply_play_column(ui, app.play_column());
    apply_instrument_visual(ui, app.slint_extra());
    let pads = pad_lights::compose(app.grid_led_overlay(), held);
    let colors: Vec<slint::Color> = pads.iter().map(|&c| { let (r, g, b) = pad_lights::rgb(c); slint::Color::from_rgb_u8(r, g, b) }).collect();
    ui.set_live_pad_colors(Rc::new(slint::VecModel::from(colors)).into());
}

fn write_wav(path: &str, samples: &[f32]) {
    let spec = hound::WavSpec { channels: 2, sample_rate: SR as u32, bits_per_sample: 32, sample_format: hound::SampleFormat::Float };
    let mut w = hound::WavWriter::create(path, spec).unwrap();
    for s in samples {
        w.write_sample(*s).unwrap();
    }
    w.finalize().unwrap();
}

pub fn render(directory: &str) {
    let track = track_by_name(&std::env::var("SHOWCASE_TRACK").unwrap_or_default());
    let fps: usize = std::env::var("SHOWCASE_FPS").ok().and_then(|s| s.parse().ok()).unwrap_or(30);
    let directory = &format!("{directory}/{}", track.slug);
    struct FilmPlatform(Rc<MinimalSoftwareWindow>, Rc<std::cell::Cell<std::time::Duration>>);
    impl Platform for FilmPlatform {
        fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
            Ok(self.0.clone())
        }
        fn duration_since_start(&self) -> std::time::Duration {
            self.1.get()
        }
    }
    let audio_only = std::env::var("SHOWCASE_AUDIO_ONLY").is_ok();
    std::fs::create_dir_all(directory).unwrap();
    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    let clock = Rc::new(std::cell::Cell::new(std::time::Duration::ZERO));
    slint::platform::set_platform(Box::new(FilmPlatform(window.clone(), clock.clone()))).unwrap();
    window.set_size(PhysicalSize::new(1460, 656));
    let ui = LiveHomeScreen::new().unwrap();
    ui.set_preview_render(false);
    ui.set_audio_connected(true);
    ui.show().unwrap();

    sandbox_media(directory);
    let (registry, mixer) = build_registry();
    let manifests = manifest::discover(std::path::Path::new(APPS_DIR));
    let all_names: Vec<String> = manifests.iter().map(|m| m.name.clone()).collect();
    launcher::install_catalog(manifests.iter().map(|m| (m.name.clone(), m.category.clone(), m.description.clone())));

    let master = Arc::new(AtomicF32::new(1.0));
    let bus = audio::MixBus::new(Arc::clone(&master));
    let mut players: Vec<Player> = Vec::new();
    let mixer_member = m("Mixer", 1.0, vec![], vec![]);
    for mem in track.members.iter().chain(std::iter::once(&mixer_member)) {
        let mf = manifests.iter().find(|x| x.name == mem.app).unwrap();
        let mut app = registry.build(std::slice::from_ref(mf)).pop().unwrap().1;
        if mem.app == "Mixer" { app.on_enter(); } else { dress_track(mem, &mut app); }
        if let Some(p) = app.audio_processor() {
            bus.add(p);
        }
        players.push(Player { name: mem.app, app, held: [false; 16] });
    }
    println!("mixer channels: {:?}", mixer.names());
    // Balance: the band, not a sound check. (Levels are the Mixer app's own faders.)
    for mem in &track.members {
        if let Some(i) = mixer.names().iter().position(|n| n == mem.app) {
            if let Some(l) = mixer.level(i) {
                let solo = std::env::var("SHOWCASE_SOLO").ok();
                l.set(if solo.as_deref().is_some_and(|s| s != mem.app) { 0.0 } else { mem.level });
            }
        }
    }

    // Scores are written part by part, so put the events in time order (stable: an off at the same instant stays after its on).
    let mut track = track;
    track.film.events.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    let film = &track.film;
    let total_secs = film.events.last().map(|e| e.0).unwrap_or(0.0) + 1.0;
    let total_blocks = (total_secs * SR as f64 / BLOCK as f64).ceil() as usize;
    let blocks_per_frame = (SR as usize / BLOCK) / fps;
    println!("film: {:.1} s, {} blocks", total_secs, total_blocks);

    let mut ffmpeg = if audio_only {
        None
    } else {
        let out = format!("{directory}/showcase-silent.mp4");
        Some(
            std::process::Command::new("ffmpeg")
                .args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", "1460x656", "-r", &fps.to_string(), "-i", "-"])
                .args(["-c:v", "libx264", "-preset", "slow", "-crf", "15", "-pix_fmt", "yuv420p", &out])
                .stdin(std::process::Stdio::piped())
                .spawn()
                .expect("ffmpeg"),
        )
    };
    let mut pixels = SharedPixelBuffer::<Rgb8Pixel>::new(1460, 656);

    enum View {
        Splash(bool),
        Home(&'static str),
        App(&'static str),
    }
    let mut view = View::Splash(true);
    let mut next = 0usize;
    let mut wav: Vec<f32> = Vec::with_capacity(total_blocks * BLOCK * 2);
    let mut buf = vec![0.0f32; BLOCK * 2];
    let mut ended = false;
    let mut counts: std::collections::BTreeMap<&str, usize> = std::collections::BTreeMap::new();
    for b in 0..total_blocks {
        let t = (b * BLOCK) as f64 / SR as f64;
        while next < film.events.len() && film.events[next].0 <= t {
            match &film.events[next].1 {
                Ev::Splash(szyk) => view = View::Splash(*szyk),
                Ev::Home(n) => view = View::Home(n),
                Ev::Open(n) => view = View::App(n),
                Ev::Toggle(n) => {
                    if let Some(p) = players.iter_mut().find(|p| p.name == *n) {
                        p.app.toggle_running();
                    }
                }
                Ev::PadOn(n, l) | Ev::PadOff(n, l) => {
                    let on = matches!(film.events[next].1, Ev::PadOn(..));
                    if let Some(p) = players.iter_mut().find(|p| p.name == *n) {
                        match pad_of(p.app.as_ref(), l) {
                            Some(i) => p.held[i] = on,
                            None => println!("!! {n} has no pad {l}"),
                        }
                    }
                }
                Ev::RankOn(n, r) | Ev::RankOff(n, r) => {
                    let on = matches!(film.events[next].1, Ev::RankOn(..));
                    if let Some(p) = players.iter_mut().find(|p| p.name == *n) {
                        match rank_pad(p.app.as_ref(), *r) {
                            Some(i) => {
                                p.held[i] = on;
                                if on { *counts.entry(*n).or_insert(0usize) += 1; }
                            }
                            None => println!("!! {n} has no pad of rank {r}"),
                        }
                    }
                }
                Ev::PadI(n, i) | Ev::PadIOff(n, i) => {
                    let on = matches!(film.events[next].1, Ev::PadI(..));
                    if let Some(p) = players.iter_mut().find(|p| p.name == *n) {
                        p.held[*i] = on;
                    }
                }
                Ev::Master(v) => master.set(*v),
                Ev::End => ended = true,
            }
            next += 1;
        }
        if ended {
            break;
        }
        for p in players.iter_mut() {
            let input = Input { grid: p.held, ..Default::default() };
            p.app.tick(&input);
        }
        buf.fill(0.0);
        bus.process(&mut buf, 2, SR);
        wav.extend_from_slice(&buf);

        if !audio_only && b % blocks_per_frame == 0 {
            clock.set(std::time::Duration::from_secs_f64(t));
            match &view {
                View::Splash(szyk) => {
                    ui.set_live_bg(slint::Color::from_rgb_u8(6, 8, 8));
                    let off: Vec<slint::Color> = (0..16).map(|_| slint::Color::from_rgb_u8(35, 35, 35)).collect();
                    ui.set_live_pad_colors(Rc::new(slint::VecModel::from(off)).into());
                    ui.set_splash_active(true);
                    ui.set_splash_is_szyk(*szyk);
                    ui.set_splash_image(logo_to_slint_image(if *szyk { &startup_logo::SZYK } else { &startup_logo::ROVE }));
                }
                View::Home(sel) => {
                    ui.set_splash_active(false);
                    ui.set_on_home(true);
                    ui.set_transport_action("".into());
                    ui.set_hint_text(crate::app::hints::HOME.into());
                    ui.set_live_bg(slint::Color::from_rgb_u8(11, 11, 12));
                    ui.set_live_ink(slint::Color::from_rgb_u8(237, 237, 237));
                    ui.set_live_accent(slint::Color::from_rgb_u8(255, 218, 138));
                    let idx = all_names.iter().position(|n| n == sel).unwrap_or(0);
                    let start = idx.saturating_sub(2).min(all_names.len().saturating_sub(6));
                    let visible: Vec<usize> = (start..(start + 6).min(all_names.len())).collect();
                    ui.set_home_names(Rc::new(slint::VecModel::from(visible.iter().map(|i| slint::SharedString::from(all_names[*i].as_str())).collect::<Vec<_>>())).into());
                    ui.set_home_ids(Rc::new(slint::VecModel::from(visible.iter().map(|i| *i as i32).collect::<Vec<_>>())).into());
                    ui.set_home_running(Rc::new(slint::VecModel::from(visible.iter().map(|i| players.iter().any(|p| p.name == all_names[*i] && p.app.running() == Some(true))).collect::<Vec<_>>())).into());
                    ui.set_home_category(0);
                    ui.set_home_count(all_names.len() as i32);
                    ui.set_home_total(all_names.len() as i32);
                    ui.set_home_title(sel.to_string().into());
                    ui.set_home_description(launcher::description(sel).into());
                    ui.set_home_family(launcher::CATEGORIES[launcher::category(sel)].into());
                    ui.set_home_selected((idx - start) as i32);
                    ui.set_home_more_above(start > 0);
                    ui.set_home_more_below(start + 6 < all_names.len());
                    ui.set_pad_lock_available(false);
                    let pads: Vec<slint::Color> = (0..16).map(|_| slint::Color::from_rgb_u8(35, 35, 35)).collect();
                    ui.set_live_pad_colors(Rc::new(slint::VecModel::from(pads)).into());
                }
                View::App(n) => {
                    let p = players.iter_mut().find(|p| p.name == *n).unwrap();
                    show_app(&ui, n, &mut p.app, p.held);
                }
            }
            slint::platform::update_timers_and_animations();
            window.request_redraw();
            window.draw_if_needed(|renderer| {
                renderer.render(pixels.make_mut_slice(), 1460);
            });
            if let Some(child) = ffmpeg.as_mut() {
                child.stdin.as_mut().unwrap().write_all(pixels.as_bytes()).unwrap();
            }
        }
        if b % 2000 == 0 {
            println!("  {:.0}%  t={:.1}s", 100.0 * b as f32 / total_blocks as f32, t);
        }
    }
    if let Some(mut child) = ffmpeg {
        drop(child.stdin.take());
        child.wait().unwrap();
    }
    println!("rank notes played: {counts:?}");
    write_wav(&format!("{directory}/showcase.wav"), &wav);
    let caps: Vec<String> = film.caps.iter().map(|c| format!("[{:.2},{:.2},{:?},{:?}]", c.0, c.1, c.2, c.3)).collect();
    std::fs::write(format!("{directory}/caps.json"), format!("[{}]", caps.join(","))).unwrap();
    println!("wrote {directory}/showcase.wav ({:.1} s)", wav.len() as f32 / 2.0 / SR);
}

/// One still per app: each plays for a couple of seconds so waveforms, orbits and step grids are live, then its
/// console and its bare 800x480 screen are saved. `names` empty = the whole shortlist.
pub fn stills(directory: &str) {
    struct StillPlatform(Rc<MinimalSoftwareWindow>, Rc<std::cell::Cell<std::time::Duration>>);
    impl Platform for StillPlatform {
        fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
            Ok(self.0.clone())
        }
        fn duration_since_start(&self) -> std::time::Duration {
            self.1.get()
        }
    }
    std::fs::create_dir_all(directory).unwrap();
    // Sorter and Chop scan a media folder: give them only the ROVE sample pack, so the pictures never show anyone
    // else's file names.
    sandbox_media(directory);
    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    let clock = Rc::new(std::cell::Cell::new(std::time::Duration::ZERO));
    slint::platform::set_platform(Box::new(StillPlatform(window.clone(), clock.clone()))).unwrap();
    window.set_size(PhysicalSize::new(1460, 656));
    let ui = LiveHomeScreen::new().unwrap();
    ui.set_preview_render(false);
    ui.set_audio_connected(true);
    ui.show().unwrap();
    let manifests = manifest::discover(std::path::Path::new(APPS_DIR));
    launcher::install_catalog(manifests.iter().map(|m| (m.name.clone(), m.category.clone(), m.description.clone())));
    let mut pixels = SharedPixelBuffer::<Rgb8Pixel>::new(1460, 656);
    let save = |window: &MinimalSoftwareWindow, pixels: &mut SharedPixelBuffer<Rgb8Pixel>, slug: &str| {
        slint::platform::update_timers_and_animations();
        window.request_redraw();
        window.draw_if_needed(|renderer| {
            renderer.render(pixels.make_mut_slice(), 1460);
        });
        let write = |path: String, w: u32, h: u32, data: &[u8]| {
            let mut enc = png::Encoder::new(std::io::BufWriter::new(std::fs::File::create(path).unwrap()), w, h);
            enc.set_color(png::ColorType::Rgb);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header().unwrap().write_image_data(data).unwrap();
        };
        write(format!("{directory}/{slug}-console.png"), 1460, 656, pixels.as_bytes());
        let mut screen = Vec::with_capacity(800 * 480 * 3);
        for y in 92..572 {
            let start = (y * 1460 + 208) * 3;
            screen.extend_from_slice(&pixels.as_bytes()[start..start + 800 * 3]);
        }
        write(format!("{directory}/{slug}.png"), 800, 480, &screen);
    };
    let mut stills_time = 0.0f64; // the Slint clock only ever moves forward
    let only = std::env::var("SHOWCASE_APPS").ok();
    let list: Vec<&str> = match &only {
        Some(s) => s.split(',').collect(),
        None => vec![
            "Plaits", "Pulsar", "Voltage", "Dexed", "Anemone", "Chop", "Sorter", "Clouds", "Beads", "Umbra", "Nebula", "Constellation", "Dream",
            "Orbit", "Vector Filter", "Vistas", "Turing Machine", "Scope", "Norns", "O&C", "Teletype", "Timbre Map", "Wisp", "Chordsmith",
        ],
    };
    for name in list {
        let Some(m) = manifests.iter().find(|m| m.name == name) else { println!("skip {name}"); continue };
        let (registry, _mixer) = build_registry();
        let mut app = registry.build(std::slice::from_ref(m)).pop().unwrap().1;
        let n: &'static str = Box::leak(name.to_string().into_boxed_str());
        app.on_enter();
        let mut dsp = app.audio_processor();
        if matches!(name, "Plaits" | "Dexed" | "Voltage" | "Anemone" | "Orbit" | "Constellation" | "Dream" | "Nebula" | "Vistas" | "Pulsar" | "Turing Machine") {
            dress_play(n, &mut app);
        }
        let mut held = [false; 16];
        let mut buf = vec![0.0f32; BLOCK * 2];
        // firmware and the sound-sorting model boot on their own threads, in real time
        let slow = matches!(name, "O&C" | "Sorter" | "Chop" | "Teletype");
        let secs = if name == "O&C" || name == "Sorter" { 9.0 } else if slow { 3.0 } else { 2.75 };
        if name == "Chop" {
            std::thread::sleep(std::time::Duration::from_millis(1500));
            chop_kit(&mut app);
        }
        // Marbles and the like generate only while running (F3).
        if app.running() == Some(false) {
            app.toggle_running();
        }
        let blocks = (SR as usize * secs as usize / BLOCK / 60) * 60 + 30; // ends mid-note, pads still down
        for blk in 0..blocks {
            // a little hand on the pads: a slow walk of three at a time
            let step = blk / 60;
            held = [false; 16];
            if !matches!(name, "Mixer" | "Norns" | "Scope" | "Radio" | "Settings" | "Chop") {
                for k in 0..3 {
                    held[(step * 5 + k * 3) % 16] = blk % 60 < 38;
                }
            }
            app.tick(&Input { grid: held, ..Default::default() });
            if let Some(d) = dsp.as_mut() {
                buf.fill(0.0);
                d.process(&mut buf, 2, SR);
            }
            if slow {
                std::thread::sleep(std::time::Duration::from_millis(8));
            }
            if blk % 2 == 0 {
                stills_time += 2.0 * BLOCK as f64 / SR as f64;
                clock.set(std::time::Duration::from_secs_f64(stills_time));
            }
        }
        show_app(&ui, name, &mut app, held);
        ui.set_splash_active(false);
        let slug = name.to_lowercase().replace(' ', "-").replace('&', "and");
        save(&window, &mut pixels, &slug);
        println!("still {name}");
        app.on_exit();
    }
    // home and boot
    let names: Vec<String> = manifests.iter().map(|m| m.name.clone()).collect();
    ui.set_on_home(true);
    ui.set_hint_text(crate::app::hints::HOME.into());
    ui.set_live_bg(slint::Color::from_rgb_u8(11, 11, 12));
    ui.set_live_ink(slint::Color::from_rgb_u8(237, 237, 237));
    ui.set_live_accent(slint::Color::from_rgb_u8(255, 218, 138));
    let pick = names.iter().position(|n| n == "Plaits").unwrap_or(0);
    let first = pick.saturating_sub(2);
    let visible: Vec<usize> = (first..first + 6).collect();
    ui.set_home_names(Rc::new(slint::VecModel::from(visible.iter().map(|i| slint::SharedString::from(names[*i].as_str())).collect::<Vec<_>>())).into());
    ui.set_home_ids(Rc::new(slint::VecModel::from(visible.iter().map(|i| *i as i32).collect::<Vec<_>>())).into());
    ui.set_home_running(Rc::new(slint::VecModel::from(vec![false; 6])).into());
    ui.set_home_count(names.len() as i32);
    ui.set_home_total(names.len() as i32);
    ui.set_home_title(names[pick].clone().into());
    ui.set_home_description(launcher::description(&names[pick]).into());
    ui.set_home_family(launcher::CATEGORIES[launcher::category(&names[pick])].into());
    ui.set_home_selected((pick - first) as i32);
    ui.set_home_more_above(true);
    ui.set_home_more_below(true);
    save(&window, &mut pixels, "home");
    ui.set_home_tiles(false);
    save(&window, &mut pixels, "apps");
    ui.set_home_tiles(true);
    ui.set_on_home(false);
    ui.set_splash_active(true);
    ui.set_splash_is_szyk(true);
    ui.set_splash_image(logo_to_slint_image(&startup_logo::SZYK));
    save(&window, &mut pixels, "boot-szyk");
    ui.set_splash_is_szyk(false);
    ui.set_splash_image(logo_to_slint_image(&startup_logo::ROVE));
    save(&window, &mut pixels, "boot-rove");
}

/// The sounds the film uses, for the stills too.
fn dress_play(name: &'static str, app: &mut Box<dyn App>) {
    dress(name, app);
    if matches!(name, "Pulsar" | "Anemone" | "Orbit" | "Constellation" | "Dream" | "Nebula" | "Vistas" | "Turing Machine") {
        app.toggle_running();
    }
}

fn sandbox_media(directory: &str) {
    let sandbox = std::path::Path::new(directory).join("sandbox-media");
    let pack = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("samples/Samples/ROVE Pack");
    std::fs::create_dir_all(&sandbox).unwrap();
    if !sandbox.join("ROVE Pack").exists() {
        let _ = std::process::Command::new("cp").arg("-R").arg(&pack).arg(&sandbox).status();
    }
    std::env::set_var("PORTAMAX_MEDIA_DIR", &sandbox);
}

/// Chop opens with the ROVE pack's hip-hop kit on its pads, loaded the way a player would: pick a pad, pick a
/// sample in the library, Load.
fn chop_kit(app: &mut Box<dyn App>) {
    chop_kit_with(app, &[
        "Kick Boom", "Kick Dusty", "Snare Boom Bap", "Snare Dusty", "Hat Closed Crisp", "Hat Open Long", "Clap Classic", "Rim Click", "Tom Mid",
        "Cymbal Crash", "Shaker Short", "Conga Low", "808 Bass F1", "Rhodes Stab Cm7", "Vibes C4", "Brass Stab Bb",
    ]);
}

/// The library is scanned on a background thread, so wait for it before picking.
fn chop_kit_with(app: &mut Box<dyn App>, kit: &[&str]) {
    app.tick(&Input::default());
    for _ in 0..400 {
        if matches!(app.slint_extra(), app::SlintExtra::Chop(c) if !c.library_files.is_empty()) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
        app.tick(&Input::default());
    }
    for (p, name) in kit.iter().enumerate() {
        let app::SlintExtra::Chop(c) = app.slint_extra() else { return };
        let Some(row) = c.library_files.iter().position(|f| f.ends_with(&format!("/{name}.wav"))) else { println!("chop: no {name}"); continue };
        let id = c.library_ids.get(row).copied().unwrap_or(row as i32);
        let mut down = Input::default();
        down.grid[p] = true;
        app.tick(&down);
        app.tick(&Input::default());
        app.slint_pointer_pick(2049.0, id as f32); // choose the sample
        app.slint_pointer_pick(2044.0, 0.0); // Load to pad
        app.tick(&Input::default());
    }
    app.slint_pointer_pick(2000.0, 0.0); // the Play tab
    app.tick(&Input::default());
}

/// Turing Machine film: runs the real app for `secs` seconds at a fixed tempo and saves, per video frame, the 800x480
/// screen (`screen_00000.png`...) plus the 16 pad LED colours (`pads.json`). `cargo run --example slint_home_live -- --record-turing DIR`
pub fn record_turing(directory: &str) {
    struct RecPlatform(Rc<MinimalSoftwareWindow>, Rc<std::cell::Cell<std::time::Duration>>);
    impl Platform for RecPlatform {
        fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
            Ok(self.0.clone())
        }
        fn duration_since_start(&self) -> std::time::Duration {
            self.1.get()
        }
    }
    let fps: usize = std::env::var("REC_FPS").ok().and_then(|s| s.parse().ok()).unwrap_or(24);
    let secs: f64 = std::env::var("REC_SECS").ok().and_then(|s| s.parse().ok()).unwrap_or(50.0);
    std::fs::create_dir_all(format!("{directory}/screens")).unwrap();
    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    let clock = Rc::new(std::cell::Cell::new(std::time::Duration::ZERO));
    slint::platform::set_platform(Box::new(RecPlatform(window.clone(), clock.clone()))).unwrap();
    window.set_size(PhysicalSize::new(1460, 656));
    let ui = LiveHomeScreen::new().unwrap();
    ui.set_preview_render(false);
    ui.set_audio_connected(true);
    ui.show().unwrap();
    let manifests = manifest::discover(std::path::Path::new(APPS_DIR));
    launcher::install_catalog(manifests.iter().map(|m| (m.name.clone(), m.category.clone(), m.description.clone())));
    let m = manifests.iter().find(|m| m.name == "Turing Machine").expect("Turing Machine manifest");
    let (registry, _mixer) = build_registry();
    let mut app = registry.build(std::slice::from_ref(m)).pop().unwrap().1;
    app.on_enter();
    let mut dsp = app.audio_processor();
    dress_play("Turing Machine", &mut app);
    let mut pixels = SharedPixelBuffer::<Rgb8Pixel>::new(1460, 656);
    let mut buf = vec![0.0f32; BLOCK * 2];
    let blocks_per_frame = (SR as usize / BLOCK) / fps;
    let frames = (secs * fps as f64) as usize;
    let mut pads_json = String::from("[");
    let mut held = [false; 16];
    for f in 0..frames {
        for k in 0..blocks_per_frame {
            let t = (f * blocks_per_frame + k) as f64 * BLOCK as f64 / SR as f64;
            // a light hand on the pads: one pad down for 0.25 s every 1.5 s, walking round the grid
            let slot = (t / 1.5) as usize;
            held = [false; 16];
            if t >= 4.0 && (t % 1.5) < 0.25 {
                held[(slot * 7 + 3) % 16] = true;
            }
            app.tick(&Input { grid: held, ..Default::default() });
            if let Some(d) = dsp.as_mut() {
                buf.fill(0.0);
                d.process(&mut buf, 2, SR);
            }
        }
        let t = f as f64 / fps as f64;
        clock.set(std::time::Duration::from_secs_f64(t));
        show_app(&ui, "Turing Machine", &mut app, held);
        ui.set_splash_active(false);
        slint::platform::update_timers_and_animations();
        window.request_redraw();
        window.draw_if_needed(|renderer| {
            renderer.render(pixels.make_mut_slice(), 1460);
        });
        let mut screen = Vec::with_capacity(800 * 480 * 3);
        for y in 92..572 {
            let start = (y * 1460 + 208) * 3;
            screen.extend_from_slice(&pixels.as_bytes()[start..start + 800 * 3]);
        }
        let mut enc = png::Encoder::new(std::io::BufWriter::new(std::fs::File::create(format!("{directory}/screens/screen_{f:05}.png")).unwrap()), 800, 480);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header().unwrap().write_image_data(&screen).unwrap();
        let pads = pad_lights::compose(app.grid_led_overlay(), held);
        let row: Vec<String> = pads.iter().map(|&c| { let (r, g, b) = pad_lights::rgb(c); format!("[{r},{g},{b}]") }).collect();
        let reg = match app.slint_extra() {
            app::SlintExtra::TuringMachine(t) => format!("{{\"bits\":[{}],\"pulse\":{},\"cv\":{:.3}}}", t.bits.iter().map(|b| if *b { "1" } else { "0" }).collect::<Vec<_>>().join(","), t.pulse, t.cv),
            app::SlintExtra::Rove(r) => format!("{{\"bits\":[{}],\"pulse\":{},\"cv\":{:.3}}}", r.curve.iter().map(|c| if c[1] > 0.5 { "1" } else { "0" }).collect::<Vec<_>>().join(","), r.extras.first().map(|e| e[1] > 0.5).unwrap_or(false), r.level),
            _ => "null".to_string(),
        };
        if f > 0 { pads_json.push(','); }
        pads_json.push_str(&format!("{{\"pads\":[{}],\"held\":[{}],\"reg\":{}}}", row.join(","), held.iter().map(|h| if *h { "1" } else { "0" }).collect::<Vec<_>>().join(","), reg));
        if f % 120 == 0 { println!("frame {f}/{frames}"); }
    }
    pads_json.push(']');
    std::fs::write(format!("{directory}/pads.json"), pads_json).unwrap();
    println!("wrote {frames} frames to {directory}");
}
