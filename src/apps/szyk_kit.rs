//! Shared parts of the four original ROVE synths: Membrane, Murmur, Bent
//! and Graft. Not an app itself (no `create`), the same way `mi_kit.rs` and
//! `voice_kit.rs` aren't.
//!
//! What lives here and why:
//! - `math`: the handful of real-time helpers all four engines use. They
//!   are deliberately the same functions as the engines' `no_std` build
//!   (which gets `expf`/`powf` from the `libm` crate), so the DSP in this
//!   simulator and on the STM32N6 is one piece of code, not two that drift.
//!   The `libm` module below is only a shim mapping those names onto `std`.
//! - `Controls` / `RoveSynth`: the one small interface every engine speaks,
//!   so an app wrapper is "read the surface, hand it to the engine".
//! - `Surface`: the lock-free bridge for pads, stick and shoulders from
//!   `tick` (UI thread) to `process` (audio thread). Atomics only.
//! - A few drawing helpers so the four pixel screens don't each repeat them.
//! - The `*_extra` builders: each app's real state turned into the plain data its Slint panel draws
//!   (`SzykExtra`, shown by examples/slint_common/flavour_glass_<app>.slint). Pictures with many points are
//!   handed over as path strings in the panel's own 520 x 352 units, the way a Rove screen's trace is.

use crate::app::{Input, SzykDial, SzykExtra};
use crate::display::FrameBuffer;
use crate::spleen_fonts::{SPLEEN_16X32, SPLEEN_6X12};
use crate::util::AtomicF32;
use embedded_graphics::mono_font::MonoTextStyle;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{Line, PrimitiveStyle, Rectangle};
use embedded_graphics::text::Text;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// `std` stand-ins for the `libm` functions the engines call on hardware.
pub mod libm {
    #[inline] pub fn expf(x: f32) -> f32 { x.exp() }
    #[inline] pub fn powf(x: f32, y: f32) -> f32 { x.powf(y) }
    #[inline] pub fn sqrtf(x: f32) -> f32 { x.sqrt() }
    #[inline] pub fn floorf(x: f32) -> f32 { x.floor() }
    #[inline] pub fn sinf(x: f32) -> f32 { x.sin() }
}

pub mod math {
    use super::libm;

    pub const TAU: f32 = 6.283_185_5;

    /// sin(2*pi*p) for p in [0,1). A parabola with one correction term:
    /// worst-case error about 0.1 % of full scale, i.e. harmonics near
    /// -60 dB. Good enough for additive partials and LFOs, and far cheaper
    /// than `sinf` on a Cortex-M55; not a substitute for a true sine where
    /// purity matters.
    #[inline]
    pub fn sin01(p: f32) -> f32 {
        let t = 2.0 * p - 1.0;
        let y = 4.0 * t * (1.0 - fabs(t));
        -(0.225 * (y * fabs(y) - y) + y)
    }

    #[inline]
    pub fn fabs(x: f32) -> f32 { if x < 0.0 { -x } else { x } }

    #[inline]
    pub fn clamp(x: f32, lo: f32, hi: f32) -> f32 { if x < lo { lo } else if x > hi { hi } else { x } }

    /// Soft saturator: the Pade approximant of tanh, clamped so the output
    /// can never leave -1..1 (float rounding at the |x| = 3 edge otherwise
    /// gives 1.0000001).
    #[inline]
    pub fn sat(x: f32) -> f32 {
        let x = clamp(x, -3.0, 3.0);
        clamp(x * (27.0 + x * x) / (27.0 + 9.0 * x * x), -1.0, 1.0)
    }

    #[inline]
    pub fn pow2(x: f32) -> f32 { libm::powf(2.0, x) }

    #[inline]
    pub fn mtof(note: f32) -> f32 { 440.0 * pow2((note - 69.0) / 12.0) }

    #[inline]
    pub fn wrap01(p: f32) -> f32 { p - libm::floorf(p) }

    /// xorshift32: a noise source with no state beyond one word.
    #[derive(Clone, Copy)]
    pub struct Rng(pub u32);

    impl Rng {
        #[inline]
        pub fn next_u32(&mut self) -> u32 {
            let mut x = self.0;
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            self.0 = x;
            x
        }
        /// Uniform in [-1, 1).
        #[inline]
        pub fn bipolar(&mut self) -> f32 { (self.next_u32() >> 8) as f32 * (2.0 / 16_777_216.0) - 1.0 }
    }
}

