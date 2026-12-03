//! OSTINATO: patterns that turn and swell, in the way of minimalist ostinati and a slow organ under them.
//!
//! One chord at a time (a four-chord progression, each chord lasting one to four bars), and over it a short cell
//! of chord tones played again and again as a rolling arpeggio. Up to three layers play the same cell; with
//! Drift above zero the layers run a hair apart in speed, so the cells slide against each other and the figure
//! never quite repeats (phasing), while the cell length (3 to 12 steps) sets how it sits in the bar (a cell of 8
//! agrees with the bar, 7 or 11 leaves it behind). Under it an organ holds the chord. Build lifts everything at
//! once: louder and brighter notes, the organ swelling, a high octave added on top.
//!
//! As a ROVE app:
//! - START runs it. Notes routed in play the plucked voice by hand.
//! - Settings: Root, Chords, Bars, Pattern, Cell, Speed, Layers, Drift, Pluck, Organ, Build, Space, Cello, Bow, Strings,
//!   Bass, Swing, Motion, Rate. Cellos drone the chord root and fifth with a slow bow and a vibrato, a string section
//!   sings above, a bass pulses beneath, and a slow oscillator moves the sustained voices.
//!   The stick pushes Build (X) and Drift (Y).
//! - Stick click: every layer back to the first step of its cell.
//! - R1 opens the menu. Notes, mixer channel, audio bus, jacks and modulation come from `szyk_kit`.

use super::szyk_kit::{capture, draw_menu, fill, show_percent, small, szyk_host_methods, title, Audio, Host, ParamDef};
use crate::app::{App, Input, SlintExtra};
use crate::audio::AudioProcessor;
use crate::audio_bus::AudioBus;
use crate::clock::Clock;
use crate::display::{FrameBuffer, HEIGHT, WIDTH};
use crate::mixer_bus::MixerBus;
use crate::modbus::ModBus;
use embedded_graphics::pixelcolor::Rgb565;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

const NAME: &str = "Ostinato";

pub const P_ROOT: usize = 0;
pub const P_CHORDS: usize = 1;
pub const P_BARS: usize = 2;
pub const P_PATTERN: usize = 3;
pub const P_CELL: usize = 4;
pub const P_SPEED: usize = 5;
pub const P_LAYERS: usize = 6;
pub const P_DRIFT: usize = 7;
pub const P_PLUCK: usize = 8;
pub const P_ORGAN: usize = 9;
pub const P_BUILD: usize = 10;
pub const P_SPACE: usize = 11;
pub const P_CELLO: usize = 12;
pub const P_BOW: usize = 13;
pub const P_STRINGS: usize = 14;
pub const P_BASS: usize = 15;
pub const P_SWING: usize = 16;
pub const P_MOTION: usize = 17;
pub const P_RATE: usize = 18;

pub const CHORD_NAMES: [&str; 6] = ["I-VI-III-VII", "I-VII-VI-VII", "I-v-VI-III", "I-iv-VI-V", "I-V-vi-IV", "DRONE"];
pub const PATTERN_NAMES: [&str; 6] = ["ROLL", "GLASS", "WAVE", "STAIR", "PULSE", "BROKEN"];

fn show_chords(v: f32) -> String {
    CHORD_NAMES[(v.round() as usize).min(5)].to_string()
}
fn show_pattern(v: f32) -> String {
    PATTERN_NAMES[(v.round() as usize).min(5)].to_string()
}
fn show_hz(v: f32) -> String {
    format!("{:.2} Hz", 0.05 * 2f32.powf(7.0 * v / 100.0))
}
fn show_count(v: f32) -> String {
    format!("{:.0}", v)
}

static DEFS: [ParamDef; 19] = [
    ParamDef { label: "Root", lo: 24.0, hi: 60.0, default: 33.0, step: 1.0, show: super::szyk_kit::show_root },
    ParamDef { label: "Chords", lo: 0.0, hi: 5.0, default: 0.0, step: 1.0, show: show_chords },
    ParamDef { label: "Bars", lo: 1.0, hi: 4.0, default: 2.0, step: 1.0, show: show_count },
    ParamDef { label: "Pattern", lo: 0.0, hi: 5.0, default: 1.0, step: 1.0, show: show_pattern },
    ParamDef { label: "Cell", lo: 3.0, hi: 12.0, default: 8.0, step: 1.0, show: show_count },
    ParamDef { label: "Speed", lo: 0.0, hi: 100.0, default: 50.0, step: 2.0, show: show_percent },
    ParamDef { label: "Layers", lo: 1.0, hi: 3.0, default: 2.0, step: 1.0, show: show_count },
    ParamDef { label: "Drift", lo: 0.0, hi: 100.0, default: 15.0, step: 1.0, show: show_percent },
    ParamDef { label: "Pluck", lo: 0.0, hi: 100.0, default: 50.0, step: 2.0, show: show_percent },
    ParamDef { label: "Organ", lo: 0.0, hi: 100.0, default: 60.0, step: 2.0, show: show_percent },
    ParamDef { label: "Build", lo: 0.0, hi: 100.0, default: 30.0, step: 1.0, show: show_percent },
    ParamDef { label: "Space", lo: 0.0, hi: 100.0, default: 50.0, step: 2.0, show: show_percent },
    ParamDef { label: "Cello", lo: 0.0, hi: 100.0, default: 50.0, step: 2.0, show: show_percent },
    ParamDef { label: "Bow", lo: 0.0, hi: 100.0, default: 40.0, step: 2.0, show: show_percent },
    ParamDef { label: "Strings", lo: 0.0, hi: 100.0, default: 35.0, step: 2.0, show: show_percent },
    ParamDef { label: "Bass", lo: 0.0, hi: 100.0, default: 30.0, step: 2.0, show: show_percent },
    ParamDef { label: "Swing", lo: 0.0, hi: 100.0, default: 0.0, step: 2.0, show: show_percent },
    ParamDef { label: "Motion", lo: 0.0, hi: 100.0, default: 20.0, step: 1.0, show: show_percent },
    ParamDef { label: "Rate", lo: 0.0, hi: 100.0, default: 25.0, step: 1.0, show: show_hz },
];

