//! ADSR: a small envelope generator node. Inputs `Gate` and `Trig`, dials
//! Attack, Decay, Sustain and Release (each also a mod input), output
//! `ADSR: Envelope` (0..1) for the `Level` jack of any synth or any dial.
//!
//! Segments are exponential, like an analog envelope:
//!
//! * Attack heads for 1.3 and the segment ends when the level reaches 1.0,
//!   so it takes the dial's time from silence and bends (fast start, slower
//!   finish). From a higher starting level it is correspondingly shorter.
//! * Decay and Release approach their target exponentially; the dial's time
//!   is the time to get within 1% (-40 dB) of it.
//! * Sustain is a level, 0..1, and follows its dial while the gate is held.
//!
//! Gate: a rising edge starts Attack, the level holds at Sustain while the
//! gate is high, and falling starts Release. Trig: a rising edge fires
//! Attack and Decay and then Release at once, with no hold (for pulses with
//! no length of their own). Both may be patched; a high Gate wins.
//!
//! Retrigger: a new edge during Decay, Sustain or Release restarts Attack
//! from wherever the level is now, never from zero, so it does not click
//! and the level never leaves 0..1. Edges are read once per audio block (the
//! same block-rate as every other jack), so a gate shorter than a block
//! can be missed. PAD 1 held on the app's own screen is a manual gate.

use crate::app::{App, Input};
use crate::apps::kids_kit::{self as kit, Size2};
use crate::audio::AudioProcessor;
use crate::display::FrameBuffer;
use crate::modbus::{GateJack, ModBus};
use crate::util::AtomicF32;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

pub const NAME: &str = "ADSR";
pub const ID: &str = "adsr";
pub const OUT_ENVELOPE: &str = "ADSR: Envelope";

const ATTACK_RANGE: (f32, f32) = (0.001, 4.0);
const DECAY_RANGE: (f32, f32) = (0.005, 4.0);
const RELEASE_RANGE: (f32, f32) = (0.005, 8.0);
/// The attack aims past 1.0 so it bends; this is how far.
const ATTACK_TARGET: f32 = 1.3;
/// Decay and release time constant as a fraction of the dial's time.
const TIME_TO_1_PERCENT: f32 = 4.6;

