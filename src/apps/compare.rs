//! COMPARE: a comparator and a voltage-addressed switch.
//!
//! It watches `Compare: In` and decides one thing: is the signal over the Threshold? From that:
//! - `Compare: Gate` is high while the answer is yes.
//! - `Compare: Rise` pulses when it becomes yes, `Compare: Fall` when it becomes no.
//! - `Compare: Out` is a switch: it passes `Compare: A` while the answer is no and `Compare: B` while it is yes.
//!   Slew makes that a crossfade of up to half a second, not a jump.
//!
//! - Threshold: -100 to +100% of the signal's range; `Compare: Threshold` adds to it.
//! - Mode: ABOVE (yes when the signal is over the threshold), BELOW, WINDOW (yes when the signal is within Width
//!   of the threshold, either side).
//! - Hysteresis: how far the signal must come back past the threshold before the answer changes again, so a
//!   signal sitting on the line does not chatter.
//!
//! Uses: a gate from an LFO or an envelope follower at a level you choose; two sequences or two LFOs swapped by
//! a third signal; a trigger each time a slow voltage crosses a line. R1 opens the menu. Knob 1: Threshold.
//! Knob 2: Hysteresis. Audio thread: atomics and locals only.

use super::szyk_kit::{draw_menu, fill, polyline, readout, scene, small, szyk_host_methods, title, trace_push, trace_read, Deck, ParamDef};
use crate::app::{App, Input, SlintExtra};
use crate::audio::AudioProcessor;
use crate::display::{FrameBuffer, HEIGHT, WIDTH};
use crate::modbus::ModBus;
use crate::util::AtomicF32;
use embedded_graphics::pixelcolor::Rgb565;
use std::sync::Arc;

pub const NAME: &str = "Compare";
pub const ID: &str = "compare";
const MODES: [&str; 3] = ["ABOVE", "BELOW", "WINDOW"];
/// Points of the signal's history on the picture (one a block: about a second and a third).
const HISTORY: usize = 128;

const P_THRESHOLD: usize = 0;
const P_HYST: usize = 1;
const P_MODE: usize = 2;
const P_WIDTH: usize = 3;
const P_SLEW: usize = 4;
fn show_signed(v: f32) -> String {
    format!("{v:+.0}%")
}
fn show_percent(v: f32) -> String {
    format!("{v:.0}%")
}
fn show_mode(v: f32) -> String {
    MODES[(v as usize).min(2)].to_string()
}
fn show_ms(v: f32) -> String {
    format!("{v:.0} ms")
}
static DEFS: [ParamDef; 5] = [
    ParamDef { label: "Threshold", lo: -100.0, hi: 100.0, default: 0.0, step: 2.0, show: show_signed },
    ParamDef { label: "Hysteresis", lo: 0.0, hi: 20.0, default: 2.0, step: 1.0, show: show_percent },
    ParamDef { label: "Mode", lo: 0.0, hi: 2.0, default: 0.0, step: 1.0, show: show_mode },
    ParamDef { label: "Width", lo: 2.0, hi: 100.0, default: 20.0, step: 2.0, show: show_percent },
    ParamDef { label: "Slew", lo: 0.0, hi: 500.0, default: 0.0, step: 10.0, show: show_ms },
];

const S_IN: usize = 0; // ..HISTORY+1: the signal
const S_GATE: usize = HISTORY + 1; // ..HISTORY+1: the answer
const S_OUT: usize = 2 * (HISTORY + 1); // ..65: the switch's output
const S_THRESHOLD: usize = S_OUT + 65; // the threshold in force (with the jack)
const S_NOW: usize = S_THRESHOLD + 1; // in, gate, out, mix
const S_LEN: usize = S_NOW + 4;

const BG: Rgb565 = Rgb565::new(2, 5, 6);
const TITLE: Rgb565 = Rgb565::new(12, 52, 31);
const DIM: Rgb565 = Rgb565::new(7, 27, 17);

pub struct CompareApp {
    host: Deck,
    modbus: Arc<ModBus>,
    /// In, A, B, Threshold.
    jacks: [Arc<AtomicF32>; 4],
    /// Gate, Out, Rise, Fall.
    src: [usize; 4],
}

