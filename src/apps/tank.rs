//! TANK: a wave tank you play. What you see moving is what you hear.
//!
//! A sheet of water, 40 by 26 cells, obeys the wave equation (each cell is pulled towards the average of its four
//! neighbours; the standard finite-difference scheme). The edges and any walls you build reflect. Sixteen wave
//! makers sit under the pads: a held pad drives the water there at that pad's pitch, as hard as the pressure,
//! and a new press also drops a pebble. Two microphones a little apart listen to the surface, one for each
//! speaker. So the sound is the makers' tones as the tank passes them on: delayed by distance, coloured by the
//! tank's own resonances, shadowed by walls, beating where waves cross.
//!
//! The water is stepped at half the sample rate (24 000 times a second at 48 kHz) and the microphones are read
//! between steps by a straight line. It is the heaviest of these instruments: about 25 million cell updates a
//! second, not yet measured on the STM32N6.
//!
//! As a ROVE app:
//! - Pads: wave makers (minor pentatonic up from Root). Routed notes are wave makers too, each at a place of
//!   its own. With L1 held, a pad instead builds or removes a wall over that pad's part of the tank.
//! - Settings: Root, Calm (how fast the water settles), Speed (how fast waves travel: the tank's own tuning),
//!   Mic X, Mic Y. Opens with Calm selected. The stick moves the microphones.
//! - Stick click: still water and no walls.
//! - R1 opens the menu. Notes, mixer channel, audio bus, jacks and modulation come from `szyk_kit`.

use super::szyk_kit::{capture, draw_menu, fill, polyline, scene, shade, show_percent, small, strip_wave, szyk_host_methods, title, Audio, Host, ParamDef, RoveSynth, PAD_SCALE};
use crate::app::{App, Input, SlintExtra};
use crate::audio::AudioProcessor;
use crate::audio_bus::AudioBus;
use crate::display::{FrameBuffer, HEIGHT, WIDTH};
use crate::mixer_bus::MixerBus;
use crate::modbus::ModBus;
use embedded_graphics::pixelcolor::Rgb565;
use std::sync::Arc;

const NAME: &str = "Tank";
/// The picture's copy of the water: every other cell each way.
const VW: usize = 20;
const VH: usize = 13;

const P_ROOT: usize = 0;
const P_CALM: usize = 1;
const P_SPEED: usize = 2;
const P_MX: usize = 3;
const P_MY: usize = 4;
static DEFS: [ParamDef; 5] = [
    // A3 by default: the tank passes on little below its own lowest resonance (about 150 Hz at Speed 60).
    ParamDef { label: "Root", lo: 36.0, hi: 72.0, default: 57.0, step: 1.0, show: super::szyk_kit::show_root },
    ParamDef { label: "Calm", lo: 0.0, hi: 100.0, default: 40.0, step: 2.0, show: show_percent },
    ParamDef { label: "Speed", lo: 0.0, hi: 100.0, default: 60.0, step: 2.0, show: show_percent },
    ParamDef { label: "Mic X", lo: 0.0, hi: 100.0, default: 70.0, step: 2.0, show: show_percent },
    ParamDef { label: "Mic Y", lo: 0.0, hi: 100.0, default: 40.0, step: 2.0, show: show_percent },
];

// `host.scope`: the water (VW x VH heights), then:
const S_WALLS: usize = VW * VH; // ..+16: 1 where a pad's part of the tank is walled
const S_MX: usize = S_WALLS + 16; // the microphones' middle, 0..1 each way
const S_MY: usize = S_MX + 1;
const S_OUT: usize = S_MX + 2; // ..+64
const S_LEVEL: usize = S_OUT + 64;

const BG: Rgb565 = Rgb565::new(1, 3, 6);
const TITLE: Rgb565 = Rgb565::new(14, 50, 31);
const DIM: Rgb565 = Rgb565::new(8, 24, 18);

pub struct TankApp {
    host: Host,
}

impl TankApp {
    pub fn new(modbus: Arc<ModBus>, mixer: Arc<MixerBus>, bus: Arc<AudioBus>) -> Self {
        Self { host: Host::new(NAME, &DEFS, &[P_MX, P_MY], S_LEVEL + 1, &modbus, &mixer, &bus) }
    }
}