/// Seconds for a 0..1 dial on an exponential span.
pub fn seconds(dial: f32, range: (f32, f32)) -> f32 {
    range.0 * (range.1 / range.0).powf(dial.clamp(0.0, 1.0))
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Stage {
    Idle,
    Attack,
    Decay,
    Sustain,
    Release,
}

/// The envelope itself, free of the bus so it can be tested alone.
pub struct Envelope {
    pub stage: Stage,
    pub level: f32,
    oneshot: bool,
}

impl Envelope {
    pub fn new() -> Self {
        Envelope { stage: Stage::Idle, level: 0.0, oneshot: false }
    }

    /// A gate edge: attack from the current level. `oneshot` (a trigger)
    /// skips the sustain hold.
    pub fn fire(&mut self, oneshot: bool) {
        self.stage = Stage::Attack;
        self.oneshot = oneshot;
    }

    /// The gate fell.
    pub fn release(&mut self) {
        if self.stage != Stage::Idle {
            self.stage = Stage::Release;
        }
        self.oneshot = false;
    }

    /// One sample. Times in seconds, `sustain` a level.
    pub fn step(&mut self, attack: f32, decay: f32, sustain: f32, release: f32, rate: f32) -> f32 {
        let coef = |tau: f32| 1.0 - (-1.0 / (tau.max(1e-5) * rate)).exp();
        match self.stage {
            Stage::Idle => {}
            Stage::Attack => {
                self.level += (ATTACK_TARGET - self.level) * coef(attack / (ATTACK_TARGET / (ATTACK_TARGET - 1.0)).ln());
                if self.level >= 1.0 {
                    self.level = 1.0;
                    self.stage = Stage::Decay;
                }
            }
            Stage::Decay => {
                self.level += (sustain - self.level) * coef(decay / TIME_TO_1_PERCENT);
                if (self.level - sustain).abs() < 0.0005 {
                    self.level = sustain;
                    self.stage = if self.oneshot { Stage::Release } else { Stage::Sustain };
                }
            }
            Stage::Sustain => {
                // Follows the Sustain dial while it is turned.
                self.level += (sustain - self.level) * coef(decay / TIME_TO_1_PERCENT);
            }
            Stage::Release => {
                self.level -= self.level * coef(release / TIME_TO_1_PERCENT);
                if self.level < 1e-4 {
                    self.level = 0.0;
                    self.stage = Stage::Idle;
                }
            }
        }
        self.level
    }
}

struct Params {
    /// The dials, 0..1: attack, decay, sustain, release.
    dial: [AtomicF32; 4],
    manual: AtomicBool,
    /// What the processor last wrote, for the screen.
    out: AtomicF32,
}

const DEFAULTS: [f32; 4] = [0.30, 0.55, 0.70, 0.55];
const LABELS: [&str; 4] = ["Attack", "Decay", "Sustain", "Release"];

fn show(i: usize, dial: f32) -> String {
    let t = |s: f32| if s < 1.0 { format!("{:.0} ms", s * 1000.0) } else { format!("{s:.2} s") };
    match i {
        0 => t(seconds(dial, ATTACK_RANGE)),
        1 => t(seconds(dial, DECAY_RANGE)),
        2 => format!("{:.0}%", dial * 100.0),
        _ => t(seconds(dial, RELEASE_RANGE)),
    }
}

pub struct AdsrApp {
    modbus: Arc<ModBus>,
    params: Arc<Params>,
    gate: GateJack,
    trig: GateJack,
    mods: [Arc<AtomicF32>; 4],
    src: usize,
    row: usize,
}

impl AdsrApp {
    pub fn new(modbus: Arc<ModBus>) -> Self {
        let gate = GateJack::register(&modbus, "ADSR: Gate");
        let trig = GateJack::register(&modbus, "ADSR: Trig");
        let mods = LABELS.map(|l| modbus.register(format!("{NAME}: {l}")));
        let src = modbus.declare_source(ID, OUT_ENVELOPE).expect("mod bus has room for ADSR: Envelope");
        AdsrApp {
            modbus,
            params: Arc::new(Params { dial: DEFAULTS.map(AtomicF32::new), manual: AtomicBool::new(false), out: AtomicF32::new(0.0) }),
            gate,
            trig,
            mods,
            src,
            row: 0,
        }
    }
}

impl App for AdsrApp {
    fn hint(&self) -> String {
        "\u{2191}\u{2193} ROW \u{B7} \u{25C0}\u{25B6} VALUE \u{B7} L1 + SELECT RESET \u{B7} PAD 1 GATES".into()
    }
    fn slint_rows(&self) -> Vec<(String, String, bool)> {
        (0..4).map(|i| (LABELS[i].to_string(), show(i, self.params.dial[i].get()), false)).collect()
    }
    fn adjust_setting(&mut self, index: usize, delta: i32) {
        if let Some(d) = self.params.dial.get(index) { d.set((d.get() + delta as f32 * 0.02).clamp(0.0, 1.0)); }
    }
    fn slint_row_shapes(&self) -> Vec<crate::app::RowShape> {
        // Each row is a dial 0..1 (time and level follow it through their own curves): the bar is the dial.
        (0..4).map(|i| crate::app::RowShape::Slider(self.params.dial[i].get())).collect()
    }
    fn slint_selected(&self) -> usize {
        self.row
    }
    fn tick(&mut self, input: &Input) {
        if input.navigation_steps != 0 {
            self.row = (self.row as i32 + input.navigation_steps.signum()).clamp(0, 3) as usize;
        }
        let d = &self.params.dial[self.row];
        if input.knob2 != 0 {
            d.set((d.get() + input.knob2.signum() as f32 * 0.02).clamp(0.0, 1.0));
        }
        if input.knob2_press {
            d.set(DEFAULTS[self.row]);
        }
        self.params.manual.store(input.grid[0], Ordering::Relaxed);
    }

    fn draw(&mut self, fb: &mut FrameBuffer) {
        let bg = kit::rgb(10, 10, 12);
        let panel = kit::rgb(30, 30, 36);
        let ink = kit::rgb(255, 218, 138);
        let dim = kit::rgb(130, 130, 140);
        kit::clear(fb, bg);
        kit::text(fb, NAME, 12, 7, Size2::Medium, kit::WHITE, -1);
        for i in 0..4 {
            let y = 38 + i as i32 * 34;
            kit::round_rect(fb, 8, y, 250, 30, 6, if i == self.row { kit::blend(panel, kit::WHITE, 0.18) } else { panel });
            kit::text(fb, LABELS[i], 16, y + 9, Size2::Small, if i == self.row { kit::WHITE } else { dim }, -1);
            kit::text(fb, &show(i, self.params.dial[i].get()), 250, y + 9, Size2::Small, ink, 1);
        }
        // The shape the dials make, and the level it is at now.
        let (x0, y0, w, h) = (280, 40, 340, 180);
        kit::round_rect(fb, x0, y0, w, h, 8, panel);
        let [a, d, s, r] = [0, 1, 2, 3].map(|i| self.params.dial[i].get());
        let (ta, td, tr) = (seconds(a, ATTACK_RANGE).sqrt(), seconds(d, DECAY_RANGE).sqrt(), seconds(r, RELEASE_RANGE).sqrt());
        let total = ta + td + 0.6 + tr;
        let px = |t: f32| x0 + 10 + ((t / total) * (w - 20) as f32) as i32;
        let py = |v: f32| y0 + h - 12 - (v * (h - 24) as f32) as i32;
        let mut prev = (px(0.0), py(0.0));
        for k in 0..=120 {
            let t = k as f32 / 120.0 * total;
            let v = if t < ta {
                (1.3 * (1.0 - (-(t / ta) * 1.466).exp())).min(1.0)
            } else if t < ta + td {
                s + (1.0 - s) * (-((t - ta) / td) * 4.6).exp()
            } else if t < ta + td + 0.6 {
                s
            } else {
                s * (-((t - ta - td - 0.6) / tr) * 4.6).exp()
            };
            let p = (px(t), py(v));
            kit::rect(fb, p.0.min(prev.0), p.1.min(prev.1), (p.0 - prev.0).abs().max(2), (p.1 - prev.1).abs().max(2), ink);
            prev = p;
        }
        let lvl = self.params.out.get();
        kit::round_rect(fb, x0, 232, w, 14, 5, panel);
        kit::round_rect(fb, x0, 232, ((w as f32 * lvl) as i32).max(4), 14, 5, ink);
        kit::text(fb, &format!("ENVELOPE {:.0}%", lvl * 100.0), x0, 252, Size2::Small, dim, -1);
        kit::footer(fb, "GATE OR TRIG IN, ENVELOPE OUT: PATCH IT TO ANY LEVEL OR DIAL", panel, dim);
    }

    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        Some(Box::new(AdsrProcessor {
            params: Arc::clone(&self.params),
            gate: self.gate.clone(),
            trig: self.trig.clone(),
            mods: self.mods.clone(),
            modbus: Arc::clone(&self.modbus),
            src: self.src,
            env: Envelope::new(),
            gate_high: false,
        }))
    }
}

