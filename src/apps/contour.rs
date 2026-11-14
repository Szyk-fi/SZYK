//! CONTOUR: an envelope with a bank of shapes.
//!
//! A gate on `Contour: Trig` (or any pad) plays one of 24 shapes, once, from `Contour: Out`: plucks, swells,
//! hills, a bouncing ball, ratchets, stairs. Every shape is a formula worked out here (the list is in
//! `engine::shape`); the picture draws the same formula the output plays.
//!
//! - Shape: which one. `Contour: Shape` moves through the bank by voltage.
//! - Time: how long the whole shape takes, 10 ms to 20 s. `Contour: Time` halves or doubles it up to four times.
//! - Warp: bends time inside the shape: below zero the shape happens early and then waits, above zero it waits
//!   and then happens. `Contour: Warp` adds to it.
//! - Level: how high it goes (the output is 0 to Level, never negative).
//! - Repeat: ONCE or LOOP (it starts again when it ends: a strangely shaped LFO).
//! - `Contour: End` pulses when the shape ends.
//!
//! A new trigger always starts the shape again from its beginning. R1 opens the menu. Knob 1: Shape. Knob 2: Time.
//! Audio thread: atomics and locals only.

use super::szyk_kit::{draw_menu, fill, polyline, readout, scene, small, szyk_host_methods, title, trace_push, trace_read, Deck, ParamDef};
use crate::app::{App, Input, SlintExtra};
use crate::audio::AudioProcessor;
use crate::display::{FrameBuffer, HEIGHT, WIDTH};
use crate::modbus::{GateJack, ModBus};
use crate::util::AtomicF32;
use embedded_graphics::pixelcolor::Rgb565;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

pub const NAME: &str = "Contour";
pub const ID: &str = "contour";

const P_SHAPE: usize = 0;
const P_TIME: usize = 1;
const P_WARP: usize = 2;
const P_LEVEL: usize = 3;
const P_REPEAT: usize = 4;
fn show_shape(v: f32) -> String {
    format!("{} {}", v as usize + 1, engine::NAMES[(v as usize).min(engine::SHAPES - 1)])
}
fn show_time(v: f32) -> String {
    let s = engine::seconds(v / 100.0);
    if s < 1.0 { format!("{:.0} ms", s * 1000.0) } else { format!("{s:.1} s") }
}
fn show_warp(v: f32) -> String {
    format!("{v:+.0}")
}
fn show_level(v: f32) -> String {
    format!("{v:.0}%")
}
fn show_repeat(v: f32) -> String {
    (if v >= 0.5 { "LOOP" } else { "ONCE" }).to_string()
}
static DEFS: [ParamDef; 5] = [
    ParamDef { label: "Shape", lo: 0.0, hi: 23.0, default: 0.0, step: 1.0, show: show_shape },
    ParamDef { label: "Time", lo: 0.0, hi: 100.0, default: 50.0, step: 1.0, show: show_time },
    ParamDef { label: "Warp", lo: -100.0, hi: 100.0, default: 0.0, step: 5.0, show: show_warp },
    ParamDef { label: "Level", lo: 0.0, hi: 100.0, default: 100.0, step: 2.0, show: show_level },
    ParamDef { label: "Repeat", lo: 0.0, hi: 1.0, default: 0.0, step: 1.0, show: show_repeat },
];

const S_PHASE: usize = 0; // 0..1 while it plays, -1 at rest
const S_OUT: usize = 1;
const S_SHAPE: usize = 2; // the shape and warp in force (with the jacks)
const S_WARP: usize = 3;
const S_TRACE: usize = 4; // ..+65
const S_LEN: usize = S_TRACE + 65;

const BG: Rgb565 = Rgb565::new(5, 4, 2);
const TITLE: Rgb565 = Rgb565::new(31, 46, 14);
const DIM: Rgb565 = Rgb565::new(16, 23, 8);

