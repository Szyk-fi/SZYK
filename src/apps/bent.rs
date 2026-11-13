//! BENT: a classic acid voice you circuit-bend with the pads.
//!
//! A saw/sub oscillator into a 4-pole ladder filter with a decay envelope,
//! in the family of early-80s bass synths. The twist: sixteen points in the
//! signal and control path are exposed as "solder points", one per pad.
//! Touch two pads and those two nodes are shorted together: each is pulled
//! towards the other, with strength set by pressure. Shorting the output to
//! the pitch CV, or the envelope to filter stage 2, does what it would do on
//! a real board, minus the smoke.
//!
//! Pad map (row-major):
//!   SAW   SQR   SUB    NOISE
//!   F.IN  POLE1 POLE2  POLE3
//!   POLE4 RESO  OUT    ENV
//!   LFO   PITCH CUTOFF GND
//!
//! - Joystick X: cutoff. Joystick Y: resonance.
//! - L1: latch the bends currently held (up to 8). R1: clear latched bends.
//!
//! In this app (simulator wiring):
//! - The pads are the solder points, so the voice is played by a built-in
//!   16-step line (start/stop with the transport button). Bend it as it runs.
//! - Knob 1: root note (press: back to C2). Knob 2: tempo.
//! - The filter is a four-pole ladder with a saturating input and feedback,
//!   in the Moog/transistor-ladder family. It is NOT a component model of
//!   any specific instrument's filter (a TB-303's is a diode ladder with a
//!   different slope), and the app does not claim to be one.
//!
//! Not wired yet, on purpose, until it is agreed with Max: note-bus input
//! (`notes_in`), a mixer channel / audio-bus output, and modulation inputs.
//! The manifest declares none of them, so nothing claims what it can't do.

use super::szyk_kit::{fill, line, shade, small, title, RoveSynth, Surface};
use crate::app::{App, Input, SlintExtra};
use crate::audio::AudioProcessor;
use crate::display::{FrameBuffer, HEIGHT, WIDTH};
use crate::util::AtomicF32;
use embedded_graphics::pixelcolor::Rgb565;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

const DEFAULT_ROOT: f32 = 36.0;
const MIN_ROOT: f32 = 24.0;
const MAX_ROOT: f32 = 60.0;
const DEFAULT_BPM: f32 = 126.0;

/// (semitones above root, accent, slide into this step). Sixteen 16th notes.
const PATTERN: [(u8, bool, bool); 16] = [
    (0, true, false), (0, false, false), (12, false, true), (0, false, false),
    (3, true, false), (0, false, true), (7, false, false), (0, false, false),
    (0, true, false), (12, false, false), (10, false, true), (0, false, false),
    (5, true, false), (0, false, false), (10, false, true), (12, false, false),
];
/// A step's gate is open for this fraction of the step unless the next step slides.
const GATE_FRACTION: f32 = 0.55;

const BG: Rgb565 = Rgb565::new(3, 3, 2);
const TITLE: Rgb565 = Rgb565::new(31, 50, 6);
const DIM: Rgb565 = Rgb565::new(14, 24, 8);
const NODE: Rgb565 = Rgb565::new(6, 10, 5);
const HOT: Rgb565 = Rgb565::new(31, 40, 4);
const WIRE: Rgb565 = Rgb565::new(31, 20, 8);

pub struct BentApp {
    surface: Arc<Surface>,
    running: Arc<AtomicBool>,
    root: Arc<AtomicF32>,
    bpm: Arc<AtomicF32>,
    /// Published by the audio thread for the screens: 0..16 node voltages, 16 the number of latched bends,
    /// 17 the step sounding now (-1 stopped), 18 the output peak, 19.. the latched bends as pairs of node indexes.
    nodes: Arc<Vec<AtomicF32>>,
}

impl BentApp {
    pub fn new() -> Self {
        Self {
            surface: Surface::new(),
            running: Arc::new(AtomicBool::new(false)),
            root: Arc::new(AtomicF32::new(DEFAULT_ROOT)),
            bpm: Arc::new(AtomicF32::new(DEFAULT_BPM)),
            nodes: super::szyk_kit::scope(35),
        }
    }

    fn node_centre(i: usize) -> (i32, i32) {
        (150 + (i % 4) as i32 * 115, 95 + (i / 4) as i32 * 58)
    }
}