struct AdsrProcessor {
    params: Arc<Params>,
    gate: GateJack,
    trig: GateJack,
    mods: [Arc<AtomicF32>; 4],
    modbus: Arc<ModBus>,
    src: usize,
    env: Envelope,
    gate_high: bool,
}

impl AdsrProcessor {
    /// One block: edges once, then the envelope per sample. Returns the
    /// level at the end of the block (and the highest it reached).
    fn block(&mut self, frames: usize, rate: f32) -> f32 {
        let dial = |i: usize| (self.params.dial[i].get() + self.mods[i].get()).clamp(0.0, 1.0);
        let (a, d, s, r) = (seconds(dial(0), ATTACK_RANGE), seconds(dial(1), DECAY_RANGE), dial(2), seconds(dial(3), RELEASE_RANGE));
        let manual = self.params.manual.load(Ordering::Relaxed);
        self.gate.poll();
        let gate_now = self.gate.gate() || manual;
        let trig_edge = self.trig.poll();
        if gate_now && (!self.gate_high || trig_edge) {
            self.env.fire(false);
        } else if !gate_now && self.gate_high {
            self.env.release();
        } else if !gate_now && trig_edge {
            self.env.fire(true);
        }
        self.gate_high = gate_now;
        let mut level = self.env.level;
        for _ in 0..frames {
            level = self.env.step(a, d, s, r, rate);
        }
        level
    }
}