/// Scope layout: a header (cell step, chord, share of the chord done, build), the recent notes (midi, layer, age
/// in seconds), the output, then the run flag, a step count and the level.
const EVENTS: usize = 24;
const S_HEAD: usize = 0;
const S_EVENTS: usize = 6;
const S_OUT: usize = S_EVENTS + EVENTS * 3;
const S_RUN: usize = S_OUT + 64;
const S_TICKS: usize = S_RUN + 1;
const S_LEVEL: usize = S_RUN + 2;

const BG: Rgb565 = Rgb565::new(2, 4, 8);
const TITLE: Rgb565 = Rgb565::new(20, 50, 24);
const DIM: Rgb565 = Rgb565::new(10, 24, 14);

pub struct OstinatoApp {
    host: Host,
    /// The slide (`slide_kit`).
    slide: Option<crate::ui_kit::slide_kit::Slide>,
    clock: Arc<Clock>,
    running: Arc<AtomicBool>,
}

impl OstinatoApp {
    /// What the slide's pictures read besides the settings: the header and each recent note, the output and the clock.
    fn slide_live(&self) -> crate::ui_kit::slide_kit::Live {
        let s = &self.host.scope;
        let mut lanes = vec![(0..6).map(|f| s[S_HEAD + f].get()).collect::<Vec<f32>>()];
        for e in 0..EVENTS {
            lanes.push((0..3).map(|f| s[S_EVENTS + e * 3 + f].get()).collect());
        }
        let trace = (0..64).map(|i| s[S_OUT + i].get()).collect();
        crate::ui_kit::slide_kit::Live { meters: vec![("Level".into(), s[S_LEVEL].get())], lanes, trace, running: self.running(), ..Default::default() }
    }

    fn slide_with<R>(&mut self, f: impl FnOnce(&mut dyn crate::app::play_kit::PlayHost) -> R) -> R {
        f(&mut crate::ui_kit::slide_kit::ParamsHost(&self.host.params))
    }

    /// Points the slide's theme file at another folder (tests).
    #[cfg(test)]
    pub fn set_slide_dir(&mut self, dir: std::path::PathBuf) {
        if let Some(s) = self.slide.as_mut() {
            s.set_dir(dir);
        }
    }

    pub fn new(clock: Arc<Clock>, modbus: Arc<ModBus>, mixer: Arc<MixerBus>, bus: Arc<AudioBus>) -> Self {
        Self { host: Host::new(NAME, &DEFS, &[P_BUILD, P_DRIFT, P_CELLO, P_STRINGS, P_BASS, P_MOTION], S_LEVEL + 1, &modbus, &mixer, &bus), slide: Some(crate::ui_kit::slide_kit::Slide::new(&super::ostinato_slide::SPEC)), clock, running: Arc::new(AtomicBool::new(false)) }
    }
}

impl App for OstinatoApp {
    szyk_host_methods!();

    fn running(&self) -> Option<bool> {
        Some(self.running.load(Ordering::Relaxed))
    }

    fn toggle_running(&mut self) {
        self.running.fetch_xor(true, Ordering::Relaxed);
    }

    crate::slide_app_hooks!();

    fn tick(&mut self, input: &Input) {
        if let Some(mut s) = self.slide.take() {
            self.host.tick_slide(input, [P_ROOT, P_BUILD], &mut s);
            self.slide = Some(s);
            return;
        }
        self.host.tick(input, [P_ROOT, P_BUILD]);
    }

    fn slint_extra(&mut self) -> SlintExtra {
        if self.slide.is_some() {
            return match crate::ui_kit::pan::rest_picture(self, 0) {
                Some(e) => SlintExtra::Screen(e),
                None => SlintExtra::None,
            };
        }
        SlintExtra::None
    }

    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        Some(Box::new(OstinatoProcessor { audio: self.host.audio(), engine: engine::Ostinato::new(48_000.0, 0x0571_7a70), clock: Arc::clone(&self.clock), running: Arc::clone(&self.running), rate: 48_000.0 }))
    }

    fn draw(&mut self, fb: &mut FrameBuffer) {
        if self.host.menu {
            return draw_menu(fb, NAME, &self.host.params.rows(), self.host.row, BG, TITLE, DIM);
        }
        fill(fb, 0, 0, WIDTH as u32, HEIGHT as u32, BG);
        title(fb, NAME, TITLE);
        small(fb, &format!("{}   {}   build {}", self.host.params.text(P_CHORDS), self.host.params.text(P_PATTERN), self.host.params.text(P_BUILD)), 20, 56, DIM);
        small(fb, "START: run   Stick: build / drift   Stick click: restart cells   R1: menu", 20, 344, DIM);
    }
}

