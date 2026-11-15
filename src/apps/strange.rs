//! STRANGE: Chua's circuit played as an oscillator.
//!
//! Chua's circuit is the simplest electronic circuit that goes chaotic: two capacitors, an inductor and one
//! nonlinear resistor. Its three equations are solved here sample by sample (fourth-order Runge-Kutta), and the
//! voltages are the sound. One setting, Chaos, takes it from a plain loop (a tone) through period doubling
//! (subharmonics appear) into a single scroll and then the double scroll (noise with a pitch inside it).
//!
//! Pitch: the circuit's own loop time is measured once for a grid of Chaos and Warp settings when the app
//! starts, and the equations are run faster or slower so that the loop comes round at the note's frequency. In the
//! periodic regimes that is in tune; in chaos the loop time wanders, so the pitch is a centre, not a note.
//!
//! As a ROVE app:
//! - Pads: keys (minor pentatonic from Root), one voice, newest wins. Pressing harder adds chaos.
//!   Routed notes play it too.
//! - Settings: Root, Chaos, Warp (the inductor: it moves where the regimes fall and how the loop is shaped),
//!   Tap (which voltage is heard: the smooth one to the jagged one). Opens with Chaos selected.
//!   The stick pushes Chaos (X) and Warp (Y).
//! - L1: hold the note. Stick click: kick the circuit over to its mirror state.
//! - R1 opens the menu. Notes, mixer channel, audio bus, jacks and modulation come from `szyk_kit`.

use super::szyk_kit::{capture, draw_menu, fill, mono_step, polyline, scene, show_percent, small, strip_wave, szyk_host_methods, title, Audio, Host, ParamDef, RoveSynth, PAD_SCALE};
use crate::app::{App, Input, SlintExtra};
use crate::audio::AudioProcessor;
use crate::audio_bus::AudioBus;
use crate::display::{FrameBuffer, HEIGHT, WIDTH};
use crate::mixer_bus::MixerBus;
use crate::modbus::ModBus;
use embedded_graphics::pixelcolor::Rgb565;
use std::sync::Arc;

const NAME: &str = "Strange";
const TRACE: usize = 256;

const P_ROOT: usize = 0;
const P_CHAOS: usize = 1;
const P_WARP: usize = 2;
const P_TAP: usize = 3;
static DEFS: [ParamDef; 4] = [
    ParamDef { label: "Root", lo: 24.0, hi: 72.0, default: 45.0, step: 1.0, show: super::szyk_kit::show_root },
    ParamDef { label: "Chaos", lo: 0.0, hi: 100.0, default: 30.0, step: 2.0, show: show_percent },
    ParamDef { label: "Warp", lo: 0.0, hi: 100.0, default: 50.0, step: 2.0, show: show_percent },
    ParamDef { label: "Tap", lo: 0.0, hi: 100.0, default: 40.0, step: 2.0, show: show_percent },
];

// `host.scope`: the last TRACE states as x, y pairs (oldest first), then:
const S_OUT: usize = TRACE * 2; // ..+64
const S_GATE: usize = S_OUT + 64;
const S_LEVEL: usize = S_GATE + 1;

const BG: Rgb565 = Rgb565::new(4, 1, 3);
const TITLE: Rgb565 = Rgb565::new(31, 22, 20);
const DIM: Rgb565 = Rgb565::new(16, 12, 12);

pub struct StrangeApp {
    host: Host,
    /// The circuit's loop time for a grid of settings, measured once (`engine::measure`).
    table: engine::Table,
}

impl StrangeApp {
    pub fn new(modbus: Arc<ModBus>, mixer: Arc<MixerBus>, bus: Arc<AudioBus>) -> Self {
        Self { host: Host::new(NAME, &DEFS, &[P_CHAOS, P_WARP], S_LEVEL + 1, &modbus, &mixer, &bus), table: engine::measure() }
    }
}

/// A state of the circuit on the panel: x across (the two scrolls sit left and right), y up.
fn place(x: f32, y: f32) -> (f32, f32) {
    (260.0 + x * 78.0, 131.0 - y * 235.0)
}

impl App for StrangeApp {
    szyk_host_methods!();

