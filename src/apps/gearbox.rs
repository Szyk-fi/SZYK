//! GEARBOX: rhythm from gears. Eight gears, each a ring of teeth, each tooth a hit (or a gap).
//!
//! A motor turns the train one tooth at a time, a sixteenth note at the project tempo when Motor is at its
//! middle. Every gear in the train moves one tooth per tick, as meshed gears do, so a gear with 12 teeth comes
//! round every 12 ticks and one with 16 every 16: the groove is their patterns sliding against each other
//! (polymetre). Slip makes a gear miss a tick now and then, which shifts it against the others for good; Wear
//! files a tooth off or cuts one back in every so often. With both at zero it repeats exactly; with a little of
//! either it never does.
//!
//! The eight gears are eight voices, all made here: kick, snare, closed hat, open hat, tom, clave, a bass and a
//! bell (those two also carry a note per tooth, from the pad scale on Root).
//!
//! As a ROVE app:
//! - START runs the motor.
//! - Pads: the two upper rows of each pair are the gears (1-4 on the top row, 5-8 on the third): a tap puts a
//!   gear in the train or takes it out. The pad under each gear is its brake: held, that gear stands still.
//!   L1 + a brake pad cuts that gear new (another number of teeth, another pattern).
//! - Settings: Root, Motor (half speed to double), Slip, Wear, Space. Opens with Motor selected.
//!   The stick pushes Motor (X) and Slip (Y).
//! - Stick click: every gear back to its first tooth (they line up again).
//! - Routed notes and the Trig jack hit a gear by hand (the note picks which); V/Oct tunes the lot.
//! - R1 opens the menu. Notes, mixer channel, audio bus, jacks and modulation come from `szyk_kit`.

use super::szyk_kit::{capture, draw_menu, fill, polyline, scene, show_percent, small, strip_wave, szyk_host_methods, title, Audio, Host, ParamDef, RoveSynth};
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

const NAME: &str = "Gearbox";
const GEARS: usize = 8;
/// What the audio thread publishes per gear: teeth, where it stands (in teeth, with the part of a tick done),
/// in the train, braked, how lately it hit (1 fading to 0), and which teeth hit (two halves of a 32-bit mask).
const FIELDS: usize = 7;
const NAMES: [&str; GEARS] = ["KICK", "SNARE", "HAT", "OPEN", "TOM", "CLAVE", "BASS", "BELL"];

const P_ROOT: usize = 0;
const P_MOTOR: usize = 1;
const P_SLIP: usize = 2;
const P_WEAR: usize = 3;
const P_SPACE: usize = 4;
/// Per-gear control: pick a gear, then put it in or out of the train, hold its brake, or cut it new.
const P_GEAR: usize = 5;
const P_IN: usize = 6;
const P_BRAKE: usize = 7;
const P_CUT: usize = 8;
fn show_gear(v: f32) -> String {
    NAMES[(v.round() as usize).min(GEARS - 1)].to_string()
}
fn show_in(v: f32) -> String {
    (if v > 0.5 { "IN" } else { "OUT" }).to_string()
}
fn show_hold(v: f32) -> String {
    (if v > 0.5 { "HELD" } else { "FREE" }).to_string()
}
fn show_cut(v: f32) -> String {
    format!("{:.0}", v)
}
static DEFS: [ParamDef; 9] = [
    ParamDef { label: "Root", lo: 24.0, hi: 60.0, default: 36.0, step: 1.0, show: super::szyk_kit::show_root },
    ParamDef { label: "Motor", lo: 0.0, hi: 100.0, default: 50.0, step: 2.0, show: show_percent },
    ParamDef { label: "Slip", lo: 0.0, hi: 100.0, default: 10.0, step: 2.0, show: show_percent },
    ParamDef { label: "Wear", lo: 0.0, hi: 100.0, default: 20.0, step: 2.0, show: show_percent },
    ParamDef { label: "Space", lo: 0.0, hi: 100.0, default: 30.0, step: 2.0, show: show_percent },
    ParamDef { label: "Gear", lo: 0.0, hi: 7.0, default: 0.0, step: 1.0, show: show_gear },
    ParamDef { label: "In train", lo: 0.0, hi: 1.0, default: 1.0, step: 1.0, show: show_in },
    ParamDef { label: "Brake", lo: 0.0, hi: 1.0, default: 0.0, step: 1.0, show: show_hold },
    ParamDef { label: "Cut new", lo: 0.0, hi: 16.0, default: 0.0, step: 1.0, show: show_cut },
];

const S_OUT: usize = GEARS * FIELDS; // ..+64
const S_RUN: usize = S_OUT + 64;
const S_TICKS: usize = S_RUN + 1;
const S_LEVEL: usize = S_RUN + 2;