pub struct ContourApp {
    host: Deck,
    modbus: Arc<ModBus>,
    trig: GateJack,
    cvs: [Arc<AtomicF32>; 3],
    src: [usize; 2],
    /// Pad presses, counted by the UI thread: each is a trigger.
    taps: Arc<AtomicU32>,
    pads: [bool; 16],
}

impl ContourApp {
    pub fn new(modbus: Arc<ModBus>) -> Self {
        let trig = GateJack::register(&modbus, "Contour: Trig");
        let cvs = [modbus.register("Contour: Shape"), modbus.register("Contour: Time"), modbus.register("Contour: Warp")];
        let src = [modbus.declare_source(ID, "Contour: Out").expect("room for Contour: Out"), modbus.declare_source(ID, "Contour: End").expect("room for Contour: End")];
        Self { host: Deck::new(&DEFS, S_LEN), modbus, trig, cvs, src, taps: Arc::new(AtomicU32::new(0)), pads: [false; 16] }
    }
}

impl App for ContourApp {
    szyk_host_methods!();

    fn tick(&mut self, input: &Input) {
        self.host.tick(input, [P_SHAPE, P_TIME]);
        if !self.host.menu && input.grid.iter().zip(&self.pads).any(|(now, was)| *now && !was) {
            self.taps.fetch_add(1, Ordering::Relaxed);
        }
        self.pads = input.grid;
    }

    fn slint_extra(&mut self) -> SlintExtra {
        if self.host.menu {
            return SlintExtra::None;
        }
        let scope = &self.host.scope;
        let (shape, warp, phase, out) = (scope[S_SHAPE].get() as usize, scope[S_WARP].get(), scope[S_PHASE].get(), scope[S_OUT].get());
        let level = self.host.params.norm(P_LEVEL);
        // The shape as it will play: the same formula, with the warp and the level in force.
        let place = |t: f32, v: f32| (30.0 + t * 460.0, 236.0 - v * 200.0);
        let curve = polyline((0..=230).map(|i| {
            let t = i as f32 / 230.0;
            place(t, engine::shape(shape, engine::warp(t, warp)) * level)
        }));
        let lines = String::from("M 30 236 L 490 236 M 30 36 L 490 36 ");
        let marks = if phase >= 0.0 { vec![place(phase, out).0, place(phase, out).1, 7.0, 2.0] } else { Vec::new() };
        let trace = trace_read(&scope[S_TRACE..S_TRACE + 65]);
        SlintExtra::Szyk(self.host.dress(scene(
            17,
            "CONTOUR",
            &format!("SHAPE {} \u{B7} {} \u{B7} {}", self.host.params.text(P_SHAPE), self.host.params.text(P_TIME).to_uppercase(), self.host.params.text(P_REPEAT)),
            if phase >= 0.0 { "PLAYING" } else { "WAITING" },
            phase >= 0.0,
            out,
            vec![self.host.params.dial(P_SHAPE, true), self.host.params.dial(P_TIME, false), self.host.params.dial(P_WARP, false), readout("OUT", format!("{out:.2}"), out)],
            [lines, curve, String::new(), polyline(trace.iter().enumerate().map(|(i, v)| (i as f32 * 520.0 / 63.0, 48.0 - v.clamp(0.0, 1.0) * 44.0)))],
            std::array::from_fn(|i| if self.pads[i] { 1.0 } else { 0.0 }),
            marks,
            "CONTOUR: OUT",
            "ANY PAD fires it   KNOB 1 press: next pair   R1 menu",
        )))
    }

    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        Some(Box::new(ContourProcessor {
            engine: engine::Contour::default(),
            params: Arc::clone(&self.host.params),
            scope: Arc::clone(&self.host.scope),
            modbus: Arc::clone(&self.modbus),
            trig: self.trig.clone(),
            cvs: self.cvs.clone(),
            src: self.src,
            taps: Arc::clone(&self.taps),
            seen: self.taps.load(Ordering::Relaxed),
            end_blocks: 0,
        }))
    }

    fn draw(&mut self, fb: &mut FrameBuffer) {
        if self.host.menu {
            return draw_menu(fb, NAME, &self.host.params.rows(), self.host.row, BG, TITLE, DIM);
        }
        fill(fb, 0, 0, WIDTH as u32, HEIGHT as u32, BG);
        title(fb, NAME, TITLE);
        small(fb, &format!("Shape {} (knob 1)   Time {} (knob 2)   Warp {}", self.host.params.text(P_SHAPE), self.host.params.text(P_TIME), self.host.params.text(P_WARP)), 20, 56, DIM);
        let (shape, warp, level) = (self.host.scope[S_SHAPE].get() as usize, self.host.scope[S_WARP].get(), self.host.params.norm(P_LEVEL));
        for x in 0..400 {
            let v = engine::shape(shape, engine::warp(x as f32 / 399.0, warp)) * level;
            fill(fb, 120 + x, 300 - (v * 200.0) as i32, 2, 2, TITLE);
        }
        small(fb, "Any pad or a gate on Contour: Trig plays the shape from Contour: Out   R1: menu", 20, 344, DIM);
    }
}