/// What an engine is told about the control surface each block.
#[derive(Clone, Copy, Default)]
pub struct Controls {
    /// Pad pressure 0..1, row-major, pad 0 top-left.
    pub pads: [f32; 16],
    pub joy_x: f32,
    pub joy_y: f32,
    pub l1: bool,
    pub r1: bool,
}

pub trait RoveSynth {
    fn note_on(&mut self, note: u8, vel: f32);
    fn note_off(&mut self, note: u8);
    fn set_controls(&mut self, c: &Controls);
    /// Interleaved; `out.len()` is a multiple of `channels`.
    fn render(&mut self, out: &mut [f32], channels: usize);
}

/// Semitone offsets for pads used as keys: two and a half octaves of minor
/// pentatonic, so any combination of pads is consonant and a first-time
/// player can't hit a wrong note.
pub const PAD_SCALE: [u8; 16] = [0, 3, 5, 7, 10, 12, 15, 17, 19, 22, 24, 27, 29, 31, 34, 36];

/// A pad that reports "down" but no pressure (the computer keyboard, a
/// plain button) still has to mean something to engines that scale by
/// pressure, so it counts as a firm press.
const DIGITAL_PRESS: f32 = 0.7;

pub struct Surface {
    pads: [AtomicF32; 16],
    stick: [AtomicF32; 2],
    l1: AtomicBool,
    r1: AtomicBool,
}

impl Surface {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            pads: std::array::from_fn(|_| AtomicF32::new(0.0)),
            stick: [AtomicF32::new(0.0), AtomicF32::new(0.0)],
            l1: AtomicBool::new(false),
            r1: AtomicBool::new(false),
        })
    }

    /// UI thread: copy this frame's surface state for the audio thread.
    pub fn read(&self, input: &Input) {
        for i in 0..16 {
            let p = if input.grid[i] { input.pad_pressure[i].clamp(0.0, 1.0).max(DIGITAL_PRESS) } else { 0.0 };
            self.pads[i].set(p);
        }
        self.stick[0].set(input.stick[0].clamp(-1.0, 1.0));
        self.stick[1].set(input.stick[1].clamp(-1.0, 1.0));
        self.l1.store(input.shoulders[0], Ordering::Relaxed);
        self.r1.store(input.shoulders[1], Ordering::Relaxed);
    }

    /// Either thread: a consistent-enough snapshot (each value is one atomic).
    pub fn controls(&self) -> Controls {
        Controls {
            pads: std::array::from_fn(|i| self.pads[i].get()),
            joy_x: self.stick[0].get(),
            joy_y: self.stick[1].get(),
            l1: self.l1.load(Ordering::Relaxed),
            r1: self.r1.load(Ordering::Relaxed),
        }
    }
}

/// A row of numbers the audio thread publishes for the screen to draw.
pub fn scope(n: usize) -> Arc<Vec<AtomicF32>> {
    Arc::new((0..n).map(|_| AtomicF32::new(0.0)).collect())
}

pub fn fill(fb: &mut FrameBuffer, x: i32, y: i32, w: u32, h: u32, c: Rgb565) {
    Rectangle::new(Point::new(x, y), Size::new(w, h)).into_styled(PrimitiveStyle::with_fill(c)).draw(fb).ok();
}

pub fn line(fb: &mut FrameBuffer, a: (i32, i32), b: (i32, i32), c: Rgb565, width: u32) {
    Line::new(Point::new(a.0, a.1), Point::new(b.0, b.1)).into_styled(PrimitiveStyle::with_stroke(c, width)).draw(fb).ok();
}

pub fn title(fb: &mut FrameBuffer, s: &str, c: Rgb565) {
    Text::new(s, Point::new(20, 34), MonoTextStyle::new(&SPLEEN_16X32, c)).draw(fb).ok();
}

pub fn small(fb: &mut FrameBuffer, s: &str, x: i32, y: i32, c: Rgb565) {
    Text::new(s, Point::new(x, y), MonoTextStyle::new(&SPLEEN_6X12, c)).draw(fb).ok();
}

