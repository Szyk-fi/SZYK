//! GRAFT: morphs between two instrument spectra, rendered as 32 harmonics
//! plus four bands of filtered noise.
//!
//! What this is, and is not: the audio path is ordinary additive synthesis.
//! 250 times a second a `TimbreModel` is asked what the spectrum should be
//! for the current pitch, loudness and morph position. The model shipped
//! here, `AnalyticModel`, is two hand-written formulas (a bowed-string-like
//! profile and a hollow, odd-harmonic reed-like profile). It is NOT a neural
//! network, it was not trained on recordings, and it does not model any
//! specific instrument. The trait exists so a trained network on the
//! STM32N6's NPU can replace it later; until one does, describe this app as
//! a spectral morph synth, nothing more.
//!
//! - Stick X: morph between profile A and B.
//! - Stick Y (up): vibrato depth.
//! - L1: hold the loudest level reached.
//!
//! In this app (simulator wiring):
//! - Pads are the keys (minor pentatonic up from the root), one note at a
//!   time, last pad wins.
//! - Knob 1: root note (press: back to A2).
//! - The engine can also boost harmonic pairs from pad pressure and follow
//!   an audio input's level. Both need the pads/input free, so they are
//!   left for when notes arrive from the note bus and a Source row exists.
//!
//! Not wired yet, on purpose, until it is agreed with Max: note-bus input
//! (`notes_in`), a mixer channel / audio-bus output, and modulation inputs.
//! The manifest declares none of them, so nothing claims what it can't do.

use super::szyk_kit::{fill, shade, small, title, Controls, RoveSynth, Surface, PAD_SCALE};
use crate::app::{App, Input, SlintExtra};
use crate::audio::AudioProcessor;
use crate::display::{FrameBuffer, HEIGHT, WIDTH};
use crate::util::AtomicF32;
use embedded_graphics::pixelcolor::Rgb565;
use std::sync::Arc;

const DEFAULT_ROOT: f32 = 45.0;
const MIN_ROOT: f32 = 24.0;
const MAX_ROOT: f32 = 72.0;

const BG: Rgb565 = Rgb565::new(4, 2, 5);
const TITLE: Rgb565 = Rgb565::new(31, 34, 20);
const DIM: Rgb565 = Rgb565::new(15, 18, 13);
const A_COL: Rgb565 = Rgb565::new(31, 30, 6);
const B_COL: Rgb565 = Rgb565::new(10, 40, 31);

pub struct GraftApp {
    surface: Arc<Surface>,
    root: Arc<AtomicF32>,
    /// Published by the audio thread for the screens: 0..32 the harmonic gains being rendered, 32 the note
    /// sounding (-1 none), 33 the output peak.
    spectrum: Arc<Vec<AtomicF32>>,
}

impl GraftApp {
    pub fn new() -> Self {
        Self { surface: Surface::new(), root: Arc::new(AtomicF32::new(DEFAULT_ROOT)), spectrum: super::szyk_kit::scope(engine::HARMONICS + 2) }
    }
}

impl App for GraftApp {
    fn slint_rows(&self) -> Vec<(String, String, bool)> {
        let c = self.surface.controls();
        vec![
            ("Root".into(), format!("{:.0}", self.root.get()), false),
            ("Morph".into(), format!("{:.0}% B", (c.joy_x * 0.5 + 0.5) * 100.0), false),
            ("Vibrato".into(), format!("{:.0}%", c.joy_y.max(0.0) * 100.0), false),
        ]
    }

    fn play_surface(&self) -> bool {
        true
    }

    fn slint_extra(&mut self) -> SlintExtra {
        use engine::TimbreModel;
        let c = self.surface.controls();
        let root = self.root.get() as u8;
        let note = self.spectrum[32].get();
        let note = (note >= 0.0).then_some(note as u8);
        // The two profiles' own spectra at the pitch being played (the root when silent), at a fixed loudness,
        // so the outlines show what the morph is travelling between.
        let f0 = super::szyk_kit::math::mtof(note.unwrap_or(root) as f32);
        let (mut a, mut b) = (engine::Frame::default(), engine::Frame::default());
        engine::AnalyticModel.infer(f0, 0.85, 0.0, &mut a);
        engine::AnalyticModel.infer(f0, 0.85, 1.0, &mut b);
        let spectrum: Vec<f32> = (0..engine::HARMONICS).map(|k| self.spectrum[k].get()).collect();
        SlintExtra::Szyk(super::szyk_kit::graft_extra(&spectrum, &a.harm, &b.harm, c.joy_x * 0.5 + 0.5, note, root, c.joy_y.max(0.0), self.spectrum[33].get()))
    }

