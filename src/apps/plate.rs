//! PLATE: a square metal plate, built from its resonant modes and played with the 16 pads.
//!
//! The plate is 36 resonators, one per mode (m, n) of a simply supported square plate, m and n from 1 to 6.
//! Mode (m, n) rings at (m^2 + n^2) / 2 times the fundamental and has the shape sin(m pi x) sin(n pi y), so where
//! the plate is struck decides how hard each mode is hit, and where it is listened to decides how loud each one
//! is heard. That is all the synthesis there is: no samples, no filters.
//!
//! As a ROVE app:
//! - The 4 x 4 pads are 16 places on the plate. A press strikes it there; holding the pad keeps rubbing it there
//!   (a little noise, scaled by pressure), so a held pad sustains and shimmers instead of dying away.
//! - Routed notes strike it too (each note at its own fixed place) and retune the whole plate to the note.
//! - Settings: Root, Decay, Material (how much faster the high modes die: glass to wood), Pickup X, Pickup Y.
//!   Opens with Decay selected. The stick pushes the pickup around the plate.
//! - L1: a palm on the plate (damps it while held). Stick click: one hit in the middle.
//! - R1 opens the menu. Notes, mixer channel, audio bus, jacks and modulation come from `szyk_kit`.
//!
//! The picture is the sand on the plate, in slow motion: the 36 modes at the levels the audio thread publishes,
//! turning at their true ratios but far slower, with a grain wherever the plate is passing through rest. The
//! levels and ratios are the sound's; the slowing down is the only liberty.

use super::szyk_kit::{draw_menu, fill, readout, scene, show_percent, small, szyk_host_methods, title, Audio, Host, ParamDef, RoveSynth};
use crate::app::{App, Input, SlintExtra};
use crate::audio::AudioProcessor;
use crate::audio_bus::AudioBus;
use crate::display::{FrameBuffer, HEIGHT, WIDTH};
use crate::mixer_bus::MixerBus;
use crate::modbus::ModBus;
use embedded_graphics::pixelcolor::Rgb565;
use std::sync::Arc;

const NAME: &str = "Plate";

const P_ROOT: usize = 0;
const P_DECAY: usize = 1;
const P_MATERIAL: usize = 2;
const P_PX: usize = 3;
const P_PY: usize = 4;
static DEFS: [ParamDef; 5] = [
    ParamDef { label: "Root", lo: 24.0, hi: 72.0, default: 43.0, step: 1.0, show: super::szyk_kit::show_root },
    ParamDef { label: "Decay", lo: 0.0, hi: 100.0, default: 56.0, step: 2.0, show: show_percent },
    ParamDef { label: "Material", lo: 0.0, hi: 100.0, default: 36.0, step: 2.0, show: show_percent },
    // Off centre by default: in the exact middle every even mode is silent.
    ParamDef { label: "Pickup X", lo: 0.0, hi: 100.0, default: 30.0, step: 2.0, show: show_percent },
    ParamDef { label: "Pickup Y", lo: 0.0, hi: 100.0, default: 38.0, step: 2.0, show: show_percent },
];

// `host.scope`: 0..36 the mode levels, then:
const S_PX: usize = 36;
const S_PY: usize = 37;
const S_LEVEL: usize = 38;

const BG: Rgb565 = Rgb565::new(1, 3, 4);
const TITLE: Rgb565 = Rgb565::new(27, 54, 31);
const DIM: Rgb565 = Rgb565::new(12, 26, 16);

/// Where pad `i` is on the plate (0..1 each way, row-major, pad 0 top-left).
fn pad_place(i: usize) -> (f32, f32) {
    ((i % 4) as f32 * 0.25 + 0.125, (i / 4) as f32 * 0.25 + 0.125)
}

pub struct PlateApp {
    host: Host,
    /// The slide (`slide_kit`).
    slide: Option<crate::ui_kit::slide_kit::Slide>,
    /// Seconds of screen time, for the slow-motion picture. UI thread only.
    clock: f32,
}

