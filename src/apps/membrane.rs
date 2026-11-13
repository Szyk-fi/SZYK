//! MEMBRANE: scanned synthesis played with the 16 pads.
//!
//! An 8x8 grid of masses joined by springs is simulated at a slow "haptic"
//! rate. The oscillator does not model a string: it *scans* the surface along
//! a fixed path and uses the 64 heights as its wavetable, so the timbre is
//! whatever shape the surface currently has.
//!
//! - Pads: each pad pins the 2x2 block of masses under it at its pressure.
//! - Note on: strikes the surface (position depends on the note) and starts a voice.
//! - Joystick X: spring stiffness (how fast the timbre moves).
//! - Joystick Y: damping (how long a strike rings in the timbre).
//! - L1: freeze the surface. R1: flatten it.
//!
//! In this app (simulator wiring):
//! - A pad both plays a note (minor pentatonic up from the root) and pins
//!   the surface under it, so playing is what reshapes the timbre.
//! - Knob 1: root note (press: back to A2). Stick, L1, R1 as above.
//!
//! Not wired yet, on purpose, until it is agreed with Max: note-bus input
//! (`notes_in`), a mixer channel / audio-bus output, and modulation inputs.
//! The manifest declares none of them, so nothing claims what it can't do.

use super::szyk_kit::{fill, shade, small, title, RoveSynth, Surface, PAD_SCALE};
use crate::app::{App, Input, SlintExtra};
use crate::audio::AudioProcessor;
use crate::display::{FrameBuffer, HEIGHT, WIDTH};
use crate::util::AtomicF32;
use embedded_graphics::pixelcolor::Rgb565;
use std::sync::Arc;

const DEFAULT_ROOT: f32 = 45.0; // A2: low enough that the 64-point table still has harmonics to spare
const MIN_ROOT: f32 = 24.0;
const MAX_ROOT: f32 = 72.0;

const BG: Rgb565 = Rgb565::new(1, 3, 5);
const TITLE: Rgb565 = Rgb565::new(8, 52, 28);
const DIM: Rgb565 = Rgb565::new(9, 26, 16);
const LOW: Rgb565 = Rgb565::new(2, 10, 12);
const HIGH: Rgb565 = Rgb565::new(20, 63, 26);
const DIP: Rgb565 = Rgb565::new(24, 14, 20);

pub struct MembraneApp {
    surface: Arc<Surface>,
    root: Arc<AtomicF32>,
    /// Published by the audio thread for the screens: 0..64 the mass heights, 64..128 the wavetable being
    /// read, 128 how many pads hold a voice, 129 the output peak.
    heights: Arc<Vec<AtomicF32>>,
}

impl MembraneApp {
    pub fn new() -> Self {
        Self { surface: Surface::new(), root: Arc::new(AtomicF32::new(DEFAULT_ROOT)), heights: super::szyk_kit::scope(130) }
    }
}

impl App for MembraneApp {
    fn slint_rows(&self) -> Vec<(String, String, bool)> {
        let c = self.surface.controls();
        vec![
            ("Root".into(), format!("{:.0}", self.root.get()), false),
            ("Stiffness".into(), format!("{:.0}%", (c.joy_x * 0.5 + 0.5) * 100.0), false),
            ("Damping".into(), format!("{:.0}%", (c.joy_y * 0.5 + 0.5) * 100.0), false),
        ]
    }

    fn play_surface(&self) -> bool {
        true
    }

    fn slint_extra(&mut self) -> SlintExtra {
        let c = self.surface.controls();
        let read = |from: usize, n: usize| (from..from + n).map(|i| self.heights[i].get()).collect::<Vec<f32>>();
        SlintExtra::Szyk(super::szyk_kit::membrane_extra(&read(0, 64), &read(64, 64), c.pads, self.root.get() as u8, c.joy_x * 0.5 + 0.5, c.joy_y * 0.5 + 0.5, self.heights[128].get() as usize, self.heights[129].get()))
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
        Some(Box::new(MembraneProcessor {
            surface: Arc::clone(&self.surface),
            root: Arc::clone(&self.root),
            heights: Arc::clone(&self.heights),
            engine: engine::Membrane::new(48_000.0),
            rate: 0.0,
            held: [None; 16],
        }))
    }

