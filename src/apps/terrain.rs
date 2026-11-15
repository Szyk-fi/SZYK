//! TERRAIN: fly a loop over a landscape; the ground under the loop is the waveform.
//!
//! This is wave terrain synthesis. There is a landscape (it wraps round at its edges; the picture samples it
//! on a 32 by 32 grid), and each voice runs round an ellipse on it once per cycle of its note. The height it passes over is
//! the sound. A small loop on a smooth slope is nearly a sine; a wide loop crosses more ridges and is brighter;
//! moving the loop somewhere else is another timbre.
//!
//! The land moves. It is four long ridges (sine waves across the grid) whose positions drift, slowly and at
//! different speeds, plus sixteen hills you can raise with the pads, which wear away again. So the same loop in
//! the same place does not sound the same a minute later.
//!
//! As a ROVE app:
//! - Pads: keys (minor pentatonic up from Root), six voices. Routed notes play it too.
//! - With L1 held, a pad instead raises a hill at that pad's place on the land, higher the longer and harder
//!   it is held.
//! - Settings: Root, Loop (the ellipse's size), Drift (how fast the land moves; 0 stops it), East, North
//!   (where the loop is). Opens with Loop selected. The stick flies the loop east-west and north-south.
//! - Stick click: the hills are levelled.
//! - R1 opens the menu. Notes, mixer channel, audio bus, jacks and modulation come from `szyk_kit`.

use super::szyk_kit::{draw_menu, fill, polyline, readout, scene, shade, show_percent, small, strip_wave, szyk_host_methods, title, Audio, Host, ParamDef, RoveSynth, PAD_SCALE};
use crate::app::{App, Input, SlintExtra};
use crate::audio::AudioProcessor;
use crate::audio_bus::AudioBus;
use crate::display::{FrameBuffer, HEIGHT, WIDTH};
use crate::mixer_bus::MixerBus;
use crate::modbus::ModBus;
use embedded_graphics::pixelcolor::Rgb565;
use std::sync::Arc;

const NAME: &str = "Terrain";
/// The picture's copy of the land: every other cell each way.
const V: usize = 16;
const LOOP_POINTS: usize = 64;

const P_ROOT: usize = 0;
const P_LOOP: usize = 1;
const P_DRIFT: usize = 2;
const P_EAST: usize = 3;
const P_NORTH: usize = 4;
static DEFS: [ParamDef; 5] = [
    ParamDef { label: "Root", lo: 24.0, hi: 60.0, default: 45.0, step: 1.0, show: super::szyk_kit::show_root },
    ParamDef { label: "Loop", lo: 0.0, hi: 100.0, default: 40.0, step: 2.0, show: show_percent },
    ParamDef { label: "Drift", lo: 0.0, hi: 100.0, default: 40.0, step: 2.0, show: show_percent },
    ParamDef { label: "East", lo: 0.0, hi: 100.0, default: 50.0, step: 2.0, show: show_percent },
    ParamDef { label: "North", lo: 0.0, hi: 100.0, default: 50.0, step: 2.0, show: show_percent },
];

// `host.scope`: the land (V x V heights), then:
const S_LOOP: usize = V * V; // ..+LOOP_POINTS: the height round the loop, which is one cycle of the waveform
const S_X: usize = S_LOOP + LOOP_POINTS; // the loop's middle, 0..1 each way, and its radius as a share of the land
const S_Y: usize = S_X + 1;
const S_R: usize = S_X + 2;
const S_VOICES: usize = S_X + 3;
const S_LEVEL: usize = S_X + 4;

const BG: Rgb565 = Rgb565::new(3, 2, 4);
const TITLE: Rgb565 = Rgb565::new(28, 40, 30);
const DIM: Rgb565 = Rgb565::new(13, 20, 16);

pub struct TerrainApp {
    host: Host,
    seed: u32,
}

impl TerrainApp {
    pub fn new(modbus: Arc<ModBus>, mixer: Arc<MixerBus>, bus: Arc<AudioBus>) -> Self {
        // The land always starts in the same place (and drifts from there), so the same note sounds the same on
        // a fresh start: nothing here is random.
        Self::seeded(modbus, mixer, bus, 31)
    }