impl PlateApp {
    /// What the slide's pictures read besides the settings: the 36 mode levels and the output level.
    fn slide_live(&self) -> crate::ui_kit::slide_kit::Live {
        let levels: Vec<f32> = (0..36).map(|i| self.host.scope[i].get()).collect();
        crate::ui_kit::slide_kit::Live { meters: vec![("Level".into(), self.host.scope[S_LEVEL].get())], lanes: vec![levels], ..Default::default() }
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

    pub fn new(modbus: Arc<ModBus>, mixer: Arc<MixerBus>, bus: Arc<AudioBus>) -> Self {
        Self { host: Host::new(NAME, &DEFS, &[P_PX, P_PY], 39, &modbus, &mixer, &bus), slide: Some(crate::ui_kit::slide_kit::Slide::new(&super::plate_slide::SPEC)), clock: 0.0 }
    }

    /// The sand: the plate in slow motion. Each mode is drawn at the level the audio thread reports, turning at
    /// its true ratio to the others but about a thousand times slower (`clock`), and a grain lies wherever that
    /// shape is passing through rest: the lines are the plate's nodal lines at that slowed instant. A still
    /// plate keeps all its sand.
    fn sand(levels: &[f32], clock: f32) -> String {
        const G: usize = 40;
        let mut shape = [[0.0f32; G]; 6];
        for (m, row) in shape.iter_mut().enumerate() {
            for (g, v) in row.iter_mut().enumerate() {
                *v = ((m + 1) as f32 * std::f32::consts::PI * (g as f32 + 0.5) / G as f32).sin();
            }
        }
        let turn: Vec<f32> = (0..36usize).map(|k| {
            let ratio = (((k % 6 + 1).pow(2) + (k / 6 + 1).pow(2)) as f32) * 0.5;
            levels[k] * (std::f32::consts::TAU * clock * ratio * 0.12).cos()
        }).collect();
        let mut field = [[0.0f32; G]; G];
        let mut top = 0.0f32;
        for (gy, row) in field.iter_mut().enumerate() {
            for (gx, v) in row.iter_mut().enumerate() {
                let mut d = 0.0;
                for (k, t) in turn.iter().enumerate() {
                    d += t * shape[k % 6][gx] * shape[k / 6][gy];
                }
                *v = d.abs();
                top = top.max(d.abs());
            }
        }
        let still = levels.iter().map(|l| l * l).sum::<f32>() < 1e-5;
        let mut d = String::new();
        for (gy, row) in field.iter().enumerate() {
            for (gx, power) in row.iter().enumerate() {
                if still || *power < top * 0.05 {
                    // A fixed scatter per grain, so the sand does not sit on a ruled grid.
                    let h = (gx * 73 + gy * 151) % 17;
                    let x = 135.0 + (gx as f32 + 0.5) * 250.0 / G as f32 + (h % 5) as f32 * 0.7 - 1.4;
                    let y = 6.0 + (gy as f32 + 0.5) * 250.0 / G as f32 + (h / 5) as f32 * 0.8 - 1.2;
                    d.push_str(&format!("M {x:.1} {y:.1} l 1.8 0 "));
                }
            }
        }
        d
    }
}

impl App for PlateApp {
    szyk_host_methods!();

    crate::slide_app_hooks!();