struct ContourProcessor {
    engine: engine::Contour,
    params: Arc<super::szyk_kit::Params>,
    scope: Arc<Vec<AtomicF32>>,
    modbus: Arc<ModBus>,
    trig: GateJack,
    cvs: [Arc<AtomicF32>; 3],
    src: [usize; 2],
    taps: Arc<AtomicU32>,
    seen: u32,
    end_blocks: u32,
}

impl AudioProcessor for ContourProcessor {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        let dt = (buffer.len() / channels.max(1)).max(1) as f32 / sample_rate.max(1.0);
        let p = &self.params;
        let cv = |i: usize| {
            let v = self.cvs[i].get();
            if v.is_finite() { v.clamp(-1.0, 1.0) } else { 0.0 }
        };
        let taps = self.taps.load(Ordering::Relaxed);
        let fire = self.trig.poll() || taps != self.seen;
        self.seen = taps;
        // The Shape jack moves through the whole bank: +1 is 23 shapes on, and it goes round.
        let shape = (p.get(P_SHAPE) + cv(0) * (engine::SHAPES - 1) as f32).round().rem_euclid(engine::SHAPES as f32) as usize;
        let time = engine::seconds(p.norm(P_TIME)) * super::szyk_kit::math::pow2(4.0 * cv(1));
        let warp = (p.get(P_WARP) / 100.0 + cv(2)).clamp(-1.0, 1.0);
        let (out, end) = self.engine.step(dt, fire, shape, time, warp, p.norm(P_LEVEL), p.get(P_REPEAT) >= 0.5);
        if end {
            self.end_blocks = ((0.010 / dt).ceil() as u32).max(2);
        }
        self.modbus.set_source(self.src[0], out);
        self.modbus.set_source(self.src[1], if self.end_blocks > 0 { 1.0 } else { 0.0 });
        self.end_blocks = self.end_blocks.saturating_sub(1);
        let scope = &self.scope;
        scope[S_PHASE].set(self.engine.phase());
        scope[S_OUT].set(out);
        scope[S_SHAPE].set(shape as f32);
        scope[S_WARP].set(warp);
        trace_push(&scope[S_TRACE..S_TRACE + 65], out);
    }
}

pub(crate) mod engine {
    use super::super::szyk_kit::libm;
    use super::super::szyk_kit::math::*;

    pub const SHAPES: usize = 24;
    pub const NAMES: [&str; SHAPES] = [
        "PLUCK", "SNAP", "FALL", "SLOW FALL", "RISE", "SWELL", "TRIANGLE", "HILL", "BELL", "STRIKE", "HOLD", "TWO HILLS", "THREE HILLS", "BOUNCE", "TREMOR", "RATCHET", "STAIRS DOWN", "STAIRS UP", "TEETH", "PULSE", "SHARK", "SLIDE", "WOBBLE", "LADDER",
    ];
    /// LADDER's eight rungs.
    const RUNGS: [f32; 8] = [0.9, 0.3, 0.7, 0.1, 1.0, 0.5, 0.2, 0.6];