    fn tick(&mut self, input: &Input) {
        self.host.tick(input, [P_ROOT, P_CHAOS]);
    }

    fn slint_extra(&mut self) -> SlintExtra {
        if self.host.menu {
            return SlintExtra::None;
        }
        let pads = self.host.surface.controls().pads;
        let scope = &self.host.scope;
        let points: Vec<(f32, f32)> = (0..TRACE).map(|i| (scope[i * 2].get(), scope[i * 2 + 1].get())).collect();
        // The axes, and a small cross on each of the circuit's two resting points.
        let mut axes = String::from("M 40 131 L 480 131 M 260 14 L 260 248 ");
        for side in [-1.5f32, 1.5] {
            let (x, y) = place(side, 0.0);
            axes.push_str(&format!("M {:.1} {y:.1} l 10 0 M {x:.1} {:.1} l 0 10 ", x - 5.0, y - 5.0));
        }
        let trace = polyline(points.iter().map(|(x, y)| place(*x, *y)));
        let head = polyline(points[TRACE - 20..].iter().map(|(x, y)| place(*x, *y)));
        let now = place(points[TRACE - 1].0, points[TRACE - 1].1);
        let out: Vec<f32> = (0..64).map(|i| scope[S_OUT + i].get()).collect();
        // What can be said for certain from the trace: has it been on both sides?
        let both = points.iter().any(|p| p.0 > 0.5) && points.iter().any(|p| p.0 < -0.5);
        let gate = scope[S_GATE].get() > 0.5;
        SlintExtra::Szyk(self.host.dress(scene(
            8,
            "STRANGE",
            "CHUA'S CIRCUIT \u{B7} 3 EQUATIONS",
            if both { "DOUBLE SCROLL" } else { "ONE SIDE" },
            gate,
            scope[S_LEVEL].get(),
            vec![self.host.params.dial(P_ROOT, false), self.host.params.dial(P_CHAOS, true), self.host.params.dial(P_WARP, false), self.host.params.dial(P_TAP, false)],
            [axes, trace, head, strip_wave(&out)],
            pads,
            vec![now.0, now.1, 4.0, 2.0],
            "THE VOLTAGE YOU HEAR",
            "PADS play, harder = chaos   STICK chaos / warp   L1 hold   CLICK kick   R1 menu",
        )))
    }

    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        Some(Box::new(StrangeProcessor { audio: self.host.audio(), engine: engine::Strange::new(48_000.0, self.table), table: self.table, rate: 0.0, cur: None, prev: [false; 128], sounding: None }))
    }

    fn draw(&mut self, fb: &mut FrameBuffer) {
        if self.host.menu {
            return draw_menu(fb, NAME, &self.host.params.rows(), self.host.row, BG, TITLE, DIM);
        }
        fill(fb, 0, 0, WIDTH as u32, HEIGHT as u32, BG);
        title(fb, NAME, TITLE);
        small(fb, &format!("Root {}   Chaos {}", self.host.params.text(P_ROOT), self.host.params.text(P_CHAOS)), 20, 56, DIM);
        for i in 0..TRACE {
            let (x, y) = (self.host.scope[i * 2].get(), self.host.scope[i * 2 + 1].get());
            fill(fb, 320 + (x * 90.0) as i32, 196 - (y * 220.0) as i32, 2, 2, TITLE);
        }
        small(fb, "Pads: play, harder = more chaos.  Stick: chaos / warp", 20, 328, DIM);
        small(fb, "L1: hold   Stick click: kick   R1: menu", 20, 344, DIM);
    }
}

struct StrangeProcessor {
    audio: Audio,
    engine: engine::Strange,
    table: engine::Table,
    rate: f32,
    cur: Option<u8>,
    prev: [bool; 128],
    /// The note last played: what L1 holds.
    sounding: Option<u8>,
}

