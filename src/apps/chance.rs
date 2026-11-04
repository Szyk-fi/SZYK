//! Chance: a probabilistic clock splitter. Two independent splitters; each takes a clock or gate and sends every
//! pulse to output A or output B by chance. Original design (not a port of any hardware firmware); it stands in
//! for the "Branches" of the Rove patch book (docs/PATCH_BOOK.md).
//!
//! Per splitter:
//!
//! * `Prob`: the dial, 0..1 (also a mod input, added to the dial).
//! * `Direct` mode: every rising edge goes to A with probability `Prob`, otherwise to B (100% = all to A,
//!   0% = all to B, 50% = a coin toss).
//! * `Toggle` mode: A and B take turns, and every rising edge SWITCHES sides with probability `Prob`
//!   (0% never switches, 100% alternates every pulse).
//!
//! The chosen output follows the input gate (high while the clock is high), so a long gate stays a long gate and a
//! short trigger stays a trigger. Edges are read once per audio block, like every other jack, so a pulse shorter than
//! a block can be missed. Outputs: `Chance: A 1`, `B 1`, `A 2`, `B 2` (0 or 1).
//!
//! Audio thread: atomics and a few locals only. The random numbers come from a small xorshift generator held by the
//! processor; nothing is allocated or locked in `process`.

use crate::app::{App, Input, RowShape};
use crate::apps::kids_kit::{self as kit, Size2};
use crate::audio::AudioProcessor;
use crate::display::FrameBuffer;
use crate::modbus::{GateJack, ModBus};
use crate::util::AtomicF32;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

pub const NAME: &str = "Chance";
pub const ID: &str = "chance";
pub const OUTS: [&str; 4] = ["Chance: A 1", "Chance: B 1", "Chance: A 2", "Chance: B 2"];
const DEFAULT_PROB: f32 = 0.5;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Dest {
    A,
    B,
}

/// One splitter's decision, free of the bus so it can be tested alone.
pub struct Splitter {
    pub dest: Dest,
    state: u64,
}

impl Splitter {
    pub fn new(seed: u64) -> Self {
        Splitter { dest: Dest::A, state: seed.max(1) }
    }
    /// 0..1 from xorshift64*.
    fn next(&mut self) -> f32 {
        let mut x = self.state;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.state = x;
        ((x.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 40) as f32) / (1u64 << 24) as f32
    }
    /// A rising edge: where does this pulse go?
    pub fn edge(&mut self, prob: f32, toggle: bool) -> Dest {
        let r = self.next();
        if toggle {
            if r < prob {
                self.dest = if self.dest == Dest::A { Dest::B } else { Dest::A };
            }
        } else {
            self.dest = if r < prob { Dest::A } else { Dest::B };
        }
        self.dest
    }
}

struct Params {
    prob: [AtomicF32; 2],
    toggle: [AtomicBool; 2],
    /// What the processor last wrote (A1, B1, A2, B2), for the screen.
    out: [AtomicF32; 4],
}

fn show_prob(p: f32, toggle: bool) -> String {
    if toggle { format!("{:.0}% switch", p * 100.0) } else { format!("{:.0}% to A", p * 100.0) }
}

pub struct ChanceApp {
    modbus: Arc<ModBus>,
    params: Arc<Params>,
    clocks: [GateJack; 2],
    mods: [Arc<AtomicF32>; 2],
    src: [usize; 4],
    row: usize,
}

impl ChanceApp {
    pub fn new(modbus: Arc<ModBus>) -> Self {
        let clocks = [GateJack::register(&modbus, "Chance: Clock 1"), GateJack::register(&modbus, "Chance: Clock 2")];
        let mods = [modbus.register("Chance: Prob 1"), modbus.register("Chance: Prob 2")];
        let src = OUTS.map(|n| modbus.declare_source(ID, n).expect("mod bus has room for Chance"));
        ChanceApp {
            modbus,
            params: Arc::new(Params {
                prob: [AtomicF32::new(DEFAULT_PROB), AtomicF32::new(DEFAULT_PROB)],
                toggle: [AtomicBool::new(false), AtomicBool::new(false)],
                out: std::array::from_fn(|_| AtomicF32::new(0.0)),
            }),
            clocks,
            mods,
            src,
            row: 0,
        }
    }
    fn labels(&self) -> [&'static str; 4] {
        ["Probability 1", "Mode 1", "Probability 2", "Mode 2"]
    }
    fn value(&self, row: usize) -> String {
        let ch = row / 2;
        let toggle = self.params.toggle[ch].load(Ordering::Relaxed);
        if row % 2 == 0 { show_prob(self.params.prob[ch].get(), toggle) } else { (if toggle { "Toggle" } else { "Direct" }).into() }
    }
    fn nudge(&mut self, row: usize, d: i32) {
        let ch = row / 2;
        if row % 2 == 0 {
            let p = &self.params.prob[ch];
            p.set((p.get() + d as f32 * 0.02).clamp(0.0, 1.0));
        } else {
            self.params.toggle[ch].store(d > 0, Ordering::Relaxed);
        }
    }
}

