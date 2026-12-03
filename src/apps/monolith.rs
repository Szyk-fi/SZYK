//! MONOLITH: huge cinematic sounds. A cycle of a few bars builds like a film cue and ends in a blast.
//!
//! Through the cycle a riser climbs (filtered noise and a rising tone), war drums march (one of four patterns, harder
//! as it builds), a wall of strings swells over the chord, and a low drone holds the root. At the end of the cycle
//! everything lands at once: a brass blast of the chord (detuned saws through a filter that opens and closes) and a
//! sub boom that falls and rings, in a very large room. The next cycle starts on the next chord of the progression.
//! Tension scales the whole build: more weight, more brightness, harder hits.
//!
//! As a ROVE app:
//! - START runs the cycle. Notes routed in play the brass by hand.
//! - Settings: Root, Chords, Rise (bars to the blast), Drone, Strings, Brass, Boom, Drums, Pulse, Riser, Tension, Space.
//!   The stick pushes Tension (X) and Riser (Y).
//! - Stick click: the blast now, and the next chord.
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

const NAME: &str = "Monolith";

pub const P_ROOT: usize = 0;
pub const P_CHORDS: usize = 1;
pub const P_RISE: usize = 2;
pub const P_DRONE: usize = 3;
pub const P_STRINGS: usize = 4;
pub const P_BRASS: usize = 5;
pub const P_BOOM: usize = 6;
pub const P_DRUMS: usize = 7;
pub const P_PULSE: usize = 8;
pub const P_RISER: usize = 9;
pub const P_TENSION: usize = 10;
pub const P_SPACE: usize = 11;
pub const P_OSTI: usize = 12;
pub const P_FIGURE: usize = 13;
pub const P_SWING: usize = 14;
pub const P_FILL: usize = 15;
pub const P_RATE: usize = 16;
pub const P_DEPTH: usize = 17;
pub const P_DEST: usize = 18;

pub const CHORD_NAMES: [&str; 4] = ["DARK", "HEROIC", "DOOM", "AWE"];
pub const PULSE_NAMES: [&str; 9] = ["OFF", "MARCH", "GALLOP", "STRIDE", "HEARTBEAT", "6/8", "SYNCOPATED", "ROLLING", "5 AGAINST 4"];
pub const FIGURE_NAMES: [&str; 6] = ["OFF", "DRIVE", "SIXTEENTHS", "3+3+2", "TRIPLET", "PEDAL"];
pub const DEST_NAMES: [&str; 5] = ["FILTER", "PITCH", "TREMOLO", "PAN", "ALL"];

fn show_chords(v: f32) -> String {
    CHORD_NAMES[(v.round() as usize).min(3)].to_string()
}
fn show_pulse(v: f32) -> String {
    PULSE_NAMES[(v.round() as usize).min(8)].to_string()
}
fn show_figure(v: f32) -> String {
    FIGURE_NAMES[(v.round() as usize).min(5)].to_string()
}
fn show_dest(v: f32) -> String {
    DEST_NAMES[(v.round() as usize).min(4)].to_string()
}
fn show_bars(v: f32) -> String {
    format!("{:.0} bars", v)
}
fn show_hz(v: f32) -> String {
    format!("{:.2} Hz", 0.05 * 2f32.powf(7.0 * v / 100.0))
}

static DEFS: [ParamDef; 19] = [
    ParamDef { label: "Root", lo: 24.0, hi: 60.0, default: 33.0, step: 1.0, show: super::szyk_kit::show_root },
    ParamDef { label: "Chords", lo: 0.0, hi: 3.0, default: 0.0, step: 1.0, show: show_chords },
    ParamDef { label: "Rise", lo: 2.0, hi: 16.0, default: 8.0, step: 2.0, show: show_bars },
    ParamDef { label: "Drone", lo: 0.0, hi: 100.0, default: 50.0, step: 2.0, show: show_percent },
    ParamDef { label: "Strings", lo: 0.0, hi: 100.0, default: 60.0, step: 2.0, show: show_percent },
    ParamDef { label: "Brass", lo: 0.0, hi: 100.0, default: 60.0, step: 2.0, show: show_percent },
    ParamDef { label: "Boom", lo: 0.0, hi: 100.0, default: 70.0, step: 2.0, show: show_percent },
    ParamDef { label: "Drums", lo: 0.0, hi: 100.0, default: 50.0, step: 2.0, show: show_percent },
    ParamDef { label: "Pulse", lo: 0.0, hi: 8.0, default: 1.0, step: 1.0, show: show_pulse },
    ParamDef { label: "Riser", lo: 0.0, hi: 100.0, default: 60.0, step: 2.0, show: show_percent },
    ParamDef { label: "Tension", lo: 0.0, hi: 100.0, default: 40.0, step: 1.0, show: show_percent },
    ParamDef { label: "Space", lo: 0.0, hi: 100.0, default: 70.0, step: 2.0, show: show_percent },
    ParamDef { label: "Ostinato", lo: 0.0, hi: 100.0, default: 40.0, step: 2.0, show: show_percent },
    ParamDef { label: "Figure", lo: 0.0, hi: 5.0, default: 1.0, step: 1.0, show: show_figure },
    ParamDef { label: "Swing", lo: 0.0, hi: 100.0, default: 0.0, step: 2.0, show: show_percent },
    ParamDef { label: "Fill", lo: 0.0, hi: 100.0, default: 40.0, step: 2.0, show: show_percent },
    ParamDef { label: "Rate", lo: 0.0, hi: 100.0, default: 30.0, step: 1.0, show: show_hz },
    ParamDef { label: "Depth", lo: 0.0, hi: 100.0, default: 25.0, step: 1.0, show: show_percent },
    ParamDef { label: "Dest", lo: 0.0, hi: 4.0, default: 4.0, step: 1.0, show: show_dest },
];