    pub fn seeded(modbus: Arc<ModBus>, mixer: Arc<MixerBus>, bus: Arc<AudioBus>, seed: u32) -> Self {
        Self { host: Host::new(NAME, &DEFS, &[P_EAST, P_NORTH], S_LEVEL + 1, &modbus, &mixer, &bus), seed }
    }
}

/// A place on the land (0..1 each way) at height `h`, on the panel: seen from the south and above.
fn place(x: f32, y: f32, h: f32) -> (f32, f32) {
    (70.0 + x * 330.0 + (1.0 - y) * 70.0, 62.0 + y * 176.0 - h * 34.0)
}

impl App for TerrainApp {
    szyk_host_methods!();

    fn tick(&mut self, input: &Input) {
        self.host.tick(input, [P_ROOT, P_LOOP]);
    }

    fn slint_extra(&mut self) -> SlintExtra {
        if self.host.menu {
            return SlintExtra::None;
        }
        let pads = self.host.surface.controls().pads;
        let scope = &self.host.scope;
        let height = |c: usize, r: usize| scope[(r % V) * V + c % V].get();
        // The land: a line along every row and a fainter one along every column.
        let rows: String = (0..V).map(|r| polyline((0..V).map(|c| place(c as f32 / (V - 1) as f32, r as f32 / (V - 1) as f32, height(c, r))))).collect();
        let cols: String = (0..V).step_by(3).map(|c| polyline((0..V).map(|r| place(c as f32 / (V - 1) as f32, r as f32 / (V - 1) as f32, height(c, r))))).collect();
        // The loop, lying on the land: its place from the engine, its height from the same samples the voice reads.
        let (x, y, radius) = (scope[S_X].get(), scope[S_Y].get(), scope[S_R].get());
        let wave: Vec<f32> = (0..LOOP_POINTS).map(|i| scope[S_LOOP + i].get()).collect();
        let lap = polyline((0..=LOOP_POINTS).map(|i| {
            let a = i as f32 / LOOP_POINTS as f32 * std::f32::consts::TAU;
            let (px, py) = ((x + radius * a.cos()).rem_euclid(1.0), (y + radius * engine::SQUASH * a.sin()).rem_euclid(1.0));
            place(px, py, wave[i % LOOP_POINTS] + 0.06)
        }));
        // Where the loop wraps round an edge the line would cross the whole picture: break it there instead.
        let lap = {
            let mut out = String::new();
            let mut last: Option<(f32, f32)> = None;
            for part in lap.split(|ch| ch == 'M' || ch == 'L').filter(|p| !p.trim().is_empty()) {
                let mut n = part.split_whitespace().filter_map(|v| v.parse::<f32>().ok());
                if let (Some(px), Some(py)) = (n.next(), n.next()) {
                    let jump = last.is_some_and(|(lx, ly)| (lx - px).abs() + (ly - py).abs() > 60.0);
                    out.push_str(&format!("{} {px:.1} {py:.1} ", if last.is_none() || jump { "M" } else { "L" }));
                    last = Some((px, py));
                }
            }
            out
        };
        let mut marks = Vec::new();
        for (i, p) in pads.iter().enumerate() {
            if *p > 0.02 {
                let (px, py) = place((i % 4) as f32 * 0.25 + 0.125, (i / 4) as f32 * 0.25 + 0.125, 0.0);
                marks.extend([px, py, 5.0 + 6.0 * p, 0.0]);
            }
        }
        let voices = scope[S_VOICES].get() as usize;
        SlintExtra::Szyk(self.host.dress(scene(
            13,
            "TERRAIN",
            "WAVE TERRAIN \u{B7} 4 RIDGES \u{B7} 16 HILLS",
            &if voices > 0 { format!("{voices} FLYING") } else { "SILENT".to_string() },
            voices > 0,
            scope[S_LEVEL].get(),
            vec![self.host.params.dial(P_ROOT, false), self.host.params.dial(P_LOOP, true), self.host.params.dial(P_DRIFT, false), readout("PLACE", format!("{:.0} / {:.0}", x * 100.0, y * 100.0), x)],
            [cols, rows, lap, strip_wave(&wave)],
            pads,
            marks,
            "ONE LAP OF THE LOOP = ONE CYCLE OF THE SOUND",
            "PADS play   L1 + PAD raise a hill   STICK fly the loop   CLICK level the hills   R1 menu",
        )))
    }

    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        Some(Box::new(TerrainProcessor { audio: self.host.audio(), engine: engine::Terrain::new(48_000.0, self.seed), rate: 0.0, held: [None; 16] }))
    }

    fn draw(&mut self, fb: &mut FrameBuffer) {
        if self.host.menu {
            return draw_menu(fb, NAME, &self.host.params.rows(), self.host.row, BG, TITLE, DIM);
        }
        fill(fb, 0, 0, WIDTH as u32, HEIGHT as u32, BG);
        title(fb, NAME, TITLE);
        small(fb, &format!("Root {}   Loop {}", self.host.params.text(P_ROOT), self.host.params.text(P_LOOP)), 20, 56, DIM);
        for i in 0..V * V {
            let h = self.host.scope[i].get().clamp(-1.0, 1.0);
            fill(fb, 200 + (i % V) as i32 * 15, 76 + (i / V) as i32 * 15, 14, 14, shade(DIM, TITLE, 0.5 + 0.5 * h));
        }
        small(fb, "Pads: play.  L1 + pad: raise a hill.  Stick: fly the loop over the land", 20, 328, DIM);
        small(fb, "Stick click: level the hills   R1: menu", 20, 344, DIM);
    }
}