impl App for ChanceApp {
    fn hint(&self) -> String {
        "\u{2191}\u{2193} ROW \u{B7} \u{25C0}\u{25B6} VALUE \u{B7} L1 + SELECT RESET".into()
    }
    fn slint_rows(&self) -> Vec<(String, String, bool)> {
        (0..4).map(|i| (self.labels()[i].to_string(), self.value(i), false)).collect()
    }
    fn adjust_setting(&mut self, index: usize, delta: i32) {
        if index < 4 { self.nudge(index, delta); }
    }
    fn slint_row_shapes(&self) -> Vec<RowShape> {
        (0..4).map(|i| if i % 2 == 0 { RowShape::Slider(self.params.prob[i / 2].get()) } else { RowShape::choice(self.params.toggle[i / 2].load(Ordering::Relaxed) as usize, 2) }).collect()
    }
    fn slint_selected(&self) -> usize {
        self.row
    }
    fn instance_params(&self) -> Vec<crate::app::Param> {
        (0..4)
            .map(|i| crate::app::Param {
                label: self.labels()[i].into(),
                value: self.value(i),
                norm: Some(if i % 2 == 0 { self.params.prob[i / 2].get() } else { self.params.toggle[i / 2].load(Ordering::Relaxed) as u8 as f32 }),
            })
            .collect()
    }
    fn restore_params(&mut self, saved: &[crate::app::Param]) {
        for p in saved {
            let Some(i) = self.labels().iter().position(|l| *l == p.label) else { continue };
            let Some(n) = p.norm.filter(|n| n.is_finite()) else { continue };
            if i % 2 == 0 { self.params.prob[i / 2].set(n.clamp(0.0, 1.0)) } else { self.params.toggle[i / 2].store(n >= 0.5, Ordering::Relaxed) }
        }
    }
    fn tick(&mut self, input: &Input) {
        if input.navigation_steps != 0 {
            self.row = (self.row as i32 + input.navigation_steps.signum()).clamp(0, 3) as usize;
        }
        if input.knob2 != 0 {
            self.nudge(self.row, input.knob2.signum());
        }
        if input.knob2_press {
            let ch = self.row / 2;
            self.params.prob[ch].set(DEFAULT_PROB);
            self.params.toggle[ch].store(false, Ordering::Relaxed);
        }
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
            kit::round_rect(fb, 8, y, 300, 30, 6, if i == self.row { kit::blend(panel, kit::WHITE, 0.18) } else { panel });
            kit::text(fb, self.labels()[i], 16, y + 9, Size2::Small, if i == self.row { kit::WHITE } else { dim }, -1);
            kit::text(fb, &self.value(i), 300, y + 9, Size2::Small, ink, 1);
        }
        for (k, name) in ["A 1", "B 1", "A 2", "B 2"].iter().enumerate() {
            let (x, y) = (340 + (k as i32 % 2) * 130, 50 + (k as i32 / 2) * 70);
            let on = self.params.out[k].get() > 0.5;
            kit::round_rect(fb, x, y, 110, 54, 8, if on { ink } else { panel });
            kit::text(fb, name, x + 55, y + 20, Size2::Medium, if on { bg } else { dim }, 0);
        }
        kit::footer(fb, "CLOCK IN, CHANCE PICKS A OR B: PATCH THE OUTPUTS TO ANY TRIG", panel, dim);
    }
    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        Some(Box::new(ChanceProcessor {
            params: Arc::clone(&self.params),
            clocks: self.clocks.clone(),
            mods: self.mods.clone(),
            modbus: Arc::clone(&self.modbus),
            src: self.src,
            split: [Splitter::new(0x9E37_79B9_7F4A_7C15), Splitter::new(0xD1B5_4A32_D192_ED03)],
        }))
    }
}