/// Scope layout: the header (progress, chord, drum step, drum / brass / boom flashes, riser, tension, ostinato step, motion), the output,
/// the run flag, a step count and the level.
const HEAD: usize = 10;
const S_OUT: usize = HEAD;
const S_RUN: usize = S_OUT + 64;
const S_TICKS: usize = S_RUN + 1;
const S_LEVEL: usize = S_RUN + 2;

const BG: Rgb565 = Rgb565::new(3, 3, 2);
const TITLE: Rgb565 = Rgb565::new(31, 34, 8);
const DIM: Rgb565 = Rgb565::new(16, 16, 8);

pub struct MonolithApp {
    host: Host,
    /// The slide (`slide_kit`).
    slide: Option<crate::ui_kit::slide_kit::Slide>,
    clock: Arc<Clock>,
    running: Arc<AtomicBool>,
}

impl MonolithApp {
    /// What the slide's pictures read besides the settings: the header, the output and the clock.
    fn slide_live(&self) -> crate::ui_kit::slide_kit::Live {
        let s = &self.host.scope;
        let lanes = vec![(0..HEAD).map(|f| s[f].get()).collect::<Vec<f32>>()];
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
        Self { host: Host::new(NAME, &DEFS, &[P_TENSION, P_RISER, P_STRINGS, P_BRASS, P_BOOM, P_DRUMS, P_SPACE, P_DEPTH], S_LEVEL + 1, &modbus, &mixer, &bus), slide: Some(crate::ui_kit::slide_kit::Slide::new(&super::monolith_slide::SPEC)), clock, running: Arc::new(AtomicBool::new(false)) }
    }
}

impl App for MonolithApp {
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
            self.host.tick_slide(input, [P_ROOT, P_TENSION], &mut s);
            self.slide = Some(s);
            return;
        }
        self.host.tick(input, [P_ROOT, P_TENSION]);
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
        Some(Box::new(MonolithProcessor { audio: self.host.audio(), engine: engine::Monolith::new(48_000.0, 0x0b10_c4ed), clock: Arc::clone(&self.clock), running: Arc::clone(&self.running), rate: 48_000.0 }))
    }

    fn draw(&mut self, fb: &mut FrameBuffer) {
        if self.host.menu {
            return draw_menu(fb, NAME, &self.host.params.rows(), self.host.row, BG, TITLE, DIM);
        }
        fill(fb, 0, 0, WIDTH as u32, HEIGHT as u32, BG);
        title(fb, NAME, TITLE);
        small(fb, &format!("{}   {}   tension {}", self.host.params.text(P_CHORDS), self.host.params.text(P_PULSE), self.host.params.text(P_TENSION)), 20, 56, DIM);
        small(fb, "START: run   Stick: tension / riser   Stick click: blast now   R1: menu", 20, 344, DIM);
    }
}

struct MonolithProcessor {
    audio: Audio,
    engine: engine::Monolith,
    clock: Arc<Clock>,
    running: Arc<AtomicBool>,
    rate: f32,
}

impl AudioProcessor for MonolithProcessor {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        if self.rate != sample_rate {
            self.engine.set_rate(sample_rate);
            self.rate = sample_rate;
        }
        let c = self.audio.controls((P_TENSION, Some(0)), (P_RISER, Some(1)));
        let p = &self.audio.params;
        let root = crate::song_key::pad_root(p.get(P_ROOT) as u8);
        let running = self.running.load(Ordering::Relaxed);
        self.engine.set(&engine::Settings {
            root: root as f32 + self.audio.transpose(),
            chords: p.get(P_CHORDS).round() as usize,
            rise: p.get(P_RISE).round() as usize,
            drone: p.norm(P_DRONE),
            strings: p.norm(P_STRINGS),
            brass: p.norm(P_BRASS),
            boom: p.norm(P_BOOM),
            drums: p.norm(P_DRUMS),
            pulse: p.get(P_PULSE).round() as usize,
            riser: p.norm(P_RISER),
            tension: p.norm(P_TENSION),
            space: p.norm(P_SPACE),
            osti: p.norm(P_OSTI),
            figure: p.get(P_FIGURE).round() as usize,
            swing: p.norm(P_SWING),
            fill: p.norm(P_FILL),
            rate: p.norm(P_RATE),
            depth: p.norm(P_DEPTH),
            dest: p.get(P_DEST).round() as usize,
            bpm: self.clock.bpm(),
            running,
            tune: self.audio.transpose(),
        });
        self.engine.set_controls(&c);
        let engine = &mut self.engine;
        self.audio.key_edges(root, |note, vel| if vel > 0 { engine.note_on(note, vel as f32 / 127.0) });
        self.engine.render(buffer, channels);
        let scope = &self.audio.scope;
        self.engine.publish(&scope[..HEAD]);
        capture(&scope[S_OUT..S_OUT + 64], buffer, channels, 12);
        scope[S_RUN].set(if running { 1.0 } else { 0.0 });
        scope[S_TICKS].set((self.engine.slams % 100_000) as f32);
        self.audio.finish(buffer, channels, S_LEVEL);
    }
}

pub(crate) mod engine {
    use super::super::szyk_kit::libm;
    use super::super::szyk_kit::math::*;
    use super::super::szyk_kit::{Controls, Room};