impl App for BentApp {
    fn slint_rows(&self) -> Vec<(String, String, bool)> {
        let c = self.surface.controls();
        vec![
            ("Root".into(), format!("{:.0}", self.root.get()), false),
            ("Tempo".into(), format!("{:.0} BPM", self.bpm.get()), false),
            ("Cutoff".into(), format!("{:.0}%", (c.joy_x * 0.5 + 0.5) * 100.0), false),
            ("Resonance".into(), format!("{:.0}%", (c.joy_y * 0.5 + 0.5) * 100.0), false),
            ("Latched bends".into(), format!("{:.0}", self.nodes[16].get()), false),
        ]
    }

    fn play_surface(&self) -> bool {
        true
    }

    fn slint_extra(&mut self) -> SlintExtra {
        let c = self.surface.controls();
        let nodes: Vec<f32> = (0..16).map(|i| self.nodes[i].get()).collect();
        let latched = (0..(self.nodes[16].get() as usize).min(8)).map(|i| (self.nodes[19 + 2 * i].get() as usize, self.nodes[20 + 2 * i].get() as usize)).collect();
        SlintExtra::Szyk(super::szyk_kit::bent_extra(super::szyk_kit::BentView {
            names: &engine::NODE_NAMES,
            nodes: &nodes,
            pads: c.pads,
            latched,
            step: self.nodes[17].get() as i32,
            pattern: &PATTERN,
            bpm: self.bpm.get(),
            root: self.root.get() as u8,
            cutoff: c.joy_x * 0.5 + 0.5,
            reso: c.joy_y * 0.5 + 0.5,
            level: self.nodes[18].get(),
        }))
    }

    fn running(&self) -> Option<bool> {
        Some(self.running.load(Ordering::Relaxed))
    }

    fn toggle_running(&mut self) {
        self.running.fetch_xor(true, Ordering::Relaxed);
    }

    fn tick(&mut self, input: &Input) {
        self.surface.read(input);
        if input.knob1 != 0 {
            self.root.set((self.root.get() + input.knob1 as f32).clamp(MIN_ROOT, MAX_ROOT));
        }
        if input.knob1_press {
            self.root.set(DEFAULT_ROOT);
        }
        if input.knob2 != 0 {
            self.bpm.set((self.bpm.get() + input.knob2 as f32 * 2.0).clamp(60.0, 200.0));
        }
    }

    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        Some(Box::new(BentProcessor {
            surface: Arc::clone(&self.surface),
            running: Arc::clone(&self.running),
            root: Arc::clone(&self.root),
            bpm: Arc::clone(&self.bpm),
            nodes: Arc::clone(&self.nodes),
            engine: engine::Bent::new(48_000.0),
            rate: 0.0,
            step: 0,
            until_step: 0.0,
            until_gate_off: f32::MAX,
            last: 0,
            was_running: false,
        }))
    }

    fn draw(&mut self, fb: &mut FrameBuffer) {
        fill(fb, 0, 0, WIDTH as u32, HEIGHT as u32, BG);
        title(fb, "Bent", TITLE);
        let state = if self.running.load(Ordering::Relaxed) { "RUNNING" } else { "STOPPED" };
        small(fb, &format!("{state}   {:.0} BPM (knob 2)   root {:.0} (knob 1)   latched {:.0}/8", self.bpm.get(), self.root.get(), self.nodes[16].get()), 20, 56, DIM);
        let pads = self.surface.controls().pads;
        // Wires first so the nodes sit on top of them: pressed pads chain in pad order,
        // exactly the pairing the engine uses.
        let mut prev: Option<usize> = None;
        for i in 0..16 {
            if pads[i] > 0.05 {
                if let Some(a) = prev {
                    line(fb, Self::node_centre(a), Self::node_centre(i), WIRE, 3);
                }
                prev = Some(i);
            }
        }
        for i in 0..16 {
            let (cx, cy) = Self::node_centre(i);
            let v = self.nodes[i].get().abs().min(1.0);
            let c = if pads[i] > 0.05 { HOT } else { shade(NODE, TITLE, v * 0.6) };
            fill(fb, cx - 46, cy - 20, 92, 40, c);
            small(fb, engine::NODE_NAMES[i], cx - 3 * engine::NODE_NAMES[i].len() as i32, cy + 4, BG);
        }
        small(fb, "Hold two pads: short those two points.  Stick X: cutoff  Y: resonance", 20, 328, DIM);
        small(fb, "L1: latch the bends held   R1: clear latched", 20, 344, DIM);
    }
}