/// A place on the water (0..1 each way) at height `h`, on the panel: seen from the front and a little above.
fn place(x: f32, y: f32, h: f32) -> (f32, f32) {
    (56.0 + x * 360.0 + (1.0 - y) * 52.0, 44.0 + y * 190.0 - h * 46.0)
}

impl App for TankApp {
    szyk_host_methods!();

    fn tick(&mut self, input: &Input) {
        self.host.tick(input, [P_ROOT, P_CALM]);
    }

    fn slint_extra(&mut self) -> SlintExtra {
        if self.host.menu {
            return SlintExtra::None;
        }
        let pads = self.host.surface.controls().pads;
        let scope = &self.host.scope;
        // The water: one line per row of cells, lifted by the height there. Scaled to its own peak so ripples
        // show at any loudness (the level meter says how big they really are).
        let peak = (0..VW * VH).fold(0.02f32, |m, i| m.max(scope[i].get().abs()));
        let water: String = (0..VH).map(|r| polyline((0..VW).map(|c| place(c as f32 / (VW - 1) as f32, r as f32 / (VH - 1) as f32, scope[r * VW + c].get() / peak * 0.5)))).collect();
        // The rim, and each wall as the outline of its part of the tank.
        let corner = |x: f32, y: f32| place(x, y, 0.0);
        let quad = |x0: f32, y0: f32, x1: f32, y1: f32| polyline([corner(x0, y0), corner(x1, y0), corner(x1, y1), corner(x0, y1), corner(x0, y0)].into_iter());
        let mut rim = quad(0.0, 0.0, 1.0, 1.0);
        let mut walls = String::new();
        let mut marks = Vec::new();
        for p in 0..16 {
            let (x, y) = ((p % 4) as f32 * 0.25, (p / 4) as f32 * 0.25);
            if scope[S_WALLS + p].get() > 0.5 {
                walls.push_str(&quad(x + 0.02, y + 0.03, x + 0.23, y + 0.22));
                walls.push_str(&polyline([corner(x + 0.02, y + 0.03), corner(x + 0.23, y + 0.22)].into_iter()));
            } else if pads[p] > 0.02 {
                let (px, py) = place(x + 0.125, y + 0.125, 0.0);
                marks.extend([px, py, 6.0 + 9.0 * pads[p], 0.0]);
            }
            rim.push_str(&format!("M {:.1} {:.1} l 3 0 ", corner(x + 0.125, y + 0.125).0 - 1.5, corner(x + 0.125, y + 0.125).1));
        }
        // The two microphones.
        let (mx, my) = (scope[S_MX].get(), scope[S_MY].get());
        for side in [-1.0f32, 1.0] {
            let (px, py) = place((mx + side * engine::MIC_APART).clamp(0.0, 1.0), my, 0.0);
            marks.extend([px, py, 4.0, 2.0]);
        }
        let out: Vec<f32> = (0..64).map(|i| scope[S_OUT + i].get()).collect();
        let moving = peak > 0.021;
        SlintExtra::Szyk(self.host.dress(scene(
            11,
            "TANK",
            "WAVE TANK \u{B7} 40 x 26 CELLS",
            if moving { "WAVES" } else { "STILL" },
            moving,
            scope[S_LEVEL].get(),
            vec![self.host.params.dial(P_ROOT, false), self.host.params.dial(P_CALM, true), self.host.params.dial(P_SPEED, false), super::szyk_kit::readout("MICS", format!("{:.0} / {:.0}", mx * 100.0, my * 100.0), mx)],
            [rim, water, walls, strip_wave(&out)],
            pads,
            marks,
            "AT THE LEFT MICROPHONE",
            "PADS make waves   L1 + PAD wall   STICK moves the mics   CLICK still water   R1 menu",
        )))
    }

    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        Some(Box::new(TankProcessor { audio: self.host.audio(), engine: engine::Tank::new(48_000.0), rate: 0.0 }))
    }

    fn draw(&mut self, fb: &mut FrameBuffer) {
        if self.host.menu {
            return draw_menu(fb, NAME, &self.host.params.rows(), self.host.row, BG, TITLE, DIM);
        }
        fill(fb, 0, 0, WIDTH as u32, HEIGHT as u32, BG);
        title(fb, NAME, TITLE);
        small(fb, &format!("Root {}   Calm {}", self.host.params.text(P_ROOT), self.host.params.text(P_CALM)), 20, 56, DIM);
        for i in 0..VW * VH {
            let h = (self.host.scope[i].get() * 4.0).clamp(-1.0, 1.0);
            fill(fb, 160 + (i % VW) as i32 * 16, 76 + (i / VW) as i32 * 16, 15, 15, shade(DIM, TITLE, 0.5 + 0.5 * h));
        }
        small(fb, "Pads: wave makers.  L1 + pad: wall.  Stick: move the microphones", 20, 328, DIM);
        small(fb, "Stick click: still water, no walls   R1: menu", 20, 344, DIM);
    }
}