    const BRAAM: usize = 12;
    const TAIKO: usize = 6;
    const STRINGS: usize = 5;
    const STABS: usize = 10;

    /// The chord roots of each progression (semitones above Root) and whether each is minor.
    pub const PROGRESSIONS: [[(i8, bool); 4]; 4] = [
        [(0, true), (8, false), (3, false), (10, false)],
        [(0, true), (3, false), (10, false), (8, false)],
        [(0, true), (1, false), (0, true), (10, false)],
        [(0, false), (7, false), (9, true), (5, false)],
    ];

    /// The drum patterns: how hard each step is hit, and how many steps make a beat (4 sixteenths, 3 for the triplet).
    /// Their lengths differ: the last one is five beats long and turns against a bar of four.
    pub const PULSES: [(&[f32], usize); 9] = [
        (&[0.0; 16], 4),
        (&[1.0, 0.0, 0.0, 0.0, 0.7, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.7, 0.0, 0.0, 0.0], 4),
        (&[1.0, 0.0, 0.5, 0.6, 0.9, 0.0, 0.5, 0.6, 1.0, 0.0, 0.5, 0.6, 0.9, 0.0, 0.5, 0.6], 4),
        (&[1.0, 0.0, 0.5, 0.0, 0.8, 0.0, 0.5, 0.0, 1.0, 0.0, 0.5, 0.0, 0.8, 0.0, 0.5, 0.7], 4),
        (&[1.0, 0.0, 0.7, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.7, 0.0, 0.0, 0.0, 0.0, 0.0], 4),
        (&[1.0, 0.0, 0.4, 0.7, 0.0, 0.4, 0.9, 0.0, 0.4, 0.7, 0.4, 0.5], 3),
        (&[1.0, 0.0, 0.0, 0.6, 0.0, 0.8, 0.0, 0.0, 1.0, 0.0, 0.6, 0.0, 0.0, 0.7, 0.0, 0.5], 4),
        (&[1.0, 0.3, 0.4, 0.3, 0.8, 0.3, 0.4, 0.3, 1.0, 0.3, 0.4, 0.3, 0.8, 0.3, 0.5, 0.6], 4),
        (&[1.0, 0.0, 0.0, 0.0, 0.7, 0.0, 0.0, 0.0, 0.8, 0.0, 0.0, 0.0, 0.7, 0.0, 0.0, 0.0, 1.0, 0.0, 0.6, 0.0], 4),
    ];

    /// The ostinato figures: a step up the ladder of chord tones (0 root, 1 third, 2 fifth, 3 octave, 4 tenth,
    /// 5 twelfth), or a rest (255), and the steps to a beat.
    pub const FIGURES: [(&[u8], usize); 6] = [
        (&[255; 16], 4),
        (&[0, 255, 0, 255, 3, 255, 0, 255, 0, 255, 3, 255, 0, 255, 2, 255], 4),
        (&[0, 2, 3, 2, 0, 2, 3, 2, 1, 2, 3, 2, 1, 2, 3, 5], 4),
        (&[0, 255, 255, 2, 255, 255, 3, 255], 4),
        (&[0, 2, 3, 2, 0, 2, 3, 2, 1, 2, 3, 2], 3),
        (&[0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3], 4),
    ];

    /// The chord tone `i` steps up the ladder, in semitones above the chord root.
    pub fn ladder(minor: bool, i: u8) -> f32 {
        let tones = [0, if minor { 3 } else { 4 }, 7];
        (tones[i as usize % 3] + 12 * (i as i32 / 3)) as f32
    }

    /// A band-limited saw (polyBLEP): the step of the wave is rounded over one sample either side, so no energy
    /// folds back as the grit a plain saw makes at high pitch.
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

    /// The step of a pattern at `beats` of the cycle: `div` steps a beat, the second of each pair held back by `swing`.
    pub fn step_of(beats: f32, div: usize, swing: f32) -> i64 {
        let p = beats * div as f32;
        if div != 4 || swing <= 0.0 {
            return p.floor() as i64;
        }
        let pair = (p / 2.0).floor();
        let r = p - 2.0 * pair;
        2 * pair as i64 + (r >= 1.0 + swing * 0.6) as i64
    }

    #[derive(Clone, Copy)]
    pub struct Settings {
        pub root: f32,
        pub chords: usize,
        pub rise: usize,
        pub drone: f32,
        pub strings: f32,
        pub brass: f32,
        pub boom: f32,
        pub drums: f32,
        pub pulse: usize,
        pub riser: f32,
        pub tension: f32,
        pub space: f32,
        pub osti: f32,
        pub figure: usize,
        pub swing: f32,
        pub fill: f32,
        pub rate: f32,
        pub depth: f32,
        pub dest: usize,
        pub bpm: f32,
        pub running: bool,
        /// The V/Oct jack and transpose in semitones, for notes played by hand.
        pub tune: f32,
    }

    #[derive(Clone, Copy, Default)]
    struct Braam {
        ph: [f32; 3],
        sub: f32,
        hz: f32,
        age: f32,
        lev: f32,
        fall: f32,
        open: f32,
        open_fall: f32,
        bright: f32,
        lp: [f32; 2],
    }

    #[derive(Clone, Copy, Default)]
    struct Drum {
        ph: f32,
        hz: f32,
        lev: f32,
        fall: f32,
        noise: f32,
    }

    #[derive(Clone, Copy, Default)]
    struct Pad {
        hz: f32,
        target: f32,
        ph: [f32; 2],
        lp: f32,
    }