/// Blend two colours, `t` 0..1.
pub fn shade(lo: Rgb565, hi: Rgb565, t: f32) -> Rgb565 {
    let t = t.clamp(0.0, 1.0);
    let mix = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
    Rgb565::new(mix(lo.r(), hi.r()), mix(lo.g(), hi.g()), mix(lo.b(), hi.b()))
}

/// Block peak into a slot the screen reads, falling slowly so a meter is readable between blocks.
pub fn publish_level(slot: &AtomicF32, buffer: &[f32]) {
    let peak = buffer.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    slot.set(peak.max(slot.get() * 0.85));
}

pub fn note_name(n: u8) -> String {
    format!("{}{}", ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"][n as usize % 12], n as i32 / 12 - 1)
}

fn dial(label: &str, value: String, unit: &str, norm: f32, lit: bool) -> SzykDial {
    SzykDial { label: label.into(), value, unit: unit.into(), norm: norm.clamp(0.0, 1.0), lit }
}

#[allow(clippy::too_many_arguments)]
fn frame(kind: u8, title: &str, kicker: &str, status: &str, on: bool, level: f32, dials: Vec<SzykDial>, paths: Vec<String>, pads: [f32; 16], values: Vec<f32>, labels: Vec<String>, hint: String) -> SzykExtra {
    let level_text = if level > 0.0001 { format!("{:.0} dB", 20.0 * level.log10()) } else { "-inf".into() };
    // An empty path string is not a valid path; "M 0 0" draws nothing.
    let paths = paths.into_iter().map(|p| if p.is_empty() { "M 0 0".to_string() } else { p }).collect();
    SzykExtra { kind, title: title.into(), kicker: kicker.into(), status: status.into(), status_on: on, level: level.clamp(0.0, 1.0), level_text, dials, paths, pads: pads.to_vec(), values, labels, hint, menu: false }
}

fn polyline(points: impl Iterator<Item = (f32, f32)>) -> String {
    points.enumerate().map(|(i, (x, y))| format!("{} {x:.1} {y:.1} ", if i == 0 { "M" } else { "L" })).collect()
}

/// Surface point (column, row, height) in panel units: an oblique projection, columns to the right, rows towards the viewer.
fn iso(c: f32, r: f32, h: f32) -> (f32, f32) {
    (260.0 + (c - r) * 29.0, 78.0 + (c + r) * 11.5 - h * 60.0)
}

/// Membrane. `surface` and `table` are the engine's 64 heights and its current 64-point wavetable.
#[allow(clippy::too_many_arguments)]
pub fn membrane_extra(surface: &[f32], table: &[f32], pads: [f32; 16], root: u8, stiff: f32, damp: f32, voices: usize, level: f32) -> SzykExtra {
    // The rim is fixed at height 0 one step outside the masses, so every line starts and ends on it.
    let h = |c: i32, r: i32| if (0..8).contains(&c) && (0..8).contains(&r) { surface.get((r * 8 + c) as usize).copied().unwrap_or(0.0) } else { 0.0 };
    let rows: String = (0..8).map(|r| polyline((-1..9).map(|c| iso(c as f32, r as f32, h(c, r))))).collect();
    let cols: String = (0..8).map(|c| polyline((-1..9).map(|r| iso(c as f32, r as f32, h(c, r))))).collect();
    let peak = table.iter().fold(0.0f32, |m, v| m.max(v.abs())).max(0.05);
    let wave = polyline(table.iter().enumerate().map(|(i, v)| (i as f32 * 520.0 / 63.0, 26.0 - v / peak * 22.0)));
    let mut pins = Vec::new();
    for p in 0..16 {
        if pads[p] > 0.02 {
            let (x, y) = iso((p % 4) as f32 * 2.0 + 0.5, (p / 4) as f32 * 2.0 + 0.5, pads[p]);
            pins.extend([x, y, pads[p]]);
        }
    }
    let energy = (surface.iter().map(|v| v * v).sum::<f32>() / surface.len().max(1) as f32).sqrt().min(1.0);
    frame(0, "MEMBRANE", "SCANNED SYNTHESIS \u{B7} 64 MASSES", if voices > 0 { "SOUNDING" } else { "AT REST" }, voices > 0, level,
        vec![dial("ROOT", note_name(root), "", (root as f32 - 24.0) / 48.0, false), dial("STIFFNESS", format!("{:.0}", stiff * 100.0), "%", stiff, true),
             dial("DAMPING", format!("{:.0}", damp * 100.0), "%", damp, false), dial("ENERGY", format!("{:.0}", energy * 100.0), "%", energy, false)],
        vec![rows, cols, wave], pads, pins, vec!["SCAN \u{B7} THE SURFACE AS A WAVE".into()],
        "PADS play + pin   STICK stiffness / damping   L1 freeze   R1 flatten".into())
}

/// Murmur. `levels` is one amplitude per partial, lowest first.
pub fn murmur_extra(levels: &[f32], pads: [f32; 16], root: u8, stretch: f32, cloud: f32, sounding: bool, level: f32) -> SzykExtra {
    let n = levels.len().max(1);
    let (cx, cy, r0) = (260.0f32, 176.0f32, 84.0f32);
    // Partial 0 at twelve o'clock, running clockwise.
    let at = |k: f32, r: f32| { let a = (k / n as f32 - 0.25) * std::f32::consts::TAU; (cx + r * a.cos(), cy + r * a.sin()) };
    let spoke = |k: usize, a: f32, b: f32| { let (p, q) = (at(k as f32 + 0.5, a), at(k as f32 + 0.5, b)); format!("M {:.1} {:.1} L {:.1} {:.1} ", p.0, p.1, q.0, q.1) };
    let guide: String = (0..n).map(|k| spoke(k, r0, r0 + 5.0)).collect();
    let peak = levels.iter().fold(0.0f32, |m, v| m.max(*v)).max(1e-4);
    // sqrt of the level: the quiet upper partials are most of the ring and would otherwise be invisible.
    let lit: String = (0..levels.len()).filter(|k| levels[*k] > peak * 0.01).map(|k| spoke(k, r0, r0 + 6.0 + 66.0 * (levels[k] / peak).sqrt())).collect();
    let mut arcs = String::new();
    for b in 0..16 {
        if pads[b] > 0.02 {
            let (p, q) = (at((b as f32 + 0.08) * n as f32 / 16.0, 166.0), at((b as f32 + 0.92) * n as f32 / 16.0, 166.0));
            arcs += &format!("M {:.1} {:.1} A 166 166 0 0 1 {:.1} {:.1} ", p.0, p.1, q.0, q.1);
        }
    }
    let total: f32 = levels.iter().sum::<f32>().max(1e-6);
    let mass = levels.iter().enumerate().map(|(k, v)| k as f32 * v).sum::<f32>() / total;
    let (p, q) = (at(mass + 0.5, 156.0), at(mass + 0.5, 172.0));
    let marker = if sounding { format!("M {:.1} {:.1} L {:.1} {:.1}", p.0, p.1, q.0, q.1) } else { String::new() };
    let kind = if (stretch - 1.0).abs() < 0.02 { "HARMONIC" } else if stretch > 1.0 { "STRETCHED" } else { "COMPRESSED" };
    frame(1, "MURMUR", "ADDITIVE \u{B7} ONE PARTIAL PER JACK", if sounding { "SOUNDING" } else { "SILENT" }, sounding, level,
        vec![dial("ROOT", note_name(root), "", (root as f32 - 21.0) / 39.0, false), dial("PARTIALS", format!("{n}"), "", n as f32 / 320.0, false),
             dial("STRETCH", format!("{stretch:.2}"), "\u{D7}", (stretch - 0.7) / 0.6, true), dial("CLOUD", format!("{:.0}", cloud * 100.0), "%", cloud, false)],
        vec![guide, lit, arcs, marker], pads, Vec::new(), vec![note_name(root), format!("{n} PARTIALS"), format!("{kind} \u{B7} k^{stretch:.2}")],
        "HOLD PADS sound those bands   STICK stretch / cloud   L1 narrow   R1 freeze".into())
}

pub struct BentView<'a> {
    pub names: &'a [&'a str; 16],
    pub nodes: &'a [f32],
    pub pads: [f32; 16],
    pub latched: Vec<(usize, usize)>,
    /// The step sounding now, or -1 when stopped.
    pub step: i32,
    pub pattern: &'a [(u8, bool, bool); 16],
    pub bpm: f32,
    pub root: u8,
    pub cutoff: f32,
    pub reso: f32,
    pub level: f32,
}