    fn draw(&mut self, fb: &mut FrameBuffer) {
        fill(fb, 0, 0, WIDTH as u32, HEIGHT as u32, BG);
        title(fb, "Membrane", TITLE);
        small(fb, &format!("Root {:.0}  (knob 1)", self.root.get()), 20, 56, DIM);
        // The surface, seen from above: brighter = pushed up, magenta = pulled below rest.
        let (x0, y0, cell) = (200, 70, 30);
        for i in 0..64 {
            let h = self.heights[i].get();
            let c = if h >= 0.0 { shade(LOW, HIGH, h) } else { shade(LOW, DIP, -h) };
            fill(fb, x0 + (i % 8) as i32 * cell, y0 + (i / 8) as i32 * cell, cell as u32 - 2, cell as u32 - 2, c);
        }
        small(fb, "Pads: play + pin the surface.  Stick X: stiffness  Y: damping", 20, 328, DIM);
        small(fb, "L1: freeze   R1: flatten   Knob 1 press: root to A2", 20, 344, DIM);
    }
}

struct MembraneProcessor {
    surface: Arc<Surface>,
    root: Arc<AtomicF32>,
    heights: Arc<Vec<AtomicF32>>,
    engine: engine::Membrane,
    rate: f32,
    /// The note each pad started, so a root change mid-hold still releases the right voice.
    held: [Option<u8>; 16],
}

impl AudioProcessor for MembraneProcessor {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        if self.rate != sample_rate {
            // Plain struct, no heap: rebuilding here allocates nothing.
            self.engine = engine::Membrane::new(sample_rate);
            self.rate = sample_rate;
            self.held = [None; 16];
        }
        let c = self.surface.controls();
        let root = self.root.get() as u8;
        for i in 0..16 {
            match (c.pads[i] > 0.02, self.held[i]) {
                (true, None) => {
                    let note = root + PAD_SCALE[i];
                    self.engine.note_on(note, c.pads[i]);
                    self.held[i] = Some(note);
                }
                (false, Some(note)) => {
                    self.engine.note_off(note);
                    self.held[i] = None;
                }
                _ => {}
            }
        }
        self.engine.set_controls(&c);
        self.engine.render(buffer, channels);
        for (slot, h) in self.heights.iter().zip(self.engine.surface().iter()) {
            slot.set(*h);
        }
        for (slot, v) in self.heights[64..128].iter().zip(self.engine.table().iter()) {
            slot.set(*v);
        }
        self.heights[128].set(self.held.iter().filter(|h| h.is_some()).count() as f32);
        super::szyk_kit::publish_level(&self.heights[129], buffer);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(p: &mut Box<dyn AudioProcessor>, blocks: usize) -> Vec<f32> {
        let mut buffer = vec![0.0f32; 512];
        for _ in 0..blocks {
            p.process(&mut buffer, 1, 48_000.0);
        }
        buffer
    }

    #[test]
    fn a_held_pad_sounds_and_a_released_one_goes_quiet() {
        let mut app = MembraneApp::new();
        let mut p = app.audio_processor().unwrap();
        app.tick(&Input { grid: std::array::from_fn(|i| i == 5), ..Default::default() });
        let on = run(&mut p, 40);
        assert!(on.iter().any(|s| s.abs() > 0.01), "a held pad must be audible");
        assert!(on.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
        app.tick(&Input::default());
        let off = run(&mut p, 400);
        assert!(off.iter().all(|s| s.abs() < 0.001), "releasing every pad must decay to silence");
    }

    #[test]
    fn the_panel_shows_the_surface_the_pins_and_the_scan() {
        let mut app = MembraneApp::new();
        let mut p = app.audio_processor().unwrap();
        app.tick(&Input { grid: std::array::from_fn(|i| i == 5 || i == 10), ..Default::default() });
        run(&mut p, 40);
        let SlintExtra::Szyk(x) = app.slint_extra() else { panic!("Membrane must hand its panel over") };
        assert_eq!((x.kind, x.dials.len(), x.paths.len()), (0, 4, 3));
        assert_eq!(x.values.len(), 6, "two held pads are two pins (x, y, pressure each)");
        assert!(x.status_on && x.level > 0.01, "a sounding surface says so and shows a level");
        assert!(x.paths[2].matches('L').count() == 63, "the scan is the 64-point table");
    }

    #[test]
    fn pinning_a_second_pad_changes_the_waveform_not_just_the_level() {
        // Scanned synthesis claims the surface IS the wavetable. Prove it: same note,
        // a different pad held as well, and the normalised wave shape must differ.
        let shape = |extra: Option<usize>| {
            let mut app = MembraneApp::new();
            let mut p = app.audio_processor().unwrap();
            app.tick(&Input { grid: std::array::from_fn(|i| i == 0 || Some(i) == extra), stick: [0.0, 1.0], ..Default::default() });
            let b = run(&mut p, 300);
            let peak = b.iter().fold(0.0f32, |m, s| m.max(s.abs())).max(1e-9);
            b.iter().map(|s| s / peak).collect::<Vec<_>>()
        };
        let (a, b) = (shape(None), shape(Some(15)));
        let diff = a.iter().zip(&b).map(|(x, y)| (x - y).abs()).sum::<f32>() / a.len() as f32;
        assert!(diff > 0.02, "a second pinned pad must reshape the wave (mean difference {diff})");
    }
}

/// The engine itself. Kept free of anything simulator-specific (it only
/// uses `szyk_kit`'s math and the `RoveSynth` interface) so the same code
/// builds `no_std` for the STM32N6.
mod engine {
    use super::super::szyk_kit::libm;
    use super::super::szyk_kit::math::*;
    use super::super::szyk_kit::{Controls, RoveSynth};