    #[derive(Clone, Copy, Default)]
    struct Stab {
        ph: f32,
        hz: f32,
        lev: f32,
        fall: f32,
        lp: f32,
        age: f32,
    }

    pub struct Monolith {
        sr: f32,
        s: Settings,
        room: Room,
        rng: Rng,
        braams: [Braam; BRAAM],
        drums: [Drum; TAIKO],
        pads: [Pad; STRINGS],
        stabs: [Stab; STABS],
        drone_ph: [f32; 3],
        drone_hz: f32,
        drone_lp: f32,
        boom: Drum,
        riser_lp: f32,
        riser_hp: f32,
        riser_ph: f32,
        strings_level: f32,
        /// Where we are in the cycle, in sixteenth steps, and the steps last played of the drums, the ostinato and a fill.
        master: f32,
        last_drum: i64,
        last_osti: i64,
        last_fill: i64,
        chord: usize,
        lfo: f32,
        lfo_now: f32,
        limit: f32,
        drum_step: usize,
        osti_step: usize,
        pub slams: u64,
        pub hits: u64,
        pub stabbed: u64,
        flash: [f32; 3],
        riser_now: f32,
    }

    impl Monolith {
        /// Not for the audio thread: it allocates the room.
        pub fn new(sr: f32, seed: u32) -> Self {
            let s = Settings { root: 33.0, chords: 0, rise: 8, drone: 0.5, strings: 0.6, brass: 0.6, boom: 0.7, drums: 0.5, pulse: 1, riser: 0.6, tension: 0.4, space: 0.7, osti: 0.4, figure: 1, swing: 0.0, fill: 0.4, rate: 0.3, depth: 0.25, dest: 4, bpm: 100.0, running: true, tune: 0.0 };
            Self { sr, s, room: Room::new(sr), rng: Rng(seed | 1), braams: [Braam::default(); BRAAM], drums: [Drum::default(); TAIKO], pads: [Pad::default(); STRINGS], stabs: [Stab::default(); STABS], drone_ph: [0.0; 3], drone_hz: 0.0, drone_lp: 0.0, boom: Drum::default(), riser_lp: 0.0, riser_hp: 0.0, riser_ph: 0.0, strings_level: 0.0, master: 0.0, last_drum: -1, last_osti: -1, last_fill: -1, chord: 0, lfo: 0.0, lfo_now: 0.0, limit: 1.0, drum_step: 0, osti_step: 0, slams: 0, hits: 0, stabbed: 0, flash: [0.0; 3], riser_now: 0.0 }
        }

        pub fn set_rate(&mut self, sr: f32) {
            self.sr = sr;
            self.room.set_rate(sr);
        }

        pub fn set(&mut self, s: &Settings) {
            self.s = Settings { chords: s.chords.min(3), rise: s.rise.clamp(2, 16), pulse: s.pulse.min(8), figure: s.figure.min(5), dest: s.dest.min(4), bpm: s.bpm.clamp(30.0, 300.0), ..*s };
        }

        pub fn set_controls(&mut self, c: &Controls) {
            if c.r1 {
                self.slam();
            }
        }

        /// A note played by hand: a brass blast on that note.
        pub fn note_on(&mut self, note: u8, vel: f32) {
            self.braam(note as f32 + self.s.tune, 0.5 + 0.5 * vel.clamp(0.0, 1.0));
        }

        fn cycle_steps(&self) -> f32 {
            self.s.rise as f32 * 16.0
        }

        pub fn progress(&self) -> f32 {
            (self.master / self.cycle_steps()).clamp(0.0, 1.0)
        }

        fn chord_root(&self) -> (f32, bool) {
            let (off, minor) = PROGRESSIONS[self.s.chords][self.chord % 4];
            (self.s.root + off as f32, minor)
        }

        fn braam(&mut self, midi: f32, vel: f32) {
            let sr = self.sr;
            let seconds = 2.0 + 2.5 * self.s.brass + 1.5 * self.s.tension;
            let k = (0..BRAAM).min_by(|a, b| self.braams[*a].lev.partial_cmp(&self.braams[*b].lev).unwrap()).unwrap_or(0);
            let b = &mut self.braams[k];
            *b = Braam { hz: mtof(midi) / sr, lev: vel, fall: libm::expf(-6.9 / (seconds * sr)), open: 1.0, open_fall: libm::expf(-6.9 / (1.6 * sr)), bright: 0.4 + 0.5 * self.s.tension, ..Braam::default() };
            self.flash[1] = 1.0;
        }

        fn taiko(&mut self, vel: f32) {
            let sr = self.sr;
            let k = (0..TAIKO).min_by(|a, b| self.drums[*a].lev.partial_cmp(&self.drums[*b].lev).unwrap()).unwrap_or(0);
            self.drums[k] = Drum { ph: 0.0, hz: 130.0 / sr, lev: vel, fall: libm::expf(-6.9 / (0.7 * sr)), noise: 0.5 };
            self.hits += 1;
            self.flash[0] = 1.0;
        }

        /// One staccato note of the ostinato, `tone` semitones above the chord root.
        fn stab(&mut self, tone: f32, vel: f32) {
            let sr = self.sr;
            let (root, _) = self.chord_root();
            let k = (0..STABS).min_by(|a, b| self.stabs[*a].lev.partial_cmp(&self.stabs[*b].lev).unwrap()).unwrap_or(0);
            self.stabs[k] = Stab { hz: mtof(root + 12.0 + tone) / sr, lev: vel, fall: libm::expf(-6.9 / (0.16 * sr)), ..Stab::default() };
            self.stabbed += 1;
        }