impl AudioProcessor for StrangeProcessor {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        if self.rate != sample_rate {
            self.engine = engine::Strange::new(sample_rate, self.table); // plain struct, no heap
            self.rate = sample_rate;
        }
        let c = self.audio.controls((P_CHAOS, Some(0)), (P_WARP, Some(1)));
        let root = crate::song_key::pad_root(self.audio.params.get(P_ROOT) as u8);
        self.audio.key_edges(root, |_, _| {});
        // One voice from the pads and the routed notes together.
        let mut down: [bool; 128] = std::array::from_fn(|n| self.audio.held()[n] != 0);
        let mut press = 0.0f32;
        for i in 0..16 {
            if c.pads[i] > 0.02 {
                down[(root + PAD_SCALE[crate::pad_order::rank(i)]).min(127) as usize] = true;
                press = press.max(c.pads[i]);
            }
        }
        mono_step(&mut self.cur, &mut self.prev, &down);
        if self.cur.is_some() {
            self.sounding = self.cur;
        }
        let gate = self.cur.is_some() || (c.l1 && self.sounding.is_some());
        if !gate && !c.l1 {
            self.sounding = None;
        }
        let note = self.cur.or(self.sounding).unwrap_or(root);
        // A plain press is 0.7; only what is pressed beyond that adds chaos.
        let squeeze = ((press - 0.7) / 0.3).clamp(0.0, 1.0) * 0.35;
        self.engine.voice(gate, note as f32 + self.audio.transpose(), squeeze, self.audio.params.norm(P_TAP));
        self.engine.set_controls(&c);
        self.engine.render(buffer, channels);
        let scope = &self.audio.scope;
        self.engine.publish(&scope[..S_OUT]);
        capture(&scope[S_OUT..S_OUT + 64], buffer, channels, 8);
        scope[S_GATE].set(if gate { 1.0 } else { 0.0 });
        self.audio.finish(buffer, channels, S_LEVEL);
    }
}

mod engine {
    use super::super::szyk_kit::math::*;
    use super::super::szyk_kit::{Controls, RoveSynth};
    use super::TRACE;
    use crate::util::AtomicF32;

    /// The nonlinear resistor's two slopes (the textbook double-scroll values).
    const M0: f32 = -8.0 / 7.0;
    const M1: f32 = -5.0 / 7.0;
    const WARPS: usize = 5;
    const CHAOSES: usize = 9;
    /// The loop time, in the equations' own time units, at each (warp, chaos) grid point.
    pub type Table = [[f32; CHAOSES]; WARPS];

    /// Chaos and warp (0..1 each) as the circuit's two numbers. Warp is beta (the inductor); alpha runs from
    /// just above where the circuit starts to oscillate for that beta to well inside its double scroll, so
    /// Chaos covers the same journey at every Warp. The two lines were fitted to a scan of the equations.
    fn circuit(chaos: f32, warp: f32) -> (f32, f32) {
        let beta = 25.0 + 6.0 * warp;
        let (lo, hi) = (0.245 * beta + 3.55, 0.31 * beta + 6.9);
        (lo + chaos * (hi - lo), beta)
    }

    fn slope(s: [f32; 3], alpha: f32, beta: f32) -> [f32; 3] {
        let [x, y, z] = s;
        let resistor = M1 * x + 0.5 * (M0 - M1) * (fabs(x + 1.0) - fabs(x - 1.0));
        [alpha * (y - x - resistor), x - y + z, -beta * y]
    }

    /// One Runge-Kutta step of length `h`.
    fn step(s: [f32; 3], alpha: f32, beta: f32, h: f32) -> [f32; 3] {
        let add = |a: [f32; 3], b: [f32; 3], k: f32| [a[0] + b[0] * k, a[1] + b[1] * k, a[2] + b[2] * k];
        let k1 = slope(s, alpha, beta);
        let k2 = slope(add(s, k1, h * 0.5), alpha, beta);
        let k3 = slope(add(s, k2, h * 0.5), alpha, beta);
        let k4 = slope(add(s, k3, h), alpha, beta);
        [s[0] + h / 6.0 * (k1[0] + 2.0 * k2[0] + 2.0 * k3[0] + k4[0]), s[1] + h / 6.0 * (k1[1] + 2.0 * k2[1] + 2.0 * k3[1] + k4[1]), s[2] + h / 6.0 * (k1[2] + 2.0 * k2[2] + 2.0 * k3[2] + k4[2])]
    }