    const N: usize = 8;
    const M: usize = N * N;
    const VOICES: usize = 4;
    const PHYS_DIV: u32 = 16;

    #[derive(Clone, Copy, Default)]
    struct Voice {
        note: u8,
        phase: f32,
        inc: f32,
        env: f32,
        gate: bool,
        age: u32,
    }

    pub struct Membrane {
        sr: f32,
        pos: [f32; M],
        vel: [f32; M],
        table_a: [f32; M],
        table_b: [f32; M],
        path: [u8; M],
        pads: [f32; 16],
        stiffness: f32,
        damping: f32,
        frozen: bool,
        voices: [Voice; VOICES],
        tick: u32,
        clock: u32,
    }

    impl Membrane {
        pub fn new(sample_rate: f32) -> Self {
            // Boustrophedon scan path: neighbours in the table are neighbours on the surface.
            let mut path = [0u8; M];
            let mut i = 0;
            for y in 0..N {
                for x in 0..N {
                    let xx = if y % 2 == 0 { x } else { N - 1 - x };
                    path[i] = (y * N + xx) as u8;
                    i += 1;
                }
            }
            Self {
                sr: sample_rate,
                pos: [0.0; M],
                vel: [0.0; M],
                table_a: [0.0; M],
                table_b: [0.0; M],
                path,
                pads: [0.0; 16],
                stiffness: 0.15,
                damping: 0.004,
                frozen: false,
                voices: [Voice::default(); VOICES],
                tick: 0,
                clock: 0,
            }
        }

        /// Current surface heights, row-major 8x8, for the display.
        pub fn surface(&self) -> &[f32; M] {
            &self.pos
        }

        /// The wavetable the oscillator is reading right now (the surface along the scan path, DC removed).
        pub fn table(&self) -> &[f32; M] {
            &self.table_b
        }

        fn strike(&mut self, note: u8, vel: f32) {
            let cx = (note as usize * 3) % N;
            let cy = (note as usize * 5 / 2) % N;
            for y in 0..N {
                for x in 0..N {
                    let dx = x as f32 - cx as f32;
                    let dy = y as f32 - cy as f32;
                    let w = libm::expf(-(dx * dx + dy * dy) * 0.6);
                    self.vel[y * N + x] += 0.35 * vel * w;
                }
            }
        }