const BG: Rgb565 = Rgb565::new(4, 3, 1);
const TITLE: Rgb565 = Rgb565::new(31, 46, 12);
const DIM: Rgb565 = Rgb565::new(15, 22, 7);

impl GearboxApp {
    /// When a new gear is picked, show that gear's own state in the in-train and brake settings.
    fn sync_gear(&mut self) {
        let g = (self.host.params.get(P_GEAR).round() as usize).min(GEARS - 1);
        if g == self.shown {
            return;
        }
        self.shown = g;
        let engaged = self.host.scope[g * FIELDS + 2].get() > 0.5;
        let braked = self.host.scope[g * FIELDS + 3].get() > 0.5;
        self.host.params.set(P_IN, if engaged { 1.0 } else { 0.0 });
        self.host.params.set(P_BRAKE, if braked { 1.0 } else { 0.0 });
    }
}

pub struct GearboxApp {
    /// The gear whose own settings the slide shows.
    shown: usize,
    host: Host,
    /// The slide (`slide_kit`).
    slide: Option<crate::ui_kit::slide_kit::Slide>,
    clock: Arc<Clock>,
    running: Arc<AtomicBool>,
    seed: u32,
}

impl GearboxApp {
    /// What the slide's pictures read besides the settings: each gear's seven fields, the output and the clock.
    fn slide_live(&self) -> crate::ui_kit::slide_kit::Live {
        let lanes = (0..GEARS).map(|g| (0..FIELDS).map(|f| self.host.scope[g * FIELDS + f].get()).collect()).collect();
        let trace = (0..64).map(|i| self.host.scope[S_OUT + i].get()).collect();
        crate::ui_kit::slide_kit::Live { meters: vec![("Level".into(), self.host.scope[S_LEVEL].get())], lanes, trace, running: self.running(), ..Default::default() }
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
        let seed = if cfg!(test) { 0x5eed_1235 } else { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u32).unwrap_or(1) | 1 }; // a fixed seed in tests: two runs must be comparable
        Self::seeded(clock, modbus, mixer, bus, seed)
    }

    pub fn seeded(clock: Arc<Clock>, modbus: Arc<ModBus>, mixer: Arc<MixerBus>, bus: Arc<AudioBus>, seed: u32) -> Self {
        Self { shown: usize::MAX, host: Host::new(NAME, &DEFS, &[P_MOTOR, P_SLIP], S_LEVEL + 1, &modbus, &mixer, &bus), slide: Some(crate::ui_kit::slide_kit::Slide::new(&super::gearbox_slide::SPEC)), clock, running: Arc::new(AtomicBool::new(false)), seed }
    }
}