struct TerrainProcessor {
    audio: Audio,
    engine: engine::Terrain,
    rate: f32,
    /// The note each pad started, so a root change mid-hold still releases the right voice.
    held: [Option<u8>; 16],
}

impl AudioProcessor for TerrainProcessor {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        if self.rate != sample_rate {
            self.engine.set_rate(sample_rate);
            self.rate = sample_rate;
        }
        let c = self.audio.controls((P_EAST, Some(0)), (P_NORTH, Some(1)));
        let p = &self.audio.params;
        let root = crate::song_key::pad_root(p.get(P_ROOT) as u8);
        self.engine.set(self.audio.transpose(), p.norm(P_LOOP), p.norm(P_DRIFT));
        // With L1 held the pads shape the land; otherwise they are keys.
        for i in 0..16 {
            let down = c.pads[i] > 0.02 && !c.l1;
            match (down, self.held[i]) {
                (true, None) => {
                    let note = root + PAD_SCALE[crate::pad_order::rank(i)];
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
        let engine = &mut self.engine;
        self.audio.key_edges(root, |note, vel| if vel > 0 { engine.note_on(note, vel as f32 / 127.0) } else { engine.note_off(note) });
        self.engine.set_controls(&c);
        self.engine.render(buffer, channels);
        let scope = &self.audio.scope;
        self.engine.publish(&scope[..S_X]);
        let (x, y, r) = self.engine.lap();
        scope[S_X].set(x);
        scope[S_Y].set(y);
        scope[S_R].set(r);
        scope[S_VOICES].set(self.engine.sounding() as f32);
        self.audio.finish(buffer, channels, S_LEVEL);
    }
}

pub(crate) mod engine {
    use super::super::szyk_kit::libm;
    use super::super::szyk_kit::math::*;
    use super::super::szyk_kit::{Controls, RoveSynth};
    use super::{LOOP_POINTS, V};
    use crate::util::AtomicF32;

    pub const N: usize = 32;
    const VOICES: usize = 6;
    /// The loop is an ellipse: this much as tall as it is wide.
    pub const SQUASH: f32 = 0.6;
    /// The four ridges: how many times each crosses the land east-west and north-south, its height, and how
    /// fast it travels (land-widths a second at Drift 100).
    const RIDGES: [(f32, f32, f32, f32); 4] = [(1.0, 0.0, 0.42, 0.011), (0.0, 1.0, 0.3, -0.017), (2.0, 1.0, 0.2, 0.029), (1.0, -3.0, 0.12, -0.041)];

    #[derive(Clone, Copy, Default)]
    struct Voice {
        on: bool,
        held: bool,
        note: u8,
        phase: f32,
        level: f32,
        want: f32,
        /// A slow follower of this voice's height: the loop's average height is not sound.
        mean: f32,
    }

    pub struct Terrain {
        sr: f32,
        /// The picture's copy of the land (the voices work the height out exactly), and how tall each hill is.
        land: [f32; N * N],
        hills: [f32; 16],
        ridge: [f32; 4],
        /// The next row of the picture's copy to be worked out again.
        row: usize,
        voices: [Voice; VOICES],
        transpose: f32,
        size: f32,
        drift: f32,
        at: (f32, f32),
        shaping: bool,
        pads: [f32; 16],
        born: u32,
    }

    impl Terrain {
        pub fn new(sr: f32, seed: u32) -> Self {
            let mut rng = Rng(seed | 1);
            let mut t = Self { sr, land: [0.0; N * N], hills: [0.0; 16], ridge: core::array::from_fn(|_| 0.5 + 0.5 * rng.bipolar()), row: 0, voices: [Voice::default(); VOICES], transpose: 0.0, size: 0.4, drift: 0.4, at: (0.5, 0.5), shaping: false, pads: [0.0; 16], born: 0 };
            for _ in 0..N {
                t.survey();
            }
            t
        }

        pub fn set_rate(&mut self, sr: f32) {
            self.sr = sr;
        }

        pub fn set(&mut self, transpose: f32, size: f32, drift: f32) {
            self.transpose = transpose;
            self.size = size;
            self.drift = drift;
        }

        /// The loop: its middle (0..1 each way) and its radius as a share of the land's width.
        pub fn lap(&self) -> (f32, f32, f32) {
            (self.at.0, self.at.1, self.radius())
        }

        pub fn sounding(&self) -> usize {
            self.voices.iter().filter(|v| v.on).count()
        }

        fn radius(&self) -> f32 {
            0.03 + 0.42 * self.size
        }

        /// The picture's copy of the land, then the height round the loop.
        pub fn publish(&self, out: &[AtomicF32]) {
            for r in 0..V {
                for c in 0..V {
                    out[r * V + c].set(self.land[(r * 2) * N + c * 2]);
                }
            }
            for i in 0..LOOP_POINTS {
                out[V * V + i].set(self.height_at(i as f32 / LOOP_POINTS as f32));
            }
        }

        /// The land's height at a point (0..1 each way, any value: it wraps): the four ridges and whatever hills
        /// stand, worked out exactly, so a small loop is as smooth as the land is.
        fn height(&self, u: f32, v: f32) -> f32 {
            let mut h = 0.0;
            for (k, (east, north, tall, _)) in RIDGES.iter().enumerate() {
                h += tall * sin01(wrap01(east * u + north * v + self.ridge[k]));
            }
            for (p, hill) in self.hills.iter().enumerate() {
                if *hill > 0.001 {
                    // Distance to the hill's middle, the short way round each edge.
                    let (dx, dy) = (wrap01(u - (p % 4) as f32 * 0.25 - 0.125 + 0.5) - 0.5, wrap01(v - (p / 4) as f32 * 0.25 - 0.125 + 0.5) - 0.5);
                    h += hill * libm::expf(-(dx * dx + dy * dy) * 73.0);
                }
            }
            h
        }

        /// The height under the loop at `phase` (0..1 round it).
        fn height_at(&self, phase: f32) -> f32 {
            let r = self.radius();
            self.height(self.at.0 + r * sin01(phase + 0.25), self.at.1 + r * SQUASH * sin01(phase))
        }

        /// Work out four rows of the picture's copy of the land again (the whole of it every eight blocks).
        fn survey(&mut self) {
            for _ in 0..4 {
                let y = self.row;
                for x in 0..N {
                    self.land[y * N + x] = self.height(x as f32 / N as f32, y as f32 / N as f32);
                }
                self.row = (self.row + 1) % N;
            }
        }

        /// The land moves on by `dt` seconds: the ridges travel, held pads (with L1) raise their hills, and
        /// every hill wears down.
        pub fn evolve(&mut self, dt: f32) {
            for (k, (_, _, _, speed)) in RIDGES.iter().enumerate() {
                self.ridge[k] = wrap01(self.ridge[k] + speed * self.drift * dt);
            }
            for p in 0..16 {
                if self.shaping && self.pads[p] > 0.02 {
                    self.hills[p] = (self.hills[p] + self.pads[p] * 1.2 * dt).min(1.2);
                }
                // A hill is half gone in about 25 s at Drift 100 and stands for good at Drift 0.
                self.hills[p] *= 1.0 - (0.028 * self.drift * dt).min(1.0);
            }
        }
    }

    impl RoveSynth for Terrain {
        fn note_on(&mut self, note: u8, vel: f32) {
            // A free voice, or the one let go longest ago, or the oldest.
            let slot = (0..VOICES).find(|i| !self.voices[*i].on).unwrap_or_else(|| (0..VOICES).find(|i| !self.voices[*i].held).unwrap_or((self.born as usize) % VOICES));
            self.born = self.born.wrapping_add(1);
            self.voices[slot] = Voice { on: true, held: true, note, phase: 0.0, level: 0.0, want: 0.3 + 0.6 * vel, mean: self.height_at(0.0) };
        }

        fn note_off(&mut self, note: u8) {
            for v in self.voices.iter_mut().filter(|v| v.on && v.held && v.note == note) {
                v.held = false;
                v.want = 0.0;
            }
        }

        fn set_controls(&mut self, c: &Controls) {
            self.at = (0.5 + 0.5 * c.joy_x, 0.5 + 0.5 * c.joy_y);
            self.shaping = c.l1;
            self.pads = c.pads;
            if c.r1 {
                self.hills = [0.0; 16];
            }
        }

        fn render(&mut self, out: &mut [f32], channels: usize) {
            let channels = channels.max(1);
            self.evolve((out.len() / channels) as f32 / self.sr);
            self.survey();
            let r = self.radius();
            let (cx, cy) = self.at;
            for frame in out.chunks_mut(channels) {
                let mut s = 0.0;
                for i in 0..VOICES {
                    let v = self.voices[i];
                    if !v.on {
                        continue;
                    }
                    let f = mtof(v.note as f32 + self.transpose).min(self.sr * 0.25);
                    let phase = wrap01(v.phase + f / self.sr);
                    let h = self.height(cx + r * sin01(phase + 0.25), cy + r * SQUASH * sin01(phase));
                    let v = &mut self.voices[i];
                    v.phase = phase;
                    v.mean += (h - v.mean) * 0.0008;
                    v.level += (v.want - v.level) * if v.want > v.level { 0.004 } else { 0.0003 };
                    if !v.held && v.level < 0.0005 {
                        v.on = false;
                    }
                    s += (h - v.mean) * v.level;
                }
                let s = sat(s * 0.55);
                let s = if s.is_finite() { s } else { 0.0 };
                for o in frame.iter_mut() {
                    *o = s;
                }
            }
            if !self.land.iter().all(|h| h.is_finite()) {
                self.hills = [0.0; 16];
                self.ridge = [0.0; 4];
            }
        }
    }
}

// `ctx` by that exact name: build.rs finds an app by this signature's text.
pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    Box::new(TerrainApp::new(ctx.get(), ctx.get(), ctx.get()))
}

#[cfg(test)]
mod tests {
    use super::engine::Terrain;
    use super::*;
    use super::super::szyk_kit::Controls;