    /// The Time setting (0..1) in seconds: 10 ms to 20 s, each tenth a little more than twice the last.
    pub fn seconds(setting: f32) -> f32 {
        0.01 * libm::powf(2000.0, clamp(setting, 0.0, 1.0))
    }

    /// Time bent inside the shape: `amount` -1..1. At -1 a quarter of the way through is already half the shape;
    /// at +1 half the shape has not happened until three quarters through.
    pub fn warp(t: f32, amount: f32) -> f32 {
        let t = clamp(t, 0.0, 1.0);
        if amount == 0.0 { t } else { libm::powf(t, pow2(2.0 * clamp(amount, -1.0, 1.0))) }
    }

    /// A decay that reaches zero at 1: `rate` is how many times it falls by e on the way.
    fn decay(t: f32, rate: f32) -> f32 {
        let floor = libm::expf(-rate);
        (libm::expf(-rate * t) - floor) / (1.0 - floor)
    }

    /// Shape `i` at `t` (0..1): a value 0..1.
    pub fn shape(i: usize, t: f32) -> f32 {
        let t = clamp(t, 0.0, 1.0);
        let fract = |x: f32| x - libm::floorf(x);
        let v = match i % SHAPES {
            0 => decay(t, 6.0),
            1 => (1.0 - t) * (1.0 - t) * (1.0 - t) * (1.0 - t),
            2 => 1.0 - t,
            3 => 1.0 - t * t,
            4 => t,
            // A slow rise that drops away in the last tenth.
            5 => if t < 0.9 { (t / 0.9) * (t / 0.9) * (t / 0.9) } else { (1.0 - t) * 10.0 },
            6 => 1.0 - fabs(2.0 * t - 1.0),
            7 => sin01(t * 0.5),
            8 => {
                let d = (t - 0.5) / 0.17;
                let edge = libm::expf(-(0.5 / 0.17) * (0.5 / 0.17));
                (libm::expf(-d * d) - edge) / (1.0 - edge)
            }
            // Up in a twentieth of the time, then a decay.
            9 => if t < 0.05 { t * 20.0 } else { decay((t - 0.05) / 0.95, 5.0) },
            10 => if t < 0.5 { 1.0 } else { 2.0 - 2.0 * t },
            11 => {
                let s = sin01(t);
                s * s * (1.0 - 0.45 * t) / (1.0 - 0.45 * 0.25)
            }
            12 => {
                let s = sin01(t * 1.5);
                s * s * (1.0 - 0.7 * t) / (1.0 - 0.7 / 6.0)
            }
            // A ball dropped from the top: each bounce 0.6 as long and 0.36 as high as the one before.
            13 => {
                let (mut start, mut span, mut height) = (0.0, 0.42, 1.0);
                // The first arc is the fall alone: its top is at the start.
                if t < span * 0.5 {
                    let x = t / (span * 0.5);
                    return clamp(1.0 - x * x, 0.0, 1.0);
                }
                start += span * 0.5;
                for _ in 0..6 {
                    span *= 0.6;
                    height *= 0.36;
                    if t < start + span {
                        let x = (t - start) / span * 2.0 - 1.0;
                        return clamp(height * (1.0 - x * x), 0.0, 1.0);
                    }
                    start += span;
                }
                0.0
            }
            14 => decay(t, 3.0) * (0.5 + 0.5 * sin01(t * 8.0 + 0.25)),
            // Four plucks, each lower.
            15 => {
                let k = libm::floorf(t * 4.0).min(3.0);
                decay(fract(t * 4.0).min(if t >= 1.0 { 1.0 } else { 0.9999 }), 4.0) * (1.0 - k / 4.0)
            }
            16 => 1.0 - libm::floorf(t * 5.0).min(4.0) / 4.0,
            17 => libm::floorf(t * 5.0).min(4.0) / 4.0,
            18 => if t >= 1.0 { 1.0 } else { fract(t * 3.0) },
            19 => if t < 0.5 { 1.0 } else { 0.0 },
            // A fast curved rise to the peak at 0.3, a long curved fall.
            20 => if t < 0.3 { 1.0 - decay(t / 0.3, 4.0) } else { decay((t - 0.3) / 0.7, 3.0) },
            21 => {
                let x = 1.0 - t;
                x * x * (3.0 - 2.0 * x)
            }
            22 => (1.0 - t) * (1.0 + 0.3 * sin01(t * 6.0)),
            _ => RUNGS[(libm::floorf(t * 8.0) as usize).min(7)],
        };
        clamp(v, 0.0, 1.0)
    }