impl App for GearboxApp {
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
            self.host.tick_slide(input, [P_ROOT, P_MOTOR], &mut s);
            self.slide = Some(s);
            self.sync_gear();
            return;
        }
        self.host.tick(input, [P_ROOT, P_MOTOR]);
    }

    fn slint_extra(&mut self) -> SlintExtra {
        if self.slide.is_some() {
            return match crate::ui_kit::pan::rest_picture(self, 0) {
                Some(e) => SlintExtra::Screen(e),
                None => SlintExtra::None,
            };
        }
        if self.host.menu {
            return SlintExtra::None;
        }
        let pads = self.host.surface.controls().pads;
        let scope = &self.host.scope;
        let (mut idle, mut turning, mut struck, mut marks) = (String::new(), String::new(), String::new(), Vec::new());
        let mut train = 0;
        for g in 0..GEARS {
            let read = |f: usize| scope[g * FIELDS + f].get();
            let (teeth, at, engaged, braked, flash) = ((read(0) as usize).clamp(3, 32), read(1), read(2) > 0.5, read(3) > 0.5, read(4));
            let mask = read(5) as u32 | (read(6) as u32) << 16;
            // Four gears to a row, as the pads are. A gear is as big as it has teeth.
            let (cx, cy) = (74.0 + (g % 4) as f32 * 124.0, 70.0 + (g / 4) as f32 * 122.0);
            let r = 15.0 + teeth as f32 * 0.95;
            // Its rim: a tooth that hits stands proud, a gap is flat. The tooth under the pawl (straight up) is `at`.
            let rim = polyline((0..=teeth * 4).map(|k| {
                let tooth = (k / 4) % teeth;
                let tall = mask >> tooth & 1 == 1 && (k % 4 == 1 || k % 4 == 2);
                let a = ((k as f32 / 4.0 - 0.375 - at) / teeth as f32 - 0.25) * std::f32::consts::TAU;
                let rr = if tall { r + 6.0 } else { r };
                (cx + rr * a.cos(), cy + rr * a.sin())
            }));
            // The hub, and the pawl above it.
            let hub = polyline((0..=12).map(|k| {
                let a = k as f32 / 12.0 * std::f32::consts::TAU;
                (cx + 4.0 * a.cos(), cy + 4.0 * a.sin())
            }));
            let pawl = format!("M {cx:.1} {:.1} l -4 -7 l 8 0 Z ", cy - r - 8.0);
            if engaged {
                train += 1;
                if flash > 0.3 { struck.push_str(&rim) } else { turning.push_str(&rim) }
                turning.push_str(&hub);
                turning.push_str(&pawl);
                if flash > 0.05 {
                    marks.extend([cx, cy - r - 4.0, 4.0 + 10.0 * flash, 3.0]);
                }
            } else {
                idle.push_str(&rim);
            }
            if braked {
                marks.extend([cx, cy, 7.0, 2.0]);
            }
            for (p, held) in [(g % 4 + (g / 4) * 8, false), (g % 4 + (g / 4) * 8 + 4, true)] {
                if pads[p] > 0.02 && !held {
                    marks.extend([cx, cy, r + 9.0, 0.0]);
                }
            }
        }
        let out: Vec<f32> = (0..64).map(|i| scope[S_OUT + i].get()).collect();
        let running = scope[S_RUN].get() > 0.5;
        SlintExtra::Szyk(self.host.dress(scene(
            12,
            "GEARBOX",
            &format!("{train} IN THE TRAIN \u{B7} TICK {}", scope[S_TICKS].get() as u32),
            if running { "RUNNING" } else { "STOPPED" },
            running,
            scope[S_LEVEL].get(),
            vec![self.host.params.dial(P_MOTOR, true), self.host.params.dial(P_SLIP, false), self.host.params.dial(P_WEAR, false), self.host.params.dial(P_SPACE, false)],
            [idle, turning, struck, strip_wave(&out)],
            pads,
            marks,
            "KICK  SNARE  HAT  OPEN  /  TOM  CLAVE  BASS  BELL",
            "START motor   PADS gear in/out, brake under it   L1 + BRAKE new gear   STICK motor / slip",
        )))
    }

    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        Some(Box::new(GearboxProcessor { audio: self.host.audio(), engine: engine::Gearbox::new(48_000.0, self.seed), clock: Arc::clone(&self.clock), running: Arc::clone(&self.running), rate: 48_000.0, seen: [-1.0; 4] }))
    }

    fn draw(&mut self, fb: &mut FrameBuffer) {
        if self.host.menu {
            return draw_menu(fb, NAME, &self.host.params.rows(), self.host.row, BG, TITLE, DIM);
        }
        fill(fb, 0, 0, WIDTH as u32, HEIGHT as u32, BG);
        title(fb, NAME, TITLE);
        small(fb, &format!("Root {}   Motor {}", self.host.params.text(P_ROOT), self.host.params.text(P_MOTOR)), 20, 56, DIM);
        for g in 0..GEARS {
            let (x, y) = (60 + (g % 4) as i32 * 140, 90 + (g / 4) as i32 * 110);
            let engaged = self.host.scope[g * FIELDS + 2].get() > 0.5;
            let lit = self.host.scope[g * FIELDS + 4].get() > 0.3;
            fill(fb, x, y, 120, 70, if lit { TITLE } else if engaged { DIM } else { BG });
            small(fb, &format!("{} {}", NAMES[g], self.host.scope[g * FIELDS].get() as u32), x + 6, y + 6, if engaged { TITLE } else { DIM });
        }
        small(fb, "Pads: gears in and out (rows 1, 3), brakes (rows 2, 4).  L1 + brake: new gear", 20, 328, DIM);
        small(fb, "START: motor   Stick: motor / slip   Stick click: line up   R1: menu", 20, 344, DIM);
    }
}

struct GearboxProcessor {
    audio: Audio,
    engine: engine::Gearbox,
    clock: Arc<Clock>,
    running: Arc<AtomicBool>,
    rate: f32,
    /// The last per-gear settings seen, so only a change is applied (and a new gear applies nothing).
    seen: [f32; 4],
}

impl AudioProcessor for GearboxProcessor {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        if self.rate != sample_rate {
            self.engine.set_rate(sample_rate); // the room was sized for any rate when the engine was built
            self.rate = sample_rate;
        }
        let c = self.audio.controls((P_MOTOR, Some(0)), (P_SLIP, Some(1)));
        let p = &self.audio.params;
        let root = crate::song_key::pad_root(p.get(P_ROOT) as u8);
        let running = self.running.load(Ordering::Relaxed);
        self.engine.set(root as f32 + self.audio.transpose(), p.norm(P_WEAR), p.norm(P_SPACE), self.clock.bpm(), running);
        self.engine.set_controls(&c);
        let now = [p.get(P_GEAR).round(), p.get(P_IN), p.get(P_BRAKE), p.get(P_CUT)];
        let k = (now[0] as usize).min(GEARS - 1);
        if now[0] == self.seen[0] {
            if now[1] != self.seen[1] {
                self.engine.gears[k].engaged = now[1] > 0.5;
            }
            if now[2] != self.seen[2] {
                self.engine.hold[k] = now[2] > 0.5;
            }
            if now[3] != self.seen[3] {
                self.engine.cut(k);
            }
        }
        self.seen = now;
        let engine = &mut self.engine;
        self.audio.key_edges(root, |note, vel| if vel > 0 { engine.note_on(note, vel as f32 / 127.0) });
        self.engine.render(buffer, channels);
        let scope = &self.audio.scope;
        self.engine.publish(&scope[..S_OUT]);
        capture(&scope[S_OUT..S_OUT + 64], buffer, channels, 12);
        scope[S_RUN].set(if running { 1.0 } else { 0.0 });
        scope[S_TICKS].set((self.engine.ticks % 100_000) as f32);
        self.audio.finish(buffer, channels, S_LEVEL);
    }
}