pub fn bent_extra(v: BentView) -> SzykExtra {
    // A wire lands on the point's solder dot (the left of its chip), not on its name.
    let dot = |i: usize| (35.0 + (i % 4) as f32 * 122.0, 38.0 + (i / 4) as f32 * 56.0);
    // A wire hangs: both ends leave downwards, and the slack grows with the distance.
    let wire = |a: usize, b: usize| {
        let (p, q) = (dot(a), dot(b));
        let sag = 18.0 + 0.18 * ((p.0 - q.0).abs() + (p.1 - q.1).abs());
        format!("M {:.1} {:.1} C {:.1} {:.1} {:.1} {:.1} {:.1} {:.1} ", p.0, p.1, p.0, p.1 + sag, q.0, q.1 + sag, q.0, q.1)
    };
    // Live shorts chain the held pads in pad order: the same pairing the engine uses.
    let mut live = String::new();
    let mut prev: Option<usize> = None;
    for i in 0..16 {
        if v.pads[i] > 0.05 {
            if let Some(a) = prev {
                live += &wire(a, i);
            }
            prev = Some(i);
        }
    }
    let latched: String = v.latched.iter().filter(|(a, b)| *a < 16 && *b < 16).map(|(a, b)| wire(*a, *b)).collect();
    let mut values: Vec<f32> = (0..16).map(|i| v.nodes.get(i).copied().unwrap_or(0.0).abs().min(1.0)).collect();
    values.push(v.step as f32);
    values.extend(v.pattern.iter().map(|s| (s.0 as f32 / 12.0).min(1.0)));
    values.extend(v.pattern.iter().map(|s| (s.1 as u8 + 2 * s.2 as u8) as f32));
    let running = v.step >= 0;
    frame(2, "BENT", "ACID VOICE \u{B7} 16 SOLDER POINTS", if running { "RUNNING" } else { "STOPPED" }, running, v.level,
        vec![dial("TEMPO", format!("{:.0}", v.bpm), "BPM", (v.bpm - 60.0) / 140.0, false), dial("ROOT", note_name(v.root), "", (v.root as f32 - 24.0) / 36.0, false),
             dial("CUTOFF", format!("{:.0}", v.cutoff * 100.0), "%", v.cutoff, true), dial("RESONANCE", format!("{:.0}", v.reso * 100.0), "%", v.reso, false)],
        vec![live, latched], v.pads, values, v.names.iter().map(|s| s.to_string()).collect(),
        format!("HOLD TWO PADS short them   L1 latch ({}/8)   R1 clear   STICK cutoff / resonance", v.latched.len()))
}