    fn tick(&mut self, input: &Input) {
        self.clock += 1.0 / 60.0;
        if let Some(mut s) = self.slide.take() {
            self.host.tick_slide(input, [P_ROOT, P_DECAY], &mut s);
            self.slide = Some(s);
            return;
        }
        self.host.tick(input, [P_ROOT, P_DECAY]);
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
        let levels: Vec<f32> = (0..36).map(|i| self.host.scope[i].get()).collect();
        let energy = levels.iter().map(|l| l * l).sum::<f32>().sqrt();
        // The plate's edge and the 4 x 4 pad lines.
        let mut edge = String::from("M 135 6 L 385 6 L 385 256 L 135 256 Z ");
        for i in 1..4 {
            let t = i as f32 * 62.5;
            edge.push_str(&format!("M {:.1} 6 l 0 6 M {:.1} 250 l 0 6 M 135 {:.1} l 6 0 M 379 {:.1} l 6 0 ", 135.0 + t, 135.0 + t, 6.0 + t, 6.0 + t));
        }
        let (px, py) = (135.0 + self.host.scope[S_PX].get() * 250.0, 6.0 + self.host.scope[S_PY].get() * 250.0);
        let pickup = format!("M {:.1} {py:.1} L {:.1} {py:.1} M {px:.1} {:.1} L {px:.1} {:.1}", px - 9.0, px + 9.0, py - 9.0, py + 9.0);
        // The strip: the 36 modes from low to high, each as tall as it is ringing.
        let mut order: Vec<usize> = (0..36).collect();
        order.sort_by_key(|k| (k % 6 + 1).pow(2) + (k / 6 + 1).pow(2));
        let top = levels.iter().cloned().fold(0.02f32, f32::max);
        let modes: String = order.iter().enumerate().map(|(i, k)| format!("M {x:.1} 50 L {x:.1} {y:.1} ", x = 8.0 + i as f32 * 14.4, y = 50.0 - levels[*k] / top * 46.0)).collect();
        let mut marks = vec![px, py, 5.0, 2.0];
        for (i, p) in pads.iter().enumerate() {
            if *p > 0.02 {
                let (x, y) = pad_place(i);
                marks.extend([135.0 + x * 250.0, 6.0 + y * 250.0, 8.0 + 10.0 * p, 0.0]);
            }
        }
        SlintExtra::Szyk(self.host.dress(scene(
            4,
            "PLATE",
            "MODAL PLATE \u{B7} 36 MODES",
            if energy > 0.01 { "RINGING" } else { "AT REST" },
            energy > 0.01,
            self.host.scope[S_LEVEL].get(),
            vec![self.host.params.dial(P_ROOT, false), self.host.params.dial(P_DECAY, true), self.host.params.dial(P_MATERIAL, false), readout("PICKUP", format!("{:.0} / {:.0}", self.host.scope[S_PX].get() * 100.0, self.host.scope[S_PY].get() * 100.0), self.host.scope[S_PX].get())],
            [edge, Self::sand(&levels, self.clock), pickup, modes],
            pads,
            marks,
            "MODES \u{B7} LOW TO HIGH",
            "PADS strike + rub   STICK pickup   L1 damp   CLICK centre hit   R1 menu",
        )))
    }

    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        Some(Box::new(PlateProcessor { audio: self.host.audio(), engine: engine::Plate::new(48_000.0), rate: 0.0, down: [false; 16] }))
    }

    fn draw(&mut self, fb: &mut FrameBuffer) {
        if self.host.menu {
            return draw_menu(fb, NAME, &self.host.params.rows(), self.host.row, BG, TITLE, DIM);
        }
        fill(fb, 0, 0, WIDTH as u32, HEIGHT as u32, BG);
        title(fb, NAME, TITLE);
        small(fb, &format!("Root {}   Decay {}", self.host.params.text(P_ROOT), self.host.params.text(P_DECAY)), 20, 56, DIM);
        // The 36 modes as a 6 x 6 block, brighter = ringing harder.
        for k in 0..36 {
            let l = (self.host.scope[k].get() * 3.0).min(1.0);
            fill(fb, 200 + (k % 6) as i32 * 40, 80 + (k / 6) as i32 * 40, 38, 38, super::szyk_kit::shade(DIM, TITLE, l));
        }
        small(fb, "Pads: strike + rub the plate there.  Stick: move the pickup", 20, 328, DIM);
        small(fb, "L1: damp   Stick click: centre hit   R1: menu", 20, 344, DIM);
    }
}

struct PlateProcessor {
    audio: Audio,
    engine: engine::Plate,
    rate: f32,
    down: [bool; 16],
}

impl AudioProcessor for PlateProcessor {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        if self.rate != sample_rate {
            self.engine = engine::Plate::new(sample_rate); // plain struct, no heap
            self.rate = sample_rate;
        }
        let c = self.audio.controls((P_PX, Some(0)), (P_PY, Some(1)));
        let root = crate::song_key::pad_root(self.audio.params.get(P_ROOT) as u8);
        let engine = &mut self.engine;
        self.audio.key_edges(root, |note, vel| if vel > 0 { engine.note_on(note, vel as f32 / 127.0) });
        // The plate is tuned to the lowest routed note while one is held, else to Root.
        let pitch = self.audio.lowest_held().unwrap_or(root) as f32 + self.audio.transpose();
        self.engine.tune(pitch, self.audio.params.norm(P_DECAY), self.audio.params.norm(P_MATERIAL));
        for i in 0..16 {
            let now = c.pads[i] > 0.02;
            if now && !self.down[i] {
                let (x, y) = pad_place(i);
                self.engine.strike(x, y, c.pads[i]);
            }
            self.down[i] = now;
        }
        self.engine.set_controls(&c);
        self.engine.render(buffer, channels);
        let scope = &self.audio.scope;
        for (slot, l) in scope.iter().zip(self.engine.levels().iter()) {
            slot.set(*l);
        }
        let (px, py) = self.engine.pickup();
        scope[S_PX].set(px);
        scope[S_PY].set(py);
        self.audio.finish(buffer, channels, S_LEVEL);
    }
}