struct OstinatoProcessor {
    audio: Audio,
    engine: engine::Ostinato,
    clock: Arc<Clock>,
    running: Arc<AtomicBool>,
    rate: f32,
}

impl AudioProcessor for OstinatoProcessor {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        if self.rate != sample_rate {
            self.engine.set_rate(sample_rate);
            self.rate = sample_rate;
        }
        let c = self.audio.controls((P_BUILD, Some(0)), (P_DRIFT, Some(1)));
        let p = &self.audio.params;
        let root = crate::song_key::pad_root(p.get(P_ROOT) as u8);
        let running = self.running.load(Ordering::Relaxed);
        self.engine.set(&engine::Settings {
            root: root as f32 + self.audio.transpose(),
            chords: p.get(P_CHORDS).round() as usize,
            bars: p.get(P_BARS).round() as usize,
            pattern: p.get(P_PATTERN).round() as usize,
            cell: p.get(P_CELL).round() as usize,
            speed: p.norm(P_SPEED),
            layers: p.get(P_LAYERS).round() as usize,
            drift: p.norm(P_DRIFT),
            pluck: p.norm(P_PLUCK),
            organ: p.norm(P_ORGAN),
            build: p.norm(P_BUILD),
            space: p.norm(P_SPACE),
            cello: p.norm(P_CELLO),
            bow: p.norm(P_BOW),
            strings: p.norm(P_STRINGS),
            bass: p.norm(P_BASS),
            swing: p.norm(P_SWING),
            motion: p.norm(P_MOTION),
            lfo_rate: p.norm(P_RATE),
            bpm: self.clock.bpm(),
            running,
            tune: self.audio.transpose(),
        });
        self.engine.set_controls(&c);
        let engine = &mut self.engine;
        self.audio.key_edges(root, |note, vel| if vel > 0 { engine.note_on(note, vel as f32 / 127.0) });
        self.engine.render(buffer, channels);
        let scope = &self.audio.scope;
        self.engine.publish(&scope[..S_OUT]);
        capture(&scope[S_OUT..S_OUT + 64], buffer, channels, 12);
        scope[S_RUN].set(if running { 1.0 } else { 0.0 });
        scope[S_TICKS].set((self.engine.steps % 100_000) as f32);
        self.audio.finish(buffer, channels, S_LEVEL);
    }
}

pub(crate) mod engine {
    use super::super::szyk_kit::libm;
    use super::super::szyk_kit::math::*;
    use super::super::szyk_kit::{Controls, Room, RoveSynth};
    use super::EVENTS;

    const LAYERS: usize = 3;
    const POOL: usize = 28;
    const ORGAN: usize = 5;
    const CELLOS: usize = 3;
    const SECTION: usize = 4;

    /// A band-limited saw (polyBLEP): the step is rounded over a sample either side so nothing folds back as grit.
    #[inline]
    fn saw(ph: f32, dt: f32) -> f32 {
        let mut y = 2.0 * ph - 1.0;
        let dt = dt.clamp(1e-6, 0.45);
        if ph < dt {
            let t = ph / dt;
            y -= t + t - t * t - 1.0;
        } else if ph > 1.0 - dt {
            let t = (ph - 1.0) / dt;
            y -= t * t + t + t + 1.0;
        }
        y
    }

    /// Chord roots (semitones above Root) and whether each is minor, four to a progression.
    pub const PROGRESSIONS: [[(i8, bool); 4]; 6] = [
        [(0, true), (8, false), (3, false), (10, false)],
        [(0, true), (10, false), (8, false), (10, false)],
        [(0, true), (7, true), (8, false), (3, false)],
        [(0, true), (5, true), (8, false), (7, false)],
        [(0, false), (7, false), (9, true), (5, false)],
        [(0, true), (0, true), (0, true), (10, false)],
    ];

    /// Cells as steps up a ladder of chord tones: 0 root, 1 third, 2 fifth, 3 octave, 4 tenth, 5 twelfth, 6 double octave.
    pub const PATTERNS: [[u8; 12]; 6] = [
        [0, 1, 2, 3, 2, 1, 0, 1, 2, 3, 4, 3],
        [0, 1, 2, 0, 1, 2, 0, 1, 2, 3, 4, 5],
        [0, 2, 1, 3, 2, 4, 3, 5, 4, 3, 2, 1],
        [0, 1, 2, 3, 4, 5, 4, 3, 2, 1, 0, 1],
        [0, 3, 0, 3, 1, 4, 1, 4, 2, 5, 2, 5],
        [0, 2, 4, 2, 0, 2, 4, 5, 4, 2, 1, 2],
    ];