        /// The end of the cycle: the chord lands as brass and the boom, and the next chord begins.
        fn slam(&mut self) {
            let (root, _) = self.chord_root();
            let vel = 0.7 + 0.3 * self.s.tension;
            self.braam(root, vel);
            self.braam(root + 7.0, vel * 0.8);
            self.braam(root + 12.0, vel * 0.7);
            if self.s.tension > 0.5 {
                self.braam(root + 24.0, vel * 0.4);
            }
            let sr = self.sr;
            let seconds = 2.5 + 3.5 * self.s.boom;
            self.boom = Drum { ph: 0.0, hz: 85.0 / sr, lev: 1.0, fall: libm::expf(-6.9 / (seconds * sr)), noise: 1.0 };
            self.flash[2] = 1.0;
            self.taiko(1.0);
            self.slams += 1;
            self.chord = (self.chord + 1) % 4;
            self.master = 0.0;
            self.last_drum = -1;
            self.last_osti = -1;
            self.last_fill = -1;
        }

        pub fn publish(&self, out: &[crate::util::AtomicF32]) {
            out[0].set(self.progress());
            out[1].set(self.chord as f32);
            out[2].set(self.drum_step as f32);
            out[3].set(self.flash[0]);
            out[4].set(self.flash[1]);
            out[5].set(self.flash[2]);
            out[6].set(self.riser_now);
            out[7].set(self.s.tension);
            out[8].set(self.osti_step as f32);
            out[9].set(self.lfo_now);
        }

        /// What the drums, the ostinato and the fill do on a new step.
        fn sequence(&mut self, prog: f32) {
            let beats = self.master / 4.0;
            let tension = self.s.tension;
            let steps_left = self.cycle_steps() - self.master;
            let fill_len = 2.0 + 14.0 * self.s.fill;
            let filling = self.s.fill > 0.0 && steps_left <= fill_len;
            let (vels, div) = PULSES[self.s.pulse];
            let ds = step_of(beats, div, self.s.swing);
            if ds != self.last_drum {
                self.last_drum = ds;
                self.drum_step = (ds.rem_euclid(vels.len() as i64)) as usize;
                let hit = vels[self.drum_step];
                if hit > 0.0 && self.s.drums > 0.0 && !filling {
                    self.taiko(hit * self.s.drums * (0.4 + 0.6 * prog) * (0.6 + 0.4 * tension));
                }
            }
            if filling && self.s.drums > 0.0 {
                // a roll into the blast: a hit on every sixteenth, getting harder
                let fs = self.master.floor() as i64;
                if fs != self.last_fill {
                    self.last_fill = fs;
                    let k = 1.0 - steps_left / fill_len;
                    self.taiko(self.s.drums * (0.3 + 0.7 * k) * (0.7 + 0.3 * tension));
                }
            }
            let (notes, odiv) = FIGURES[self.s.figure];
            let os = step_of(beats, odiv, self.s.swing);
            if os != self.last_osti {
                self.last_osti = os;
                self.osti_step = (os.rem_euclid(notes.len() as i64)) as usize;
                let n = notes[self.osti_step];
                if n != 255 && self.s.osti > 0.0 {
                    let (_, minor) = self.chord_root();
                    let accent = if self.osti_step == 0 { 1.3 } else { 1.0 };
                    self.stab(ladder(minor, n), self.s.osti * (0.25 + 0.75 * prog) * accent * (0.6 + 0.4 * tension));
                }
            }
        }