impl CompareApp {
    pub fn new(modbus: Arc<ModBus>) -> Self {
        let jacks = ["In", "A", "B", "Threshold"].map(|j| modbus.register(format!("Compare: {j}")));
        let src = ["Gate", "Out", "Rise", "Fall"].map(|j| modbus.declare_source(ID, &format!("Compare: {j}")).expect("room for Compare's outputs"));
        Self { host: Deck::new(&DEFS, S_LEN), modbus, jacks, src }
    }
}

impl App for CompareApp {
    szyk_host_methods!();

    fn tick(&mut self, input: &Input) {
        self.host.tick(input, [P_THRESHOLD, P_HYST]);
    }

    fn slint_extra(&mut self) -> SlintExtra {
        if self.host.menu {
            return SlintExtra::None;
        }
        let scope = &self.host.scope;
        let p = &self.host.params;
        let (signal, gate) = (trace_read(&scope[S_IN..S_IN + HISTORY + 1]), trace_read(&scope[S_GATE..S_GATE + HISTORY + 1]));
        let x_of = |i: usize| 20.0 + i as f32 * 480.0 / (HISTORY - 1) as f32;
        // The signal in the top two thirds, the answer under it.
        let y_of = |v: f32| 100.0 - v.clamp(-1.0, 1.0) * 84.0;
        let threshold = scope[S_THRESHOLD].get();
        let mut lines = String::from("M 20 100 L 500 100 M 20 196 L 500 196 ");
        let mut limits = String::new();
        let levels: Vec<f32> = if p.get(P_MODE) as usize == 2 { vec![threshold - p.get(P_WIDTH) / 100.0, threshold + p.get(P_WIDTH) / 100.0] } else { vec![threshold] };
        for level in levels {
            if (-1.0..=1.0).contains(&level) {
                // Dashes.
                for k in 0..24 {
                    limits.push_str(&format!("M {:.1} {y:.1} l 12 0 ", 20.0 + k as f32 * 20.0, y = y_of(level)));
                }
            }
        }
        // The answer: a step trace between 240 (no) and 206 (yes).
        let mut answer = String::new();
        for (i, g) in gate.iter().enumerate() {
            let y = if *g > 0.5 { 206.0 } else { 240.0 };
            answer.push_str(&format!("{} {:.1} {y:.1} ", if i == 0 { "M" } else { "L" }, x_of(i)));
            if let Some(next) = gate.get(i + 1) {
                if (*next > 0.5) != (*g > 0.5) {
                    answer.push_str(&format!("L {:.1} {y:.1} ", x_of(i + 1)));
                }
            }
        }
        lines.push_str("M 20 240 L 500 240 ");
        let (now, yes, out, mix) = (scope[S_NOW].get(), scope[S_NOW + 1].get() > 0.5, scope[S_NOW + 2].get(), scope[S_NOW + 3].get());
        let trace = trace_read(&scope[S_OUT..S_OUT + 65]);
        SlintExtra::Szyk(self.host.dress(scene(
            18,
            "COMPARE",
            &format!("{} {} \u{B7} OUT IS {}", p.text(P_MODE), p.text(P_THRESHOLD), if mix <= 0.02 { "A" } else if mix >= 0.98 { "B" } else { "A + B" }),
            if yes { "YES" } else { "NO" },
            yes,
            out.abs(),
            vec![p.dial(P_THRESHOLD, true), p.dial(P_HYST, false), p.dial(P_MODE, false), readout("IN", format!("{now:+.2}"), 0.5 + 0.5 * now)],
            [lines, polyline(signal.iter().enumerate().map(|(i, v)| (x_of(i), y_of(*v)))), limits + &answer, polyline(trace.iter().enumerate().map(|(i, v)| (i as f32 * 520.0 / 63.0, 26.0 - v.clamp(-1.0, 1.0) * 22.0)))],
            [0.0; 16],
            vec![500.0, y_of(now), 6.0, if yes { 2.0 } else { 1.0 }],
            "COMPARE: OUT (A OR B)",
            "KNOB 1 press: next pair   KNOB 2 press: reset   R1 menu",
        )))
    }

    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        Some(Box::new(CompareProcessor { engine: engine::Compare::default(), params: Arc::clone(&self.host.params), scope: Arc::clone(&self.host.scope), modbus: Arc::clone(&self.modbus), jacks: self.jacks.clone(), src: self.src, pulses: [0; 2] }))
    }

    fn draw(&mut self, fb: &mut FrameBuffer) {
        if self.host.menu {
            return draw_menu(fb, NAME, &self.host.params.rows(), self.host.row, BG, TITLE, DIM);
        }
        fill(fb, 0, 0, WIDTH as u32, HEIGHT as u32, BG);
        title(fb, NAME, TITLE);
        let scope = &self.host.scope;
        let yes = scope[S_NOW + 1].get() > 0.5;
        small(fb, &format!("{}   In {:+.2}   {} {} (knob 1)   Hysteresis {} (knob 2)", if yes { "YES" } else { "no" }, scope[S_NOW].get(), self.host.params.text(P_MODE), self.host.params.text(P_THRESHOLD), self.host.params.text(P_HYST)), 20, 56, DIM);
        fill(fb, 300, 160, 40, 40, if yes { TITLE } else { DIM });
        small(fb, "Gate: In against the threshold.  Out: A while no, B while yes.   R1: menu", 20, 344, DIM);
    }
}

