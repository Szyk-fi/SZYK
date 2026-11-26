//! CONDUCTOR: a small ensemble that follows your hands.
//!
//! Four sections play in a minor key: a bass, a string pad, a lead line and a plucked pulse. They compose as
//! they go (the chords move bar by bar among six of the key's chords; the lead walks the scale and lands on
//! chord notes; the pulse runs up the chord), and you lead them:
//!
//! - The LEFT depth sensor is the dynamics: a hand close to it is loud, bright and busy; a hand far away is
//!   soft and sparse. With no hand there, the Dynamics setting is used.
//! - The RIGHT depth sensor is the beat: each time your hand comes down towards it is a beat, and the ensemble
//!   takes its tempo from the time between your beats (between 40 and 200 a minute). Stop beating and after four
//!   seconds it goes back to the project tempo.
//!
//! It works without the sensors too: the stick pushes Dynamics, and the tempo is the project's.
//!
//! As a ROVE app:
//! - START begins the piece.
//! - Pads, top row: the four sections in and out (BASS, STRINGS, LEAD, PULSE). Second row and half the third:
//!   the six chords; press one and the ensemble goes there at the next bar, and stays while it is held.
//!   Then HOLD (a fermata: time stops and the notes hang while it is held) and HIT (everyone strikes the chord
//!   now). Bottom row: hold one to hear that section alone.
//! - Settings: Root, Dynamics, Motion (how busy the lead and the pulse are), Space.
//!   Opens with Dynamics selected. The stick pushes Dynamics (X) and Motion (Y).
//! - Routed notes and the Trig jack: everyone strikes the chord built on that note. V/Oct moves the key.
//! - R1 opens the menu. Notes, mixer channel, audio bus, jacks and modulation come from `szyk_kit`.
//!
//! What it is not: an orchestra. The four sections are simple additive voices; the point is the leading.

use super::szyk_kit::{capture, draw_menu, fill, note_name, scene, show_percent, small, strip_wave, szyk_host_methods, title, Audio, Host, ParamDef, RoveSynth};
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

const NAME: &str = "Conductor";
/// The notes the audio thread remembers for the picture, each as: when it began (in beats), how long (beats),
/// its note number, its section.
const LOG: usize = 64;
const SECTIONS: [&str; 4] = ["BASS", "STRINGS", "LEAD", "PULSE"];
/// The six chords, as (semitones above the key, the four notes above that, name): the same six Monsoon uses.
const CHORDS: [(u8, [u8; 4], &str); 6] = [(0, [0, 3, 7, 10], "m7"), (8, [0, 4, 7, 11], "maj7"), (3, [0, 4, 7, 11], "maj7"), (5, [0, 3, 7, 10], "m7"), (7, [0, 3, 7, 10], "m7"), (10, [0, 4, 7, 10], "7")];

const P_ROOT: usize = 0;
const P_DYNAMICS: usize = 1;
const P_MOTION: usize = 2;
const P_SPACE: usize = 3;
static DEFS: [ParamDef; 4] = [
    ParamDef { label: "Root", lo: 36.0, hi: 60.0, default: 45.0, step: 1.0, show: super::szyk_kit::show_root },
    ParamDef { label: "Dynamics", lo: 0.0, hi: 100.0, default: 50.0, step: 2.0, show: show_percent },
    ParamDef { label: "Motion", lo: 0.0, hi: 100.0, default: 50.0, step: 2.0, show: show_percent },
    ParamDef { label: "Space", lo: 0.0, hi: 100.0, default: 60.0, step: 2.0, show: show_percent },
];

const S_NOW: usize = LOG * 4; // the beat count now
const S_TEMPO: usize = S_NOW + 1;
const S_CHORD: usize = S_NOW + 2;
const S_DYN: usize = S_NOW + 3; // the dynamics in force, 0..1
const S_HANDS: usize = S_NOW + 4; // ..+2
const S_IN: usize = S_NOW + 6; // ..+4: which sections are in
const S_LED: usize = S_NOW + 10; // 1 while the tempo is your hand's
const S_KEY: usize = S_NOW + 11;
const S_RUN: usize = S_NOW + 12;
const S_OUT: usize = S_NOW + 13; // ..+64
const S_LEVEL: usize = S_OUT + 64;

const BG: Rgb565 = Rgb565::new(4, 2, 2);
const TITLE: Rgb565 = Rgb565::new(31, 44, 22);
const DIM: Rgb565 = Rgb565::new(16, 22, 12);