struct BentProcessor {
    surface: Arc<Surface>,
    running: Arc<AtomicBool>,
    root: Arc<AtomicF32>,
    bpm: Arc<AtomicF32>,
    nodes: Arc<Vec<AtomicF32>>,
    engine: engine::Bent,
    rate: f32,
    step: usize,
    until_step: f32,
    until_gate_off: f32,
    last: u8,
    was_running: bool,
}

impl AudioProcessor for BentProcessor {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        if self.rate != sample_rate {
            self.engine = engine::Bent::new(sample_rate);
            self.rate = sample_rate;
        }
        let c = self.surface.controls();
        self.engine.set_controls(&c);
        let run = self.running.load(Ordering::Relaxed);
        let root = self.root.get() as u8;
        let step_len = sample_rate * 60.0 / self.bpm.get().max(1.0) / 4.0;
        if !run && self.was_running {
            self.engine.note_off(self.last);
            self.step = 0;
            self.until_step = 0.0;
        }
        self.was_running = run;

        for frame in buffer.chunks_mut(channels) {
            if run {
                if self.until_step <= 0.0 {
                    let (offset, accent, slide) = PATTERN[self.step];
                    if !slide {
                        self.engine.note_off(self.last); // a fresh gate: the engine only glides across overlapping notes
                    }
                    self.last = root + offset;
                    self.engine.note_on(self.last, if accent { 1.0 } else { 0.6 });
                    self.step = (self.step + 1) % PATTERN.len();
                    // Hold the gate through the step if the next one slides, else close it early.
                    self.until_gate_off = if PATTERN[self.step].2 { f32::MAX } else { step_len * GATE_FRACTION };
                    self.until_step += step_len;
                }
                self.until_step -= 1.0;
                self.until_gate_off -= 1.0;
                if self.until_gate_off <= 0.0 {
                    self.engine.note_off(self.last);
                    self.until_gate_off = f32::MAX;
                }
            }
            self.engine.render(frame, channels);
        }