        pub fn render(&mut self, out: &mut [f32], channels: usize) {
            let channels = channels.max(1);
            let sr = self.sr;
            let steps_per_sample = self.s.bpm / 60.0 * 4.0 / sr;
            self.room.set_tail(1.5 + 6.0 * self.s.space);
            let wet = 0.6 * self.s.space;
            let glide = 1.0 - libm::expf(-1.0 / (0.25 * sr));
            let swell = 1.0 - libm::expf(-1.0 / (0.8 * sr));
            let flash_fall = libm::expf(-1.0 / (0.25 * sr));
            let two_pi = 6.283_185_5 / sr;
            let tension = self.s.tension;
            let lfo_hz = 0.05 * pow2(7.0 * self.s.rate);
            let depth = self.s.depth;
            let (d_filter, d_pitch, d_trem, d_pan) = (matches!(self.s.dest, 0 | 4), matches!(self.s.dest, 1 | 4), matches!(self.s.dest, 2 | 4), matches!(self.s.dest, 3 | 4));
            let release = libm::expf(-1.0 / (0.25 * sr));
            for frame in out.chunks_mut(channels) {
                let prog = self.progress();
                self.lfo = wrap01(self.lfo + lfo_hz / sr);
                let m = sin01(self.lfo);
                self.lfo_now = m * depth;
                let filt = if d_filter { pow2(m * depth * 1.2) } else { 1.0 };
                let bend = if d_pitch { 1.0 + m * depth * 0.012 } else { 1.0 };
                let trem = if d_trem { 1.0 - depth * 0.45 * (0.5 + 0.5 * m) } else { 1.0 };
                let sway = if d_pan { m * depth * 0.5 } else { 0.0 };
                if self.s.running {
                    self.master += steps_per_sample;
                    if self.master >= self.cycle_steps() {
                        self.slam();
                    } else {
                        self.sequence(prog);
                    }
                }
                let (root, minor) = self.chord_root();
                let (mut l, mut r) = (0.0f32, 0.0f32);
                // the strings: a wall over the chord, brighter and louder as the cycle climbs
                let tones = [root, root + if minor { 3.0 } else { 4.0 }, root + 7.0, root + 12.0, root + 19.0];
                let target = if self.s.running { self.s.strings * (0.2 + 0.8 * prog) } else { 0.0 };
                self.strings_level += (target - self.strings_level) * swell;
                let cut = ((300.0 + 4500.0 * (0.25 * prog * prog + 0.75 * tension * prog + 0.1)) * filt * two_pi).min(0.7);
                for (i, p) in self.pads.iter_mut().enumerate() {
                    p.target = mtof(tones[i]) / sr;
                    if p.hz == 0.0 {
                        p.hz = p.target;
                    }
                    p.hz += (p.target - p.hz) * glide;
                    let hz = p.hz * bend;
                    p.ph[0] = wrap01(p.ph[0] + hz);
                    p.ph[1] = wrap01(p.ph[1] + hz * 1.004);
                    let x = (saw(p.ph[0], hz) + saw(p.ph[1], hz * 1.004)) * 0.5;
                    p.lp += cut * (x - p.lp);
                    let v = p.lp * self.strings_level * 0.13 * trem;
                    let pan = (i as f32 / (STRINGS - 1) as f32 + sway).clamp(0.0, 1.0);
                    l += v * (1.0 - 0.6 * pan);
                    r += v * (0.4 + 0.6 * pan);
                }
                // the drone: the chord's root, low
                let dt = mtof(root - 12.0) / sr;
                if self.drone_hz == 0.0 {
                    self.drone_hz = dt;
                }
                self.drone_hz += (dt - self.drone_hz) * glide;
                let dh = self.drone_hz * bend;
                let mut d = sin01(self.drone_ph[0]) * 0.8;
                self.drone_ph[0] = wrap01(self.drone_ph[0] + dh);
                let saw2 = (saw(self.drone_ph[1], dh * 2.0) + saw(self.drone_ph[2], dh * 2.006)) * 0.5;
                self.drone_ph[1] = wrap01(self.drone_ph[1] + dh * 2.0);
                self.drone_ph[2] = wrap01(self.drone_ph[2] + dh * 2.003);
                self.drone_lp += ((200.0 + 500.0 * tension) * filt * two_pi).min(0.3) * (saw2 - self.drone_lp);
                d += self.drone_lp * 0.5;
                let dl = if self.s.running { d * self.s.drone * (0.4 + 0.6 * tension) * 0.2 * trem } else { 0.0 };
                l += dl;
                r += dl;
                // the riser: soft noise opening upward and a clean tone climbing two octaves
                let n = self.rng.bipolar();
                let rcut = (250.0 * pow2(prog * 4.5) * two_pi).min(0.5);
                self.riser_lp += rcut * (n - self.riser_lp);
                self.riser_hp += (150.0 * two_pi) * (self.riser_lp - self.riser_hp);
                let band = self.riser_lp - self.riser_hp;
                let rh = mtof(root + 12.0 + prog * 24.0) / sr;
                self.riser_ph = wrap01(self.riser_ph + rh);
                let tone = (sin01(self.riser_ph) + 0.4 * sin01(self.riser_ph * 2.0)) * 0.5;
                let ramp = if self.s.running { self.s.riser * prog * prog * prog * (0.4 + 0.6 * tension) } else { 0.0 };
                self.riser_now = ramp;
                let rv = (band * 0.5 + tone * 0.35) * ramp * 0.5;
                l += rv;
                r -= rv * 0.3;
                // the drums
                for dr in self.drums.iter_mut() {
                    if dr.lev > 1e-4 {
                        dr.hz = (dr.hz * libm::expf(-1.0 / (0.05 * sr))).max(55.0 / sr);
                        dr.ph = wrap01(dr.ph + dr.hz);
                        let x = sin01(dr.ph) * 0.9 + self.rng.bipolar() * dr.noise * 0.05;
                        dr.noise *= 0.99;
                        let v = x * dr.lev * 0.6;
                        dr.lev *= dr.fall;
                        l += v;
                        r += v;
                    }
                }
                // the boom: a sine that falls from 85 to 30 Hz and rings
                if self.boom.lev > 1e-4 {
                    let b = &mut self.boom;
                    b.hz = (b.hz * libm::expf(-1.0 / (0.35 * sr))).max(30.0 / sr);
                    b.ph = wrap01(b.ph + b.hz);
                    let v = (sin01(b.ph) + self.rng.bipolar() * b.noise * 0.02) * b.lev * self.s.boom * 0.8;
                    b.noise *= 0.99;
                    b.lev *= b.fall;
                    l += v;
                    r += v;
                }
                // the ostinato: short staccato saws through a filter that follows the climb
                for st in self.stabs.iter_mut() {
                    if st.lev > 1e-4 {
                        st.age += 1.0;
                        st.ph = wrap01(st.ph + st.hz * bend);
                        let att = (st.age / (0.004 * sr)).min(1.0);
                        let c = ((500.0 + 3000.0 * (0.3 + 0.7 * tension) * (0.4 + 0.6 * prog)) * filt * two_pi).min(0.6);
                        st.lp += c * (saw(st.ph, st.hz * bend) - st.lp);
                        let v = st.lp * st.lev * att * 0.28 * trem;
                        st.lev *= st.fall;
                        l += v * 0.8;
                        r += v * 1.2;
                    }
                }
                // the brass: three band-limited saws and a sub through a filter that opens on the hit and closes
                for b in self.braams.iter_mut() {
                    if b.lev > 1e-4 {
                        b.age += 1.0;
                        let att = (b.age / (0.03 * sr)).min(1.0);
                        let mut x = 0.0;
                        for (j, mul) in [1.0f32, 1.006, 0.994].iter().enumerate() {
                            b.ph[j] = wrap01(b.ph[j] + b.hz * mul);
                            x += saw(b.ph[j], b.hz * mul);
                        }
                        b.sub = wrap01(b.sub + b.hz * 0.5);
                        let x = x / 3.0 + sin01(b.sub) * 0.5;
                        let c = ((150.0 + 3500.0 * b.bright * b.open * b.open) * two_pi).min(0.6);
                        b.lp[0] += c * (x - b.lp[0]);
                        b.lp[1] += c * (b.lp[0] - b.lp[1]);
                        let v = b.lp[1] * b.lev * att * self.s.brass * 0.3;
                        b.lev *= b.fall;
                        b.open *= b.open_fall;
                        l += v;
                        r += v;
                    }
                }
                let (wl, wr) = self.room.step(l, r);
                let (mut l, mut r) = (l + wl * wet, r + wr * wet);
                // a limiter: a gain that falls at once when the sum nears full scale and rises slowly after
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
                for f in self.flash.iter_mut() {
                    *f *= flash_fall;
                }
            }
            for b in self.braams.iter_mut() {
                if !(b.lev.is_finite() && b.lp[0].is_finite() && b.lp[1].is_finite() && b.ph[0].is_finite()) {
                    *b = Braam::default();
                }
            }
            for p in self.pads.iter_mut() {
                if !(p.lp.is_finite() && p.hz.is_finite()) {
                    *p = Pad::default();
                }
            }
            for st in self.stabs.iter_mut() {
                if !(st.lp.is_finite() && st.lev.is_finite() && st.ph.is_finite()) {
                    *st = Stab::default();
                }
            }
            if !(self.drone_lp.is_finite() && self.riser_lp.is_finite() && self.riser_hp.is_finite() && self.strings_level.is_finite() && self.master.is_finite() && self.boom.lev.is_finite() && self.boom.hz.is_finite() && self.limit.is_finite()) {
                self.drone_lp = 0.0;
                self.riser_lp = 0.0;
                self.riser_hp = 0.0;
                self.strings_level = 0.0;
                self.master = 0.0;
                self.limit = 1.0;
                self.boom = Drum::default();
            }
            for d in self.drums.iter_mut() {
                if !(d.lev.is_finite() && d.hz.is_finite() && d.ph.is_finite()) {
                    *d = Drum::default();
                }
            }
        }
    }
}