pub struct ConductorApp {
    host: Host,
    clock: Arc<Clock>,
    running: Arc<AtomicBool>,
    seed: u32,
}

impl ConductorApp {
    pub fn new(clock: Arc<Clock>, modbus: Arc<ModBus>, mixer: Arc<MixerBus>, bus: Arc<AudioBus>) -> Self {
        let seed = if cfg!(test) { 0x5eed_1235 } else { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u32).unwrap_or(1) | 1 }; // a fixed seed in tests: two runs must be comparable
        Self::seeded(clock, modbus, mixer, bus, seed)
    }

    pub fn seeded(clock: Arc<Clock>, modbus: Arc<ModBus>, mixer: Arc<MixerBus>, bus: Arc<AudioBus>, seed: u32) -> Self {
        Self { host: Host::new(NAME, &DEFS, &[P_DYNAMICS, P_MOTION], S_LEVEL + 1, &modbus, &mixer, &bus), clock, running: Arc::new(AtomicBool::new(false)), seed }
    }
}

impl App for ConductorApp {
    szyk_host_methods!();

    fn running(&self) -> Option<bool> {
        Some(self.running.load(Ordering::Relaxed))
    }

    fn toggle_running(&mut self) {
        self.running.fetch_xor(true, Ordering::Relaxed);
    }

    fn tick(&mut self, input: &Input) {
        self.host.tick(input, [P_ROOT, P_DYNAMICS]);
    }

    fn slint_extra(&mut self) -> SlintExtra {
        if self.host.menu {
            return SlintExtra::None;
        }
        let pads = self.host.surface.controls().pads;
        let scope = &self.host.scope;
        let now = scope[S_NOW].get();
        // The score: the last eight beats, time left to right, pitch bottom to top. Bar lines and beat ticks.
        let x_of = |beat: f32| 30.0 + (beat - (now - 8.0)) / 8.0 * 440.0;
        let y_of = |note: f32| 250.0 - (note - 30.0) / 66.0 * 236.0;
        let mut grid = String::new();
        let first = (now - 8.0).ceil() as i32;
        for b in first..=now as i32 {
            let x = x_of(b as f32);
            if b.rem_euclid(4) == 0 {
                grid.push_str(&format!("M {x:.1} 14 L {x:.1} 250 "));
            } else {
                grid.push_str(&format!("M {x:.1} 244 l 0 6 "));
            }
        }
        // The baton: where "now" is.
        grid.push_str("M 470 10 L 470 254 ");
        let (mut low, mut high) = (String::new(), String::new());
        for e in 0..LOG {
            let (start, len, note, section) = (scope[e * 4].get(), scope[e * 4 + 1].get(), scope[e * 4 + 2].get(), scope[e * 4 + 3].get() as usize);
            if len <= 0.0 || start + len < now - 8.0 || start > now {
                continue;
            }
            let (x0, x1) = (x_of(start.max(now - 8.0)), x_of((start + len).min(now)));
            let stroke = format!("M {x0:.1} {y:.1} L {:.1} {y:.1} ", x1.max(x0 + 1.5), y = y_of(note));
            // The bass and the strings in the main colour, the lead and the pulse in the second.
            if section < 2 { low.push_str(&stroke) } else { high.push_str(&stroke) }
        }
        // Your two hands, as the engine has them: left = dynamics, right = the beat.
        let mut marks = Vec::new();
        for h in 0..2 {
            let v = scope[S_HANDS + h].get();
            let x = if h == 0 { 12.0 } else { 502.0 };
            marks.extend([x, 250.0 - v * 236.0, 5.0 + 5.0 * v, if v > 0.02 { 2.0 } else { 1.0 }]);
        }
        let chord = CHORDS[(scope[S_CHORD].get() as usize).min(5)];
        let name = note_name(((scope[S_KEY].get().clamp(0.0, 115.0) as u8) + chord.0) % 12 + 12);
        let playing: Vec<&str> = (0..4).filter(|s| scope[S_IN + s].get() > 0.5).map(|s| SECTIONS[s]).collect();
        let out: Vec<f32> = (0..64).map(|i| scope[S_OUT + i].get()).collect();
        let running = scope[S_RUN].get() > 0.5;
        let led = scope[S_LED].get() > 0.5;
        SlintExtra::Szyk(self.host.dress(scene(
            14,
            "CONDUCTOR",
            &format!("{}{} \u{B7} {:.0} BPM{} \u{B7} {}", name.trim_end_matches(|c: char| c.is_ascii_digit() || c == '-'), chord.2, scope[S_TEMPO].get(), if led { " (YOURS)" } else { "" }, if playing.is_empty() { "TACET".to_string() } else { playing.join(" ") }),
            if !running { "STOPPED" } else if led { "FOLLOWING" } else { "PLAYING" },
            running,
            scope[S_LEVEL].get(),
            vec![self.host.params.dial(P_DYNAMICS, true), self.host.params.dial(P_MOTION, false), self.host.params.dial(P_SPACE, false), super::szyk_kit::readout("DYNAMICS NOW", format!("{:.0}%", scope[S_DYN].get() * 100.0), scope[S_DYN].get())],
            [grid, low, high, strip_wave(&out)],
            pads,
            marks,
            "LEFT HAND = DYNAMICS \u{B7} RIGHT HAND = THE BEAT",
            "START   PADS sections / chords / HOLD HIT / solos   STICK dynamics / motion   R1 menu",
        )))
    }

    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        Some(Box::new(ConductorProcessor { audio: self.host.audio(), engine: engine::Conductor::new(48_000.0, self.seed), clock: Arc::clone(&self.clock), running: Arc::clone(&self.running), rate: 48_000.0 }))
    }

    fn draw(&mut self, fb: &mut FrameBuffer) {
        if self.host.menu {
            return draw_menu(fb, NAME, &self.host.params.rows(), self.host.row, BG, TITLE, DIM);
        }
        fill(fb, 0, 0, WIDTH as u32, HEIGHT as u32, BG);
        title(fb, NAME, TITLE);
        small(fb, &format!("{:.0} bpm   Root {}   Dynamics {}", self.host.scope[S_TEMPO].get(), self.host.params.text(P_ROOT), self.host.params.text(P_DYNAMICS)), 20, 56, DIM);
        for s in 0..4 {
            let on = self.host.scope[S_IN + s].get() > 0.5;
            fill(fb, 60 + s as i32 * 140, 100, 120, 60, if on { TITLE } else { DIM });
            small(fb, SECTIONS[s], 66 + s as i32 * 140, 106, BG);
        }
        for h in 0..2 {
            let v = (self.host.scope[S_HANDS + h].get() * 120.0) as u32;
            fill(fb, 20 + h as i32 * 590, 300 - v as i32, 10, v.max(2), TITLE);
        }
        small(fb, "Left hand: dynamics.  Right hand: the beat.  Pads: sections, chords, HOLD, HIT, solos", 20, 328, DIM);
        small(fb, "START: begin   Stick: dynamics / motion   R1: menu", 20, 344, DIM);
    }
}