mod engine {
    use super::super::szyk_kit::libm;
    use super::super::szyk_kit::math::*;
    use super::super::szyk_kit::{Controls, RoveSynth};

    const MODES: usize = 36;
    const PI: f32 = core::f32::consts::PI;

    #[derive(Clone, Copy, Default)]
    struct Mode {
        /// A decaying rotation: (re, im) turns by the mode's angle every sample and shrinks by `r`.
        re: f32,
        im: f32,
        cos: f32,
        sin: f32,
        r: f32,
        /// How loud the pickup hears this mode, and how hard the held pads rub it.
        hear: f32,
        rub: f32,
        live: bool,
    }

    pub struct Plate {
        sr: f32,
        modes: [Mode; MODES],
        levels: [f32; MODES],
        pitch: f32,
        decay: f32,
        material: f32,
        pick: (f32, f32),
        damped: bool,
        rng: Rng,
    }

    fn shape(k: usize, x: f32, y: f32) -> f32 {
        libm::sinf((k % 6 + 1) as f32 * PI * x) * libm::sinf((k / 6 + 1) as f32 * PI * y)
    }

    fn ratio(k: usize) -> f32 {
        (((k % 6 + 1) * (k % 6 + 1) + (k / 6 + 1) * (k / 6 + 1)) as f32) * 0.5
    }

    impl Plate {
        pub fn new(sr: f32) -> Self {
            let mut p = Self { sr, modes: [Mode::default(); MODES], levels: [0.0; MODES], pitch: -1.0, decay: -1.0, material: -1.0, pick: (0.30, 0.38), damped: false, rng: Rng(0x9E37_79B9) };
            p.tune(43.0, 0.56, 0.36);
            p.hear();
            p
        }

        /// Pitch of the lowest mode (a note number), decay and material (0..1). Cheap when nothing changed.
        pub fn tune(&mut self, pitch: f32, decay: f32, material: f32) {
            if pitch == self.pitch && decay == self.decay && material == self.material {
                return;
            }
            self.pitch = pitch;
            self.decay = decay;
            self.material = material;
            self.coefficients();
        }

        fn coefficients(&mut self) {
            let f0 = mtof(self.pitch);
            // 0.3 s to 12 s for the lowest mode; material makes the high modes die up to 12 times sooner per octave-ish.
            let seconds = 0.3 * libm::powf(40.0, self.decay);
            for (k, m) in self.modes.iter_mut().enumerate() {
                let f = f0 * ratio(k);
                m.live = f < self.sr * 0.45;
                let w = 2.0 * PI * f / self.sr;
                m.cos = libm::cosf(w);
                m.sin = libm::sinf(w);
                let t = seconds / (1.0 + (ratio(k) - 1.0) * (0.05 + 1.2 * self.material));
                let t = if self.damped { t.min(0.05) } else { t };
                m.r = libm::expf(-1.0 / (t * self.sr));
            }
        }

        fn hear(&mut self) {
            for (k, m) in self.modes.iter_mut().enumerate() {
                m.hear = shape(k, self.pick.0, self.pick.1);
            }
        }

        /// Hit the plate at (x, y), 0..1 each way.
        pub fn strike(&mut self, x: f32, y: f32, vel: f32) {
            for (k, m) in self.modes.iter_mut().enumerate() {
                if m.live {
                    // Higher modes take less of a soft hit, as a soft mallet would give.
                    m.re += vel * shape(k, x, y) / libm::sqrtf(ratio(k));
                }
            }
        }

        pub fn levels(&self) -> &[f32; MODES] {
            &self.levels
        }

        pub fn pickup(&self) -> (f32, f32) {
            self.pick
        }
    }