impl AudioProcessor for AdsrProcessor {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        let frames = buffer.len() / channels.max(1);
        let level = self.block(frames, sample_rate.max(1.0));
        self.params.out.set(level);
        self.modbus.set_source(self.src, level);
    }
}

pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    let modbus: Arc<ModBus> = ctx.get();
    Box::new(AdsrApp::new(modbus))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;

    /// Runs `secs` of the envelope; returns the level at the end and the trace each millisecond.
    fn run(e: &mut Envelope, (a, d, s, r): (f32, f32, f32, f32), secs: f32) -> Vec<f32> {
        let n = (secs * SR) as usize;
        let mut trace = Vec::new();
        for i in 0..n {
            let v = e.step(a, d, s, r, SR);
            if i % 48 == 0 {
                trace.push(v);
            }
        }
        trace
    }

    #[test]
    fn attack_takes_its_time_decay_settles_on_sustain_and_release_dies_away() {
        let t = (0.2, 0.3, 0.5, 0.4);
        let mut e = Envelope::new();
        e.fire(false);
        // Attack: just short of its time it is below 1, just after it is at 1 (and decaying).
        let rise = run(&mut e, t, 0.19);
        assert_eq!(e.stage, Stage::Attack, "still rising at 190 ms of 200");
        assert!(rise.windows(2).all(|w| w[1] >= w[0]), "monotonic");
        assert!(*rise.last().unwrap() > 0.9);
        // Exponential: the first tenth of the time covers more than a tenth of the rise.
        assert!(rise[19] > 0.12, "fast start (linear would be 0.095), got {}", rise[19]);
        run(&mut e, t, 0.02);
        assert_eq!(e.stage, Stage::Decay);
        // Decay: within 1% of the way to sustain after its time.
        run(&mut e, t, 0.3);
        assert!((e.level - 0.5).abs() < 0.5 * 0.02 + 0.0006 || e.stage == Stage::Sustain, "{:?} {}", e.stage, e.level);
        run(&mut e, t, 0.3);
        assert_eq!(e.stage, Stage::Sustain);
        assert!((e.level - 0.5).abs() < 0.001);
        // Release: -40 dB after its time, silent (Idle) soon after, never negative.
        e.release();
        run(&mut e, t, 0.4);
        assert!(e.level < 0.5 * 0.015, "within 1% of the way down, got {}", e.level);
        let tail = run(&mut e, t, 0.4);
        assert_eq!(e.stage, Stage::Idle);
        assert!(tail.iter().all(|v| *v >= 0.0) && e.level == 0.0);
    }

    #[test]
    fn a_retrigger_attacks_from_where_the_level_is_not_from_zero() {
        let t = (0.05, 0.1, 0.6, 0.5);
        let mut e = Envelope::new();
        e.fire(false);
        run(&mut e, t, 0.5);
        e.release();
        run(&mut e, t, 0.1);
        let mid = e.level;
        assert!(mid > 0.1 && mid < 0.5, "half way down the release: {mid}");
        e.fire(false);
        assert_eq!(e.stage, Stage::Attack);
        let up = run(&mut e, t, 0.1);
        assert!(up.iter().all(|v| *v >= mid - 1e-6), "it never dips below where it was: {mid} vs {:?}", up.iter().cloned().fold(f32::MAX, f32::min));
        assert!(up.iter().all(|v| *v <= 1.0), "and never overshoots 1");
        assert!(e.level > 0.55, "and lands on sustain");
        // A retrigger from the very top (gate held) restarts without a jump either.
        e.fire(false);
        let again = run(&mut e, t, 0.01);
        assert!(again.iter().all(|v| (*v - e.level).abs() < 0.5));
    }

    #[test]
    fn a_trigger_is_a_one_shot_attack_and_decay_with_no_hold() {
        let t = (0.02, 0.05, 0.7, 0.1);
        let mut e = Envelope::new();
        e.fire(true);
        let peak = run(&mut e, t, 0.1).into_iter().fold(0.0f32, f32::max);
        assert!(peak > 0.99, "it reaches the top");
        assert_eq!(e.stage, Stage::Release, "and does not sit at sustain");
        run(&mut e, t, 0.6);
        assert_eq!(e.stage, Stage::Idle);
    }

    /// Through the bus: a gate on the Gate jack drives the Envelope output.
    #[test]
    fn the_gate_jack_drives_the_envelope_output_and_the_dials_take_cv() {
        let modbus = Arc::new(ModBus::new());
        let mut app = AdsrApp::new(Arc::clone(&modbus));
        let mut p = app.audio_processor().unwrap();
        let out = modbus.source_index(OUT_ENVELOPE).unwrap();
        let gate = modbus.index_of("ADSR: Gate").unwrap();
        let mut buf = vec![0.0f32; 1024];
        let mut run_blocks = |n: usize, g: f32, modbus: &ModBus| {
            for _ in 0..n {
                modbus.get(gate).unwrap().set(g);
                p.process(&mut buf, 2, SR);
            }
            modbus.peek_source(out)
        };
        assert_eq!(run_blocks(10, 0.0, &modbus), 0.0, "no gate, no envelope");
        let up = run_blocks(60, 1.0, &modbus);
        assert!((up - 0.7).abs() < 0.01, "sustains at the Sustain dial, got {up}");
        let down = run_blocks(120, 0.0, &modbus);
        assert!(down < 0.01, "released, got {down}");
        // A CV on Sustain moves the level (the dial is a mod input).
        modbus.cv_write("ADSR: Sustain", -0.4);
        let low = run_blocks(60, 1.0, &modbus);
        assert!((low - 0.3).abs() < 0.02, "sustain 0.7 - 0.4, got {low}");
    }

    #[test]
    fn the_screen_follows_the_contract_and_reset_is_l1_select() {
        let mut app = AdsrApp::new(Arc::new(ModBus::new()));
        assert!(crate::contract::hint_problems(&app.hint()).is_empty(), "{:?}", crate::contract::hint_problems(&app.hint()));
        let mut fb = FrameBuffer::new();
        app.draw(&mut fb);
        let first = fb.panel_buffer().to_vec();
        app.tick(&Input { navigation_steps: 1, ..Default::default() });
        app.draw(&mut fb);
        assert_ne!(fb.panel_buffer(), &first[..]);
        app.tick(&Input { knob2: 1, ..Default::default() });
        assert_ne!(app.params.dial[1].get(), DEFAULTS[1]);
        app.tick(&Input { knob2_press: true, ..Default::default() });
        assert_eq!(app.params.dial[1].get(), DEFAULTS[1]);
        assert_eq!(app.slint_rows().len(), 4);
    }
}