    /// The chord tone `i` steps up the ladder, in semitones above the chord root.
    pub fn ladder(minor: bool, i: u8) -> i32 {
        let tones = [0, if minor { 3 } else { 4 }, 7];
        tones[i as usize % 3] + 12 * (i as i32 / 3)
    }

    #[derive(Clone, Copy)]
    pub struct Settings {
        pub root: f32,
        pub chords: usize,
        pub bars: usize,
        pub pattern: usize,
        pub cell: usize,
        pub speed: f32,
        pub layers: usize,
        pub drift: f32,
        pub pluck: f32,
        pub organ: f32,
        pub build: f32,
        pub space: f32,
        pub bpm: f32,
        pub running: bool,
        pub cello: f32,
        pub bow: f32,
        pub strings: f32,
        pub bass: f32,
        pub swing: f32,
        pub motion: f32,
        pub lfo_rate: f32,
        /// The V/Oct jack and transpose, in semitones, for notes played by hand.
        pub tune: f32,
    }

    #[derive(Clone, Copy, Default)]
    struct Pluck {
        phase: f32,
        hz: f32,
        level: f32,
        fall: f32,
        bright: f32,
    }

    #[derive(Clone, Copy, Default)]
    struct Pipe {
        hz: f32,
        target: f32,
        phase: f32,
    }

    /// A bowed voice: band-limited saws through a low-pass, a slow attack and a vibrato.
    #[derive(Clone, Copy, Default)]
    struct Bowed {
        hz: f32,
        target: f32,
        ph: [f32; 3],
        lp: [f32; 2],
    }

    #[derive(Clone, Copy, Default)]
    struct Thump {
        ph: f32,
        hz: f32,
        lev: f32,
        fall: f32,
        lp: f32,
    }

    #[derive(Clone, Copy, Default)]
    struct Event {
        midi: f32,
        layer: f32,
        age: f32,
    }

    pub struct Ostinato {
        sr: f32,
        s: Settings,
        room: Room,
        plucks: [Pluck; POOL],
        pipes: [Pipe; ORGAN],
        organ_level: f32,
        cellos: [Bowed; CELLOS],
        section: [Bowed; SECTION],
        thump: Thump,
        cello_level: f32,
        section_level: f32,
        vib: f32,
        lfo: f32,
        lfo_now: f32,
        limit: f32,
        last_bass: i64,
        pub bass_hits: u64,
        /// Per layer: steps done (fractional) and the whole step last played.
        phase: [f32; LAYERS],
        last: [i64; LAYERS],
        /// The master clock in steps (eighths at the middle of Speed), which decides when the chord changes.
        master: f32,
        pub steps: u64,
        events: [Event; EVENTS],
        next_event: usize,
        chord: usize,
        chord_share: f32,
        cell_step: usize,
    }

    impl Ostinato {
        /// Not for the audio thread: it allocates the room.
        pub fn new(sr: f32, _seed: u32) -> Self {
            let s = Settings { root: 33.0, chords: 0, bars: 2, pattern: 1, cell: 8, speed: 0.5, layers: 2, drift: 0.15, pluck: 0.5, organ: 0.6, build: 0.3, space: 0.5, cello: 0.5, bow: 0.4, strings: 0.35, bass: 0.3, swing: 0.0, motion: 0.2, lfo_rate: 0.25, bpm: 100.0, running: true, tune: 0.0 };
            Self { sr, s, room: Room::new(sr), plucks: [Pluck::default(); POOL], pipes: [Pipe::default(); ORGAN], organ_level: 0.0, cellos: [Bowed::default(); CELLOS], section: [Bowed::default(); SECTION], thump: Thump::default(), cello_level: 0.0, section_level: 0.0, vib: 0.0, lfo: 0.0, lfo_now: 0.0, limit: 1.0, last_bass: -1, bass_hits: 0, phase: [0.0; LAYERS], last: [-1; LAYERS], master: 0.0, steps: 0, events: [Event { midi: 0.0, layer: 0.0, age: 99.0 }; EVENTS], next_event: 0, chord: 0, chord_share: 0.0, cell_step: 0 }
        }

        pub fn set_rate(&mut self, sr: f32) {
            self.sr = sr;
            self.room.set_rate(sr);
        }

        pub fn set(&mut self, s: &Settings) {
            self.s = Settings { chords: s.chords.min(5), bars: s.bars.clamp(1, 4), pattern: s.pattern.min(5), cell: s.cell.clamp(3, 12), layers: s.layers.clamp(1, LAYERS), bpm: s.bpm.clamp(30.0, 300.0), ..*s };
        }

        pub fn set_controls(&mut self, c: &Controls) {
            if c.r1 {
                self.phase = [0.0; LAYERS];
                self.last = [-1; LAYERS];
                self.master = 0.0;
            }
        }

        /// A note played by hand: a pluck at its pitch.
        pub fn note_on(&mut self, note: u8, vel: f32) {
            self.pluck(note as f32 + self.s.tune, 0.4 + 0.6 * vel.clamp(0.0, 1.0), 0);
        }

        /// Steps a second at the current tempo and Speed (the middle is an eighth note, half to double).
        fn rate(&self) -> f32 {
            2.0 * self.s.bpm / 60.0 * pow2(self.s.speed * 2.0 - 1.0)
        }

