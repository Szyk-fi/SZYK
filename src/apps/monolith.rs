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

pub const CHORD_NAMES: [&str; 4] = ["DARK", "HEROIC", "DOOM", "AWE"];
pub const PULSE_NAMES: [&str; 5] = ["OFF", "MARCH", "GALLOP", "STRIDE", "HEARTBEAT"];

fn show_chords(v: f32) -> String {
    CHORD_NAMES[(v.round() as usize).min(3)].to_string()
}
fn show_pulse(v: f32) -> String {
    PULSE_NAMES[(v.round() as usize).min(4)].to_string()
}
fn show_bars(v: f32) -> String {
    format!("{:.0} bars", v)
}

static DEFS: [ParamDef; 12] = [
    ParamDef { label: "Root", lo: 24.0, hi: 60.0, default: 33.0, step: 1.0, show: super::szyk_kit::show_root },
    ParamDef { label: "Chords", lo: 0.0, hi: 3.0, default: 0.0, step: 1.0, show: show_chords },
    ParamDef { label: "Rise", lo: 2.0, hi: 16.0, default: 8.0, step: 2.0, show: show_bars },
    ParamDef { label: "Drone", lo: 0.0, hi: 100.0, default: 50.0, step: 2.0, show: show_percent },
    ParamDef { label: "Strings", lo: 0.0, hi: 100.0, default: 60.0, step: 2.0, show: show_percent },
    ParamDef { label: "Brass", lo: 0.0, hi: 100.0, default: 60.0, step: 2.0, show: show_percent },
    ParamDef { label: "Boom", lo: 0.0, hi: 100.0, default: 70.0, step: 2.0, show: show_percent },
    ParamDef { label: "Drums", lo: 0.0, hi: 100.0, default: 50.0, step: 2.0, show: show_percent },
    ParamDef { label: "Pulse", lo: 0.0, hi: 4.0, default: 1.0, step: 1.0, show: show_pulse },
    ParamDef { label: "Riser", lo: 0.0, hi: 100.0, default: 60.0, step: 2.0, show: show_percent },
    ParamDef { label: "Tension", lo: 0.0, hi: 100.0, default: 40.0, step: 1.0, show: show_percent },
    ParamDef { label: "Space", lo: 0.0, hi: 100.0, default: 70.0, step: 2.0, show: show_percent },
];