    fn tick(&mut self, input: &Input) {
        self.surface.read(input);
        if input.knob1 != 0 {
            self.root.set((self.root.get() + input.knob1 as f32).clamp(MIN_ROOT, MAX_ROOT));
        }
        if input.knob1_press {
            self.root.set(DEFAULT_ROOT);
        }
    }

    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        Some(Box::new(GraftProcessor {
            surface: Arc::clone(&self.surface),
            root: Arc::clone(&self.root),
            spectrum: Arc::clone(&self.spectrum),
            engine: engine::Graft::new(48_000.0, engine::AnalyticModel),
            rate: 0.0,
            down: [false; 16],
            sounding: None,
        }))
    }

    fn draw(&mut self, fb: &mut FrameBuffer) {
        fill(fb, 0, 0, WIDTH as u32, HEIGHT as u32, BG);
        title(fb, "Graft", TITLE);
        let morph = self.surface.controls().joy_x * 0.5 + 0.5;
        small(fb, &format!("Root {:.0} (knob 1)   A {:.0}% : {:.0}% B", self.root.get(), (1.0 - morph) * 100.0, morph * 100.0), 20, 56, DIM);
        let colour = shade(A_COL, B_COL, morph);
        for k in 0..engine::HARMONICS {
            // sqrt so the weak upper harmonics, which carry the character, are visible at all
            let h = (self.spectrum[k].get().clamp(0.0, 1.0).sqrt() * 210.0) as u32;
            fill(fb, 40 + k as i32 * 18, 290 - h as i32, 14, h.max(1), colour);
        }
        small(fb, "Pads: notes.  Stick X: morph A <-> B   Stick up: vibrato   L1: hold level", 20, 328, DIM);
        small(fb, "A: bowed-string profile   B: hollow reed profile (hand-written, not trained)", 20, 344, DIM);
    }
}

struct GraftProcessor {
    surface: Arc<Surface>,
    root: Arc<AtomicF32>,
    spectrum: Arc<Vec<AtomicF32>>,
    engine: engine::Graft<engine::AnalyticModel>,
    rate: f32,
    down: [bool; 16],
    sounding: Option<(usize, u8)>,
}

impl AudioProcessor for GraftProcessor {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        if self.rate != sample_rate {
            self.engine = engine::Graft::new(sample_rate, engine::AnalyticModel);
            self.rate = sample_rate;
            self.sounding = None;
        }
        let c = self.surface.controls();
        let root = self.root.get() as u8;
        // Monophonic, last pad wins; releasing it falls back to the highest pad still held.
        let mut newest = None;
        for i in 0..16 {
            let is_down = c.pads[i] > 0.02;
            if is_down && !self.down[i] {
                newest = Some(i);
            }
            self.down[i] = is_down;
        }
        let want = match (newest, self.sounding) {
            (Some(i), _) => Some(i),
            (None, Some((i, _))) if self.down[i] => Some(i),
            _ => (0..16).rev().find(|i| self.down[*i]),
        };
        match (want, self.sounding) {
            (Some(i), cur) if cur.map(|(p, _)| p) != Some(i) => {
                let note = root + PAD_SCALE[i];
                self.engine.note_on(note, c.pads[i]);
                self.sounding = Some((i, note));
            }
            (None, Some((_, note))) => {
                self.engine.note_off(note);
                self.sounding = None;
            }
            _ => {}
        }
        // The pads are keys here, so the engine's harmonic-boost input stays at rest.
        self.engine.set_controls(&Controls { pads: [0.0; 16], ..c });
        self.engine.render(buffer, channels);
        for (slot, g) in self.spectrum.iter().zip(self.engine.spectrum().iter()) {
            slot.set(*g);
        }
        self.spectrum[32].set(self.sounding.map(|(_, note)| note as f32).unwrap_or(-1.0));
        super::szyk_kit::publish_level(&self.spectrum[33], buffer);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn play(stick_x: f32) -> (GraftApp, Vec<f32>) {
        let mut app = GraftApp::new();
        let mut p = app.audio_processor().unwrap();
        let mut buffer = vec![0.0f32; 512];
        app.tick(&Input { grid: std::array::from_fn(|i| i == 4), stick: [stick_x, 0.0], ..Default::default() });
        for _ in 0..200 {
            p.process(&mut buffer, 1, 48_000.0);
        }
        (app, buffer)
    }