struct CompareProcessor {
    engine: engine::Compare,
    params: Arc<super::szyk_kit::Params>,
    scope: Arc<Vec<AtomicF32>>,
    modbus: Arc<ModBus>,
    jacks: [Arc<AtomicF32>; 4],
    src: [usize; 4],
    /// Blocks the Rise and Fall pulses still last.
    pulses: [u32; 2],
}

impl AudioProcessor for CompareProcessor {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        let dt = (buffer.len() / channels.max(1)).max(1) as f32 / sample_rate.max(1.0);
        let p = &self.params;
        let jack = |i: usize| {
            let v = self.jacks[i].get();
            if v.is_finite() { v.clamp(-1.0, 1.0) } else { 0.0 }
        };
        let threshold = (p.get(P_THRESHOLD) / 100.0 + jack(3)).clamp(-1.0, 1.0);
        let x = jack(0);
        let r = self.engine.step(dt, x, jack(1), jack(2), threshold, p.get(P_HYST) / 100.0, p.get(P_MODE) as usize, p.get(P_WIDTH) / 100.0, p.get(P_SLEW) / 1000.0);
        let blocks = ((0.010 / dt).ceil() as u32).max(2);
        if r.rise {
            self.pulses[0] = blocks;
        }
        if r.fall {
            self.pulses[1] = blocks;
        }
        self.modbus.set_source(self.src[0], if r.gate { 1.0 } else { 0.0 });
        self.modbus.set_source(self.src[1], r.out);
        for k in 0..2 {
            self.modbus.set_source(self.src[2 + k], if self.pulses[k] > 0 { 1.0 } else { 0.0 });
            self.pulses[k] = self.pulses[k].saturating_sub(1);
        }
        let scope = &self.scope;
        trace_push(&scope[S_IN..S_IN + HISTORY + 1], x);
        trace_push(&scope[S_GATE..S_GATE + HISTORY + 1], if r.gate { 1.0 } else { 0.0 });
        trace_push(&scope[S_OUT..S_OUT + 65], r.out);
        scope[S_THRESHOLD].set(threshold);
        for (slot, v) in scope[S_NOW..].iter().zip([x, r.gate as u8 as f32, r.out, self.engine.mix()]) {
            slot.set(v);
        }
    }
}

pub(crate) mod engine {
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct Answer {
        pub gate: bool,
        pub out: f32,
        pub rise: bool,
        pub fall: bool,
    }

    #[derive(Default)]
    pub struct Compare {
        yes: bool,
        /// How much of B is in the output, 0..1.
        mix: f32,
    }

    impl Compare {
        pub fn mix(&self) -> f32 {
            self.mix
        }