        fn physics(&mut self) {
            if !self.frozen {
                let k = self.stiffness;
                let mut acc = [0.0f32; M];
                for y in 0..N {
                    for x in 0..N {
                        let i = y * N + x;
                        // Fixed rim: neighbours outside the grid sit at height 0.
                        let l = if x > 0 { self.pos[i - 1] } else { 0.0 };
                        let r = if x < N - 1 { self.pos[i + 1] } else { 0.0 };
                        let u = if y > 0 { self.pos[i - N] } else { 0.0 };
                        let d = if y < N - 1 { self.pos[i + N] } else { 0.0 };
                        acc[i] = k * (l + r + u + d - 4.0 * self.pos[i]) - 0.002 * self.pos[i];
                    }
                }
                // A held pad acts like a finger: it drags its 2x2 block to its pressure.
                for p in 0..16 {
                    let pr = self.pads[p];
                    if pr > 0.02 {
                        let (px, py) = (p % 4, p / 4);
                        for oy in 0..2 {
                            for ox in 0..2 {
                                let i = (py * 2 + oy) * N + px * 2 + ox;
                                acc[i] += 0.3 * (pr - self.pos[i]);
                                self.vel[i] *= 0.7;
                            }
                        }
                    }
                }
                let keep = 1.0 - self.damping;
                for i in 0..M {
                    self.vel[i] = (self.vel[i] + acc[i]) * keep;
                    self.pos[i] = clamp(self.pos[i] + self.vel[i], -2.0, 2.0);
                }
            }
            // Publish a new DC-free wavetable and crossfade towards it.
            self.table_a = self.table_b;
            let mut mean = 0.0;
            for i in 0..M {
                mean += self.pos[i];
            }
            mean /= M as f32;
            for i in 0..M {
                self.table_b[i] = self.pos[self.path[i] as usize] - mean;
            }
        }

        #[inline]
        fn scan(&self, phase: f32, xf: f32) -> f32 {
            let f = phase * M as f32;
            let i = f as usize % M;
            let j = (i + 1) % M;
            let t = f - libm::floorf(f);
            let a = self.table_a[i] + (self.table_a[j] - self.table_a[i]) * t;
            let b = self.table_b[i] + (self.table_b[j] - self.table_b[i]) * t;
            a + (b - a) * xf
        }
    }

    impl RoveSynth for Membrane {
        fn note_on(&mut self, note: u8, vel: f32) {
            self.strike(note, vel);
            self.clock += 1;
            // Reuse a free voice, else steal the oldest.
            let mut best = 0;
            let mut best_age = u32::MAX;
            for (i, v) in self.voices.iter().enumerate() {
                let age = if !v.gate && v.env < 0.001 { 0 } else { v.age };
                if age < best_age {
                    best_age = age;
                    best = i;
                }
            }
            let v = &mut self.voices[best];
            v.note = note;
            v.inc = mtof(note as f32) / self.sr;
            v.gate = true;
            v.age = self.clock;
        }

        fn note_off(&mut self, note: u8) {
            for v in self.voices.iter_mut() {
                if v.gate && v.note == note {
                    v.gate = false;
                }
            }
        }

        fn set_controls(&mut self, c: &Controls) {
            self.pads = c.pads;
            self.stiffness = 0.02 + 0.38 * (c.joy_x * 0.5 + 0.5);
            self.damping = 0.0005 * pow2((c.joy_y * 0.5 + 0.5) * 6.5);
            self.frozen = c.l1;
            if c.r1 {
                self.pos = [0.0; M];
                self.vel = [0.0; M];
            }
        }

        fn render(&mut self, out: &mut [f32], channels: usize) {
            let attack = 1.0 - libm::expf(-1.0 / (0.004 * self.sr));
            let release = 1.0 - libm::expf(-1.0 / (0.35 * self.sr));
            for frame in out.chunks_mut(channels) {
                if self.tick == 0 {
                    self.physics();
                }
                let xf = self.tick as f32 / PHYS_DIV as f32;
                self.tick = (self.tick + 1) % PHYS_DIV;

                for (c, s) in frame.iter_mut().enumerate() {
                    // Each output reads the surface from a different start point: free stereo width.
                    let offset = c as f32 * 0.25 / channels.max(1) as f32;
                    let mut sum = 0.0;
                    for v in self.voices.iter() {
                        if v.env > 0.0005 || v.gate {
                            sum += self.scan(wrap01(v.phase + offset), xf) * v.env;
                        }
                    }
                    *s = sat(sum * 1.6);
                }
                for v in self.voices.iter_mut() {
                    let target = if v.gate { 1.0 } else { 0.0 };
                    let rate = if v.gate { attack } else { release };
                    v.env += (target - v.env) * rate;
                    v.phase = wrap01(v.phase + v.inc);
                }
            }
        }
    }
}

// `ctx` by that exact name: build.rs finds an app by this signature's text.
pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    let _ = ctx; // nothing shared is taken yet (no note bus, mixer or modulation; see the module notes)
    Box::new(MembraneApp::new())
}