struct ConductorProcessor {
    audio: Audio,
    engine: engine::Conductor,
    clock: Arc<Clock>,
    running: Arc<AtomicBool>,
    rate: f32,
}

impl AudioProcessor for ConductorProcessor {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        if self.rate != sample_rate {
            self.engine.set_rate(sample_rate); // the room was sized for any rate when the engine was built
            self.rate = sample_rate;
        }
        let c = self.audio.controls((P_DYNAMICS, Some(0)), (P_MOTION, Some(1)));
        let p = &self.audio.params;
        let root = crate::song_key::pad_root(p.get(P_ROOT) as u8);
        let transpose = self.audio.transpose();
        let running = self.running.load(Ordering::Relaxed);
        self.engine.set(root as f32 + transpose, p.norm(P_SPACE), self.clock.bpm(), running);
        self.engine.set_controls(&c);
        let engine = &mut self.engine;
        self.audio.key_edges(root, |note, vel| if vel > 0 { engine.strike(note as f32 + transpose, vel as f32 / 127.0) });
        self.engine.render(buffer, channels);
        let scope = &self.audio.scope;
        self.engine.publish(&scope[..S_OUT]);
        scope[S_RUN].set(if running { 1.0 } else { 0.0 });
        capture(&scope[S_OUT..S_OUT + 64], buffer, channels, 8);
        self.audio.finish(buffer, channels, S_LEVEL);
    }
}

pub(crate) mod engine {
    use super::super::szyk_kit::libm;
    use super::super::szyk_kit::math::*;
    use super::super::szyk_kit::{Controls, Room, RoveSynth};
    use super::{CHORDS, LOG};
    use crate::util::AtomicF32;