        for (slot, v) in self.nodes.iter().zip(self.engine.nodes().iter()) {
            slot.set(*v);
        }
        let latched = self.engine.latched_count();
        self.nodes[16].set(latched as f32);
        // `step` already points at the next step, so the one sounding is the one before it.
        self.nodes[17].set(if run { ((self.step + PATTERN.len() - 1) % PATTERN.len()) as f32 } else { -1.0 });
        super::szyk_kit::publish_level(&self.nodes[18], buffer);
        for (i, b) in self.engine.bends().take(latched).enumerate() {
            self.nodes[19 + 2 * i].set(b.a as f32);
            self.nodes[20 + 2 * i].set(b.b as f32);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render(app: &mut BentApp, p: &mut Box<dyn AudioProcessor>, input: &Input, blocks: usize) -> Vec<f32> {
        let mut all = Vec::new();
        let mut buffer = vec![0.0f32; 512];
        for _ in 0..blocks {
            app.tick(input);
            p.process(&mut buffer, 1, 48_000.0);
            all.extend_from_slice(&buffer);
        }
        all
    }

    #[test]
    fn the_line_plays_while_running_and_stops_when_stopped() {
        let mut app = BentApp::new();
        let mut p = app.audio_processor().unwrap();
        assert_eq!(app.running(), Some(false));
        let idle = render(&mut app, &mut p, &Input::default(), 20);
        assert!(idle.iter().all(|s| s.abs() < 1e-6), "stopped and unbent, it is silent");
        app.toggle_running();
        let on = render(&mut app, &mut p, &Input::default(), 200);
        assert!(on.iter().any(|s| s.abs() > 0.05), "running, the line must be audible");
        assert!(on.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
        app.toggle_running();
        let off = render(&mut app, &mut p, &Input::default(), 100);
        assert!(off[off.len() - 512..].iter().all(|s| s.abs() < 0.001), "stopping must decay to silence");
    }

    #[test]
    fn shorting_the_output_to_ground_pulls_the_level_down() {
        // The physical claim of a short: tie OUT (pad 10) to GND (pad 15) and the output drops.
        let rms = |pads: &[usize]| {
            let mut app = BentApp::new();
            let mut p = app.audio_processor().unwrap();
            app.toggle_running();
            let input = Input { grid: std::array::from_fn(|i| pads.contains(&i)), pad_pressure: [1.0; 16], ..Default::default() };
            let a = render(&mut app, &mut p, &input, 300);
            (a.iter().map(|s| s * s).sum::<f32>() / a.len() as f32).sqrt()
        };
        let (clean, shorted) = (rms(&[]), rms(&[10, 15]));
        assert!(shorted < clean * 0.8, "OUT shorted to GND must be quieter: clean {clean}, shorted {shorted}");
    }

    #[test]
    fn shorting_the_output_into_the_pitch_changes_the_sound_and_stays_bounded() {
        let take = |pads: &[usize]| {
            let mut app = BentApp::new();
            let mut p = app.audio_processor().unwrap();
            app.toggle_running();
            let input = Input { grid: std::array::from_fn(|i| pads.contains(&i)), pad_pressure: [1.0; 16], ..Default::default() };
            render(&mut app, &mut p, &input, 300)
        };
        let (clean, bent) = (take(&[]), take(&[10, 13]));
        assert!(bent.iter().all(|s| s.is_finite() && s.abs() <= 1.0), "a bend may be ugly but never unbounded");
        let diff = clean.iter().zip(&bent).map(|(a, b)| (a - b).abs()).sum::<f32>() / clean.len() as f32;
        assert!(diff > 0.02, "OUT into PITCH must audibly change the line (mean difference {diff})");
    }

    #[test]
    fn the_panel_draws_a_wire_for_each_short_and_marks_the_step_that_is_sounding() {
        let mut app = BentApp::new();
        let mut p = app.audio_processor().unwrap();
        let hold = |pads: [usize; 2], l1: bool| Input { grid: std::array::from_fn(|i| pads.contains(&i)), shoulders: [l1, false], ..Default::default() };
        render(&mut app, &mut p, &hold([1, 4], false), 2);
        render(&mut app, &mut p, &hold([1, 4], true), 2);
        app.toggle_running();
        render(&mut app, &mut p, &hold([10, 13], false), 30);
        let SlintExtra::Szyk(x) = app.slint_extra() else { panic!("Bent must hand its panel over") };
        assert_eq!((x.kind, x.dials.len(), x.labels.len()), (2, 4, 16));
        assert_eq!(x.paths[0].matches('C').count(), 1, "one live wire: OUT to PITCH");
        assert_eq!(x.paths[1].matches('C').count(), 1, "one latched wire: SQR to F.IN");
        assert!(x.paths[1].starts_with("M 157.0 38.0"), "the latched wire starts on SQR's solder dot: {}", x.paths[1]);
        assert!((0.0..16.0).contains(&x.values[16]), "running, a step is marked: {}", x.values[16]);
        assert_eq!(x.values.len(), 49);
    }

    #[test]
    fn l1_latches_a_bend_and_r1_clears_it() {
        let mut app = BentApp::new();
        let mut p = app.audio_processor().unwrap();
        let hold = Input { grid: std::array::from_fn(|i| i == 1 || i == 4), ..Default::default() };
        render(&mut app, &mut p, &hold, 2);
        render(&mut app, &mut p, &Input { shoulders: [true, false], ..Input { grid: hold.grid, ..Default::default() } }, 2);
        render(&mut app, &mut p, &Input::default(), 2);
        assert_eq!(app.nodes[16].get(), 1.0, "the held bend stays after the pads are released");
        render(&mut app, &mut p, &Input { shoulders: [false, true], ..Default::default() }, 2);
        assert_eq!(app.nodes[16].get(), 0.0, "R1 clears latched bends");
    }
}

/// The engine itself. Kept free of anything simulator-specific (it only
/// uses `szyk_kit`'s math and the `RoveSynth` interface) so the same code
/// builds `no_std` for the STM32N6.
mod engine {
    use super::super::szyk_kit::libm;
    use super::super::szyk_kit::math::*;
    use super::super::szyk_kit::{Controls, RoveSynth};

    pub const NODES: usize = 16;
    const SAW: usize = 0;
    const SQR: usize = 1;
    const SUB: usize = 2;
    const NOISE: usize = 3;
    const FIN: usize = 4;
    const P1: usize = 5;
    const P2: usize = 6;
    const P3: usize = 7;
    const P4: usize = 8;
    const RESO: usize = 9;
    const OUT: usize = 10;
    const ENV: usize = 11;
    const LFO: usize = 12;
    const PITCH: usize = 13;
    const CUTOFF: usize = 14;
    const GND: usize = 15;

    pub const NODE_NAMES: [&str; NODES] = [
        "SAW", "SQR", "SUB", "NOISE", "F.IN", "POLE1", "POLE2", "POLE3", "POLE4", "RESO", "OUT",
        "ENV", "LFO", "PITCH", "CUTOFF", "GND",
    ];

    const MAX_BENDS: usize = 8;

    #[derive(Clone, Copy, Default)]
    pub struct Bend {
        pub a: u8,
        pub b: u8,
        pub gain: f32,
    }

    pub struct Bent {
        sr: f32,
        // voice
        note: f32,
        glide: f32,
        held: u8,
        gate: bool,
        phase: f32,
        sub_phase: f32,
        lfo_phase: f32,
        s: [f32; 4],
        fenv: f32,
        aenv: f32,
        accent: f32,
        // params
        cutoff_hz: f32,
        reso: f32,
        env_mod: f32,
        decay_s: f32,
        // bending
        v: [f32; NODES],
        live: [Bend; MAX_BENDS],
        live_n: usize,
        latched: [Bend; MAX_BENDS],
        latched_n: usize,
        l1_prev: bool,
        rng: Rng,
    }

    impl Bent {
        pub fn new(sample_rate: f32) -> Self {
            Self {
                sr: sample_rate,
                note: 36.0,
                glide: 36.0,
                held: 0,
                gate: false,
                phase: 0.0,
                sub_phase: 0.0,
                lfo_phase: 0.0,
                s: [0.0; 4],
                fenv: 0.0,
                aenv: 0.0,
                accent: 0.0,
                cutoff_hz: 400.0,
                reso: 0.6,
                env_mod: 3.0,
                decay_s: 0.25,
                v: [0.0; NODES],
                live: [Bend::default(); MAX_BENDS],
                live_n: 0,
                latched: [Bend::default(); MAX_BENDS],
                latched_n: 0,
                l1_prev: false,
                rng: Rng(0xbead_cafe),
            }
        }

        #[allow(dead_code)] // envelope amount/decay become menu rows once the app has a menu
        pub fn set_env(&mut self, env_mod_octaves: f32, decay_s: f32) {
            self.env_mod = env_mod_octaves;
            self.decay_s = decay_s.max(0.01);
        }

        /// Active bends (latched first, then live) for drawing wires on screen.
        pub fn bends(&self) -> impl Iterator<Item = &Bend> {
            self.latched[..self.latched_n].iter().chain(self.live[..self.live_n].iter())
        }

        /// How many bends are latched (0..=8).
        pub fn latched_count(&self) -> usize {
            self.latched_n
        }

        /// Node voltages from the last sample, roughly -1..1, for a scope view.
        pub fn nodes(&self) -> &[f32; NODES] {
            &self.v
        }

        #[inline]
        fn blep(t: f32, dt: f32) -> f32 {
            if t < dt {
                let x = t / dt;
                x + x - x * x - 1.0
            } else if t > 1.0 - dt {
                let x = (t - 1.0) / dt;
                x * x + x + x + 1.0
            } else {
                0.0
            }
        }

        #[inline]
        fn tick(&mut self) -> f32 {
            // 1. Shorts: every bend pulls its two nodes towards each other.
            let mut inj = [0.0f32; NODES];
            for i in 0..self.latched_n + self.live_n {
                let b = if i < self.latched_n { self.latched[i] } else { self.live[i - self.latched_n] };
                let d = b.gain * (self.v[b.b as usize] - self.v[b.a as usize]);
                inj[b.a as usize] += d;
                inj[b.b as usize] -= d;
            }

            // 2. Control path.
            self.glide += (self.note - self.glide) * 0.0015;
            self.lfo_phase = wrap01(self.lfo_phase + 5.0 / self.sr);
            let lfo = clamp(sin01(self.lfo_phase) + inj[LFO], -1.5, 1.5);
            self.fenv *= libm::expf(-1.0 / (self.decay_s * self.sr));
            let target = if self.gate { 1.0 } else { 0.0 };
            self.aenv += (target - self.aenv) * if self.gate { 0.02 } else { 0.002 };
            let env = clamp(self.fenv + inj[ENV], 0.0, 1.5);
            let pitch_cv = (self.glide - 48.0) / 24.0;
            let pitch = pitch_cv + clamp(inj[PITCH], -1.5, 1.5);
            let freq = clamp(mtof(48.0 + pitch * 24.0), 8.0, 0.45 * self.sr);
            let cut_cv = clamp(inj[CUTOFF], -1.5, 1.5);
            let fc = clamp(
                self.cutoff_hz * pow2(self.env_mod * env * (1.0 + self.accent) + 3.0 * cut_cv),
                20.0,
                0.3 * self.sr,
            );

            // 3. Oscillators.
            let dt = freq / self.sr;
            self.phase = wrap01(self.phase + dt);
            self.sub_phase = wrap01(self.sub_phase + dt * 0.5);
            let saw = 2.0 * self.phase - 1.0 - Self::blep(self.phase, dt) + inj[SAW];
            let sqr_t = wrap01(self.phase + 0.5);
            let sqr = (if self.phase < 0.5 { 1.0 } else { -1.0 }) + Self::blep(self.phase, dt)
                - Self::blep(sqr_t, dt)
                + inj[SQR];
            let sub = sin01(self.sub_phase) + inj[SUB];
            let noise = self.rng.bipolar() + inj[NOISE];

            // 4. Ladder filter. Only SAW and SUB are wired in by default;
            //    SQR and NOISE reach the filter only if you bend them in.
            let fin = clamp(0.7 * saw + 0.35 * sub + inj[FIN] * 1.5, -4.0, 4.0);
            let fb = clamp(4.0 * self.reso * self.s[3] + inj[RESO] * 2.0, -6.0, 6.0);
            let g = 1.0 - libm::expf(-TAU * fc / self.sr);
            let mut x = sat(fin - fb);
            for i in 0..4 {
                self.s[i] = clamp(self.s[i] + g * (x - sat(self.s[i])) + 0.5 * inj[P1 + i], -2.0, 2.0);
                x = self.s[i];
            }
            let out = clamp(self.s[3] * self.aenv * (1.0 + 0.6 * self.accent) * 1.8 + inj[OUT], -3.0, 3.0);

            // 5. Publish node voltages for the next sample's shorts.
            self.v[SAW] = saw;
            self.v[SQR] = sqr;
            self.v[SUB] = sub;
            self.v[NOISE] = noise;
            self.v[FIN] = fin;
            self.v[P1] = self.s[0];
            self.v[P2] = self.s[1];
            self.v[P3] = self.s[2];
            self.v[P4] = self.s[3];
            self.v[RESO] = fb * 0.25;
            self.v[OUT] = out;
            self.v[ENV] = env;
            self.v[LFO] = lfo;
            self.v[PITCH] = pitch_cv;
            self.v[CUTOFF] = self.env_mod * env / 4.0;
            self.v[GND] = 0.0;

            sat(out)
        }
    }

    impl RoveSynth for Bent {
        fn note_on(&mut self, note: u8, vel: f32) {
            self.note = note as f32;
            if !self.gate {
                self.glide = self.note; // no slide unless notes overlap
            }
            self.held = note;
            self.gate = true;
            self.fenv = 1.0;
            self.accent = if vel > 0.8 { 1.0 } else { 0.0 };
        }

        fn note_off(&mut self, note: u8) {
            if note == self.held {
                self.gate = false;
            }
        }

        fn set_controls(&mut self, c: &Controls) {
            self.cutoff_hz = 60.0 * pow2((c.joy_x * 0.5 + 0.5) * 6.5);
            self.reso = 0.95 * (c.joy_y * 0.5 + 0.5);

            // Pressed pads, in pad order, are chained pairwise: 2 pads = 1 short, 3 pads = 2, ...
            self.live_n = 0;
            let mut prev: Option<usize> = None;
            for p in 0..16 {
                if c.pads[p] > 0.05 {
                    if let Some(a) = prev {
                        if self.live_n < MAX_BENDS {
                            let g = 0.5 * if c.pads[a] < c.pads[p] { c.pads[a] } else { c.pads[p] };
                            self.live[self.live_n] = Bend { a: a as u8, b: p as u8, gain: g };
                            self.live_n += 1;
                        }
                    }
                    prev = Some(p);
                }
            }
            if c.l1 && !self.l1_prev {
                for i in 0..self.live_n {
                    if self.latched_n < MAX_BENDS {
                        self.latched[self.latched_n] = self.live[i];
                        self.latched_n += 1;
                    }
                }
            }
            self.l1_prev = c.l1;
            if c.r1 {
                self.latched_n = 0;
            }
        }

        fn render(&mut self, out: &mut [f32], channels: usize) {
            for frame in out.chunks_mut(channels) {
                let y = self.tick();
                for s in frame.iter_mut() {
                    *s = y;
                }
            }
        }
    }
}

// `ctx` by that exact name: build.rs finds an app by this signature's text.
pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    let _ = ctx; // nothing shared is taken yet (no note bus, mixer or modulation; see the module notes)
    Box::new(BentApp::new())
}