    fn new_app() -> TerrainApp {
        TerrainApp::seeded(Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()), 31)
    }

    /// A second of one note with the loop at (x, y) and this size, the land standing still.
    fn tone(size: f32, x: f32, y: f32) -> Vec<f32> {
        let mut e = Terrain::new(48_000.0, 31);
        e.set(0.0, size, 0.0);
        e.set_controls(&Controls { joy_x: x, joy_y: y, ..Default::default() });
        e.note_on(57, 1.0); // 220 Hz
        let mut out = vec![0.0f32; 48_000];
        for b in out.chunks_mut(480) {
            e.render(b, 1);
        }
        out[24_000..].to_vec()
    }

    fn band(b: &[f32], hz: f32) -> f32 {
        let (mut re, mut im) = (0.0f32, 0.0f32);
        for (i, s) in b.iter().enumerate() {
            let a = std::f32::consts::TAU * hz * i as f32 / 48_000.0;
            re += s * a.cos();
            im += s * a.sin();
        }
        (re * re + im * im).sqrt() / b.len() as f32
    }

    /// How much of the sound is in its upper harmonics: the fourth to the twelfth against all twelve.
    fn brightness(b: &[f32]) -> f32 {
        (4..=12).map(|h| band(b, 220.0 * h as f32)).sum::<f32>() / (1..=12).map(|h| band(b, 220.0 * h as f32)).sum::<f32>().max(1e-9)
    }