        /// One block of `dt` seconds. `hysteresis` is the whole gap between where the answer turns to yes and
        /// where it turns back; `width` is WINDOW's half-width; `slew` the crossfade's length in seconds.
        #[allow(clippy::too_many_arguments)]
        pub fn step(&mut self, dt: f32, x: f32, a: f32, b: f32, threshold: f32, hysteresis: f32, mode: usize, width: f32, slew: f32) -> Answer {
            let h = hysteresis.max(0.0) * 0.5;
            // "Over": is the signal over this line, given what the answer was (the line moves away once crossed).
            let over = |line: f32, was: bool| if was { x > line - h } else { x > line + h };
            let yes = match mode {
                1 => !over(threshold, !self.yes),
                2 => {
                    // Inside the window: harder to get in than to stay in.
                    let reach = if self.yes { width + h } else { (width - h).max(0.0) };
                    (x - threshold).abs() < reach
                }
                _ => over(threshold, self.yes),
            };
            let (rise, fall) = (yes && !self.yes, !yes && self.yes);
            self.yes = yes;
            let target = if yes { 1.0 } else { 0.0 };
            self.mix = if slew > 0.0005 && dt.is_finite() { (self.mix + (target - self.mix).signum() * dt / slew).clamp(self.mix.min(target), self.mix.max(target)) } else { target };
            // At either end it is exactly A or exactly B: a switch, not arithmetic.
            let out = if self.mix <= 0.0 { a } else if self.mix >= 1.0 { b } else { a + (b - a) * self.mix };
            Answer { gate: yes, out: if out.is_finite() { out.clamp(-1.0, 1.0) } else { 0.0 }, rise, fall }
        }
    }
}

// `ctx` by that exact name: build.rs finds an app by this signature's text.
pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    Box::new(CompareApp::new(ctx.get()))
}

#[cfg(test)]
mod tests {
    use super::engine::Compare;
    use super::*;

    const DT: f32 = 512.0 / 48_000.0;

    #[test]
    fn above_below_and_window_with_hysteresis() {
        let mut c = Compare::default();
        let gate = |c: &mut Compare, x: f32, mode: usize| c.step(DT, x, 0.0, 1.0, 0.2, 0.1, mode, 0.3, 0.0);
        // ABOVE 0.2 with a gap of 0.1: yes over 0.25, no again under 0.15.
        let a = gate(&mut c, 0.24, 0);
        assert!(!a.gate && !a.rise);
        let a = gate(&mut c, 0.26, 0);
        assert!(a.gate && a.rise && !a.fall && a.out == 1.0, "over the line: yes, a Rise, and Out is B");
        assert!(gate(&mut c, 0.16, 0).gate, "back inside the gap: still yes");
        let a = gate(&mut c, 0.14, 0);
        assert!(!a.gate && a.fall && !a.rise && a.out == 0.0, "under it: no, a Fall, and Out is A");
        // A signal that sits on the line and shakes by less than the gap does not chatter.
        let mut c = Compare::default();
        let flips = (0..200).filter(|k| { let a = c.step(DT, 0.2 + 0.04 * if k % 2 == 0 { 1.0 } else { -1.0 }, 0.0, 1.0, 0.2, 0.1, 0, 0.3, 0.0); a.rise || a.fall }).count();
        assert_eq!(flips, 0);
        let mut c = Compare::default();
        let flips = (0..200).filter(|k| { let a = c.step(DT, 0.2 + 0.04 * if k % 2 == 0 { 1.0 } else { -1.0 }, 0.0, 1.0, 0.2, 0.0, 0, 0.3, 0.0); a.rise || a.fall }).count();
        assert_eq!(flips, 200, "with no hysteresis it does");
        // BELOW is the opposite answer.
        let mut c = Compare::default();
        assert!(gate(&mut c, -0.5, 1).gate && !gate(&mut c, 0.5, 1).gate && gate(&mut c, 0.1, 1).gate);
        // WINDOW: yes within 0.3 of 0.2 (in at 0.25, out at 0.35 from the centre).
        let mut c = Compare::default();
        assert!(!gate(&mut c, 0.9, 2).gate && !gate(&mut c, 0.47, 2).gate, "outside");
        assert!(gate(&mut c, 0.44, 2).gate && gate(&mut c, -0.04, 2).gate && gate(&mut c, 0.53, 2).gate, "inside, and it stays in a little past the edge");
        assert!(!gate(&mut c, 0.56, 2).gate && !gate(&mut c, -0.2, 2).gate);
    }

