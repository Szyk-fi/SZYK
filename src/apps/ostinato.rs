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
//! - Settings: Root, Chords, Bars, Pattern, Cell, Speed, Layers, Drift, Pluck, Organ, Build, Space.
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

pub const CHORD_NAMES: [&str; 6] = ["I-VI-III-VII", "I-VII-VI-VII", "I-v-VI-III", "I-iv-VI-V", "I-V-vi-IV", "DRONE"];
pub const PATTERN_NAMES: [&str; 6] = ["ROLL", "GLASS", "WAVE", "STAIR", "PULSE", "BROKEN"];

fn show_chords(v: f32) -> String {
    CHORD_NAMES[(v.round() as usize).min(5)].to_string()
}
fn show_pattern(v: f32) -> String {
    PATTERN_NAMES[(v.round() as usize).min(5)].to_string()
}
fn show_count(v: f32) -> String {
    format!("{:.0}", v)
}

static DEFS: [ParamDef; 12] = [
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
];

/// Scope layout: a header (cell step, chord, share of the chord done, build), the recent notes (midi, layer, age
/// in seconds), the output, then the run flag, a step count and the level.
const EVENTS: usize = 24;
const S_HEAD: usize = 0;
const S_EVENTS: usize = 4;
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
        let mut lanes = vec![(0..4).map(|f| s[S_HEAD + f].get()).collect::<Vec<f32>>()];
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
        Self { host: Host::new(NAME, &DEFS, &[P_BUILD, P_DRIFT], S_LEVEL + 1, &modbus, &mixer, &bus), slide: Some(crate::ui_kit::slide_kit::Slide::new(&super::ostinato_slide::SPEC)), clock, running: Arc::new(AtomicBool::new(false)) }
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
            let s = Settings { root: 33.0, chords: 0, bars: 2, pattern: 1, cell: 8, speed: 0.5, layers: 2, drift: 0.15, pluck: 0.5, organ: 0.6, build: 0.3, space: 0.5, bpm: 100.0, running: true, tune: 0.0 };
            Self { sr, s, room: Room::new(sr), plucks: [Pluck::default(); POOL], pipes: [Pipe::default(); ORGAN], organ_level: 0.0, phase: [0.0; LAYERS], last: [-1; LAYERS], master: 0.0, steps: 0, events: [Event { midi: 0.0, layer: 0.0, age: 99.0 }; EVENTS], next_event: 0, chord: 0, chord_share: 0.0, cell_step: 0 }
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
            for frame in out.chunks_mut(channels) {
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
                        let whole = self.phase[l].floor() as i64;
                        if whole != self.last[l] {
                            self.last[l] = whole;
                            self.steps += 1;
                            self.play(l, whole);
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
                let mut s = o * 0.11 * self.organ_level;
                for p in self.plucks.iter_mut() {
                    if p.level > 1e-5 {
                        p.phase = wrap01(p.phase + p.hz);
                        let v = sin01(p.phase) + 0.5 * p.bright * sin01(p.phase * 2.0) + 0.25 * p.bright * p.bright * sin01(p.phase * 3.0);
                        s += v * p.level * 0.32;
                        p.level *= p.fall;
                    }
                }
                let (wl, wr) = self.room.step(s, s);
                let (l, r) = (sat((s + wl * wet) * 0.9), sat((s + wr * wet) * 0.9));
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
        Settings { root: 33.0, chords: 0, bars: 2, pattern: 1, cell: 8, speed: 0.5, layers: 1, drift: 0.0, pluck: 0.5, organ: 0.6, build: 0.3, space: 0.0, bpm: 120.0, running: true, tune: 0.0 }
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
            let out: Vec<crate::util::AtomicF32> = (0..4 + 3 * 24).map(|_| crate::util::AtomicF32::new(0.0)).collect();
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