struct ChanceProcessor {
    params: Arc<Params>,
    clocks: [GateJack; 2],
    mods: [Arc<AtomicF32>; 2],
    modbus: Arc<ModBus>,
    src: [usize; 4],
    split: [Splitter; 2],
}

impl AudioProcessor for ChanceProcessor {
    fn process(&mut self, _buffer: &mut [f32], _channels: usize, _sample_rate: f32) {
        for ch in 0..2 {
            let prob = (self.params.prob[ch].get() + self.mods[ch].get()).clamp(0.0, 1.0);
            let toggle = self.params.toggle[ch].load(Ordering::Relaxed);
            let edge = self.clocks[ch].poll();
            if edge {
                self.split[ch].edge(prob, toggle);
            }
            let gate = self.clocks[ch].gate();
            let a = gate && self.split[ch].dest == Dest::A;
            let b = gate && self.split[ch].dest == Dest::B;
            for (k, on) in [(ch * 2, a), (ch * 2 + 1, b)] {
                let v = if on { 1.0 } else { 0.0 };
                self.params.out[k].set(v);
                self.modbus.set_source(self.src[k], v);
            }
        }
    }
}

pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    let modbus: Arc<ModBus> = ctx.get();
    Box::new(ChanceApp::new(modbus))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;

    /// Runs `n` clocks (one block high, one low) through the real app; returns how many went to each of A1 and B1.
    fn count(app: &mut ChanceApp, modbus: &ModBus, n: usize) -> (usize, usize, usize) {
        let mut p = app.audio_processor().unwrap();
        let clk = modbus.index_of("Chance: Clock 1").unwrap();
        let (a, b) = (modbus.source_index("Chance: A 1").unwrap(), modbus.source_index("Chance: B 1").unwrap());
        let mut buf = vec![0.0f32; 1024];
        let (mut na, mut nb, mut both) = (0, 0, 0);
        for _ in 0..n {
            modbus.get(clk).unwrap().set(1.0);
            p.process(&mut buf, 2, SR);
            let (va, vb) = (modbus.peek_source(a) > 0.5, modbus.peek_source(b) > 0.5);
            if va { na += 1 }
            if vb { nb += 1 }
            if va && vb { both += 1 }
            modbus.get(clk).unwrap().set(0.0);
            p.process(&mut buf, 2, SR);
            assert_eq!(modbus.peek_source(a) + modbus.peek_source(b), 0.0, "both outputs fall with the clock");
        }
        (na, nb, both)
    }

    #[test]
    fn the_probability_sets_how_many_pulses_go_to_a() {
        for (prob, lo, hi) in [(0.0, 0, 0), (1.0, 2000, 2000), (0.25, 400, 600), (0.5, 900, 1100), (0.9, 1700, 1900)] {
            let modbus = Arc::new(ModBus::new());
            let mut app = ChanceApp::new(Arc::clone(&modbus));
            app.params.prob[0].set(prob);
            let (a, b, both) = count(&mut app, &modbus, 2000);
            assert!((lo..=hi).contains(&a), "prob {prob}: {a} of 2000 went to A");
            assert_eq!(a + b, 2000, "every pulse goes somewhere");
            assert_eq!(both, 0, "never to both");
        }
    }

    #[test]
    fn toggle_mode_alternates_at_full_and_holds_at_zero() {
        let modbus = Arc::new(ModBus::new());
        let mut app = ChanceApp::new(Arc::clone(&modbus));
        app.params.toggle[0].store(true, Ordering::Relaxed);
        app.params.prob[0].set(1.0);
        let (a, b, _) = count(&mut app, &modbus, 100);
        assert_eq!((a, b), (50, 50), "100% switch: A and B take turns");
        let modbus = Arc::new(ModBus::new());
        let mut app = ChanceApp::new(Arc::clone(&modbus));
        app.params.toggle[0].store(true, Ordering::Relaxed);
        app.params.prob[0].set(0.0);
        let (a, b, _) = count(&mut app, &modbus, 100);
        assert_eq!((a, b), (100, 0), "0% switch: stays on A");
    }

    #[test]
    fn the_dial_takes_cv_and_a_long_gate_stays_on_one_side() {
        let modbus = Arc::new(ModBus::new());
        let mut app = ChanceApp::new(Arc::clone(&modbus));
        app.params.prob[0].set(0.0);
        modbus.cv_write("Chance: Prob 1", 1.0);
        let (a, _, _) = count(&mut app, &modbus, 200);
        assert_eq!(a, 200, "0 + CV 1.0 = always A");
        // One gate held for many blocks is decided once.
        let mut p = app.audio_processor().unwrap();
        let clk = modbus.index_of("Chance: Clock 1").unwrap();
        let (a, b) = (modbus.source_index("Chance: A 1").unwrap(), modbus.source_index("Chance: B 1").unwrap());
        app.params.prob[0].set(0.5);
        modbus.cv_write("Chance: Prob 1", 0.0);
        let mut buf = vec![0.0f32; 512];
        modbus.get(clk).unwrap().set(0.0);
        p.process(&mut buf, 2, SR);
        modbus.get(clk).unwrap().set(1.0);
        p.process(&mut buf, 2, SR);
        let side = modbus.peek_source(a) > 0.5;
        for _ in 0..50 {
            p.process(&mut buf, 2, SR);
            assert_eq!(modbus.peek_source(a) > 0.5, side);
            assert_eq!(modbus.peek_source(b) > 0.5, !side);
        }
    }

    #[test]
    fn the_two_splitters_are_independent_and_the_screen_follows_the_contract() {
        let modbus = Arc::new(ModBus::new());
        let mut app = ChanceApp::new(Arc::clone(&modbus));
        app.params.prob[1].set(0.0);
        let mut p = app.audio_processor().unwrap();
        let (c1, c2) = (modbus.index_of("Chance: Clock 1").unwrap(), modbus.index_of("Chance: Clock 2").unwrap());
        let mut buf = vec![0.0f32; 512];
        modbus.get(c1).unwrap().set(1.0);
        modbus.get(c2).unwrap().set(1.0);
        p.process(&mut buf, 2, SR);
        assert!(modbus.peek_source(modbus.source_index("Chance: B 2").unwrap()) > 0.5, "channel 2 at 0% goes to B");
        assert!(crate::contract::hint_problems(&app.hint()).is_empty(), "{:?}", crate::contract::hint_problems(&app.hint()));
        let mut fb = FrameBuffer::new();
        app.draw(&mut fb);
        app.tick(&Input { navigation_steps: 1, ..Default::default() });
        app.tick(&Input { knob2: 1, ..Default::default() });
        assert!(app.params.toggle[0].load(Ordering::Relaxed));
        assert_eq!(app.slint_rows().len(), 4);
        assert_eq!(app.slint_row_shapes().len(), 4);
    }

    #[test]
    fn settings_save_and_come_back_as_a_patch_keeps_them() {
        let a = ChanceApp::new(Arc::new(ModBus::new()));
        a.params.prob[1].set(0.25);
        a.params.toggle[0].store(true, Ordering::Relaxed);
        let saved = a.instance_params();
        let mut b = ChanceApp::new(Arc::new(ModBus::new()));
        b.restore_params(&saved);
        assert_eq!(b.params.prob[1].get(), 0.25);
        assert!(b.params.toggle[0].load(Ordering::Relaxed));
        b.restore_params(&[crate::app::Param { label: "Probability 1".into(), value: String::new(), norm: Some(f32::NAN) }, crate::app::Param { label: "Nope".into(), value: String::new(), norm: Some(1.0) }]);
        assert_eq!(b.params.prob[0].get(), DEFAULT_PROB, "a NaN or unknown entry changes nothing");
    }

    #[test]
    fn the_audio_path_allocates_nothing() {
        let modbus = Arc::new(ModBus::new());
        let mut app = ChanceApp::new(Arc::clone(&modbus));
        let mut p = app.audio_processor().unwrap();
        let clk = modbus.index_of("Chance: Clock 1").unwrap();
        let mut buf = vec![0.0f32; 512];
        for i in 0..8 { modbus.get(clk).unwrap().set((i % 2) as f32); p.process(&mut buf, 2, SR); }
        let _t = crate::instances::tests::TURN.lock().unwrap_or_else(|e| e.into_inner());
        let ((), n) = crate::apps::studio::tests::alloc_guard::count(|| {
            for i in 0..200 { modbus.get(clk).unwrap().set((i % 2) as f32); p.process(&mut buf, 2, SR); }
        });
        assert_eq!(n, 0, "the audio path made {n} allocator calls");
    }
}