        /// The sounding chord: its root note and whether it is minor.
        fn chord_now(&self) -> (f32, bool) {
            let (off, minor) = PROGRESSIONS[self.s.chords][self.chord];
            (self.s.root + off as f32, minor)
        }

        fn pluck(&mut self, midi: f32, vel: f32, layer: usize) {
            let sr = self.sr;
            let seconds = 0.25 + 1.9 * self.s.pluck;
            let k = (0..POOL).min_by(|a, b| self.plucks[*a].level.partial_cmp(&self.plucks[*b].level).unwrap()).unwrap_or(0);
            self.plucks[k] = Pluck { phase: 0.0, hz: mtof(midi) / sr, level: vel, fall: libm::expf(-6.9 / (seconds * sr)), bright: 0.25 + 0.75 * self.s.build };
            self.events[self.next_event] = Event { midi, layer: layer as f32, age: 0.0 };
            self.next_event = (self.next_event + 1) % EVENTS;
        }

        /// Plays step `n` of layer `l`.
        fn play(&mut self, l: usize, n: i64) {
            let cell = self.s.cell as i64;
            let idx = PATTERNS[self.s.pattern][(n.rem_euclid(cell) as usize) % 12];
            let (root, minor) = self.chord_now();
            let shift = [0.0, 12.0, -12.0][l];
            let tone = ladder(minor, idx) as f32;
            let vel = (0.35 + 0.35 * self.s.build) / (1.0 + 0.35 * l as f32);
            let accent = if n.rem_euclid(cell) == 0 { 1.25 } else { 1.0 };
            self.pluck(root + 12.0 + tone + shift, vel * accent, l);
            // a high octave on top once the build is up
            if self.s.build > 0.6 && l == 0 {
                self.pluck(root + 24.0 + tone, vel * 0.5 * (self.s.build - 0.6) * 2.5, l);
            }
            if l == 0 {
                self.cell_step = n.rem_euclid(cell) as usize;
            }
        }

        pub fn publish(&self, out: &[crate::util::AtomicF32]) {
            out[0].set(self.cell_step as f32);
            out[1].set(self.chord as f32);
            out[2].set(self.chord_share);
            out[3].set(self.s.build);
            out[4].set(self.cello_level);
            out[5].set(self.lfo_now);
            for e in 0..EVENTS {
                let ev = &self.events[(self.next_event + e) % EVENTS]; // oldest first
                out[super::S_EVENTS + e * 3].set(ev.midi);
                out[super::S_EVENTS + e * 3 + 1].set(ev.layer);
                out[super::S_EVENTS + e * 3 + 2].set(ev.age);
            }
        }