    #[test]
    fn the_switch_passes_a_or_b_and_slew_crossfades() {
        let mut c = Compare::default();
        assert_eq!(c.step(DT, -1.0, 0.3, -0.7, 0.0, 0.0, 0, 0.2, 0.0).out, 0.3, "no: A");
        assert_eq!(c.step(DT, 1.0, 0.3, -0.7, 0.0, 0.0, 0, 0.2, 0.0).out, -0.7, "yes: B");
        // A 100 ms crossfade from A = 0 to B = 1: half way after 50 ms, there after 100, and back the same way.
        let mut c = Compare::default();
        let after = |c: &mut Compare, x: f32, seconds: f32| (0..(seconds / DT).round() as usize).map(|_| c.step(DT, x, 0.0, 1.0, 0.0, 0.0, 0, 0.2, 0.1).out).last().unwrap();
        assert!((after(&mut c, 1.0, 0.05) - 0.5).abs() < 0.08);
        assert_eq!(after(&mut c, 1.0, 0.08), 1.0);
        assert!((after(&mut c, -1.0, 0.05) - 0.5).abs() < 0.08);
        assert_eq!(after(&mut c, -1.0, 0.08), 0.0);
        // Nothing odd comes out of odd input.
        for v in [f32::NAN, f32::INFINITY, -f32::INFINITY, 1.0e30] {
            let a = c.step(DT, v, v, v, v, v, 7, v, v);
            assert!(a.out.is_finite() && a.out.abs() <= 1.0);
        }
    }

    #[test]
    fn the_app_turns_an_lfo_into_a_gate_two_triggers_and_a_switched_voltage() {
        let modbus = Arc::new(ModBus::new());
        let mut app = CompareApp::new(Arc::clone(&modbus));
        let mut p = app.audio_processor().unwrap();
        let mut buf = vec![0.0f32; 1024];
        let jack = |name: &str| modbus.get(modbus.index_of(&format!("Compare: {name}")).unwrap()).unwrap();
        let source = |name: &str| modbus.peek_source(modbus.source_index(&format!("Compare: {name}")).unwrap());
        jack("A").set(-0.5);
        jack("B").set(0.8);
        // Threshold +50%: a 1 Hz sine is over it for a third of each second.
        for _ in 0..25 {
            app.adjust_setting(P_THRESHOLD, 1);
        }
        let (mut high, mut rises, mut falls, mut was) = (0, 0, 0, (false, false));
        for k in 0..470 {
            jack("In").set((k as f32 * DT * std::f32::consts::TAU).sin());
            app.tick(&Input::default());
            p.process(&mut buf, 2, 48_000.0);
            let gate = source("Gate") > 0.5;
            high += gate as u32;
            assert_eq!(source("Out"), if gate { 0.8 } else { -0.5 });
            let now = (source("Rise") > 0.5, source("Fall") > 0.5);
            rises += (now.0 && !was.0) as u32;
            falls += (now.1 && !was.1) as u32;
            was = now;
        }
        assert!((high as f32 / 470.0 - 1.0 / 3.0).abs() < 0.03, "high a third of the time: {high} of 470");
        assert_eq!((rises, falls), (5, 5), "five seconds, five times up and five down");
        assert!(buf.iter().all(|s| *s == 0.0), "it makes no sound");
        // The Threshold jack adds: at -1 the threshold is the bottom rail and the answer is yes all the time.
        jack("Threshold").set(-1.0);
        jack("In").set(-0.3);
        app.tick(&Input::default());
        p.process(&mut buf, 2, 48_000.0);
        assert!(source("Gate") > 0.5);
        let SlintExtra::Szyk(s) = app.slint_extra() else { panic!("the panel") };
        assert_eq!((s.kind, s.dials.len(), s.status.as_str()), (18, 4, "YES"));
        assert!(s.kicker.contains("ABOVE +50%") && s.kicker.contains("OUT IS B"), "{}", s.kicker);
    }
}