/// Graft. `spectrum` is what is being rendered; `a` and `b` are the two profiles' own spectra at the same pitch.
#[allow(clippy::too_many_arguments)]
pub fn graft_extra(spectrum: &[f32], a: &[f32], b: &[f32], morph: f32, note: Option<u8>, root: u8, vibrato: f32, level: f32) -> SzykExtra {
    let h = |g: f32| g.clamp(0.0, 1.0).sqrt(); // sqrt: the weak upper harmonics carry the character
    let outline = |p: &[f32]| polyline(p.iter().enumerate().map(|(i, g)| (26.5 + i as f32 * 15.0, 270.0 - 230.0 * h(*g))));
    let mut values: Vec<f32> = (0..32).map(|i| h(spectrum.get(i).copied().unwrap_or(0.0))).collect();
    values.push(morph.clamp(0.0, 1.0));
    frame(3, "GRAFT", "SPECTRAL MORPH \u{B7} 32 HARMONICS + NOISE", if note.is_some() { "SOUNDING" } else { "SILENT" }, note.is_some(), level,
        vec![dial("ROOT", note_name(root), "", (root as f32 - 24.0) / 48.0, false), dial("MORPH", format!("{:.0}", morph * 100.0), "% B", morph, true),
             dial("VIBRATO", format!("{:.0}", vibrato * 100.0), "%", vibrato, false), dial("LEVEL", format!("{:.0}", level * 100.0), "%", level, false)],
        vec![outline(a), outline(b)], [0.0; 16], values, vec![note.map(note_name).unwrap_or_else(|| "\u{2014}".into()), "A \u{B7} BOWED".into(), "REED \u{B7} B".into()],
        "PADS notes   STICK \u{2190}\u{2192} morph   STICK \u{2191} vibrato   L1 hold level".into())
}