    #[derive(Default)]
    pub struct Contour {
        /// How far through the shape, 0..1; `None` at rest.
        at: Option<f32>,
    }

    impl Contour {
        /// 0..1 while it plays, -1 at rest.
        pub fn phase(&self) -> f32 {
            self.at.unwrap_or(-1.0)
        }

        /// One block of `dt` seconds. Returns the output (0..level) and whether the shape ended in this block.
        pub fn step(&mut self, dt: f32, fire: bool, shape_index: usize, time: f32, warp_amount: f32, level: f32, repeat: bool) -> (f32, bool) {
            let mut end = false;
            if fire {
                self.at = Some(0.0);
            } else if let Some(at) = self.at {
                let next = at + dt / clamp(time, 0.002, 600.0);
                self.at = if next < 1.0 {
                    Some(next)
                } else {
                    end = true;
                    // A loop carries on from where the overshoot leaves it.
                    repeat.then(|| (next - 1.0).min(0.999))
                };
            }
            let out = match self.at {
                Some(at) => shape(shape_index, warp(at, warp_amount)) * clamp(level, 0.0, 1.0),
                None => 0.0,
            };
            (if out.is_finite() { out } else { 0.0 }, end)
        }
    }
}

// `ctx` by that exact name: build.rs finds an app by this signature's text.
pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    Box::new(ContourApp::new(ctx.get()))
}

#[cfg(test)]
mod tests {
    use super::engine::{seconds, shape, warp, Contour, NAMES, SHAPES};
    use super::*;

    const DT: f32 = 512.0 / 48_000.0;

    #[test]
    fn every_shape_stays_between_zero_and_one_and_is_what_its_name_says() {
        for i in 0..SHAPES {
            let v: Vec<f32> = (0..=1000).map(|k| shape(i, k as f32 / 1000.0)).collect();
            assert!(v.iter().all(|x| x.is_finite() && (0.0..=1.0).contains(x)), "{}", NAMES[i]);
            assert!(v.iter().cloned().fold(0.0f32, f32::max) > 0.95, "{} reaches the top", NAMES[i]);
            // No two shapes are the same.
            for j in 0..i {
                let apart: f32 = (0..=100).map(|k| (shape(i, k as f32 / 100.0) - shape(j, k as f32 / 100.0)).abs()).sum();
                assert!(apart > 3.0, "{} and {} are too alike ({apart})", NAMES[i], NAMES[j]);
            }
        }
        // The falling ones start at the top and end at the bottom; the rising ones the other way.
        for i in [0, 1, 2, 3, 10, 16, 19, 21] {
            assert!(shape(i, 0.0) > 0.99 && shape(i, 1.0) < 0.01, "{} falls", NAMES[i]);
        }
        for i in [4, 17] {
            assert!(shape(i, 0.0) < 0.01 && shape(i, 1.0) > 0.99, "{} rises", NAMES[i]);
        }
        for i in [5, 6, 7, 8, 9, 11, 12, 20] {
            assert!(shape(i, 0.0) < 0.02 && shape(i, 1.0) < 0.02, "{} starts and ends at the bottom", NAMES[i]);
        }
        // A few by their marks: the peaks of the hills, the bounces of the ball, the steps of the stairs.
        let peaks = |i: usize| (1..1000).filter(|k| { let (a, b, c) = (shape(i, (*k - 1) as f32 / 1000.0), shape(i, *k as f32 / 1000.0), shape(i, (*k + 1) as f32 / 1000.0)); b > a && b >= c && b > 0.02 }).count();
        assert_eq!((peaks(7), peaks(11), peaks(12)), (1, 2, 3), "one, two and three hills");
        assert_eq!(peaks(14), 7, "the tremor shakes eight times: the first at the start, seven more");
        let touches = (1..1000).filter(|k| shape(13, *k as f32 / 1000.0) < 0.004 && shape(13, (*k - 1) as f32 / 1000.0) >= 0.004).count();
        assert!(touches >= 4, "the ball lands and bounces: {touches} landings");
        let levels = |i: usize| { let mut l: Vec<i32> = (0..1000).map(|k| (shape(i, k as f32 / 1000.0) * 100.0).round() as i32).collect(); l.dedup(); l };
        assert_eq!(levels(16), [100, 75, 50, 25, 0]);
        assert_eq!(levels(23), [90, 30, 70, 10, 100, 50, 20, 60]);
        assert!((shape(8, 0.5) - 1.0).abs() < 1.0e-4 && (shape(20, 0.3) - 1.0).abs() < 0.01, "the bell's top is in the middle, the shark's at 0.3");
    }