struct TankProcessor {
    audio: Audio,
    engine: engine::Tank,
    rate: f32,
}

impl AudioProcessor for TankProcessor {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        if self.rate != sample_rate {
            self.engine.set_rate(sample_rate);
            self.rate = sample_rate;
        }
        let c = self.audio.controls((P_MX, Some(0)), (P_MY, Some(1)));
        let p = &self.audio.params;
        let root = crate::song_key::pad_root(p.get(P_ROOT) as u8);
        self.engine.set(root as f32 + self.audio.transpose(), p.norm(P_CALM), p.norm(P_SPEED));
        let engine = &mut self.engine;
        self.audio.key_edges(root, |note, vel| if vel > 0 { engine.note_on(note, vel as f32 / 127.0) } else { engine.note_off(note) });
        self.engine.set_controls(&c);
        self.engine.render(buffer, channels);
        let scope = &self.audio.scope;
        self.engine.publish(&scope[..S_MX]);
        let (mx, my) = self.engine.mics();
        scope[S_MX].set(mx);
        scope[S_MY].set(my);
        capture(&scope[S_OUT..S_OUT + 64], buffer, channels, 8);
        self.audio.finish(buffer, channels, S_LEVEL);
    }
}

pub(crate) mod engine {
    use super::super::szyk_kit::math::*;
    use super::super::szyk_kit::{Controls, RoveSynth};
    use super::{PAD_SCALE, VH, VW};
    use crate::util::AtomicF32;

    pub const W: usize = 40;
    pub const H: usize = 26;
    const CELLS: usize = W * H;
    /// Each microphone sits this far (as a part of the tank's width) to its side of the stick's point.
    pub const MIC_APART: f32 = 0.09;
    const NOTES: usize = 8;

    /// A wave maker a routed note holds.
    #[derive(Clone, Copy, Default)]
    struct Maker {
        note: u8,
        on: bool,
        cell: usize,
        phase: f32,
        level: f32,
        want: f32,
    }

    pub struct Tank {
        sr: f32,
        /// The water now and one step ago.
        u: [f32; CELLS],
        prev: [f32; CELLS],
        /// 1 where water can move, 0 inside a wall or on the rim.
        open: [f32; CELLS],
        walls: [bool; 16],
        was: [bool; 16],
        pads: [f32; 16],
        drive: [f32; 16],
        phase: [f32; 16],
        makers: [Maker; NOTES],
        root: f32,
        calm: f32,
        speed: f32,
        mic: (f32, f32),
        /// The microphones' last two readings (left, right), and whether this sample is between steps.
        heard: [(f32, f32); 2],
        half: bool,
        low: (f32, f32),
    }

    /// The cell under the middle of pad `p`.
    pub fn pad_cell(p: usize) -> usize {
        let (x, y) = ((p % 4) * W / 4 + W / 8, (p / 4) * H / 4 + H / 8);
        y * W + x
    }

    impl Tank {
        pub fn new(sr: f32) -> Self {
            let mut t = Self { sr, u: [0.0; CELLS], prev: [0.0; CELLS], open: [1.0; CELLS], walls: [false; 16], was: [false; 16], pads: [0.0; 16], drive: [0.0; 16], phase: [0.0; 16], makers: [Maker::default(); NOTES], root: 57.0, calm: 0.4, speed: 0.6, mic: (0.7, 0.4), heard: [(0.0, 0.0); 2], half: false, low: (0.0, 0.0) };
            t.build();
            t
        }