    #[test]
    fn a_held_pad_sounds_and_a_released_one_goes_quiet() {
        let mut app = GraftApp::new();
        let mut p = app.audio_processor().unwrap();
        let mut buffer = vec![0.0f32; 512];
        app.tick(&Input { grid: std::array::from_fn(|i| i == 0), ..Default::default() });
        for _ in 0..100 {
            p.process(&mut buffer, 1, 48_000.0);
        }
        assert!(buffer.iter().any(|s| s.abs() > 0.05), "a held pad must be audible");
        assert!(buffer.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
        app.tick(&Input::default());
        for _ in 0..500 {
            p.process(&mut buffer, 1, 48_000.0);
        }
        assert!(buffer.iter().all(|s| s.abs() < 0.001), "releasing the pad must decay to silence");
    }

    #[test]
    fn the_panel_shows_the_note_the_morph_and_both_profiles() {
        let (mut app, _) = play(0.5);
        let SlintExtra::Szyk(x) = app.slint_extra() else { panic!("Graft must hand its panel over") };
        assert_eq!((x.kind, x.dials.len(), x.paths.len(), x.values.len()), (3, 4, 2, 33));
        assert_eq!(x.labels[0], "G3", "pad 4 is ten semitones above A2 (45 + 10 = 55): {}", x.labels[0]);
        assert!((x.values[32] - 0.75).abs() < 1e-3, "stick half right is 75% towards B");
        assert_ne!(x.paths[0], x.paths[1], "the two profiles are different spectra");
    }

    #[test]
    fn profile_b_is_odd_harmonic_and_profile_a_is_not() {
        // The one specific claim made about the two profiles: B is hollow (even harmonics
        // suppressed), A has the full series.
        let even_to_odd = |app: &GraftApp| app.spectrum[1].get() / app.spectrum[0].get().max(1e-9);
        let (a, _) = play(-1.0);
        let (b, _) = play(1.0);
        assert!(even_to_odd(&a) > 0.3, "profile A keeps its 2nd harmonic ({})", even_to_odd(&a));
        assert!(even_to_odd(&b) < even_to_odd(&a) * 0.6, "profile B suppresses it ({} vs {})", even_to_odd(&b), even_to_odd(&a));
    }
}

/// The engine itself. Kept free of anything simulator-specific (it only
/// uses `szyk_kit`'s math and the `RoveSynth` interface) so the same code
/// builds `no_std` for the STM32N6.
mod engine {
    use super::super::szyk_kit::libm;
    use super::super::szyk_kit::math::*;
    use super::super::szyk_kit::{Controls, RoveSynth};

    pub const HARMONICS: usize = 32;
    pub const NOISE_BANDS: usize = 4;
    const CTRL_DIV: u32 = 192; // 250 Hz at 48 kHz
    const BAND_HZ: [f32; NOISE_BANDS] = [500.0, 1500.0, 3500.0, 7000.0];

    #[derive(Clone, Copy)]
    pub struct Frame {
        pub harm: [f32; HARMONICS],
        pub noise: [f32; NOISE_BANDS],
    }

    impl Default for Frame {
        fn default() -> Self {
            Self { harm: [0.0; HARMONICS], noise: [0.0; NOISE_BANDS] }
        }
    }

    pub trait TimbreModel {
        /// `f0` in Hz, `loud` 0..1, `morph` 0..1 (A to B). Fill `out` with linear gains.
        fn infer(&mut self, f0: f32, loud: f32, morph: f32, out: &mut Frame);
    }

    /// Hand-written two-instrument stand-in for the trained network.
    pub struct AnalyticModel;

    impl AnalyticModel {
        fn formant(f: f32, centre: f32, width: f32) -> f32 {
            let d = (f - centre) / width;
            libm::expf(-d * d)
        }
    }

    impl TimbreModel for AnalyticModel {
        fn infer(&mut self, f0: f32, loud: f32, morph: f32, out: &mut Frame) {
            let mut sum = 0.0;
            for k in 0..HARMONICS {
                let h = (k + 1) as f32;
                let f = f0 * h;
                // A: bowed string. All harmonics, brighter when louder, two body resonances.
                let a = libm::powf(h, -(1.7 - 0.9 * loud))
                    * (1.0 + 1.5 * Self::formant(f, 550.0, 250.0) + 1.2 * Self::formant(f, 2600.0, 700.0));
                // B: hollow reed. Odd harmonics dominate, one nasal resonance.
                let odd = if k % 2 == 0 { 1.0 } else { 0.12 + 0.3 * loud };
                let b = odd * libm::powf(h, -(1.3 - 0.5 * loud)) * (1.0 + 2.0 * Self::formant(f, 1300.0, 400.0));
                let v = a + (b - a) * morph;
                out.harm[k] = v;
                sum += v;
            }
            let norm = if sum > 0.0 { loud / sum } else { 0.0 };
            for k in 0..HARMONICS {
                out.harm[k] *= norm * 2.2;
            }
            // Bow rasp sits high, reed breath sits in the middle.
            let a_n = [0.0, 0.01, 0.03, 0.05];
            let b_n = [0.02, 0.08, 0.05, 0.02];
            for i in 0..NOISE_BANDS {
                out.noise[i] = (a_n[i] + (b_n[i] - a_n[i]) * morph) * loud * loud;
            }
        }
    }