    impl RoveSynth for Plate {
        /// A routed note hits the plate at a place of its own (the same place every time for the same note).
        fn note_on(&mut self, note: u8, vel: f32) {
            let x = 0.12 + 0.76 * wrap01(note as f32 * 0.381_966);
            let y = 0.12 + 0.76 * wrap01(note as f32 * 0.618_034 + 0.5);
            self.strike(x, y, vel);
        }

        fn note_off(&mut self, _note: u8) {}

        fn set_controls(&mut self, c: &Controls) {
            let pick = (0.5 + 0.44 * c.joy_x, 0.5 + 0.44 * c.joy_y);
            if pick != self.pick {
                self.pick = pick;
                self.hear();
            }
            if c.l1 != self.damped {
                self.damped = c.l1;
                self.coefficients();
            }
            if c.r1 {
                self.strike(0.5, 0.5, 0.9);
            }
            for (k, m) in self.modes.iter_mut().enumerate() {
                let mut rub = 0.0;
                for (i, p) in c.pads.iter().enumerate() {
                    if *p > 0.02 {
                        rub += p * shape(k, (i % 4) as f32 * 0.25 + 0.125, (i / 4) as f32 * 0.25 + 0.125);
                    }
                }
                m.rub = rub * 0.0035 / libm::sqrtf(ratio(k));
            }
        }