pub(crate) mod engine {
    use super::super::szyk_kit::libm;
    use super::super::szyk_kit::math::*;
    use super::super::szyk_kit::{Controls, Room, RoveSynth, PAD_SCALE};
    use super::{FIELDS, GEARS};
    use crate::util::AtomicF32;

    const SIZES: [u8; 12] = [5, 6, 7, 8, 9, 10, 12, 14, 16, 20, 24, 32];
    /// Per voice: how much of a gear's rim hits, least to most (kick sparse, hats busy).
    const BUSY: [(f32, f32); GEARS] = [(0.15, 0.35), (0.1, 0.25), (0.4, 0.8), (0.08, 0.2), (0.1, 0.3), (0.15, 0.4), (0.25, 0.5), (0.2, 0.45)];
    const PAN: [f32; GEARS] = [0.5, 0.45, 0.68, 0.72, 0.3, 0.25, 0.5, 0.6];

    #[derive(Clone, Copy)]
    pub struct Gear {
        pub teeth: u8,
        /// How hard each tooth hits (0 = a gap), and for the bass and the bell which step of the scale it plays.
        pub hit: [f32; 32],
        note: [u8; 32],
        pub at: u8,
        pub engaged: bool,
        pub braked: bool,
        flash: f32,
    }

    #[derive(Clone, Copy, Default)]
    struct Voice {
        level: f32,
        fall: f32,
        phase: f32,
        turn: f32,
        /// The pitch falls to this share of itself (kick, tom) at this rate.
        end: f32,
        slide: f32,
        phase2: f32,
        turn2: f32,
        noise: f32,
        colour: f32,
        last: f32,
    }

    pub struct Gearbox {
        sr: f32,
        rng: Rng,
        pub gears: [Gear; GEARS],
        voices: [Voice; GEARS],
        room: Room,
        root: f32,
        motor: f32,
        slip: f32,
        wear: f32,
        space: f32,
        beat: f32,
        running: bool,
        /// How much of the present tick is done, 0..1.
        part: f32,
        pub ticks: u32,
        pub slips: u32,
        pads: [bool; 16],
        /// Brakes held from the slide (per gear), beside the ones the pads hold.
        pub hold: [bool; GEARS],
    }

    impl Gearbox {
        /// Not for the audio thread: it allocates the room.
        pub fn new(sr: f32, seed: u32) -> Self {
            let blank = Gear { teeth: 16, hit: [0.0; 32], note: [0; 32], at: 0, engaged: false, braked: false, flash: 0.0 };
            let mut g = Self { sr, rng: Rng(seed | 1), gears: [blank; GEARS], voices: [Voice::default(); GEARS], room: Room::new(sr), root: 36.0, motor: 0.5, slip: 0.1, wear: 0.2, space: 0.3, beat: 0.5, running: true, part: 0.0, ticks: 0, slips: 0, pads: [false; 16], hold: [false; GEARS] };
            for k in 0..GEARS {
                g.cut(k);
            }
            // The train it starts with is always the same: a 16-tooth kick, a 16-tooth snare on the backbeat and
            // a 12-tooth hat, so the first thing heard is a plain beat with three against four in the hats.
            g.gears[0].teeth = 16;
            g.gears[0].hit = [0.0; 32];
            for t in [0, 6, 10] {
                g.gears[0].hit[t] = 1.0;
            }
            g.gears[1].teeth = 16;
            g.gears[1].hit = [0.0; 32];
            g.gears[1].hit[4] = 1.0;
            g.gears[1].hit[12] = 0.9;
            g.gears[2].teeth = 12;
            g.gears[2].hit = [0.0; 32];
            for t in 0..12 {
                g.gears[2].hit[t] = if t % 3 == 0 { 0.9 } else if t % 3 == 2 { 0.0 } else { 0.5 };
            }
            for k in 0..3 {
                g.gears[k].engaged = true;
            }
            g
        }