        pub fn set_rate(&mut self, sr: f32) {
            self.sr = sr;
        }

        pub fn set(&mut self, root: f32, calm: f32, speed: f32) {
            self.root = root;
            self.calm = calm;
            self.speed = speed;
        }

        pub fn mics(&self) -> (f32, f32) {
            self.mic
        }

        /// The picture's copy of the water, then which pads are walled.
        pub fn publish(&self, out: &[AtomicF32]) {
            for r in 0..VH {
                for c in 0..VW {
                    out[r * VW + c].set(self.u[(r * 2) * W + c * 2]);
                }
            }
            for p in 0..16 {
                out[VW * VH + p].set(if self.walls[p] { 1.0 } else { 0.0 });
            }
        }

        /// Work out where water can move: not on the rim, not inside a wall.
        fn build(&mut self) {
            for y in 0..H {
                for x in 0..W {
                    let rim = x == 0 || y == 0 || x == W - 1 || y == H - 1;
                    let pad = (y * 4 / H) * 4 + x * 4 / W;
                    // A wall fills its pad's part of the tank except a one-cell channel round it.
                    let (ix, iy) = (x % (W / 4), y - (y * 4 / H) * H / 4);
                    let inside = ix >= 1 && ix < W / 4 - 1 && iy >= 1 && iy < H / 4 - 1;
                    self.open[y * W + x] = if rim || (self.walls[pad] && inside) { 0.0 } else { 1.0 };
                }
            }
        }

        fn still(&mut self) {
            self.u = [0.0; CELLS];
            self.prev = [0.0; CELLS];
            self.heard = [(0.0, 0.0); 2];
            self.drive = [0.0; 16];
            for m in self.makers.iter_mut() {
                m.level = 0.0;
            }
        }

        /// A pebble: a small hump of water round a cell.
        fn pebble(&mut self, cell: usize, size: f32) {
            for (dy, dx, w) in [(0i32, 0i32, 1.0), (0, 1, 0.5), (0, -1, 0.5), (1, 0, 0.5), (-1, 0, 0.5)] {
                let i = (cell as i32 + dy * W as i32 + dx) as usize;
                if i < CELLS {
                    self.u[i] += size * w * self.open[i];
                }
            }
        }

        /// The water's height at a point (0..1 each way), between the four cells round it.
        fn listen(&self, x: f32, y: f32) -> f32 {
            let (fx, fy) = (clamp(x, 0.0, 1.0) * (W - 1) as f32, clamp(y, 0.0, 1.0) * (H - 1) as f32);
            let (x0, y0) = ((fx as usize).min(W - 2), (fy as usize).min(H - 2));
            let (tx, ty) = (fx - x0 as f32, fy - y0 as f32);
            let at = |x: usize, y: usize| self.u[y * W + x];
            (at(x0, y0) * (1.0 - tx) + at(x0 + 1, y0) * tx) * (1.0 - ty) + (at(x0, y0 + 1) * (1.0 - tx) + at(x0 + 1, y0 + 1) * tx) * ty
        }

        /// One step of the water, then the wave makers push on it.
        fn step(&mut self, c2: f32, loss: f32, turn: f32) {
            for y in 1..H - 1 {
                let row = y * W;
                for x in 1..W - 1 {
                    let i = row + x;
                    let around = self.u[i - 1] + self.u[i + 1] + self.u[i - W] + self.u[i + W] - 4.0 * self.u[i];
                    // The new height is written over the old-old one; the two are swapped below.
                    self.prev[i] = (2.0 * self.u[i] - self.prev[i] + c2 * around - loss * (self.u[i] - self.prev[i])) * self.open[i];
                }
            }
            core::mem::swap(&mut self.u, &mut self.prev);
            for p in 0..16 {
                // Smoothed, so a press does not click and a release rings out.
                self.drive[p] += (self.pads[p] - self.drive[p]) * 0.002;
                if self.drive[p] > 0.001 {
                    self.phase[p] = wrap01(self.phase[p] + mtof(self.root + PAD_SCALE[crate::pad_order::rank(p)] as f32) * turn);
                    let cell = pad_cell(p);
                    self.u[cell] += 0.2 * self.drive[p] * sin01(self.phase[p]) * self.open[cell];
                }
            }
            for m in self.makers.iter_mut() {
                m.level += (m.want - m.level) * 0.002;
                if m.level > 0.001 {
                    m.phase = wrap01(m.phase + mtof(m.note as f32 + self.root - 57.0) * turn);
                    self.u[m.cell] += 0.2 * m.level * sin01(m.phase) * self.open[m.cell];
                } else if m.want == 0.0 {
                    m.on = false;
                }
            }
        }
    }