// `ctx` by that exact name: build.rs finds an app by this signature's text.
pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    Box::new(MonolithApp::new(Clock::shared(), ctx.get(), ctx.get(), ctx.get()))
}

#[cfg(test)]
mod tests {
    use super::engine::*;
    use super::*;

    fn settings() -> Settings {
        Settings { root: 33.0, chords: 0, rise: 2, drone: 0.5, strings: 0.6, brass: 0.6, boom: 0.7, drums: 0.5, pulse: 1, riser: 0.6, tension: 0.4, space: 0.0, osti: 0.4, figure: 0, swing: 0.0, fill: 0.0, rate: 0.3, depth: 0.0, dest: 4, bpm: 120.0, running: true, tune: 0.0 }
    }

    /// Renders `seconds` in blocks of 480 frames.
    fn run(e: &mut Monolith, seconds: f32) -> Vec<f32> {
        let mut all = Vec::new();
        let mut b = vec![0.0f32; 960];
        for _ in 0..(seconds * 100.0) as usize {
            e.render(&mut b, 2);
            all.extend_from_slice(&b);
        }
        all
    }

    fn rms(v: &[f32]) -> f32 {
        (v.iter().map(|s| s * s).sum::<f32>() / v.len().max(1) as f32).sqrt()
    }

    #[test]
    fn it_is_silent_stopped_and_sounds_running() {
        let mut e = Monolith::new(48_000.0, 1);
        e.set(&Settings { running: false, ..settings() });
        assert!(run(&mut e, 1.0).iter().all(|s| s.abs() < 1e-4));
        e.set(&settings());
        let out = run(&mut e, 5.0);
        assert!(out.iter().any(|s| s.abs() > 0.1) && out.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
    }

    #[test]
    fn the_cycle_ends_in_a_blast_every_set_number_of_bars() {
        // 120 bpm: a bar is two seconds, so a cycle of two bars is four.
        let mut e = Monolith::new(48_000.0, 1);
        e.set(&settings());
        run(&mut e, 20.5);
        assert!((e.slams as i64 - 5).abs() <= 1, "{} blasts in twenty seconds", e.slams);
        let mut long = Monolith::new(48_000.0, 1);
        long.set(&Settings { rise: 8, ..settings() });
        run(&mut long, 20.5);
        assert!(long.slams <= 2, "{} blasts at 8 bars", long.slams);
    }

    #[test]
    fn the_drums_follow_the_pattern_and_off_is_silent_of_drums() {
        let hits = |pulse: usize, swing: f32| {
            let mut e = Monolith::new(48_000.0, 1);
            e.set(&Settings { pulse, swing, rise: 16, ..settings() });
            run(&mut e, 10.0); // five bars
            e.hits
        };
        assert_eq!(hits(0, 0.0), 0);
        assert!((hits(1, 0.0) as i64 - 20).abs() <= 1, "march: {}", hits(1, 0.0));
        assert!((hits(5, 0.0) as i64 - 45).abs() <= 2, "the 6/8 pattern has nine hits to the bar: {}", hits(5, 0.0));
        assert!((hits(7, 0.0) as i64 - 80).abs() <= 3, "rolling: {}", hits(7, 0.0));
        assert!((hits(7, 1.0) as i64 - hits(7, 0.0) as i64).abs() <= 3, "swing moves the hits, it does not add or drop any");
        // five beats of the polymeter pattern against four of the bar: it does not come round with the bar
        assert!(hits(8, 0.0) > 0);
    }

    #[test]
    fn a_fill_rolls_into_the_blast() {
        let hits = |fill: f32| {
            let mut e = Monolith::new(48_000.0, 1);
            e.set(&Settings { pulse: 1, fill, rise: 2, ..settings() });
            run(&mut e, 3.9); // just short of the first blast
            e.hits
        };
        assert!(hits(1.0) > hits(0.0) + 8, "{} with a full fill, {} with none", hits(1.0), hits(0.0));
    }

    #[test]
    fn the_ostinato_plays_its_figure() {
        let stabs = |figure: usize| {
            let mut e = Monolith::new(48_000.0, 1);
            e.set(&Settings { figure, rise: 16, ..settings() });
            run(&mut e, 10.0); // five bars
            e.stabbed
        };
        assert_eq!(stabs(0), 0);
        assert!((stabs(5) as i64 - 80).abs() <= 2, "pedal: sixteen a bar: {}", stabs(5));
        assert!((stabs(1) as i64 - 40).abs() <= 3, "drive has eight notes a bar: {}", stabs(1));
        assert!(stabs(4) > 0);
    }

    #[test]
    fn motion_changes_the_sound_and_none_leaves_it_alone() {
        let still = |depth: f32, dest: usize| {
            let mut e = Monolith::new(48_000.0, 1);
            e.set(&Settings { depth, dest, rise: 16, figure: 2, space: 0.0, ..settings() });
            run(&mut e, 4.0)
        };
        let base = still(0.0, 4);
        for dest in 0..5 {
            let moved = still(1.0, dest);
            assert!(base.iter().zip(&moved).any(|(a, b)| (a - b).abs() > 1e-3), "destination {dest} changes the sound");
        }
    }

    #[test]
    fn tension_makes_it_louder_and_a_hand_played_note_blasts() {
        let level = |t: f32| {
            let mut e = Monolith::new(48_000.0, 1);
            e.set(&Settings { tension: t, rise: 16, ..settings() });
            rms(&run(&mut e, 12.0))
        };
        assert!(level(1.0) > level(0.0), "{} against {}", level(1.0), level(0.0));
        let mut e = Monolith::new(48_000.0, 1);
        e.set(&Settings { running: false, ..settings() });
        e.note_on(45, 1.0);
        assert!(run(&mut e, 0.5).iter().any(|s| s.abs() > 0.05));
    }

    #[test]
    fn everything_up_full_stays_under_full_scale() {
        let mut e = Monolith::new(48_000.0, 1);
        e.set(&Settings { tension: 1.0, drone: 1.0, strings: 1.0, brass: 1.0, boom: 1.0, drums: 1.0, riser: 1.0, osti: 1.0, space: 1.0, fill: 1.0, pulse: 7, figure: 2, rise: 4, root: 57.0, ..settings() });
        let out = run(&mut e, 12.0);
        let peak = out.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert!(peak < 0.98 && peak > 0.3, "peak {peak}");
    }

    #[test]
    fn the_top_end_is_clean_a_high_note_has_little_above_its_harmonics() {
        // A band-limited saw at a high pitch: the energy a plain saw folds back shows as noise between the
        // harmonics, so a high note must stay mostly the harmonics themselves. Compare the output to its own
        // sample-to-sample difference: a clean tone's difference is mostly the tone, a gritty one's is noise.
        let mut e = Monolith::new(48_000.0, 1);
        e.set(&Settings { running: false, brass: 1.0, tension: 1.0, space: 0.0, ..settings() });
        e.note_on(96, 1.0);
        let out = run(&mut e, 0.6);
        let mono: Vec<f32> = out.chunks(2).map(|f| f[0]).collect();
        let tail = &mono[4800..];
        let diff: Vec<f32> = tail.windows(2).map(|w| w[1] - w[0]).collect();
        assert!(rms(&diff) < rms(tail) * 1.6, "a high note: level {} and roughness {}", rms(tail), rms(&diff));
    }

    #[test]
    fn every_chord_pattern_and_cycle_stays_finite_at_any_rate() {
        for rate in [22_050.0, 48_000.0, 96_000.0] {
            let mut e = Monolith::new(rate, 1);
            for c in 0..4 {
                for p in 0..9 {
                    e.set(&Settings { chords: c, pulse: p, figure: p % 6, dest: p % 5, swing: 0.7, fill: 1.0, depth: 1.0, rate: 1.0, rise: 2 + 2 * ((c + p) % 8), tension: 1.0, drone: 1.0, strings: 1.0, brass: 1.0, boom: 1.0, drums: 1.0, riser: 1.0, osti: 1.0, space: 1.0, bpm: 300.0, ..settings() });
                    let mut b = vec![0.0f32; 2 * 480];
                    for _ in 0..80 {
                        e.render(&mut b, 2);
                        assert!(b.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
                    }
                }
            }
        }
    }
}

/// A fresh app for the slide's tests.
#[cfg(test)]
pub fn slide_test_app() -> MonolithApp {
    MonolithApp::new(Clock::shared(), Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()))
}

/// The name of setting `i` (the slide's tests check their indices against it).
#[cfg(test)]
pub fn control_name(i: usize) -> &'static str {
    DEFS[i].label
}