        pub fn set_rate(&mut self, sr: f32) {
            self.sr = sr;
            self.room.set_rate(sr);
        }

        pub fn set(&mut self, root: f32, wear: f32, space: f32, bpm: f32, running: bool) {
            self.root = root;
            self.wear = wear;
            self.space = space;
            self.beat = 60.0 / bpm.clamp(30.0, 300.0);
            self.running = running;
        }

        pub fn publish(&self, out: &[AtomicF32]) {
            for (k, g) in self.gears.iter().enumerate() {
                let mut mask = 0u32;
                for t in 0..g.teeth as usize {
                    if g.hit[t] > 0.0 {
                        mask |= 1 << t;
                    }
                }
                let moving = g.engaged && !g.braked && self.running;
                let o = &out[k * FIELDS..(k + 1) * FIELDS];
                for (slot, v) in o.iter().zip([g.teeth as f32, g.at as f32 + if moving { self.part } else { 0.0 }, g.engaged as u8 as f32, g.braked as u8 as f32, g.flash, (mask & 0xFFFF) as f32, (mask >> 16) as f32]) {
                    slot.set(v);
                }
            }
        }

        fn unit(&mut self) -> f32 {
            0.5 + 0.5 * self.rng.bipolar()
        }

        /// Cut gear `k` new: a size from the rack, and its share of teeth spread as evenly as they will go
        /// (the Euclidean rhythm), turned by a random amount, with random accents and, for the pitched two, notes
        /// that step up and down the scale.
        pub fn cut(&mut self, k: usize) {
            let teeth = SIZES[(self.unit() * SIZES.len() as f32) as usize % SIZES.len()] as usize;
            let (lo, hi) = BUSY[k];
            let hits = ((teeth as f32 * (lo + (hi - lo) * self.unit())) as usize).clamp(1, teeth);
            let turn = (self.unit() * teeth as f32) as usize;
            let mut step = (self.unit() * 5.0) as i32;
            let g = &mut self.gears[k];
            g.teeth = teeth as u8;
            g.hit = [0.0; 32];
            g.at %= g.teeth;
            for t in 0..teeth {
                if (t * hits) % teeth < hits {
                    let place = (t + turn) % teeth;
                    g.hit[place] = 0.55 + 0.45 * (0.5 + 0.5 * self.rng.bipolar());
                    step = (step + (self.rng.next_u32() % 5) as i32 - 2).clamp(0, 9);
                    g.note[place] = step as u8;
                }
            }
        }

        /// Strike voice `k`: the sound of that gear's tooth.
        fn strike(&mut self, k: usize, vel: f32, step: u8) {
            let sr = self.sr;
            let hz = |f: f32| f / sr;
            let fall = |seconds: f32| libm::expf(-6.9 / (seconds * sr));
            let tune = pow2((self.root - 36.0) / 12.0);
            let pitched = mtof(self.root + PAD_SCALE[step as usize % 10] as f32);
            let v = &mut self.voices[k];
            *v = match k {
                // Kick: a sine that drops from 150 to 48 Hz in 60 ms.
                0 => Voice { fall: fall(0.35), turn: hz(150.0 * tune), end: 0.32, slide: fall(0.06), ..*v },
                // Snare: a 190 Hz body under a burst of bright noise.
                1 => Voice { fall: fall(0.18), turn: hz(190.0 * tune), end: 0.8, slide: fall(0.05), noise: 0.8, colour: 0.7, ..*v },
                // Hats: noise with the lows taken out; the open one rings ten times as long.
                2 => Voice { fall: fall(0.045), turn: 0.0, noise: 0.7, colour: 1.0, ..*v },
                3 => Voice { fall: fall(0.45), turn: 0.0, noise: 0.55, colour: 1.0, ..*v },
                // Tom: like the kick, higher and shorter.
                4 => Voice { fall: fall(0.25), turn: hz(220.0 * tune), end: 0.6, slide: fall(0.08), ..*v },
                // Clave: a short high tone.
                5 => Voice { fall: fall(0.05), turn: hz(2_400.0 * tune), end: 1.0, slide: 1.0, ..*v },
                // Bass: a note of the scale with its octave on top.
                6 => Voice { fall: fall(0.3), turn: hz(pitched), end: 1.0, slide: 1.0, turn2: hz(pitched * 2.0), ..*v },
                // Bell: two octaves up, with a partial that is not a harmonic.
                _ => Voice { fall: fall(0.9), turn: hz(pitched * 4.0), end: 1.0, slide: 1.0, turn2: hz(pitched * 4.0 * 2.76), ..*v },
            };
            v.level = vel * [0.9, 0.6, 0.35, 0.3, 0.6, 0.35, 0.6, 0.3][k];
            v.phase = 0.0;
            v.phase2 = 0.0;
            self.gears[k].flash = 1.0;
        }