    #[test]
    fn time_and_warp() {
        assert!((seconds(0.0) - 0.01).abs() < 1.0e-5 && (seconds(1.0) - 20.0).abs() < 0.01 && (seconds(0.5) - 0.447).abs() < 0.01);
        assert_eq!(warp(0.3, 0.0), 0.3);
        assert!((warp(0.25, -1.0) - 0.707).abs() < 0.01, "early: {}", warp(0.25, -1.0));
        assert!((warp(0.75, 1.0) - 0.316).abs() < 0.01, "late: {}", warp(0.75, 1.0));
        assert_eq!((warp(0.0, 0.7), warp(1.0, -0.7)), (0.0, 1.0));
    }

    #[test]
    fn a_trigger_plays_the_shape_once_in_its_time_and_a_loop_goes_round() {
        let mut c = Contour::default();
        assert_eq!(c.step(DT, false, 2, 1.0, 0.0, 1.0, false), (0.0, false), "at rest");
        assert_eq!(c.step(DT, true, 2, 1.0, 0.0, 1.0, false), (1.0, false), "a trigger: the top of FALL");
        // Half a second into a one-second fall.
        let mut out = 0.0;
        for _ in 0..(0.5 / DT) as usize {
            out = c.step(DT, false, 2, 1.0, 0.0, 0.8, false).0;
        }
        assert!((out - 0.4).abs() < 0.02, "half way down at Level 80: {out}");
        // A new trigger starts again from the top.
        assert_eq!(c.step(DT, true, 2, 1.0, 0.0, 1.0, false).0, 1.0);
        let mut ends = Vec::new();
        for k in 0..(1.5 / DT) as usize {
            let (o, end) = c.step(DT, false, 2, 1.0, 0.0, 1.0, false);
            if end {
                ends.push(k as f32 * DT);
            }
            out = o;
        }
        assert!(ends.len() == 1 && (ends[0] - 1.0).abs() < 0.03 && out == 0.0 && c.phase() == -1.0, "one End after a second, then rest: {ends:?}");
        // LOOP at a quarter of a second: six ends in a second and a half.
        c.step(DT, true, 2, 0.25, 0.0, 1.0, true);
        let n = (0..(1.5 / DT) as usize).filter(|_| c.step(DT, false, 2, 0.25, 0.0, 1.0, true).1).count();
        assert!((5..=6).contains(&n), "{n} rounds");
        assert!(c.phase() >= 0.0);
        // Odd settings do not break it.
        for (time, warp, level) in [(0.0, 9.0, 3.0), (f32::NAN, f32::NAN, f32::NAN), (1.0e9, -9.0, -1.0)] {
            c.step(DT, true, 999, time, warp, level, true);
            for _ in 0..50 {
                let (o, _) = c.step(DT, false, 999, time, warp, level, true);
                assert!(o.is_finite() && (0.0..=1.0).contains(&o));
            }
        }
    }