    /// The key's scale (natural minor), which the lead walks.
    const SCALE: [u8; 7] = [0, 2, 3, 5, 7, 8, 10];
    /// Voices: 0 the bass, 1..5 the strings, 5 the lead, 6 the pulse.
    const VOICES: usize = 7;
    const SECTION: [usize; VOICES] = [0, 1, 1, 1, 1, 2, 3];
    const PAN: [f32; VOICES] = [0.5, 0.2, 0.4, 0.6, 0.8, 0.62, 0.36];

    #[derive(Clone, Copy, Default)]
    struct Voice {
        phase: f32,
        turn: f32,
        level: f32,
        want: f32,
        rise: f32,
        fall: f32,
        /// Samples the note is still held for; after that it falls.
        hold: f32,
    }

    pub struct Conductor {
        sr: f32,
        rng: Rng,
        voices: [Voice; VOICES],
        room: Room,
        key: f32,
        space: f32,
        clock_bpm: f32,
        running: bool,
        // Leading.
        hands: [f32; 2],
        dynamics_set: f32,
        pub dynamics: f32,
        motion: f32,
        pub tempo: f32,
        /// The right hand: whether it is down, seconds since its last beat, and whether the tempo is its own.
        down: bool,
        since: f32,
        pub led: bool,
        // The piece.
        pub beat: f32,
        tick: i32,
        pub chord: usize,
        cue: Option<usize>,
        pub sections: [bool; 4],
        solo: Option<usize>,
        fermata: bool,
        pads: [bool; 16],
        degree: i32,
        arp: usize,
        log: [(f32, f32, f32, f32); LOG],
        next: usize,
        pub notes: [u32; 4],
    }

    impl Conductor {
        /// Not for the audio thread: it allocates the room.
        pub fn new(sr: f32, seed: u32) -> Self {
            Self { sr, rng: Rng(seed | 1), voices: [Voice::default(); VOICES], room: Room::new(sr), key: 45.0, space: 0.6, clock_bpm: 120.0, running: true, hands: [0.0; 2], dynamics_set: 0.5, dynamics: 0.5, motion: 0.5, tempo: 120.0, down: false, since: 99.0, led: false, beat: 0.0, tick: -1, chord: 0, cue: None, sections: [true; 4], solo: None, fermata: false, pads: [false; 16], degree: 7, arp: 0, log: [(0.0, 0.0, 0.0, 0.0); LOG], next: 0, notes: [0; 4] }
        }

        pub fn set_rate(&mut self, sr: f32) {
            self.sr = sr;
            self.room.set_rate(sr);
        }

        pub fn set(&mut self, key: f32, space: f32, bpm: f32, running: bool) {
            self.key = key;
            self.space = space;
            self.clock_bpm = bpm.clamp(30.0, 300.0);
            self.running = running;
        }

        /// The note log, then: the beat now, the tempo, the chord, the dynamics, the hands, the sections, whether
        /// the tempo is the hand's, the key.
        pub fn publish(&self, out: &[AtomicF32]) {
            for (i, e) in self.log.iter().enumerate() {
                for (slot, v) in out[i * 4..i * 4 + 4].iter().zip([e.0, e.1, e.2, e.3]) {
                    slot.set(v);
                }
            }
            let tail = [self.beat, self.tempo, self.chord as f32, self.dynamics, self.hands[0], self.hands[1], self.sections[0] as u8 as f32, self.sections[1] as u8 as f32, self.sections[2] as u8 as f32, self.sections[3] as u8 as f32, self.led as u8 as f32, self.key];
            for (slot, v) in out[LOG * 4..].iter().zip(tail) {
                slot.set(v);
            }
        }

        fn unit(&mut self) -> f32 {
            0.5 + 0.5 * self.rng.bipolar()
        }

        /// The chord's note `k` (0..4), as a note number above the key, within one octave.
        fn chord_note(&self, k: usize) -> f32 {
            let (offset, tones, _) = CHORDS[self.chord];
            ((offset + tones[k % 4]) % 12) as f32
        }

        /// Start a note on voice `v`: `beats` long, `soft` seconds of attack, at `level`.
        fn play(&mut self, v: usize, note: f32, beats: f32, soft: f32, level: f32) {
            let seconds = beats * 60.0 / self.tempo;
            let voice = &mut self.voices[v];
            voice.turn = mtof(note).min(self.sr * 0.08) / self.sr;
            voice.want = level;
            voice.rise = 1.0 - libm::expf(-1.0 / (soft.max(0.003) * self.sr));
            voice.fall = libm::expf(-4.6 / ((0.08 + seconds * 0.6) * self.sr));
            voice.hold = seconds * self.sr;
            self.log[self.next] = (self.beat, beats, note, SECTION[v] as f32);
            self.next = (self.next + 1) % LOG;
            self.notes[SECTION[v]] += 1;
        }