        /// One tick of the motor: every gear in the train that is not braked moves a tooth, unless it slips.
        pub fn tick(&mut self) {
            self.ticks = self.ticks.wrapping_add(1);
            for k in 0..GEARS {
                let g = self.gears[k];
                if !g.engaged || g.braked {
                    continue;
                }
                // Slip: at most one tick in four is missed, at Slip 100.
                if self.unit() < self.slip * 0.25 {
                    self.slips += 1;
                    continue;
                }
                let at = (g.at + 1) % g.teeth;
                self.gears[k].at = at;
                if g.hit[at as usize] > 0.0 {
                    self.strike(k, g.hit[at as usize], g.note[at as usize]);
                }
            }
            // Wear: about once every eight bars at Wear 100, one tooth of one gear in the train changes.
            if self.unit() < self.wear / 128.0 {
                let k = (self.rng.next_u32() % GEARS as u32) as usize;
                if self.gears[k].engaged {
                    let t = (self.rng.next_u32() % self.gears[k].teeth as u32) as usize;
                    let had = self.gears[k].hit[t] > 0.0;
                    let left = self.gears[k].hit[..self.gears[k].teeth as usize].iter().filter(|h| **h > 0.0).count();
                    // A gear never loses its last tooth.
                    if !had || left > 1 {
                        self.gears[k].hit[t] = if had { 0.0 } else { 0.6 + 0.4 * self.unit() };
                        self.gears[k].note[t] = (self.rng.next_u32() % 10) as u8;
                    }
                }
            }
        }
    }

    impl RoveSynth for Gearbox {
        /// A note from outside hits a gear by hand: which gear is the note modulo eight, so eight neighbouring
        /// keys are the eight voices. The bass and the bell play the note's own place in the scale.
        fn note_on(&mut self, note: u8, vel: f32) {
            self.strike(note as usize % GEARS, 0.4 + 0.6 * vel, note % 10);
        }

        fn note_off(&mut self, _note: u8) {}

        fn set_controls(&mut self, c: &Controls) {
            self.motor = 0.5 + 0.5 * c.joy_x;
            self.slip = 0.5 + 0.5 * c.joy_y;
            if c.r1 {
                for g in self.gears.iter_mut() {
                    g.at = 0;
                }
                self.part = 0.0;
            }
            for k in 0..GEARS {
                let (gear_pad, brake_pad) = (k % 4 + (k / 4) * 8, k % 4 + (k / 4) * 8 + 4);
                let (gear_down, brake_down) = (c.pads[gear_pad] > 0.02, c.pads[brake_pad] > 0.02);
                if gear_down && !self.pads[gear_pad] {
                    self.gears[k].engaged = !self.gears[k].engaged;
                }
                if brake_down && !self.pads[brake_pad] && c.l1 {
                    self.cut(k);
                }
                self.gears[k].braked = (brake_down && !c.l1) || self.hold[k];
                self.pads[gear_pad] = gear_down;
                self.pads[brake_pad] = brake_down;
            }
        }

        fn render(&mut self, out: &mut [f32], channels: usize) {
            let channels = channels.max(1);
            // Motor: half speed at 0, a sixteenth a tick at 50, double at 100.
            let per_sample = pow2(self.motor * 2.0 - 1.0) / (self.beat * 0.25 * self.sr);
            self.room.set_tail(0.4 + 2.2 * self.space);
            let wet = 0.5 * self.space;
            let fade = libm::expf(-1.0 / (0.12 * self.sr));
            for frame in out.chunks_mut(channels) {
                if self.running {
                    self.part += per_sample;
                    if self.part >= 1.0 {
                        self.part -= 1.0;
                        self.tick();
                    }
                }
                let (mut l, mut r) = (0.0, 0.0);
                for (k, v) in self.voices.iter_mut().enumerate() {
                    if v.level < 0.0003 {
                        continue;
                    }
                    let mut s = 0.0;
                    if v.turn > 0.0 {
                        v.phase = wrap01(v.phase + v.turn);
                        // The pitch slides towards `end` of where it started.
                        if v.end < 1.0 {
                            v.turn *= 1.0 - (1.0 - v.slide) * (1.0 - v.end) * 2.0;
                            v.end += (1.0 - v.end) * (1.0 - v.slide) * 0.5;
                        }
                        s += sin01(v.phase);
                    }
                    if v.turn2 > 0.0 {
                        v.phase2 = wrap01(v.phase2 + v.turn2);
                        s += 0.4 * sin01(v.phase2);
                    }
                    if v.noise > 0.0 {
                        let n = self.rng.bipolar();
                        // Colour 1 keeps only what changes from sample to sample (bright); 0 keeps it all.
                        s += v.noise * (n - v.colour * v.last);
                        v.last = n;
                    }
                    let s = s * v.level;
                    v.level *= v.fall;
                    l += s * (1.0 - PAN[k]);
                    r += s * PAN[k];
                }
                let (wl, wr) = self.room.step(l, r);
                let (l, r) = (sat((l + wl * wet) * 0.9), sat((r + wr * wet) * 0.9));
                if channels == 1 {
                    frame[0] = (l + r) * 0.5;
                } else {
                    for (ch, o) in frame.iter_mut().enumerate() {
                        *o = if ch % 2 == 0 { l } else { r };
                    }
                }
                for g in self.gears.iter_mut() {
                    g.flash *= fade;
                }
            }
            for v in self.voices.iter_mut() {
                if !(v.level.is_finite() && v.turn.is_finite() && v.phase.is_finite()) {
                    *v = Voice::default();
                }
            }
        }
    }
}