    impl RoveSynth for Tank {
        /// A routed note: a wave maker at a place of its own (the same place every time for the same note),
        /// at the note's pitch moved by however far Root is from A3.
        fn note_on(&mut self, note: u8, vel: f32) {
            let slot = (0..NOTES).find(|i| !self.makers[*i].on).unwrap_or(0);
            let x = 2 + (wrap01(note as f32 * 0.381_966) * (W - 4) as f32) as usize;
            let y = 2 + (wrap01(note as f32 * 0.618_034 + 0.3) * (H - 4) as f32) as usize;
            self.makers[slot] = Maker { note, on: true, cell: y * W + x, phase: 0.0, level: 0.0, want: 0.3 + 0.7 * vel };
            self.pebble(y * W + x, 0.2 * vel);
        }

        fn note_off(&mut self, note: u8) {
            for m in self.makers.iter_mut().filter(|m| m.on && m.note == note) {
                m.want = 0.0;
            }
        }

        fn set_controls(&mut self, c: &Controls) {
            self.mic = (0.5 + 0.5 * c.joy_x, 0.5 + 0.5 * c.joy_y);
            if c.r1 {
                self.walls = [false; 16];
                self.build();
                self.still();
            }
            let mut rebuilt = false;
            for p in 0..16 {
                let down = c.pads[p] > 0.02;
                if down && !self.was[p] {
                    if c.l1 {
                        self.walls[p] = !self.walls[p];
                        rebuilt = true;
                    } else if !self.walls[p] {
                        self.pebble(pad_cell(p), 0.3 * c.pads[p]);
                    }
                }
                self.was[p] = down;
                // With L1 held the pads build; they make no waves. A walled pad's maker is shut in.
                self.pads[p] = if c.l1 || self.walls[p] { 0.0 } else { c.pads[p] };
            }
            if rebuilt {
                self.build();
            }
        }

        fn render(&mut self, out: &mut [f32], channels: usize) {
            let channels = channels.max(1);
            // Wave speed in cells a step, squared: from slow (0.1) to just under the scheme's limit (0.49).
            let c2 = 0.1 + 0.39 * self.speed;
            // Calm 0 rings for seconds; Calm 100 is gone in a tenth of one.
            let loss = 0.0004 * pow2(self.calm * 7.0);
            let turn = 2.0 / self.sr;
            for frame in out.chunks_mut(channels) {
                if !self.half {
                    self.step(c2, loss, turn);
                    self.heard[0] = self.heard[1];
                    self.heard[1] = (self.listen(self.mic.0 - MIC_APART, self.mic.1), self.listen(self.mic.0 + MIC_APART, self.mic.1));
                }
                // Between two steps: half way from the last reading to this one.
                let (l, r) = if self.half { self.heard[1] } else { ((self.heard[0].0 + self.heard[1].0) * 0.5, (self.heard[0].1 + self.heard[1].1) * 0.5) };
                self.half = !self.half;
                // The water's mean level is not sound: take off what moves slower than about 15 Hz.
                self.low.0 += (l - self.low.0) * 0.002;
                self.low.1 += (r - self.low.1) * 0.002;
                let (l, r) = (sat((l - self.low.0) * 0.6), sat((r - self.low.1) * 0.6));
                if channels == 1 {
                    frame[0] = (l + r) * 0.5;
                } else {
                    for (ch, o) in frame.iter_mut().enumerate() {
                        *o = if ch % 2 == 0 { l } else { r };
                    }
                }
            }
            if !self.u.iter().all(|v| v.is_finite() && v.abs() < 50.0) {
                self.still();
                self.low = (0.0, 0.0);
            }
        }
    }
}