        /// Everyone strikes the chord built on `root` (a note number) now: what HIT and a routed note do.
        pub fn strike(&mut self, root: f32, vel: f32) {
            let level = 0.35 + 0.5 * vel;
            let tones = CHORDS[self.chord].1;
            self.play(0, root - 12.0, 1.0, 0.004, level);
            for k in 0..4 {
                self.play(1 + k, root + tones[k] as f32 + if k > 1 { 0.0 } else { 12.0 }, 1.0, 0.004, level * 0.5);
            }
            self.play(5, root + 24.0, 1.0, 0.004, level * 0.6);
            self.play(6, root + 12.0 + tones[2] as f32, 0.5, 0.003, level * 0.6);
        }

        /// A sixteenth of the piece: who plays what on tick `t` (16 to the bar).
        fn sixteenth(&mut self, t: i32) {
            let d = self.dynamics;
            let busy = clamp(0.25 + 0.5 * self.motion + 0.35 * d, 0.0, 1.0);
            let in_bar = t.rem_euclid(16);
            if in_bar == 0 {
                // A new bar: the chord you cued, or one the ensemble picks (home three times in ten).
                self.chord = match self.cue.take() {
                    Some(c) => c,
                    None if t == 0 => 0,
                    None if self.unit() < 0.3 => 0,
                    None => (self.chord + 1 + (self.rng.next_u32() % 5) as usize) % 6,
                };
                if self.sections[1] {
                    for k in 0..4 {
                        // The strings: the chord, spread over two octaves, swelling in.
                        let octave = if k < 2 { 12.0 } else { 0.0 };
                        self.play(1 + k, self.key + 12.0 + octave + self.chord_note(k), 3.9, 0.35 - 0.25 * d, (0.1 + 0.16 * d) * 1.0);
                    }
                }
            }
            // The bass: the chord's root on one, again on three when it is loud enough.
            if self.sections[0] && (in_bar == 0 || (in_bar == 8 && d > 0.45)) {
                self.play(0, self.key - 12.0 + self.chord_note(0), if d > 0.45 { 1.8 } else { 3.6 }, 0.01, 0.3 + 0.3 * d);
            }
            // The lead: on the beat always possible, on the off-beats and the sixteenths as it gets busier.
            let lead_may = in_bar % 4 == 0 || (in_bar % 2 == 0 && busy > 0.45) || busy > 0.8;
            if self.sections[2] && lead_may && self.unit() < 0.35 + 0.5 * busy {
                self.degree = (self.degree + (self.rng.next_u32() % 5) as i32 - 2).clamp(0, 13);
                let mut note = SCALE[self.degree as usize % 7] as f32 + 12.0 * (self.degree / 7) as f32;
                if in_bar % 8 == 0 {
                    // On the strong beats it lands on the nearest note of the chord.
                    let best = (0..4).map(|k| self.chord_note(k)).fold(99.0f32, |b, c| if fabs(c - note.rem_euclid(12.0)) < fabs(b - note.rem_euclid(12.0)) { c } else { b });
                    note = note - note.rem_euclid(12.0) + best;
                }
                let beats = if in_bar % 4 == 0 { 0.9 } else { 0.45 };
                self.play(5, self.key + 12.0 + note, beats, 0.02, 0.2 + 0.25 * d);
            }
            // The pulse: up the chord in eighths, in sixteenths when it is busy.
            if self.sections[3] && (in_bar % 2 == 0 || busy > 0.65) {
                self.arp = (self.arp + 1) % 8;
                self.play(6, self.key + self.chord_note(self.arp % 4) + 12.0 * (self.arp / 4) as f32, 0.2, 0.003, 0.14 + 0.2 * d);
            }
        }