// `ctx` by that exact name: build.rs finds an app by this signature's text.
pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    Box::new(GearboxApp::new(Clock::shared(), ctx.get(), ctx.get(), ctx.get()))
}

#[cfg(test)]
mod tests {
    use super::engine::Gearbox;
    use super::*;
    use super::super::szyk_kit::Controls;

    fn new_app() -> GearboxApp {
        let mut a = GearboxApp::seeded(Arc::new(Clock::new()), Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()), 99);
        a.slide = None; // these tests drive the menu and its panel; the slide has its own tests
        a
    }

    /// An engine with slip and wear at `slip` and `wear`, motor in the middle, 120 bpm.
    fn gearbox(slip: f32, wear: f32) -> Gearbox {
        let mut g = Gearbox::new(48_000.0, 5);
        g.set(36.0, wear, 0.0, 120.0, true);
        g.set_controls(&Controls { joy_x: 0.0, joy_y: slip * 2.0 - 1.0, ..Default::default() });
        g
    }

    /// Where every gear stands after each of `n` ticks.
    fn positions(g: &mut Gearbox, n: usize) -> Vec<[u8; GEARS]> {
        (0..n).map(|_| { g.tick(); std::array::from_fn(|k| g.gears[k].at) }).collect()
    }

    #[test]
    fn the_motor_ticks_sixteenths_at_the_tempo_and_motor_halves_or_doubles_it() {
        for (motor, per_second) in [(0.0, 4.0), (0.5, 8.0), (1.0, 16.0)] {
            let mut g = gearbox(0.0, 0.0);
            g.set_controls(&Controls { joy_x: motor * 2.0 - 1.0, joy_y: -1.0, ..Default::default() });
            let mut b = vec![0.0f32; 480];
            for _ in 0..1000 {
                g.render(&mut b, 1); // ten seconds
            }
            assert!((g.ticks as f32 - per_second * 10.0).abs() <= 1.0, "motor {motor}: {} ticks in ten seconds", g.ticks);
        }
    }

    #[test]
    fn meshed_gears_come_round_in_their_own_number_of_teeth_and_line_up_again_together() {
        // The starting train: 16, 16 and 12 teeth. With no slip, each is back at its start after its own count,
        // and all three together only after 48 (the least common multiple).
        let mut g = gearbox(0.0, 0.0);
        let p = positions(&mut g, 96);
        assert_eq!((p[15][0], p[15][1], p[11][2]), (0, 0, 0));
        let together: Vec<usize> = (0..96).filter(|t| p[*t][0] == 0 && p[*t][1] == 0 && p[*t][2] == 0).collect();
        assert_eq!(together, vec![47, 95], "all three at their first tooth only every 48 ticks");
        assert_eq!(g.slips, 0);
    }

    #[test]
    fn slip_and_wear_keep_it_from_repeating_and_without_them_it_repeats_exactly() {
        let mut exact = gearbox(0.0, 0.0);
        let p = positions(&mut exact, 960);
        assert!((0..912).all(|t| p[t] == p[t + 48]), "no slip, no wear: 48 ticks later every gear is where it was");
        let mut loose = gearbox(0.3, 0.0);
        let p = positions(&mut loose, 960);
        assert!(loose.slips > 20 && (0..912).any(|t| p[t] != p[t + 48]), "slip shifts the gears against each other for good: {} slips", loose.slips);
        let mut worn = gearbox(0.0, 1.0);
        let before: Vec<[f32; 32]> = worn.gears.iter().map(|g| g.hit).collect();
        positions(&mut worn, 4000);
        assert!(worn.gears.iter().zip(&before).any(|(g, b)| g.hit != *b), "wear changes teeth");
        assert!(worn.gears.iter().all(|g| !g.engaged || g.hit[..g.teeth as usize].iter().any(|h| *h > 0.0)), "but never the last one");
    }

    #[test]
    fn pads_put_gears_in_and_out_brake_them_and_cut_them_new() {
        let mut g = gearbox(0.0, 0.0);
        let held = |p: &[usize]| std::array::from_fn(|i| if p.contains(&i) { 0.9 } else { 0.0 });
        let base = Controls { joy_x: 0.0, joy_y: -1.0, ..Default::default() };
        // Pad 3 is gear 4 (the open hat): a tap puts it in the train.
        g.set_controls(&Controls { pads: held(&[3]), ..base });
        g.set_controls(&base);
        assert!(g.gears[3].engaged);
        // Pad 4 is the brake under gear 1: while held the kick stands still.
        g.set_controls(&Controls { pads: held(&[4]), ..base });
        let p = positions(&mut g, 10);
        assert!(p.iter().all(|x| x[0] == 0) && p[9][1] == 10, "the braked gear stands, the others turn");
        g.set_controls(&base);
        assert_eq!(positions(&mut g, 3)[2][0], 3, "let go: it turns again");
        // L1 + the brake cuts the gear new, and does not brake it.
        let before = (g.gears[0].teeth, g.gears[0].hit);
        let mut changed = false;
        for _ in 0..6 {
            g.set_controls(&Controls { pads: held(&[4]), l1: true, ..base });
            assert!(!g.gears[0].braked);
            g.set_controls(&Controls { l1: true, ..base });
            changed |= (g.gears[0].teeth, g.gears[0].hit) != before;
        }
        assert!(changed, "a new gear");
        // A stick click lines every gear up on its first tooth.
        positions(&mut g, 7);
        g.set_controls(&Controls { r1: true, ..base });
        assert!(g.gears.iter().all(|x| x.at == 0));
    }

    #[test]
    fn the_app_is_silent_when_opened_start_runs_it_and_a_note_hits_a_gear() {
        let mut app = new_app();
        let mut p = app.audio_processor().unwrap();
        let mut b = vec![0.0f32; 1024];
        let mut peak = |app: &mut GearboxApp, input: &Input, blocks: usize| {
            let mut m = 0.0f32;
            for _ in 0..blocks {
                app.tick(input);
                p.process(&mut b, 2, 48_000.0);
                assert!(b.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
                m = m.max(b.iter().fold(0.0, |m, s| m.max(s.abs())));
            }
            m
        };
        assert_eq!(peak(&mut app, &Input::default(), 100), 0.0, "opened: the motor is off");
        let mut keys = crate::app::MidiKeys::default();
        keys.0[48] = 110; // gear 1, the kick
        assert!(peak(&mut app, &Input { midi_keys: keys, ..Default::default() }, 6) > 0.2, "a note is a hit by hand");
        app.toggle_running();
        assert!(peak(&mut app, &Input::default(), 100) > 0.2, "START: the train plays");
        let SlintExtra::Szyk(x) = app.slint_extra() else { panic!("the panel") };
        assert_eq!((x.kind, x.dials.len(), x.paths.len(), x.status.as_str()), (12, 4, 4, "RUNNING"));
        assert!(x.kicker.starts_with("3 IN THE TRAIN"), "{}", x.kicker);
        app.toggle_running();
        peak(&mut app, &Input::default(), 150);
        assert!(peak(&mut app, &Input::default(), 20) < 0.002, "stopped: it rings out and is quiet");
    }

    #[test]
    fn a_storm_of_controls_stays_finite_at_any_rate() {
        let mut e = Gearbox::new(48_000.0, 3);
        let mut seed = 41u32;
        let mut next = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as f32 / 16_777_216.0
        };
        let mut out = vec![0.0f32; 512];
        for i in 0..2000 {
            if i % 400 == 0 {
                e.set_rate([22_050.0, 44_100.0, 96_000.0, 192_000.0, 48_000.0][i / 400]);
            }
            let mut c = Controls::default();
            for p in c.pads.iter_mut() {
                *p = if next() > 0.5 { next() } else { 0.0 };
            }
            c.joy_x = next() * 2.0 - 1.0;
            c.joy_y = next() * 2.0 - 1.0;
            c.l1 = next() > 0.6;
            c.r1 = next() > 0.9;
            e.set(next() * 127.0, next(), next(), 20.0 + next() * 400.0, next() > 0.2);
            e.set_controls(&c);
            if next() > 0.5 {
                e.note_on((next() * 127.0) as u8, next());
            }
            e.render(&mut out, 2);
            assert!(out.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
            assert!(e.gears.iter().all(|g| g.at < g.teeth && g.teeth >= 5 && g.teeth <= 32));
        }
    }
}

/// A fresh app for the slide's tests.
#[cfg(test)]
pub fn slide_test_app() -> GearboxApp {
    GearboxApp::seeded(Clock::shared(), Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()), 0x5eed_1235)
}

/// The name of setting `i` (the slide's tests check their indices against it).
#[cfg(test)]
pub fn control_name(i: usize) -> &'static str {
    DEFS[i].label
}