// `ctx` by that exact name: build.rs finds an app by this signature's text.
pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    Box::new(TankApp::new(ctx.get(), ctx.get(), ctx.get()))
}

#[cfg(test)]
mod tests {
    use super::engine::Tank;
    use super::*;
    use super::super::szyk_kit::Controls;

    fn new_app() -> TankApp {
        TankApp::new(Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()))
    }

    fn pads(held: &[usize]) -> [f32; 16] {
        std::array::from_fn(|i| if held.contains(&i) { 0.9 } else { 0.0 })
    }

    /// Run the engine with these controls for `seconds`, two channels; returns (left, right).
    fn run(e: &mut Tank, c: &Controls, seconds: f32) -> (Vec<f32>, Vec<f32>) {
        let (mut l, mut r) = (Vec::new(), Vec::new());
        let mut b = vec![0.0f32; 512];
        for _ in 0..(seconds * 48_000.0 / 256.0) as usize {
            e.set_controls(c);
            e.render(&mut b, 2);
            l.extend(b.iter().step_by(2));
            r.extend(b.iter().skip(1).step_by(2));
        }
        (l, r)
    }

    fn rms(b: &[f32]) -> f32 {
        (b.iter().map(|s| s * s).sum::<f32>() / b.len().max(1) as f32).sqrt()
    }

    /// Energy of `b` round `hz` (a single-bin Fourier sum).
    fn band(b: &[f32], hz: f32) -> f32 {
        let (mut re, mut im) = (0.0f32, 0.0f32);
        for (i, s) in b.iter().enumerate() {
            let a = std::f32::consts::TAU * hz * i as f32 / 48_000.0;
            re += s * a.cos();
            im += s * a.sin();
        }
        (re * re + im * im).sqrt() / b.len() as f32
    }

    #[test]
    fn a_held_pad_is_heard_at_its_pitch_and_the_water_settles_when_let_go() {
        let mut e = Tank::new(48_000.0);
        e.set(57.0, 0.4, 0.6); // pad 0 is A3, 220 Hz
        let (l, r) = run(&mut e, &Controls { pads: pads(&[crate::pad_order::pad_of(0)]), joy_x: 0.4, joy_y: -0.2, ..Default::default() }, 1.5);
        assert!(l.iter().chain(r.iter()).all(|s| s.is_finite() && s.abs() <= 1.0));
        let steady = &l[36_000..];
        assert!(rms(steady) > 0.003, "audible: {}", rms(steady));
        assert!(band(steady, 220.0) > 3.0 * band(steady, 300.0) && band(steady, 220.0) > 3.0 * band(steady, 160.0), "the maker's pitch is what the microphone hears");
        let (l, _) = run(&mut e, &Controls { joy_x: 0.4, joy_y: -0.2, ..Default::default() }, 4.0);
        assert!(rms(&l[150_000..]) < 0.001, "let go: still water in a few seconds: {}", rms(&l[150_000..]));
    }

    #[test]
    fn a_wave_takes_time_to_cross_the_tank() {
        // A pebble at the left: the left microphone hears it before the right one, by about the distance over the speed.
        let mut e = Tank::new(48_000.0);
        e.set(57.0, 0.2, 1.0);
        let c = Controls { joy_x: 0.0, joy_y: -0.75, ..Default::default() };
        run(&mut e, &c, 0.05);
        e.note_on(0, 1.0);
        e.note_off(0);
        let (l, r) = run(&mut e, &c, 0.2);
        let first = |x: &[f32]| x.iter().position(|s| s.abs() > 0.01).unwrap_or(usize::MAX);
        let (tl, tr) = (first(&l), first(&r));
        assert!(tl < tr && tr != usize::MAX, "left at {tl}, right at {tr}");
        // The microphones are 0.18 of 39 cells apart; waves cross 0.7 cells a step, a step is two samples.
        let expect = 0.18 * 39.0 / 0.7 * 2.0;
        assert!(((tr - tl) as f32 - expect).abs() < expect * 0.6, "the gap {} against {expect:.0} samples", tr - tl);
    }

    #[test]
    fn a_wall_shadows_the_microphones() {
        let listen = |walls: bool| {
            let mut e = Tank::new(48_000.0);
            e.set(57.0, 0.5, 0.6);
            let mics = Controls { joy_x: 0.6, joy_y: 0.0, ..Default::default() };
            if walls {
                // L1 + the whole second column of pads: a wall from top to bottom (but for its channels).
                e.set_controls(&Controls { l1: true, pads: pads(&[1, 5, 9, 13]), ..mics });
                e.set_controls(&Controls { l1: true, ..mics });
            }
            let (l, r) = run(&mut e, &Controls { pads: pads(&[4]), ..mics }, 1.5);
            rms(&l[36_000..]) + rms(&r[36_000..])
        };
        let (open, shut) = (listen(false), listen(true));
        assert!(shut < open * 0.5, "behind the wall {shut}, without it {open}");
        assert!(shut > 0.0, "the channels round the wall still let some through");
    }

    #[test]
    fn calm_sets_how_long_it_rings_and_a_click_stills_it() {
        let tail = |calm: f32| {
            let mut e = Tank::new(48_000.0);
            e.set(57.0, calm, 0.6);
            let c = Controls { joy_x: 0.4, ..Default::default() };
            run(&mut e, &Controls { pads: pads(&[5]), ..c }, 0.5);
            let (l, _) = run(&mut e, &c, 1.0);
            rms(&l[24_000..])
        };
        assert!(tail(0.0) > tail(1.0) * 20.0, "calm 0 {} against calm 100 {}", tail(0.0), tail(1.0));
        let mut e = Tank::new(48_000.0);
        e.set(57.0, 0.0, 0.6);
        run(&mut e, &Controls { pads: pads(&[5]), ..Default::default() }, 0.5);
        e.set_controls(&Controls { r1: true, ..Default::default() });
        let (l, _) = run(&mut e, &Controls::default(), 0.3);
        assert!(rms(&l[4_800..]) < 0.001, "a stick click stills the water");
    }

    #[test]
    fn it_stays_finite_under_a_storm_at_any_speed() {
        let mut e = Tank::new(48_000.0);
        let mut seed = 17u32;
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
            c.l1 = next() > 0.7;
            c.r1 = next() > 0.97;
            e.set(next() * 100.0, next(), next());
            e.set_rate([22_050.0, 48_000.0, 96_000.0][i % 3]);
            if next() > 0.6 {
                e.note_on((next() * 127.0) as u8, next());
            }
            if next() > 0.6 {
                e.note_off((next() * 127.0) as u8);
            }
            e.set_controls(&c);
            e.render(&mut out, 2);
            assert!(out.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
        }
    }

    #[test]
    fn the_app_is_silent_when_opened_plays_from_pads_and_notes_and_has_its_panel() {
        let mut app = new_app();
        let mut p = app.audio_processor().unwrap();
        let mut b = vec![0.0f32; 1024];
        let mut peak = |app: &mut TankApp, input: &Input, blocks: usize| {
            let mut m = 0.0f32;
            for _ in 0..blocks {
                app.tick(input);
                p.process(&mut b, 2, 48_000.0);
                m = m.max(b.iter().fold(0.0, |m, s| m.max(s.abs())));
            }
            m
        };
        assert_eq!(peak(&mut app, &Input::default(), 100), 0.0, "still water is silent");
        assert!(peak(&mut app, &Input { grid: std::array::from_fn(|i| i == 6), ..Default::default() }, 60) > 0.02, "a pad makes waves");
        let mut keys = crate::app::MidiKeys::default();
        keys.0[57] = 100;
        assert!(peak(&mut app, &Input { midi_keys: keys, ..Default::default() }, 60) > 0.02, "so does a routed note");
        let SlintExtra::Szyk(x) = app.slint_extra() else { panic!("the panel") };
        assert_eq!((x.kind, x.dials.len(), x.paths.len(), x.status.as_str()), (11, 4, 4, "WAVES"));
        app.tick(&Input { shoulder_press: [false, true], ..Default::default() });
        assert!(app.host.menu && matches!(app.slint_extra(), SlintExtra::None));
    }
}