    #[test]
    fn one_lap_of_the_loop_is_one_cycle_of_the_note() {
        let t = tone(0.4, 0.0, 0.0);
        assert!(t.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
        assert!(band(&t, 220.0) > 0.01, "audible at the note: {}", band(&t, 220.0));
        assert!(band(&t, 220.0) > 8.0 * band(&t, 233.0) && band(&t, 220.0) > 8.0 * band(&t, 207.0), "and in tune");
        // Every bit of it is at a harmonic of the note: nothing between them.
        assert!(band(&t, 330.0) < band(&t, 220.0) * 0.05 && band(&t, 550.0) < band(&t, 220.0) * 0.05);
    }

    #[test]
    fn a_wider_loop_is_brighter_and_another_place_is_another_timbre() {
        let (small, wide) = (brightness(&tone(0.05, 0.0, 0.0)), brightness(&tone(1.0, 0.0, 0.0)));
        assert!(small < 0.02 && wide > 0.1, "upper harmonics: wide {wide} against small {small}");
        let spectrum = |x: f32, y: f32| {
            let t = tone(0.5, x, y);
            let s: Vec<f32> = (1..=8).map(|h| band(&t, 220.0 * h as f32)).collect();
            let sum = s.iter().sum::<f32>();
            s.iter().map(|v| v / sum).collect::<Vec<f32>>()
        };
        let (here, there) = (spectrum(-0.6, -0.4), spectrum(0.5, 0.7));
        let apart = here.iter().zip(&there).map(|(a, b)| (a - b).abs()).sum::<f32>();
        assert!(apart > 0.2, "the same note over different ground: {apart}");
    }

    #[test]
    fn the_land_drifts_stands_still_at_drift_zero_and_hills_rise_and_wear_away() {
        let snapshot = |e: &Terrain| {
            let scope: Vec<crate::util::AtomicF32> = (0..V * V + LOOP_POINTS).map(|_| crate::util::AtomicF32::new(0.0)).collect();
            e.publish(&scope);
            scope.iter().take(V * V).map(|s| s.get()).collect::<Vec<f32>>()
        };
        let moved = |drift: f32| {
            let mut e = Terrain::new(48_000.0, 31);
            e.set(0.0, 0.4, drift);
            let before = snapshot(&e);
            let mut b = vec![0.0f32; 4800];
            for _ in 0..300 {
                e.render(&mut b, 1); // thirty seconds
            }
            before.iter().zip(snapshot(&e)).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max)
        };
        assert_eq!(moved(0.0), 0.0, "Drift 0: the land does not move");
        assert!(moved(1.0) > 0.2, "Drift 100: it has moved on in half a minute: {}", moved(1.0));

        // L1 + pad 5 raises a hill at that pad's place (a quarter in from the west, three eighths down).
        let mut e = Terrain::new(48_000.0, 31);
        e.set(0.0, 0.4, 0.5);
        let flat = snapshot(&e);
        let mut c = Controls { l1: true, ..Default::default() };
        c.pads[5] = 1.0;
        let mut b = vec![0.0f32; 4800];
        for _ in 0..20 {
            e.set_controls(&c);
            e.render(&mut b, 1);
        }
        let cell = (V * 3 / 8) * V + V * 3 / 8;
        let raised = snapshot(&e)[cell] - flat[cell];
        assert!(raised > 0.5, "a hill under the pad: {raised}");
        e.set_controls(&Controls { r1: true, ..Default::default() });
        for _ in 0..10 {
            e.set_controls(&Controls::default());
            e.render(&mut b, 1);
        }
        assert!((snapshot(&e)[cell] - flat[cell]).abs() < 0.15, "a stick click levels it");
    }