/// Scope layout: the header (progress, chord, 16th step, drum / brass / boom flashes, riser, tension), the output,
/// the run flag, a step count and the level.
const HEAD: usize = 8;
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
        Self { host: Host::new(NAME, &DEFS, &[P_TENSION, P_RISER], S_LEVEL + 1, &modbus, &mixer, &bus), slide: Some(crate::ui_kit::slide_kit::Slide::new(&super::monolith_slide::SPEC)), clock, running: Arc::new(AtomicBool::new(false)) }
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
    const TAIKO: usize = 4;
    const STRINGS: usize = 5;

    /// The chord roots of each progression (semitones above Root) and whether each is minor.
    pub const PROGRESSIONS: [[(i8, bool); 4]; 4] = [
        [(0, true), (8, false), (3, false), (10, false)],
        [(0, true), (3, false), (10, false), (8, false)],
        [(0, true), (1, false), (0, true), (10, false)],
        [(0, false), (7, false), (9, true), (5, false)],
    ];

    /// The drum patterns on sixteen steps: how hard each step is hit.
    pub const PULSES: [[f32; 16]; 5] = [
        [0.0; 16],
        [1.0, 0.0, 0.0, 0.0, 0.7, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.7, 0.0, 0.0, 0.0],
        [1.0, 0.0, 0.5, 0.6, 0.9, 0.0, 0.5, 0.6, 1.0, 0.0, 0.5, 0.6, 0.9, 0.0, 0.5, 0.6],
        [1.0, 0.0, 0.5, 0.0, 0.8, 0.0, 0.5, 0.0, 1.0, 0.0, 0.5, 0.0, 0.8, 0.0, 0.5, 0.7],
        [1.0, 0.0, 0.7, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.7, 0.0, 0.0, 0.0, 0.0, 0.0],
    ];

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

    pub struct Monolith {
        sr: f32,
        s: Settings,
        room: Room,
        rng: Rng,
        braams: [Braam; BRAAM],
        drums: [Drum; TAIKO],
        pads: [Pad; STRINGS],
        drone_ph: [f32; 3],
        drone_hz: f32,
        drone_lp: f32,
        boom: Drum,
        boom_noise: f32,
        riser_lp: f32,
        riser_hp: f32,
        riser_ph: f32,
        strings_level: f32,
        /// Where we are in the cycle, in sixteenth steps, and the sixteenth last played.
        master: f32,
        last_step: i64,
        chord: usize,
        pub slams: u64,
        pub hits: u64,
        flash: [f32; 3],
        riser_now: f32,
    }

    impl Monolith {
        /// Not for the audio thread: it allocates the room.
        pub fn new(sr: f32, seed: u32) -> Self {
            let s = Settings { root: 33.0, chords: 0, rise: 8, drone: 0.5, strings: 0.6, brass: 0.6, boom: 0.7, drums: 0.5, pulse: 1, riser: 0.6, tension: 0.4, space: 0.7, bpm: 100.0, running: true, tune: 0.0 };
            Self { sr, s, room: Room::new(sr), rng: Rng(seed | 1), braams: [Braam::default(); BRAAM], drums: [Drum::default(); TAIKO], pads: [Pad::default(); STRINGS], drone_ph: [0.0; 3], drone_hz: 0.0, drone_lp: 0.0, boom: Drum::default(), boom_noise: 0.0, riser_lp: 0.0, riser_hp: 0.0, riser_ph: 0.0, strings_level: 0.0, master: 0.0, last_step: -1, chord: 0, slams: 0, hits: 0, flash: [0.0; 3], riser_now: 0.0 }
        }

        pub fn set_rate(&mut self, sr: f32) {
            self.sr = sr;
            self.room.set_rate(sr);
        }

        pub fn set(&mut self, s: &Settings) {
            self.s = Settings { chords: s.chords.min(3), rise: s.rise.clamp(2, 16), pulse: s.pulse.min(4), bpm: s.bpm.clamp(30.0, 300.0), ..*s };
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
            *b = Braam { hz: mtof(midi) / sr, lev: vel, fall: libm::expf(-6.9 / (seconds * sr)), open: 1.0, open_fall: libm::expf(-6.9 / (1.6 * sr)), bright: 0.5 + 0.5 * self.s.tension, ..Braam::default() };
            self.flash[1] = 1.0;
        }

        fn taiko(&mut self, vel: f32) {
            let sr = self.sr;
            let k = (0..TAIKO).min_by(|a, b| self.drums[*a].lev.partial_cmp(&self.drums[*b].lev).unwrap()).unwrap_or(0);
            self.drums[k] = Drum { ph: 0.0, hz: 130.0 / sr, lev: vel, fall: libm::expf(-6.9 / (0.7 * sr)), noise: 0.6 };
            self.hits += 1;
            self.flash[0] = 1.0;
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
            self.last_step = -1;
        }

        pub fn publish(&self, out: &[crate::util::AtomicF32]) {
            out[0].set(self.progress());
            out[1].set(self.chord as f32);
            out[2].set(self.last_step.max(0) as f32 % 16.0);
            out[3].set(self.flash[0]);
            out[4].set(self.flash[1]);
            out[5].set(self.flash[2]);
            out[6].set(self.riser_now);
            out[7].set(self.s.tension);
        }

        pub fn render(&mut self, out: &mut [f32], channels: usize) {
            let channels = channels.max(1);
            let sr = self.sr;
            let steps_per_sample = self.s.bpm / 60.0 * 4.0 / sr;
            self.room.set_tail(1.5 + 6.0 * self.s.space);
            let wet = 0.7 * self.s.space;
            let glide = 1.0 - libm::expf(-1.0 / (0.25 * sr));
            let swell = 1.0 - libm::expf(-1.0 / (0.8 * sr));
            let flash_fall = libm::expf(-1.0 / (0.25 * sr));
            let two_pi = 6.283_185_5 / sr;
            let tension = self.s.tension;
            for frame in out.chunks_mut(channels) {
                let prog = self.progress();
                if self.s.running {
                    self.master += steps_per_sample;
                    let step = self.master.floor() as i64;
                    if step != self.last_step {
                        self.last_step = step;
                        if self.master >= self.cycle_steps() {
                            self.slam();
                        } else {
                            let hit = PULSES[self.s.pulse][(step.rem_euclid(16)) as usize];
                            if hit > 0.0 && self.s.drums > 0.0 {
                                self.taiko(hit * self.s.drums * (0.4 + 0.6 * prog) * (0.6 + 0.4 * tension));
                            }
                        }
                    }
                }
                let (root, minor) = self.chord_root();
                let (mut l, mut r) = (0.0f32, 0.0f32);
                // the strings: a wall over the chord, brighter and louder as the cycle climbs
                let tones = [root, root + if minor { 3.0 } else { 4.0 }, root + 7.0, root + 12.0, root + 19.0];
                let target = if self.s.running { self.s.strings * (0.2 + 0.8 * prog) } else { 0.0 };
                self.strings_level += (target - self.strings_level) * swell;
                let cut = ((300.0 + 5000.0 * (0.25 * prog * prog + 0.75 * tension * prog + 0.1)) * two_pi).min(0.9);
                for (i, p) in self.pads.iter_mut().enumerate() {
                    p.target = mtof(tones[i]) / sr;
                    if p.hz == 0.0 {
                        p.hz = p.target;
                    }
                    p.hz += (p.target - p.hz) * glide;
                    p.ph[0] = wrap01(p.ph[0] + p.hz);
                    p.ph[1] = wrap01(p.ph[1] + p.hz * 1.004);
                    let x = (2.0 * p.ph[0] - 1.0 + 2.0 * p.ph[1] - 1.0) * 0.5;
                    p.lp += cut * (x - p.lp);
                    let v = p.lp * self.strings_level * 0.2;
                    let pan = i as f32 / (STRINGS - 1) as f32;
                    l += v * (1.0 - 0.6 * pan);
                    r += v * (0.4 + 0.6 * pan);
                }
                // the drone: the chord's root, low
                let dt = mtof(root - 12.0) / sr;
                if self.drone_hz == 0.0 {
                    self.drone_hz = dt;
                }
                self.drone_hz += (dt - self.drone_hz) * glide;
                let mut d = sin01(self.drone_ph[0]) * 0.8;
                self.drone_ph[0] = wrap01(self.drone_ph[0] + self.drone_hz);
                let saw = (2.0 * self.drone_ph[1] - 1.0 + 2.0 * self.drone_ph[2] - 1.0) * 0.5;
                self.drone_ph[1] = wrap01(self.drone_ph[1] + self.drone_hz * 2.0);
                self.drone_ph[2] = wrap01(self.drone_ph[2] + self.drone_hz * 2.003);
                self.drone_lp += ((200.0 + 500.0 * tension) * two_pi).min(0.5) * (saw - self.drone_lp);
                d += self.drone_lp * 0.6;
                let dl = if self.s.running { d * self.s.drone * (0.4 + 0.6 * tension) * 0.3 } else { 0.0 };
                l += dl;
                r += dl;
                // the riser: noise opening upward and a tone climbing two octaves
                let n = self.rng.bipolar();
                let rcut = (250.0 * pow2(prog * 5.0) * two_pi).min(0.9);
                self.riser_lp += rcut * (n - self.riser_lp);
                self.riser_hp += (150.0 * two_pi) * (self.riser_lp - self.riser_hp);
                let band = self.riser_lp - self.riser_hp;
                self.riser_ph = wrap01(self.riser_ph + mtof(root + 12.0 + prog * 24.0) / sr);
                let tone = (2.0 * self.riser_ph - 1.0) * 0.4;
                let ramp = if self.s.running { self.s.riser * prog * prog * (0.4 + 0.6 * tension) } else { 0.0 };
                self.riser_now = ramp;
                let rv = (band * 1.4 + tone * 0.3) * ramp * 0.5;
                l += rv;
                r -= rv * 0.4;
                // the drums
                for dr in self.drums.iter_mut() {
                    if dr.lev > 1e-4 {
                        dr.hz = (dr.hz * libm::expf(-1.0 / (0.05 * sr))).max(55.0 / sr);
                        dr.ph = wrap01(dr.ph + dr.hz);
                        let x = sin01(dr.ph) * 0.9 + self.rng.bipolar() * dr.noise * 0.3;
                        dr.noise *= 0.995;
                        let v = x * dr.lev * 0.9;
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
                    let v = (sin01(b.ph) + self.rng.bipolar() * b.noise * 0.15) * b.lev * self.s.boom * 1.1;
                    b.noise *= 0.998;
                    b.lev *= b.fall;
                    l += v;
                    r += v;
                }
                // the brass: three detuned saws and a sub through a filter that opens on the hit and closes
                for b in self.braams.iter_mut() {
                    if b.lev > 1e-4 {
                        b.age += 1.0;
                        let att = (b.age / (0.03 * sr)).min(1.0);
                        for (j, m) in [1.0f32, 1.006, 0.994].iter().enumerate() {
                            b.ph[j] = wrap01(b.ph[j] + b.hz * m);
                        }
                        b.sub = wrap01(b.sub + b.hz * 0.5);
                        let x = ((2.0 * b.ph[0] - 1.0) + (2.0 * b.ph[1] - 1.0) + (2.0 * b.ph[2] - 1.0)) / 3.0 + sin01(b.sub) * 0.5;
                        let c = ((150.0 + 4500.0 * b.bright * b.open * b.open) * two_pi).min(0.9);
                        b.lp[0] += c * (x - b.lp[0]);
                        b.lp[1] += c * (b.lp[0] - b.lp[1]);
                        let v = b.lp[1] * b.lev * att * self.s.brass * 0.55;
                        b.lev *= b.fall;
                        b.open *= b.open_fall;
                        l += v;
                        r += v;
                    }
                }
                let (wl, wr) = self.room.step(l, r);
                let (l, r) = (sat((l + wl * wet) * 0.85), sat((r + wr * wet) * 0.85));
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
            if !(self.drone_lp.is_finite() && self.riser_lp.is_finite() && self.riser_hp.is_finite() && self.strings_level.is_finite() && self.master.is_finite() && self.boom.lev.is_finite() && self.boom.hz.is_finite()) {
                self.drone_lp = 0.0;
                self.riser_lp = 0.0;
                self.riser_hp = 0.0;
                self.strings_level = 0.0;
                self.master = 0.0;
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
        Settings { root: 33.0, chords: 0, rise: 2, drone: 0.5, strings: 0.6, brass: 0.6, boom: 0.7, drums: 0.5, pulse: 1, riser: 0.6, tension: 0.4, space: 0.0, bpm: 120.0, running: true, tune: 0.0 }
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
    fn the_drums_follow_the_pulse_and_off_is_silent_of_drums() {
        let mut off = Monolith::new(48_000.0, 1);
        off.set(&Settings { pulse: 0, rise: 16, ..settings() });
        run(&mut off, 10.0);
        assert_eq!(off.hits, 0);
        let mut march = Monolith::new(48_000.0, 1);
        march.set(&Settings { pulse: 1, rise: 16, ..settings() });
        run(&mut march, 10.0);
        // four hits a bar, five bars
        assert!((march.hits as i64 - 20).abs() <= 1, "{} hits", march.hits);
    }

    #[test]
    fn tension_makes_it_louder_and_a_hand_played_note_blasts() {
        let peak = |t: f32| {
            let mut e = Monolith::new(48_000.0, 1);
            e.set(&Settings { tension: t, rise: 16, ..settings() });
            run(&mut e, 12.0).iter().fold(0.0f32, |m, s| m.max(s.abs()))
        };
        assert!(peak(1.0) > peak(0.0), "{} against {}", peak(1.0), peak(0.0));
        let mut e = Monolith::new(48_000.0, 1);
        e.set(&Settings { running: false, ..settings() });
        e.note_on(45, 1.0);
        assert!(run(&mut e, 0.5).iter().any(|s| s.abs() > 0.05));
    }

    #[test]
    fn every_chord_pulse_and_cycle_stays_finite_at_any_rate() {
        for rate in [22_050.0, 48_000.0, 96_000.0] {
            let mut e = Monolith::new(rate, 1);
            for c in 0..4 {
                for p in 0..5 {
                    e.set(&Settings { chords: c, pulse: p, rise: 2 + 2 * ((c + p) % 8), tension: 1.0, drone: 1.0, strings: 1.0, brass: 1.0, boom: 1.0, drums: 1.0, riser: 1.0, space: 1.0, bpm: 300.0, ..settings() });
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