    #[test]
    fn the_app_plays_from_a_pad_or_the_trig_jack_and_its_other_jacks_move_shape_time_and_warp() {
        let modbus = Arc::new(ModBus::new());
        let mut app = ContourApp::new(Arc::clone(&modbus));
        let mut p = app.audio_processor().unwrap();
        let mut buf = vec![0.0f32; 1024];
        let out = |m: &ModBus| m.peek_source(m.source_index("Contour: Out").unwrap());
        let jack = |name: &str| modbus.get(modbus.index_of(name).unwrap()).unwrap();
        let mut run = |app: &mut ContourApp, input: &Input, blocks: usize| {
            let mut seen = Vec::new();
            for _ in 0..blocks {
                app.tick(input);
                p.process(&mut buf, 2, 48_000.0);
                seen.push((out(&modbus), modbus.peek_source(modbus.source_index("Contour: End").unwrap())));
            }
            seen
        };
        assert!(run(&mut app, &Input::default(), 5).iter().all(|s| *s == (0.0, 0.0)), "nothing until it is triggered");
        // A pad: PLUCK, 447 ms.
        let mut grid = [false; 16];
        grid[3] = true;
        let seen = run(&mut app, &Input { grid, ..Default::default() }, 60);
        assert_eq!(seen[0].0, 1.0);
        assert!(seen[10].0 < 0.3 && seen[10].0 > 0.1, "a pluck a quarter of the way through: {}", seen[10].0);
        assert!(seen[59].0 == 0.0 && seen.iter().filter(|s| s.1 > 0.5).count() >= 2, "ended, with a pulse on End");
        let SlintExtra::Szyk(s) = app.slint_extra() else { panic!("the panel") };
        assert_eq!((s.kind, s.dials.len(), s.status.as_str()), (17, 4, "WAITING"));
        assert!(s.kicker.contains("1 PLUCK") && s.kicker.contains("447 MS"), "{}", s.kicker);
        // The Trig jack; Time jack at +0.25 = one octave slower... twice as long.
        jack("Contour: Time").set(0.25);
        jack("Contour: Trig").set(1.0);
        let seen = run(&mut app, &Input::default(), 60);
        jack("Contour: Trig").set(0.0);
        assert!(seen[0].0 == 1.0 && seen[59].0 > 0.0, "still falling after 640 ms: twice as long");
        // The Shape jack: nine shapes up the bank is STRIKE, which starts at zero.
        jack("Contour: Time").set(0.0);
        jack("Contour: Shape").set(9.0 / 23.0);
        run(&mut app, &Input::default(), 2);
        jack("Contour: Trig").set(1.0);
        let seen = run(&mut app, &Input::default(), 4);
        assert!(seen[0].0 == 0.0 && seen[2].0 > 0.9, "STRIKE rises first: {:?}", &seen[..4]);
        assert_eq!(app.host.scope[S_SHAPE].get(), 9.0);
        // Warp jack: at -1 the shape has all but happened early on.
        jack("Contour: Trig").set(0.0);
        jack("Contour: Shape").set(0.0);
        jack("Contour: Warp").set(-1.0);
        run(&mut app, &Input::default(), 2);
        jack("Contour: Trig").set(1.0);
        let seen = run(&mut app, &Input::default(), 12);
        assert!(seen[10].0 < 0.06, "warped early, the pluck is nearly over a quarter of the way in: {}", seen[10].0);
        assert!(buf.iter().all(|s| *s == 0.0), "it makes no sound");
    }
}