    #[test]
    fn six_voices_and_a_storm_of_controls_stay_finite() {
        let mut e = Terrain::new(48_000.0, 9);
        let mut seed = 23u32;
        let mut next = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as f32 / 16_777_216.0
        };
        let mut out = vec![0.0f32; 512];
        for i in 0..1500 {
            let mut c = Controls::default();
            for p in c.pads.iter_mut() {
                *p = if next() > 0.5 { next() } else { 0.0 };
            }
            c.joy_x = next() * 2.0 - 1.0;
            c.joy_y = next() * 2.0 - 1.0;
            c.l1 = next() > 0.5;
            c.r1 = next() > 0.95;
            e.set(next() * 48.0 - 24.0, next(), next());
            e.set_rate([22_050.0, 48_000.0, 96_000.0][i % 3]);
            if next() > 0.4 {
                e.note_on((next() * 127.0) as u8, next());
            }
            if next() > 0.5 {
                e.note_off((next() * 127.0) as u8);
            }
            e.set_controls(&c);
            e.render(&mut out, 2);
            assert!(out.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
            assert!(e.sounding() <= 6);
        }
    }

    #[test]
    fn the_app_is_silent_when_opened_plays_from_pads_and_notes_and_has_its_panel() {
        let mut app = new_app();
        let mut p = app.audio_processor().unwrap();
        let mut b = vec![0.0f32; 1024];
        let mut peak = |app: &mut TerrainApp, input: &Input, blocks: usize| {
            let mut m = 0.0f32;
            for _ in 0..blocks {
                app.tick(input);
                p.process(&mut b, 2, 48_000.0);
                m = m.max(b.iter().fold(0.0, |m, s| m.max(s.abs())));
            }
            m
        };
        assert_eq!(peak(&mut app, &Input::default(), 100), 0.0, "nothing held: silent");
        assert!(peak(&mut app, &Input { grid: std::array::from_fn(|i| i == 6), ..Default::default() }, 40) > 0.03, "a pad plays");
        let SlintExtra::Szyk(x) = app.slint_extra() else { panic!("the panel") };
        assert_eq!((x.kind, x.dials.len(), x.paths.len(), x.status.as_str()), (13, 4, 4, "1 FLYING"));
        let shaping = Input { grid: std::array::from_fn(|i| i == 6), shoulders: [true, false], ..Default::default() };
        peak(&mut app, &shaping, 150);
        assert!(peak(&mut app, &shaping, 50) < 0.002, "with L1 the pad shapes the land and the note ends");
        let mut keys = crate::app::MidiKeys::default();
        keys.0[57] = 100;
        assert!(peak(&mut app, &Input { midi_keys: keys, ..Default::default() }, 40) > 0.03, "a routed note plays");
        peak(&mut app, &Input::default(), 150);
        assert!(peak(&mut app, &Input::default(), 50) < 0.002, "let go: it fades out");
        app.tick(&Input { shoulder_press: [false, true], ..Default::default() });
        assert!(app.host.menu && matches!(app.slint_extra(), SlintExtra::None));
    }
}