        pub fn render(&mut self, out: &mut [f32], channels: usize) {
            let channels = channels.max(1);
            let sr = self.sr;
            let per_sample = self.rate() / sr;
            let bar_steps = 8.0 * self.s.bars as f32;
            self.room.set_tail(0.6 + 3.0 * self.s.space);
            let wet = 0.55 * self.s.space;
            let glide = 1.0 - libm::expf(-1.0 / (0.04 * sr));
            let swell = 1.0 - libm::expf(-1.0 / (1.2 * sr));
            let age_step = 1.0 / sr;
            let bow_rate = 1.0 - libm::expf(-1.0 / ((0.2 + 2.5 * self.s.bow) * sr));
            let section_rate = 1.0 - libm::expf(-1.0 / (2.2 * sr));
            let two_pi = 6.283_185_5 / sr;
            let lfo_hz = 0.05 * pow2(7.0 * self.s.lfo_rate);
            let depth = self.s.motion;
            let release = libm::expf(-1.0 / (0.25 * sr));
            for frame in out.chunks_mut(channels) {
                self.lfo = wrap01(self.lfo + lfo_hz / sr);
                let m = sin01(self.lfo);
                self.lfo_now = m * depth;
                let filt = pow2(m * depth * 1.0);
                let bend = 1.0 + m * depth * 0.004;
                let trem = 1.0 - depth * 0.3 * (0.5 + 0.5 * m);
                let sway = m * depth * 0.4;
                if self.s.running {
                    self.master += per_sample;
                    let len = bar_steps * 4.0;
                    if self.master >= len {
                        self.master -= len;
                    }
                    let chord = ((self.master / bar_steps) as usize) % 4;
                    self.chord_share = (self.master / bar_steps).fract();
                    self.chord = chord;
                    for l in 0..self.s.layers {
                        // each further layer runs a little faster: they drift apart and the figure never repeats
                        let rate = per_sample * (1.0 + l as f32 * self.s.drift * 0.03);
                        self.phase[l] += rate;
                        let whole = {
                            let p = self.phase[l];
                            if self.s.swing <= 0.0 {
                                p.floor() as i64
                            } else {
                                // the second of each pair of steps is held back
                                let pair = (p / 2.0).floor();
                                2 * pair as i64 + ((p - 2.0 * pair) >= 1.0 + self.s.swing * 0.6) as i64
                            }
                        };
                        if whole != self.last[l] {
                            self.last[l] = whole;
                            self.steps += 1;
                            self.play(l, whole);
                        }
                    }
                    // the bass: a soft pulse on every step, the beat a little harder
                    let bs = self.master.floor() as i64;
                    if bs != self.last_bass {
                        self.last_bass = bs;
                        if self.s.bass > 0.0 {
                            let (root, _) = self.chord_now();
                            let accent = if bs % 2 == 0 { 1.0 } else { 0.5 };
                            self.thump = Thump { ph: 0.0, hz: mtof(root) / sr, lev: self.s.bass * accent * (0.5 + 0.5 * self.s.build), fall: libm::expf(-6.9 / (0.3 * sr)), lp: 0.0 };
                            self.bass_hits += 1;
                        }
                    }
                }
                // the organ: the chord's tones, gliding when it changes, swelling with Organ and Build
                let (root, minor) = self.chord_now();
                let tones = [root - 12.0, root, root + if minor { 3.0 } else { 4.0 }, root + 7.0, root + 12.0];
                let target = if self.s.running { self.s.organ * (0.25 + 0.75 * self.s.build) } else { 0.0 };
                self.organ_level += (target - self.organ_level) * swell;
                let mut o = 0.0;
                for (i, p) in self.pipes.iter_mut().enumerate() {
                    p.target = mtof(tones[i]) / sr;
                    if p.hz == 0.0 {
                        p.hz = p.target;
                    }
                    p.hz += (p.target - p.hz) * glide;
                    p.phase = wrap01(p.phase + p.hz);
                    let w = [0.8, 1.0, 0.6, 0.6, 0.4][i];
                    o += w * (sin01(p.phase) + 0.35 * sin01(p.phase * 2.0) + 0.15 * self.s.build * sin01(p.phase * 3.0));
                }
                let mut s = o * 0.11 * self.organ_level * trem;
                for p in self.plucks.iter_mut() {
                    if p.level > 1e-5 {
                        p.phase = wrap01(p.phase + p.hz);
                        let v = sin01(p.phase) + 0.5 * p.bright * sin01(p.phase * 2.0) + 0.25 * p.bright * p.bright * sin01(p.phase * 3.0);
                        s += v * p.level * 0.28;
                        p.level *= p.fall;
                    }
                }
                let (mut l, mut r) = (s, s);
                // the bass
                if self.thump.lev > 1e-4 {
                    let t = &mut self.thump;
                    t.ph = wrap01(t.ph + t.hz);
                    t.lp += 0.05 * (saw(t.ph, t.hz) - t.lp);
                    let v = (sin01(t.ph) * 0.8 + t.lp * 0.4) * t.lev * 0.4;
                    t.lev *= t.fall;
                    l += v;
                    r += v;
                }
                // the cellos: the chord's root, fifth and octave, bowed: a slow attack, a vibrato that comes in late
                let ctones = [root, root + 7.0, root + 12.0];
                let cello_target = if self.s.running { self.s.cello * (0.3 + 0.7 * self.s.build) * (0.55 + 0.45 * (self.chord_share * std::f32::consts::PI).sin()) } else { 0.0 };
                self.cello_level += (cello_target - self.cello_level) * bow_rate;
                self.vib = wrap01(self.vib + 5.3 / sr);
                let vib = 1.0 + sin01(self.vib) * 0.006 * self.s.bow * (self.cello_level * 3.0).min(1.0);
                let ccut = ((500.0 + 1800.0 * (0.3 + 0.7 * self.s.build)) * filt * two_pi).min(0.4);
                for (i, c) in self.cellos.iter_mut().enumerate() {
                    c.target = mtof(ctones[i]) / sr;
                    if c.hz == 0.0 {
                        c.hz = c.target;
                    }
                    c.hz += (c.target - c.hz) * glide;
                    let hz = c.hz * vib * bend;
                    let mut x = 0.0;
                    for (j, m) in [1.0f32, 1.004, 0.996].iter().enumerate() {
                        c.ph[j] = wrap01(c.ph[j] + hz * m);
                        x += saw(c.ph[j], hz * m);
                    }
                    c.lp[0] += ccut * (x / 3.0 - c.lp[0]);
                    c.lp[1] += ccut * (c.lp[0] - c.lp[1]);
                    let v = c.lp[1] * self.cello_level * 0.24 * trem;
                    let pan = 0.4 + 0.1 * i as f32;
                    l += v * (1.0 - pan);
                    r += v * pan;
                }
                // the string section: four voices above, slower to arrive, wide
                let stones = [root + 12.0, root + if minor { 15.0 } else { 16.0 }, root + 19.0, root + 24.0];
                let section_target = if self.s.running { self.s.strings * (0.2 + 0.8 * self.s.build) } else { 0.0 };
                self.section_level += (section_target - self.section_level) * section_rate;
                let scut = ((900.0 + 3200.0 * (0.2 + 0.8 * self.s.build)) * filt * two_pi).min(0.5);
                for (i, c) in self.section.iter_mut().enumerate() {
                    c.target = mtof(stones[i]) / sr;
                    if c.hz == 0.0 {
                        c.hz = c.target;
                    }
                    c.hz += (c.target - c.hz) * glide;
                    let hz = c.hz * (1.0 + (vib - 1.0) * 0.6) * bend;
                    let mut x = 0.0;
                    for (j, m) in [1.0f32, 1.005, 0.995].iter().enumerate() {
                        c.ph[j] = wrap01(c.ph[j] + hz * m);
                        x += saw(c.ph[j], hz * m);
                    }
                    c.lp[0] += scut * (x / 3.0 - c.lp[0]);
                    c.lp[1] += scut * (c.lp[0] - c.lp[1]);
                    let v = c.lp[1] * self.section_level * 0.11 * trem;
                    let pan = (i as f32 / (SECTION - 1) as f32 + sway).clamp(0.0, 1.0);
                    l += v * (1.0 - 0.7 * pan);
                    r += v * (0.3 + 0.7 * pan);
                }
                let (wl, wr) = self.room.step(l, r);
                let (mut l, mut r) = (l + wl * wet, r + wr * wet);
                // a limiter: the gain falls at once as the sum nears full scale and comes back slowly
                let peak = l.abs().max(r.abs());
                let want = if peak > 0.8 { 0.8 / peak } else { 1.0 };
                if want < self.limit {
                    self.limit = want;
                } else {
                    self.limit = 1.0 - (1.0 - self.limit) * release;
                }
                l *= self.limit;
                r *= self.limit;
                let (l, r) = (sat(l * 0.9), sat(r * 0.9));
                if channels == 1 {
                    frame[0] = (l + r) * 0.5;
                } else {
                    for (ch, o) in frame.iter_mut().enumerate() {
                        *o = if ch % 2 == 0 { l } else { r };
                    }
                }
                for e in self.events.iter_mut() {
                    e.age = (e.age + age_step).min(99.0);
                }
            }
            for p in self.plucks.iter_mut() {
                if !(p.level.is_finite() && p.phase.is_finite()) {
                    *p = Pluck::default();
                }
            }
            for c in self.cellos.iter_mut().chain(self.section.iter_mut()) {
                if !(c.hz.is_finite() && c.lp[0].is_finite() && c.lp[1].is_finite() && c.ph[0].is_finite()) {
                    *c = Bowed::default();
                }
            }
            if !(self.thump.lev.is_finite() && self.thump.lp.is_finite() && self.limit.is_finite() && self.cello_level.is_finite() && self.section_level.is_finite()) {
                self.thump = Thump::default();
                self.limit = 1.0;
                self.cello_level = 0.0;
                self.section_level = 0.0;
            }
            if !(self.organ_level.is_finite() && self.master.is_finite()) {
                self.organ_level = 0.0;
                self.master = 0.0;
            }
        }
    }