    /// Run the circuit at every grid point and time its loop: the mean time between upward zero crossings of y
    /// (y is centred on zero in every regime). Not for the audio thread: about 700 000 steps.
    pub fn measure() -> Table {
        let mut table = [[1.4; CHAOSES]; WARPS];
        for (w, row) in table.iter_mut().enumerate() {
            for (c, cell) in row.iter_mut().enumerate() {
                let (alpha, beta) = circuit(c as f32 / (CHAOSES - 1) as f32, w as f32 / (WARPS - 1) as f32);
                let mut s = [0.1, 0.0, 0.0];
                let (h, mut first, mut last, mut loops) = (0.02, 0.0, 0.0, 0);
                for i in 0..16_000 {
                    let before = s[1];
                    s = step(s, alpha, beta, h);
                    if i > 6_000 && before < 0.0 && s[1] >= 0.0 {
                        if loops == 0 {
                            first = i as f32 * h;
                        }
                        last = i as f32 * h;
                        loops += 1;
                    }
                }
                if loops > 3 && s.iter().all(|v| v.is_finite()) {
                    *cell = (last - first) / (loops - 1) as f32;
                }
            }
        }
        table
    }

    pub struct Strange {
        sr: f32,
        table: Table,
        s: [f32; 3],
        chaos: f32,
        warp: f32,
        squeeze: f32,
        tap: f32,
        pitch: f32,
        gate: bool,
        env: f32,
        /// A slow follower of the output's mean, taken off it: one scroll sits well away from zero.
        mean: f32,
        trace: [(f32, f32); TRACE],
        at: usize,
        since: usize,
    }

    impl Strange {
        pub fn new(sr: f32, table: Table) -> Self {
            Self { sr, table, s: [0.1, 0.0, 0.0], chaos: 0.3, warp: 0.5, squeeze: 0.0, tap: 0.4, pitch: 45.0, gate: false, env: 0.0, mean: 0.0, trace: [(0.0, 0.0); TRACE], at: 0, since: 0 }
        }

        pub fn voice(&mut self, gate: bool, pitch: f32, squeeze: f32, tap: f32) {
            self.gate = gate;
            self.pitch = pitch;
            self.squeeze = squeeze;
            self.tap = tap;
        }

        /// The trace, oldest state first, as x, y pairs.
        pub fn publish(&self, out: &[AtomicF32]) {
            for i in 0..TRACE {
                let (x, y) = self.trace[(self.at + i) % TRACE];
                out[i * 2].set(x);
                out[i * 2 + 1].set(y);
            }
        }

        /// The measured loop time at this chaos and warp (between the grid's points, a straight blend).
        fn loop_time(&self, chaos: f32, warp: f32) -> f32 {
            let (c, w) = (chaos * (CHAOSES - 1) as f32, warp * (WARPS - 1) as f32);
            let (ci, wi) = ((c as usize).min(CHAOSES - 2), (w as usize).min(WARPS - 2));
            let (cf, wf) = (c - ci as f32, w - wi as f32);
            let row = |r: usize| self.table[r][ci] * (1.0 - cf) + self.table[r][ci + 1] * cf;
            row(wi) * (1.0 - wf) + row(wi + 1) * wf
        }
    }

    impl RoveSynth for Strange {
        fn note_on(&mut self, _note: u8, _vel: f32) {}
        fn note_off(&mut self, _note: u8) {}

        fn set_controls(&mut self, c: &Controls) {
            self.chaos = 0.5 + 0.5 * c.joy_x;
            self.warp = 0.5 + 0.5 * c.joy_y;
            if c.r1 {
                // The equations are the same upside down, so the mirror state is as valid as this one.
                self.s = [-self.s[0], -self.s[1], -self.s[2]];
            }
        }