        /// Once a block: read the hands, find the tempo, move the piece on.
        pub fn lead(&mut self, dt: f32) {
            // Left hand: the dynamics, when there is a hand; the setting otherwise. It moves over a fifth of a second.
            let want = if self.hands[0] > 0.02 { self.hands[0] } else { self.dynamics_set };
            self.dynamics += (want - self.dynamics) * (dt / 0.2).min(1.0);
            // Right hand: a beat each time it comes down past 0.55 after having been above 0.35.
            self.since += dt;
            let h = self.hands[1];
            if !self.down && h > 0.55 {
                self.down = true;
                if (0.3..=1.5).contains(&self.since) {
                    let yours = 60.0 / self.since;
                    self.tempo = if self.led { self.tempo + (yours - self.tempo) * 0.5 } else { yours };
                    self.led = true;
                }
                self.since = 0.0;
            } else if self.down && h < 0.35 {
                self.down = false;
            }
            if self.since > 4.0 {
                self.led = false;
            }
            if !self.led {
                self.tempo += (self.clock_bpm - self.tempo) * (dt / 0.5).min(1.0);
            }
            if !self.running || self.fermata {
                return;
            }
            self.beat += dt * self.tempo / 60.0;
            let t = (self.beat * 4.0) as i32;
            // A long block can hold more than one sixteenth: play each.
            while self.tick < t {
                self.tick += 1;
                let now = self.tick;
                self.sixteenth(now);
            }
        }
    }

    impl RoveSynth for Conductor {
        fn note_on(&mut self, note: u8, vel: f32) {
            self.strike(note as f32, vel);
        }

        fn note_off(&mut self, _note: u8) {}

        fn set_controls(&mut self, c: &Controls) {
            self.dynamics_set = 0.5 + 0.5 * c.joy_x;
            self.motion = 0.5 + 0.5 * c.joy_y;
            self.hands = c.hands;
            let down: [bool; 16] = core::array::from_fn(|i| c.pads[i] > 0.02);
            for p in 0..16 {
                let pressed = down[p] && !self.pads[p];
                match p {
                    0..=3 if pressed => self.sections[p] = !self.sections[p],
                    4..=9 if down[p] => self.cue = Some(p - 4),
                    11 if pressed => self.strike(self.key + CHORDS[self.chord].0 as f32, 0.5 + 0.5 * c.pads[p]),
                    _ => {}
                }
            }
            self.fermata = down[10];
            self.solo = (12..16).find(|p| down[*p]).map(|p| p - 12);
            self.pads = down;
        }

        fn render(&mut self, out: &mut [f32], channels: usize) {
            let channels = channels.max(1);
            self.lead((out.len() / channels) as f32 / self.sr);
            // Brighter as it gets louder: the upper partials fall off less.
            let tilt = 2.4 - 1.3 * self.dynamics;
            let partials: [f32; 4] = core::array::from_fn(|h| 1.0 / libm::powf((h + 1) as f32, tilt));
            let master = 0.7 * (0.35 + 0.65 * self.dynamics);
            self.room.set_tail(1.0 + 3.0 * self.space);
            let wet = 0.12 + 0.4 * self.space;
            let held = self.fermata || !self.running;
            for frame in out.chunks_mut(channels) {
                let (mut l, mut r) = (0.0, 0.0);
                for (i, v) in self.voices.iter_mut().enumerate() {
                    if v.level < 0.0002 && v.want == 0.0 {
                        continue;
                    }
                    if v.hold > 0.0 {
                        v.level += (v.want - v.level) * v.rise;
                        // A fermata stops the clock on every note: nothing runs out while it is held.
                        if !(held && self.fermata) {
                            v.hold -= 1.0;
                        }
                    } else {
                        v.want = 0.0;
                        v.level *= v.fall;
                    }
                    v.phase = wrap01(v.phase + v.turn);
                    let mut s = 0.0;
                    for (h, a) in partials.iter().enumerate() {
                        s += a * sin01(v.phase * (h + 1) as f32);
                    }
                    let duck = match self.solo {
                        Some(section) if section != SECTION[i] => 0.12,
                        _ => 1.0,
                    };
                    let s = s * v.level * master * duck;
                    l += s * (1.0 - PAN[i]);
                    r += s * PAN[i];
                }
                let (wl, wr) = self.room.step(l, r);
                let (l, r) = (sat(l + wl * wet), sat(r + wr * wet));
                if channels == 1 {
                    frame[0] = (l + r) * 0.5;
                } else {
                    for (ch, o) in frame.iter_mut().enumerate() {
                        *o = if ch % 2 == 0 { l } else { r };
                    }
                }
            }
            for v in self.voices.iter_mut() {
                if !(v.level.is_finite() && v.phase.is_finite()) {
                    *v = Voice::default();
                }
            }
            if !(self.beat.is_finite() && self.tempo.is_finite()) || self.beat > 1.0e6 {
                // Days of playing: start counting again rather than lose precision.
                self.beat = 0.0;
                self.tick = -1;
                self.tempo = self.clock_bpm;
                self.log = [(0.0, 0.0, 0.0, 0.0); LOG];
            }
        }
    }
}