    impl RoveSynth for Ostinato {
        fn note_on(&mut self, note: u8, vel: f32) {
            Ostinato::note_on(self, note, vel)
        }
        fn note_off(&mut self, _note: u8) {}
        fn set_controls(&mut self, c: &Controls) {
            Ostinato::set_controls(self, c)
        }
        fn render(&mut self, out: &mut [f32], channels: usize) {
            Ostinato::render(self, out, channels)
        }
    }
}

// `ctx` by that exact name: build.rs finds an app by this signature's text.
pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    Box::new(OstinatoApp::new(Clock::shared(), ctx.get(), ctx.get(), ctx.get()))
}

#[cfg(test)]
mod tests {
    use super::engine::*;
    use super::*;

    fn settings() -> Settings {
        Settings { root: 33.0, chords: 0, bars: 2, pattern: 1, cell: 8, speed: 0.5, layers: 1, drift: 0.0, pluck: 0.5, organ: 0.6, build: 0.3, space: 0.0, cello: 0.5, bow: 0.4, strings: 0.35, bass: 0.3, swing: 0.0, motion: 0.0, lfo_rate: 0.3, bpm: 120.0, running: true, tune: 0.0 }
    }

    fn run(e: &mut Ostinato, seconds: f32) -> Vec<f32> {
        let mut all = Vec::new();
        let mut b = vec![0.0f32; 960];
        for _ in 0..(seconds * 100.0) as usize { // 480 frames a block
            e.render(&mut b, 2);
            all.extend_from_slice(&b);
        }
        all
    }