        fn render(&mut self, out: &mut [f32], channels: usize) {
            let channels = channels.max(1);
            for frame in out.chunks_mut(channels) {
                let noise = self.rng.bipolar();
                let mut s = 0.0;
                for m in self.modes.iter_mut() {
                    if !m.live {
                        continue;
                    }
                    let re = m.r * (m.re * m.cos - m.im * m.sin) + noise * m.rub;
                    let im = m.r * (m.re * m.sin + m.im * m.cos);
                    m.re = re;
                    m.im = im;
                    s += im * m.hear;
                }
                let s = sat(s * 0.35);
                for o in frame.iter_mut() {
                    *o = s;
                }
            }
            for (l, m) in self.levels.iter_mut().zip(self.modes.iter_mut()) {
                let mag = libm::sqrtf(m.re * m.re + m.im * m.im);
                if !mag.is_finite() {
                    m.re = 0.0;
                    m.im = 0.0;
                }
                // Denormals cost time on some CPUs and nothing is audible down there.
                if mag < 1e-9 {
                    m.re = 0.0;
                    m.im = 0.0;
                }
                *l = if mag.is_finite() { mag } else { 0.0 };
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn new_app() -> PlateApp {
        let mut a = PlateApp::new(Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()));
        a.slide = None; // these tests drive the menu and its panel; the slide has its own tests
        a
    }

    fn run(p: &mut Box<dyn AudioProcessor>, blocks: usize) -> Vec<f32> {
        let mut buffer = vec![0.0f32; 512];
        for _ in 0..blocks {
            p.process(&mut buffer, 1, 48_000.0);
        }
        buffer
    }

    fn peak(b: &[f32]) -> f32 {
        b.iter().fold(0.0, |m, s| m.max(s.abs()))
    }

    #[test]
    fn a_struck_pad_rings_and_dies_away_and_a_held_one_keeps_sounding() {
        let mut app = new_app();
        let mut p = app.audio_processor().unwrap();
        app.tick(&Input { grid: std::array::from_fn(|i| i == 5), ..Default::default() });
        let hit = run(&mut p, 4);
        assert!(peak(&hit) > 0.02 && hit.iter().all(|s| s.is_finite() && s.abs() <= 1.0), "a strike must be audible and in range");
        let held = run(&mut p, 1500);
        assert!(peak(&held) > 0.003, "a held pad keeps rubbing the plate: {}", peak(&held));
        app.tick(&Input::default());
        app.host.params.set(P_DECAY, 0.0);
        let after = run(&mut p, 1500);
        assert!(peak(&after) < 0.001, "let go, the plate dies away: {}", peak(&after));
    }

    #[test]
    fn where_it_is_struck_changes_which_modes_ring() {
        let levels = |pad: usize| {
            let mut app = new_app();
            let mut p = app.audio_processor().unwrap();
            app.tick(&Input { grid: std::array::from_fn(|i| i == pad), ..Default::default() });
            run(&mut p, 2);
            (0..36).map(|k| app.host.scope[k].get()).collect::<Vec<f32>>()
        };
        let (corner, middle) = (levels(0), levels(5));
        // Mode (1,1) is strongest near the middle; a corner hit favours the high modes instead.
        assert!(middle[0] > corner[0] * 1.5, "the lowest mode: middle {} corner {}", middle[0], corner[0]);
        let high = |l: &[f32]| l[21..].iter().sum::<f32>() / l[0];
        assert!(high(&corner) > high(&middle), "a corner hit is brighter");
    }

    #[test]
    fn the_modes_sit_at_the_plate_ratios() {
        // Mode (1,1) alone: the middle of the plate excites it and (odd, odd) modes only; read the lowest by counting cycles.
        let mut e = engine::Plate::new(48_000.0);
        e.tune(57.0, 0.3, 1.0); // A3 = 220 Hz, high modes dying fast
        e.strike(0.5, 0.5, 1.0);
        let mut out = vec![0.0f32; 48_000];
        e.render(&mut out, 1);
        let tail = &out[24_000..];
        let crossings = tail.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count();
        assert!((crossings as f32 * 2.0 - 220.0).abs() < 6.0, "the lowest mode rings at the note: {} Hz", crossings * 2);
    }

    #[test]
    fn a_palm_damps_it_and_a_routed_note_strikes_and_retunes_it() {
        let mut app = new_app();
        let mut p = app.audio_processor().unwrap();
        let mut keys = crate::app::MidiKeys::default();
        keys.0[60] = 100;
        app.tick(&Input { midi_keys: keys, ..Default::default() });
        assert!(peak(&run(&mut p, 4)) > 0.02, "a routed note strikes the plate");
        app.tick(&Input { shoulders: [true, false], ..Default::default() });
        assert!(peak(&run(&mut p, 60)) < 0.001, "L1 damps it within a fraction of a second");
    }

    #[test]
    fn a_storm_of_strikes_stays_finite_and_in_range() {
        let mut e = engine::Plate::new(48_000.0);
        let mut seed = 7u32;
        let mut next = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as f32 / 16_777_216.0
        };
        let mut out = vec![0.0f32; 256];
        for _ in 0..600 {
            let mut c = super::super::szyk_kit::Controls::default();
            for p in c.pads.iter_mut() {
                *p = if next() > 0.5 { next() } else { 0.0 };
            }
            c.joy_x = next() * 2.0 - 1.0;
            c.joy_y = next() * 2.0 - 1.0;
            c.l1 = next() > 0.9;
            c.r1 = next() > 0.8;
            e.tune(24.0 + next() * 60.0, next(), next());
            for _ in 0..4 {
                e.strike(next(), next(), 1.0);
            }
            e.set_controls(&c);
            e.render(&mut out, 1);
            assert!(out.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
        }
    }

    #[test]
    fn the_menu_dials_and_saved_settings_work() {
        let mut app = new_app();
        app.tick(&Input { shoulder_press: [false, true], ..Default::default() });
        assert!(app.host.menu && matches!(app.slint_extra(), SlintExtra::None), "R1 opens the menu");
        app.tick(&Input { shoulder_press: [false, true], ..Default::default() });
        let SlintExtra::Szyk(x) = app.slint_extra() else { panic!("the panel") };
        assert_eq!((x.kind, x.dials.len(), x.paths.len()), (4, 4, 4));
        app.adjust_setting(P_DECAY, 3);
        let saved = app.instance_params();
        let mut other = new_app();
        other.restore_params(&saved);
        assert_eq!(other.host.params.get(P_DECAY), app.host.params.get(P_DECAY));
        assert!(app.reset_setting("Decay") && app.host.params.get(P_DECAY) == 56.0);
    }
}

// `ctx` by that exact name: build.rs finds an app by this signature's text.
pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    Box::new(PlateApp::new(ctx.get(), ctx.get(), ctx.get()))
}

/// A fresh app for the slide's tests.
#[cfg(test)]
pub fn slide_test_app() -> PlateApp {
    PlateApp::new(Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()))
}

/// The name of setting `i` (the slide's tests check their indices against it).
#[cfg(test)]
pub fn control_name(i: usize) -> &'static str {
    DEFS[i].label
}