    pub struct Graft<M: TimbreModel> {
        sr: f32,
        model: M,
        f0: f32,
        note: u8,
        gate: bool,
        env: f32,
        in_level: f32,
        hold: bool,
        held_loud: f32,
        morph: f32,
        vib_depth: f32,
        vib_phase: f32,
        pads: [f32; 16],
        target: Frame,
        cur: Frame,
        phase: [f32; HARMONICS],
        svf_low: [f32; NOISE_BANDS],
        svf_band: [f32; NOISE_BANDS],
        rng: Rng,
        tick: u32,
    }

    impl<M: TimbreModel> Graft<M> {
        pub fn new(sample_rate: f32, model: M) -> Self {
            Self {
                sr: sample_rate,
                model,
                f0: 220.0,
                note: 0,
                gate: false,
                env: 0.0,
                in_level: 0.0,
                hold: false,
                held_loud: 0.0,
                morph: 0.0,
                vib_depth: 0.0,
                vib_phase: 0.0,
                pads: [0.0; 16],
                target: Frame::default(),
                cur: Frame::default(),
                phase: [0.0; HARMONICS],
                svf_low: [0.0; NOISE_BANDS],
                svf_band: [0.0; NOISE_BANDS],
                rng: Rng(0x6aa7_0001),
                tick: 0,
            }
        }

        #[allow(dead_code)] // needs a Source row to read another app's audio; see the module notes
        /// Feed a block of mono input (guitar, voice). Its level drives loudness.
        pub fn feed_input(&mut self, input: &[f32]) {
            for x in input {
                let a = fabs(*x);
                let rate = if a > self.in_level { 0.01 } else { 0.0005 };
                self.in_level += (a - self.in_level) * rate;
            }
        }

        /// Latest harmonic gains, for a spectrum display.
        pub fn spectrum(&self) -> &[f32; HARMONICS] {
            &self.cur.harm
        }

        fn control(&mut self) {
            let mut loud = self.env;
            let ext = clamp(self.in_level * 3.0, 0.0, 1.0);
            if ext > loud {
                loud = ext;
            }
            if self.hold {
                if loud > self.held_loud {
                    self.held_loud = loud;
                }
                loud = self.held_loud;
            } else {
                self.held_loud = 0.0;
            }
            self.model.infer(self.f0, loud, self.morph, &mut self.target);
            for k in 0..HARMONICS {
                self.target.harm[k] *= 1.0 + 3.0 * self.pads[k / 2];
            }
        }
    }

    impl<M: TimbreModel> RoveSynth for Graft<M> {
        fn note_on(&mut self, note: u8, _vel: f32) {
            self.note = note;
            self.f0 = mtof(note as f32);
            self.gate = true;
        }

        fn note_off(&mut self, note: u8) {
            if note == self.note {
                self.gate = false;
            }
        }

        fn set_controls(&mut self, c: &Controls) {
            self.pads = c.pads;
            self.morph = c.joy_x * 0.5 + 0.5;
            self.vib_depth = 0.012 * clamp(c.joy_y, 0.0, 1.0);
            self.hold = c.l1;
        }

        fn render(&mut self, out: &mut [f32], channels: usize) {
            let attack = 1.0 - libm::expf(-1.0 / (0.08 * self.sr));
            let release = 1.0 - libm::expf(-1.0 / (0.3 * self.sr));
            let nyq = 0.45 * self.sr;
            for frame in out.chunks_mut(channels) {
                let t = if self.gate { 0.85 } else { 0.0 };
                self.env += (t - self.env) * if self.gate { attack } else { release };
                if self.tick == 0 {
                    self.control();
                }
                self.tick = (self.tick + 1) % CTRL_DIV;

                self.vib_phase = wrap01(self.vib_phase + 5.5 / self.sr);
                let f = self.f0 * (1.0 + self.vib_depth * sin01(self.vib_phase));
                let mut y = 0.0;
                for k in 0..HARMONICS {
                    self.cur.harm[k] += (self.target.harm[k] - self.cur.harm[k]) * 0.003;
                    let fk = f * (k + 1) as f32;
                    if fk >= nyq {
                        break;
                    }
                    self.phase[k] = wrap01(self.phase[k] + fk / self.sr);
                    y += sin01(self.phase[k]) * self.cur.harm[k];
                }
                let n = self.rng.bipolar();
                for i in 0..NOISE_BANDS {
                    self.cur.noise[i] += (self.target.noise[i] - self.cur.noise[i]) * 0.003;
                    let fc = 2.0 * libm::sinf(std::f32::consts::PI * BAND_HZ[i] / self.sr);
                    self.svf_low[i] += fc * self.svf_band[i];
                    let high = n - self.svf_low[i] - 0.7 * self.svf_band[i];
                    self.svf_band[i] += fc * high;
                    y += self.svf_band[i] * self.cur.noise[i];
                }
                let y = sat(y);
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
    Box::new(GraftApp::new())
}