// `ctx` by that exact name: build.rs finds an app by this signature's text.
pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    Box::new(ConductorApp::new(Clock::shared(), ctx.get(), ctx.get(), ctx.get()))
}

#[cfg(test)]
mod tests {
    use super::engine::Conductor;
    use super::*;
    use super::super::szyk_kit::Controls;

    fn new_app() -> ConductorApp {
        ConductorApp::seeded(Arc::new(Clock::new()), Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()), 55)
    }

    fn ensemble() -> Conductor {
        let mut e = Conductor::new(48_000.0, 55);
        e.set(45.0, 0.3, 120.0, true);
        e
    }

    fn pads(held: &[usize]) -> [f32; 16] {
        std::array::from_fn(|i| if held.contains(&i) { 0.9 } else { 0.0 })
    }

    /// Play `seconds` with these controls; returns the sound (one channel).
    fn play(e: &mut Conductor, c: &Controls, seconds: f32) -> Vec<f32> {
        let mut all = Vec::new();
        let mut b = vec![0.0f32; 480];
        for _ in 0..(seconds * 100.0) as usize {
            e.set_controls(c);
            e.render(&mut b, 1);
            all.extend_from_slice(&b);
        }
        all
    }

    fn rms(b: &[f32]) -> f32 {
        (b.iter().map(|s| s * s).sum::<f32>() / b.len().max(1) as f32).sqrt()
    }

    #[test]
    fn the_left_hand_is_the_dynamics() {
        let run = |hand: f32| {
            let mut e = ensemble();
            let sound = play(&mut e, &Controls { hands: [hand, 0.0], ..Default::default() }, 16.0);
            assert!(sound.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
            (rms(&sound[96_000..]), e.notes[2] + e.notes[3], e.dynamics)
        };
        let (soft, few, d0) = run(0.05);
        let (loud, many, d1) = run(1.0);
        assert!(d0 < 0.1 && d1 > 0.95, "the dynamics follow the hand: {d0} {d1}");
        assert!(loud > soft * 2.0, "a close hand is louder: {loud} against {soft}");
        assert!(many as f32 > few as f32 * 1.3, "and busier: {many} notes against {few}");
        // No hand: the setting (the stick pushes it).
        let mut e = ensemble();
        play(&mut e, &Controls { joy_x: 0.6, ..Default::default() }, 2.0);
        assert!((e.dynamics - 0.8).abs() < 0.02, "no hand: the Dynamics setting, {}", e.dynamics);
    }

    #[test]
    fn the_right_hand_beats_the_tempo_and_it_goes_back_to_the_clock_when_you_stop() {
        let mut e = ensemble();
        // Beat every 0.75 s (80 a minute): the hand is down for the first 0.2 s of each.
        let mut b = vec![0.0f32; 480];
        for i in 0..800 {
            let t = i as f32 * 0.01;
            let hand = if (t % 0.75) < 0.2 { 0.9 } else { 0.1 };
            e.set_controls(&Controls { hands: [0.0, hand], ..Default::default() });
            e.render(&mut b, 1);
        }
        assert!(e.led && (e.tempo - 80.0).abs() < 3.0, "led at {} bpm", e.tempo);
        // The piece really moves at that tempo: beats counted over the next six seconds (one more hand beat a 0.75 s).
        let before = e.beat;
        for i in 0..600 {
            let t = 8.0 + i as f32 * 0.01;
            let hand = if (t % 0.75) < 0.2 { 0.9 } else { 0.1 };
            e.set_controls(&Controls { hands: [0.0, hand], ..Default::default() });
            e.render(&mut b, 1);
        }
        assert!(((e.beat - before) - 8.0).abs() < 0.4, "eight beats in six seconds at 80: {}", e.beat - before);
        play(&mut e, &Controls::default(), 6.0);
        assert!(!e.led && (e.tempo - 120.0).abs() < 1.0, "no beats for four seconds: back to the clock, {}", e.tempo);
    }

    #[test]
    fn pads_bring_sections_in_and_out_cue_chords_hold_and_solo() {
        let mut e = ensemble();
        play(&mut e, &Controls::default(), 1.0);
        // Pads 0, 2, 3: the bass, the lead and the pulse go out. Only the strings play.
        play(&mut e, &Controls { pads: pads(&[0, 2, 3]), ..Default::default() }, 0.05);
        let before = e.notes;
        play(&mut e, &Controls::default(), 8.0);
        assert_eq!((e.notes[0] - before[0], e.notes[2] - before[2], e.notes[3] - before[3]), (0, 0, 0), "three sections are out");
        assert!(e.notes[1] > before[1], "the strings play on");
        // Pad 6 is the third chord: it is there from the next bar, and stays while held.
        play(&mut e, &Controls { pads: pads(&[6]), ..Default::default() }, 6.0);
        assert_eq!(e.chord, 2);
        // HOLD: time stops.
        let at = e.beat;
        let held = play(&mut e, &Controls { pads: pads(&[10]), ..Default::default() }, 3.0);
        assert_eq!(e.beat, at, "a fermata stops the beat");
        assert!(rms(&held[96_000..]) > 0.005, "and the notes hang: {}", rms(&held[96_000..]));
        // Solo the bass while only the strings are in: nearly silent.
        let all = rms(&play(&mut e, &Controls::default(), 4.0));
        let solo = rms(&play(&mut e, &Controls { pads: pads(&[12]), ..Default::default() }, 4.0)[48_000..]);
        assert!(solo < all * 0.4, "the strings duck under a bass solo: {solo} against {all}");
    }

    #[test]
    fn the_app_is_silent_when_opened_start_plays_and_a_note_is_a_hit() {
        let mut app = new_app();
        let mut p = app.audio_processor().unwrap();
        let mut b = vec![0.0f32; 1024];
        let mut peak = |app: &mut ConductorApp, input: &Input, blocks: usize| {
            let mut m = 0.0f32;
            for _ in 0..blocks {
                app.tick(input);
                p.process(&mut b, 2, 48_000.0);
                assert!(b.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
                m = m.max(b.iter().fold(0.0, |m, s| m.max(s.abs())));
            }
            m
        };
        assert_eq!(peak(&mut app, &Input::default(), 100), 0.0, "opened: tacet");
        let mut keys = crate::app::MidiKeys::default();
        keys.0[57] = 110;
        assert!(peak(&mut app, &Input { midi_keys: keys, ..Default::default() }, 10) > 0.1, "a note: everyone strikes");
        app.toggle_running();
        assert!(peak(&mut app, &Input { hands: [0.8, 0.0], ..Default::default() }, 200) > 0.1, "START: the piece plays");
        let SlintExtra::Szyk(x) = app.slint_extra() else { panic!("the panel") };
        assert_eq!((x.kind, x.dials.len(), x.paths.len(), x.status.as_str()), (14, 4, 4, "PLAYING"));
        assert!(x.kicker.contains("BPM") && x.kicker.contains("BASS"), "{}", x.kicker);
        // The hands are ignored when the performance is disarmed.
        app.tick(&Input { hands: [1.0, 1.0], performance_off: true, ..Default::default() });
        assert_eq!(app.host.surface.controls().hands, [0.0, 0.0]);
        app.toggle_running();
        peak(&mut app, &Input::default(), 400);
        assert!(peak(&mut app, &Input::default(), 30) < 0.002, "stopped: it rings out");
    }

    #[test]
    fn a_storm_of_controls_stays_finite_at_any_rate() {
        let mut e = Conductor::new(48_000.0, 3);
        let mut seed = 61u32;
        let mut next = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as f32 / 16_777_216.0
        };
        let mut out = vec![0.0f32; 512];
        for i in 0..2500 {
            if i % 500 == 0 {
                e.set_rate([22_050.0, 44_100.0, 96_000.0, 192_000.0, 48_000.0][i / 500]);
            }
            let mut c = Controls::default();
            for p in c.pads.iter_mut() {
                *p = if next() > 0.6 { next() } else { 0.0 };
            }
            c.joy_x = next() * 2.0 - 1.0;
            c.joy_y = next() * 2.0 - 1.0;
            c.hands = [next(), next()];
            e.set(next() * 127.0, next(), 20.0 + next() * 400.0, next() > 0.2);
            e.set_controls(&c);
            if next() > 0.7 {
                e.note_on((next() * 127.0) as u8, next());
            }
            e.render(&mut out, 2);
            assert!(out.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
            assert!((40.0..=300.0).contains(&e.tempo), "tempo {}", e.tempo);
        }
    }
}