        fn render(&mut self, out: &mut [f32], channels: usize) {
            let channels = channels.max(1);
            let chaos = clamp(self.chaos + self.squeeze, 0.0, 1.0);
            let (alpha, beta) = circuit(chaos, self.warp);
            let f = mtof(self.pitch);
            // Equation time per sample, so that one loop takes one period of the note. Capped where the steps
            // would get too coarse to trust (about 6 kHz at 48 kHz).
            let dt = (f * self.loop_time(chaos, self.warp) / self.sr).min(0.36);
            let steps = ((dt / 0.045) as usize + 1).min(8);
            let h = dt / steps as f32;
            // About 30 trace points to a loop, so the picture holds about eight loops at any pitch.
            let stride = ((self.sr / f / 30.0) as usize).max(1);
            for frame in out.chunks_mut(channels) {
                for _ in 0..steps {
                    self.s = step(self.s, alpha, beta, h);
                }
                if !(self.s.iter().all(|v| v.is_finite()) && fabs(self.s[0]) < 12.0) {
                    self.s = [0.1, 0.0, 0.0]; // it left the attractor (it can, at the far corner): start it again
                }
                self.since += 1;
                if self.since >= stride {
                    self.since = 0;
                    self.trace[self.at] = (self.s[0], self.s[1]);
                    self.at = (self.at + 1) % TRACE;
                }
                self.env += ((if self.gate { 1.0 } else { 0.0 }) - self.env) * if self.gate { 0.006 } else { 0.0003 };
                // y is the smooth voltage, x the jagged one that jumps between the scrolls.
                let raw = self.s[1] * 2.4 * (1.0 - self.tap) + self.s[0] * 0.4 * self.tap;
                self.mean += (raw - self.mean) * 0.0012;
                let s = sat((raw - self.mean) * self.env);
                for o in frame.iter_mut() {
                    *o = s;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn new_app() -> StrangeApp {
        StrangeApp::new(Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()))
    }

    fn run(p: &mut Box<dyn AudioProcessor>, blocks: usize) -> Vec<f32> {
        let mut buffer = vec![0.0f32; 4096];
        for _ in 0..blocks {
            p.process(&mut buffer, 1, 48_000.0);
        }
        buffer
    }

    fn peak(b: &[f32]) -> f32 {
        b.iter().fold(0.0, |m, s| m.max(s.abs()))
    }

    fn note(n: u8) -> crate::app::MidiKeys {
        let mut k = crate::app::MidiKeys::default();
        k.0[n as usize] = 100;
        k
    }

    /// The loop rate of a block, from upward zero crossings.
    fn hz(b: &[f32]) -> f32 {
        b.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count() as f32 * 48_000.0 / b.len() as f32
    }

    #[test]
    fn a_pad_plays_it_and_letting_go_ends_it() {
        let mut app = new_app();
        let mut p = app.audio_processor().unwrap();
        assert_eq!(peak(&run(&mut p, 4)), 0.0, "nothing held: silent (the circuit runs on underneath)");
        app.tick(&Input { grid: std::array::from_fn(|i| i == 0), ..Default::default() });
        let on = run(&mut p, 6);
        assert!(peak(&on) > 0.1 && on.iter().all(|s| s.is_finite() && s.abs() <= 1.0), "{}", peak(&on));
        app.tick(&Input::default());
        assert!(peak(&run(&mut p, 12)) < 0.001);
    }

    #[test]
    fn in_the_periodic_regime_it_is_in_tune_across_the_keyboard() {
        for warp in [0.0, 50.0, 100.0] {
            for n in [33u8, 45, 57, 69, 81] {
                let mut app = new_app();
                app.host.params.set(P_CHAOS, 10.0);
                app.host.params.set(P_WARP, warp);
                app.host.params.set(P_TAP, 0.0);
                let mut p = app.audio_processor().unwrap();
                app.tick(&Input { midi_keys: note(n), ..Default::default() });
                run(&mut p, 6);
                let mut b = Vec::new();
                for _ in 0..6 {
                    b.extend(run(&mut p, 1));
                }
                let want = 440.0 * 2f32.powf((n as f32 - 69.0) / 12.0);
                let cents = 1200.0 * (hz(&b) / want).log2();
                assert!(cents.abs() < 35.0, "note {n} warp {warp}: {cents:.0} cents off ({} Hz for {want})", hz(&b));
            }
        }
    }

    #[test]
    fn chaos_takes_it_from_one_side_to_the_double_scroll() {
        let sides = |chaos: f32| {
            let mut app = new_app();
            app.host.params.set(P_CHAOS, chaos);
            let mut p = app.audio_processor().unwrap();
            app.tick(&Input { midi_keys: note(45), ..Default::default() });
            let (mut left, mut right) = (false, false);
            for _ in 0..40 {
                run(&mut p, 1);
                for i in 0..TRACE {
                    left |= app.host.scope[i * 2].get() < -0.5;
                    right |= app.host.scope[i * 2].get() > 0.5;
                }
            }
            left && right
        };
        assert!(!sides(10.0), "low chaos: a loop round one resting point");
        assert!(sides(100.0), "full chaos: it visits both");
    }

    #[test]
    fn chaos_makes_the_loop_irregular() {
        // The spread of the loop lengths: nearly none for the tone, a lot in the double scroll.
        let jitter = |chaos: f32| {
            let mut app = new_app();
            app.host.params.set(P_CHAOS, chaos);
            app.host.params.set(P_TAP, 0.0);
            let mut p = app.audio_processor().unwrap();
            app.tick(&Input { midi_keys: note(45), ..Default::default() });
            run(&mut p, 6);
            let mut b = Vec::new();
            for _ in 0..12 {
                b.extend(run(&mut p, 1));
            }
            let ups: Vec<usize> = b.windows(2).enumerate().filter(|(_, w)| w[0] < 0.0 && w[1] >= 0.0).map(|(i, _)| i).collect();
            let gaps: Vec<f32> = ups.windows(2).map(|w| (w[1] - w[0]) as f32).collect();
            let mean = gaps.iter().sum::<f32>() / gaps.len() as f32;
            (gaps.iter().map(|g| (g - mean).powi(2)).sum::<f32>() / gaps.len() as f32).sqrt() / mean
        };
        assert!(jitter(10.0) < 0.01, "the tone's loops are all the same length: {}", jitter(10.0));
        assert!(jitter(100.0) > 0.05, "in chaos they are not: {}", jitter(100.0));
    }

    #[test]
    fn l1_holds_the_note_and_a_click_kicks_it_to_the_mirror_state() {
        let mut app = new_app();
        let mut p = app.audio_processor().unwrap();
        app.tick(&Input { grid: std::array::from_fn(|i| i == 4), shoulders: [true, false], ..Default::default() });
        run(&mut p, 4);
        app.tick(&Input { shoulders: [true, false], ..Default::default() });
        assert!(peak(&run(&mut p, 12)) > 0.1, "held by L1 after the pad is let go");
        let before = app.host.scope[(TRACE - 1) * 2].get();
        app.tick(&Input { shoulders: [true, false], stick_click: true, ..Default::default() });
        run(&mut p, 1);
        assert!(before * app.host.scope[(TRACE - 1) * 2].get() < 0.0, "the kick moved it to the other side");
        app.tick(&Input::default());
        assert!(peak(&run(&mut p, 12)) < 0.001, "L1 let go: the note ends");
    }

    #[test]
    fn every_corner_of_the_settings_stays_finite_and_keeps_oscillating() {
        let table = engine::measure();
        for chaos in [0.0, 0.25, 0.5, 0.75, 1.0] {
            for warp in [0.0, 0.5, 1.0] {
                for pitch in [24.0, 60.0, 108.0] {
                    let mut e = engine::Strange::new(48_000.0, table);
                    e.voice(true, pitch, 0.0, 0.5);
                    e.set_controls(&super::super::szyk_kit::Controls { joy_x: chaos * 2.0 - 1.0, joy_y: warp * 2.0 - 1.0, ..Default::default() });
                    let mut out = vec![0.0f32; 48_000];
                    e.render(&mut out, 1);
                    assert!(out.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
                    assert!(peak(&out[24_000..]) > 0.05, "chaos {chaos} warp {warp} pitch {pitch} went quiet: {}", peak(&out[24_000..]));
                }
            }
        }
    }

    #[test]
    fn the_menu_and_the_panel_work() {
        let mut app = new_app();
        let SlintExtra::Szyk(x) = app.slint_extra() else { panic!("the panel") };
        assert_eq!((x.kind, x.dials.len(), x.paths.len()), (8, 4, 4));
        app.tick(&Input { shoulder_press: [false, true], ..Default::default() });
        assert!(app.host.menu && matches!(app.slint_extra(), SlintExtra::None));
    }
}

// `ctx` by that exact name: build.rs finds an app by this signature's text.
pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    Box::new(StrangeApp::new(ctx.get(), ctx.get(), ctx.get()))
}