    #[test]
    fn it_is_silent_stopped_and_sounds_running() {
        let mut e = Ostinato::new(48_000.0, 1);
        e.set(&Settings { running: false, ..settings() });
        assert!(run(&mut e, 1.0).iter().all(|s| s.abs() < 1e-4));
        e.set(&settings());
        let out = run(&mut e, 3.0);
        assert!(out.iter().any(|s| s.abs() > 0.05) && out.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
    }

    #[test]
    fn the_cell_steps_at_the_tempo_and_speed_halves_or_doubles_it() {
        for (speed, per_second) in [(0.0, 2.0), (0.5, 4.0), (1.0, 8.0)] {
            let mut e = Ostinato::new(48_000.0, 1);
            e.set(&Settings { speed, ..settings() });
            run(&mut e, 10.0);
            assert!((e.steps as f32 - per_second * 10.0).abs() <= 2.0, "speed {speed}: {} steps in ten seconds", e.steps);
        }
    }

    #[test]
    fn the_chord_changes_every_set_number_of_bars() {
        let mut e = Ostinato::new(48_000.0, 1);
        e.set(&Settings { bars: 1, ..settings() }); // eight steps at four a second: two seconds a chord
        let mut seen = Vec::new();
        run(&mut e, 0.5); // sample in the middle of each second, away from the boundaries
        for _ in 0..8 {
            run(&mut e, 1.0);
            let out: Vec<crate::util::AtomicF32> = (0..6 + 3 * 24).map(|_| crate::util::AtomicF32::new(0.0)).collect();
            e.publish(&out);
            seen.push(out[1].get() as usize);
        }
        assert_eq!(seen, vec![0, 1, 1, 2, 2, 3, 3, 0], "{seen:?}");
    }

    #[test]
    fn drift_makes_the_layers_slide_apart_and_without_it_they_stay_together() {
        let mut still = Ostinato::new(48_000.0, 1);
        still.set(&Settings { layers: 2, drift: 0.0, ..settings() });
        run(&mut still, 30.0);
        assert!((still.steps as i64 - 240).abs() <= 4, "two layers, no drift: {}", still.steps);
        let mut loose = Ostinato::new(48_000.0, 1);
        loose.set(&Settings { layers: 2, drift: 1.0, ..settings() });
        run(&mut loose, 30.0);
        assert!(loose.steps > still.steps, "the second layer runs faster: {} against {}", loose.steps, still.steps);
    }

    #[test]
    fn every_pattern_chord_and_cell_stays_finite_at_any_rate() {
        for rate in [22_050.0, 48_000.0, 96_000.0] {
            let mut e = Ostinato::new(rate, 1);
            for p in 0..6 {
                for c in 0..6 {
                    e.set(&Settings { pattern: p, chords: c, cell: 3 + (p + c) % 10, layers: 3, drift: 1.0, build: 1.0, speed: 1.0, space: 1.0, ..settings() });
                    let mut b = vec![0.0f32; 2 * 480];
                    for _ in 0..40 {
                        e.render(&mut b, 2);
                        assert!(b.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
                    }
                }
            }
        }
    }

    fn rms(v: &[f32]) -> f32 {
        (v.iter().map(|s| s * s).sum::<f32>() / v.len().max(1) as f32).sqrt()
    }

    #[test]
    fn the_cellos_drone_under_everything_and_the_bow_slows_their_arrival() {
        let level = |cello: f32, secs: f32, bow: f32| {
            let mut e = Ostinato::new(48_000.0, 1);
            e.set(&Settings { cello, bow, organ: 0.0, strings: 0.0, bass: 0.0, layers: 1, pluck: 0.0, build: 1.0, ..settings() });
            // no arpeggio notes are wanted here: silence the plucks with a very high cell speed floor is not possible, so compare against no cello
            rms(&run(&mut e, secs))
        };
        assert!(level(1.0, 4.0, 0.2) > level(0.0, 4.0, 0.2), "the cellos add sound");
        assert!(level(1.0, 0.5, 0.0) > level(1.0, 0.5, 1.0), "a slow bow is quieter at the start: {} against {}", level(1.0, 0.5, 0.0), level(1.0, 0.5, 1.0));
    }

    #[test]
    fn the_bass_pulses_every_step_and_the_section_and_swing_and_motion_do_their_part() {
        let mut e = Ostinato::new(48_000.0, 1);
        e.set(&Settings { bass: 1.0, ..settings() });
        run(&mut e, 10.0); // four steps a second at 120 bpm
        assert!((e.bass_hits as i64 - 40).abs() <= 2, "{} bass hits", e.bass_hits);
        let out = |s: Settings| run(&mut { let mut e = Ostinato::new(48_000.0, 1); e.set(&s); e }, 4.0);
        let base = out(settings());
        for (name, s) in [("strings", Settings { strings: 1.0, ..settings() }), ("swing", Settings { swing: 1.0, ..settings() }), ("motion", Settings { motion: 1.0, lfo_rate: 0.8, ..settings() })] {
            let other = out(s);
            assert!(base.iter().zip(&other).any(|(a, b)| (a - b).abs() > 1e-3), "{name} changes the sound");
        }
    }

    #[test]
    fn everything_up_full_stays_under_full_scale() {
        let mut e = Ostinato::new(48_000.0, 1);
        e.set(&Settings { build: 1.0, organ: 1.0, pluck: 1.0, cello: 1.0, strings: 1.0, bass: 1.0, layers: 3, speed: 1.0, space: 1.0, ..settings() });
        let out = run(&mut e, 12.0);
        assert!(out.iter().all(|s| s.is_finite() && s.abs() < 0.99), "full scale");
    }

    #[test]
    fn a_routed_note_plucks_by_hand() {
        let mut e = Ostinato::new(48_000.0, 1);
        e.set(&Settings { running: false, ..settings() });
        e.note_on(60, 1.0);
        assert!(run(&mut e, 0.5).iter().any(|s| s.abs() > 0.05));
    }
}

/// A fresh app for the slide's tests.
#[cfg(test)]
pub fn slide_test_app() -> OstinatoApp {
    OstinatoApp::new(Clock::shared(), Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()))
}

/// The name of setting `i` (the slide's tests check their indices against it).
#[cfg(test)]
pub fn control_name(i: usize) -> &'static str {
    DEFS[i].label
}
