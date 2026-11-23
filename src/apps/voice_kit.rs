//! Small pieces shared by Theremin, Tuner, Vocoder and Looper: a reader for an AudioBus source that
//! never allocates, the Source-row helpers, a zero-delay-feedback state-variable filter (Zavalishin's
//! TPT form, coefficients computed once per block), and a three-formant vowel bank.
//!
//! Nothing here is an app (there is no `create`), `build.rs` only adds modules that have one.

use crate::audio_bus::{AudioBus, BUS_FRAMES, NO_SOURCE};
use std::f32::consts::PI;
use std::sync::Arc;

/// Copies one block of an AudioBus source into scratch that was sized when the processor was built, so the
/// audio thread never allocates. The bus buffers are mono.
pub struct SourceReader {
    bus: Arc<AudioBus>,
    block: Vec<f32>,
}

impl SourceReader {
    pub fn new(bus: Arc<AudioBus>) -> Self {
        SourceReader { bus, block: Vec::with_capacity(BUS_FRAMES) }
    }

    /// The source's latest block, or an empty slice for `NO_SOURCE`, a source that is busy this instant
    /// (`try_lock`) or one that has not rendered yet. Non-finite samples are replaced by silence.
    pub fn read(&mut self, source: usize) -> &[f32] {
        self.block.clear();
        if source != NO_SOURCE {
            if let Some(b) = self.bus.get(source) {
                if let Ok(b) = b.try_lock() {
                    let n = b.len().min(BUS_FRAMES);
                    self.block.extend_from_slice(&b[..n]);
                }
            }
        }
        for x in self.block.iter_mut() {
            if !x.is_finite() {
                *x = 0.0;
            }
        }
        &self.block
    }
}

/// The Source row: steps through the bus' sources and "none", skipping any index in `own` (an app listening to
/// its own output would feed back).
pub fn step_source(bus: &AudioBus, cur: usize, d: i32, own: &[usize]) -> usize {
    let mut s = bus.cycle(cur, d.signum());
    for _ in 0..=bus.len() {
        if s == NO_SOURCE || !own.contains(&s) {
            break;
        }
        s = bus.cycle(s, d.signum());
    }
    s
}

/// Where `cur` sits among the sources `step_source` steps through ("none" first), for the Source row's segments.
pub fn source_shape(bus: &AudioBus, cur: usize, own: &[usize]) -> crate::app::RowShape {
    let mut order = vec![NO_SOURCE];
    let mut s = step_source(bus, NO_SOURCE, 1, own);
    while s != NO_SOURCE && order.len() <= bus.len() + 1 {
        order.push(s);
        s = step_source(bus, s, 1, own);
    }
    crate::app::RowShape::choice(order.iter().position(|x| *x == cur).unwrap_or(0), order.len())
}

/// The device's microphone / line input if the bus has one, else nothing.
pub fn hardware_input(bus: &AudioBus) -> usize {
    let names = bus.names();
    names.iter().position(|n| n == "Hardware input").or_else(|| names.iter().position(|n| n.contains("Audio In"))).unwrap_or(NO_SOURCE)
}

/// Writes a mono block to the app's own bus output without waiting.
pub fn publish(out: &std::sync::Mutex<Vec<f32>>, mono: &[f32]) {
    if let Ok(mut b) = out.try_lock() {
        b.clear();
        let n = mono.len().min(BUS_FRAMES);
        b.extend_from_slice(&mono[..n]);
    }
}

/// Coefficients of a TPT state-variable filter at `freq` Hz and quality `q`.
#[derive(Clone, Copy, Default)]
pub struct Coef {
    a1: f32,
    a2: f32,
    a3: f32,
    k: f32,
}

impl Coef {
    pub fn new(freq: f32, q: f32, sr: f32) -> Coef {
        let g = (PI * (freq / sr.max(1.0)).clamp(1e-4, 0.49)).tan();
        let k = 1.0 / q.max(0.05);
        let a1 = 1.0 / (1.0 + g * (g + k));
        Coef { a1, a2: g * a1, a3: g * g * a1, k }
    }
}

/// The filter's two integrators.
#[derive(Clone, Copy, Default)]
pub struct Tpt {
    ic1: f32,
    ic2: f32,
}

impl Tpt {
    /// `(low-pass, band-pass with unity gain at the centre, high-pass)`.
    #[inline]
    pub fn run(&mut self, x: f32, c: &Coef) -> (f32, f32, f32) {
        let v3 = x - self.ic2;
        let v1 = c.a1 * self.ic1 + c.a2 * v3;
        let v2 = self.ic2 + c.a2 * self.ic1 + c.a3 * v3;
        self.ic1 = 2.0 * v1 - self.ic1;
        self.ic2 = 2.0 * v2 - self.ic2;
        (v2, c.k * v1, x - c.k * v1 - v2)
    }

    pub fn clear(&mut self) {
        *self = Tpt::default();
    }
}

/// The five vowels, first three formants in Hz (Peterson and Barney's averages for adult male voices).
pub const VOWELS: [(&str, [f32; 3]); 5] = [("A", [730.0, 1090.0, 2440.0]), ("E", [530.0, 1840.0, 2480.0]), ("I", [270.0, 2290.0, 3010.0]), ("O", [570.0, 840.0, 2410.0]), ("U", [300.0, 870.0, 2240.0])];
/// Bandwidths (Hz) of the three formants, typical of a spoken or sung vowel.
pub const FORMANT_BW: [f32; 3] = [80.0, 90.0, 120.0];
/// Relative levels of the three formants.
pub const FORMANT_GAIN: [f32; 3] = [1.0, 0.6, 0.35];

/// The formants between vowels: `pos` 0..4 runs A, E, I, O, U with linear interpolation (in Hz).
pub fn vowel_formants(pos: f32) -> [f32; 3] {
    let p = pos.clamp(0.0, 4.0);
    let i = (p.floor() as usize).min(3);
    let t = p - i as f32;
    std::array::from_fn(|k| VOWELS[i].1[k] * (1.0 - t) + VOWELS[i + 1].1[k] * t)
}

/// Three parallel resonators that turn a buzz into a vowel.
#[derive(Clone, Default)]
pub struct Formants {
    f: [Tpt; 3],
    c: [Coef; 3],
}

impl Formants {
    /// Retunes the resonators (three `tan`s: once per block).
    pub fn tune(&mut self, freqs: [f32; 3], sr: f32) {
        for k in 0..3 {
            self.c[k] = Coef::new(freqs[k].min(sr * 0.45), freqs[k] / FORMANT_BW[k], sr);
        }
    }

    #[inline]
    pub fn run(&mut self, x: f32) -> f32 {
        let mut y = 0.0;
        for k in 0..3 {
            y += FORMANT_GAIN[k] * self.f[k].run(x, &self.c[k]).1;
        }
        y
    }
}

/// A one-pole step towards `target`: `coef` = 1 - exp(-1 / (tau * rate)).
#[inline]
pub fn slew(cur: &mut f32, target: f32, coef: f32) -> f32 {
    *cur += (target - *cur) * coef;
    *cur
}

/// The one-pole coefficient for a time constant `seconds` at `rate` samples per second.
#[inline]
pub fn coef_for(seconds: f32, rate: f32) -> f32 {
    1.0 - (-1.0 / (seconds.max(1e-5) * rate.max(1.0))).exp()
}

/// A tiny white-noise source (xorshift), -1..1.
#[derive(Clone)]
pub struct Hiss(u32);

impl Hiss {
    pub fn new(seed: u32) -> Hiss {
        Hiss(seed | 1)
    }
    #[inline]
    pub fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 as f32 / u32::MAX as f32) * 2.0 - 1.0
    }
}


/// One whole-number setting of an app: an enumeration (wraps round) or a number (stops at its ends).
#[derive(Clone, Copy)]
pub struct Def {
    pub label: &'static str,
    pub min: i32,
    pub max: i32,
    pub default: i32,
    pub step: i32,
    pub wrap: bool,
}

/// The settings of an app as atomics, so the UI and the audio thread share them without a lock, with the
/// editing, saving and menu-bar helpers every app needs.
pub struct Table<const N: usize> {
    defs: &'static [Def; N],
    v: [std::sync::atomic::AtomicI32; N],
}

impl<const N: usize> Table<N> {
    pub fn new(defs: &'static [Def; N]) -> Self {
        Table { defs, v: std::array::from_fn(|i| std::sync::atomic::AtomicI32::new(defs[i].default)) }
    }
    pub fn def(&self, i: usize) -> &'static Def {
        &self.defs[i]
    }
    pub fn get(&self, i: usize) -> i32 {
        self.v[i].load(std::sync::atomic::Ordering::Relaxed)
    }
    pub fn set(&self, i: usize, value: i32) {
        self.v[i].store(value.clamp(self.defs[i].min, self.defs[i].max), std::sync::atomic::Ordering::Relaxed);
    }
    pub fn reset(&self, i: usize) {
        self.set(i, self.defs[i].default);
    }
    pub fn nudge(&self, i: usize, d: i32) {
        let def = &self.defs[i];
        let next = self.get(i) + d.signum() * def.step.max(1);
        let next = if def.wrap { (next - def.min).rem_euclid(def.max - def.min + 1) + def.min } else { next.clamp(def.min, def.max) };
        self.set(i, next);
    }
    pub fn norm(&self, i: usize) -> f32 {
        let d = &self.defs[i];
        (self.get(i) - d.min) as f32 / (d.max - d.min).max(1) as f32
    }
    pub fn set_norm(&self, i: usize, n: f32) {
        let d = &self.defs[i];
        let steps = ((n.clamp(0.0, 1.0) * (d.max - d.min) as f32) / d.step.max(1) as f32).round() as i32;
        self.set(i, d.min + steps * d.step.max(1));
    }
    /// A bar for a number: where the value sits between its ends.
    pub fn slider(&self, i: usize) -> crate::app::RowShape {
        let d = &self.defs[i];
        crate::app::RowShape::slider(self.get(i) as f32, d.min as f32, d.max as f32)
    }
    /// Segments for an enumeration: item `v` of the setting's items.
    pub fn choice(&self, i: usize) -> crate::app::RowShape {
        let d = &self.defs[i];
        crate::app::RowShape::choice(((self.get(i) - d.min) / d.step.max(1)) as usize, ((d.max - d.min) / d.step.max(1) + 1) as usize)
    }
    /// What a patch file keeps for a copy of the app, `show(i)` giving each setting's words.
    pub fn params(&self, skip: &[usize], show: impl Fn(usize) -> String) -> Vec<crate::app::Param> {
        (0..N).filter(|i| !skip.contains(i)).map(|i| crate::app::Param { label: self.defs[i].label.into(), value: show(i), norm: Some(self.norm(i)) }).collect()
    }
    pub fn restore(&self, saved: &[crate::app::Param]) {
        for s in saved {
            let Some(n) = s.norm.filter(|n| n.is_finite()) else { continue };
            if let Some(i) = self.defs.iter().position(|d| d.label == s.label) {
                self.set_norm(i, n);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_formant_bank_boosts_its_own_vowel_most() {
        // A saw-like buzz at 120 Hz through the vowel 'A' keeps more energy near 730 Hz than the same buzz through 'I'.
        let sr = 48_000.0;
        let band = |vowel: usize| {
            let mut f = Formants::default();
            f.tune(vowel_formants(vowel as f32), sr);
            let mut probe = Tpt::default();
            let c = Coef::new(730.0, 8.0, sr);
            let mut e = 0.0;
            for n in 0..48_000 {
                let ph = (n as f32 * 120.0 / sr).fract();
                let y = f.run(2.0 * ph - 1.0);
                let b = probe.run(y, &c).1;
                if n > 4800 {
                    e += b * b;
                }
            }
            e
        };
        assert!(band(0) > band(2) * 4.0, "A {} vs I {}", band(0), band(2));
    }

    #[test]
    fn vowels_interpolate_between_their_neighbours() {
        assert_eq!(vowel_formants(0.0), VOWELS[0].1);
        assert_eq!(vowel_formants(4.0), VOWELS[4].1);
        let mid = vowel_formants(0.5);
        assert!((mid[0] - (730.0 + 530.0) / 2.0).abs() < 1e-3);
    }

    #[test]
    fn the_tpt_band_pass_has_unity_gain_at_its_centre_and_none_far_away() {
        let sr = 48_000.0;
        let gain = |f: f32| {
            let mut t = Tpt::default();
            let c = Coef::new(1000.0, 4.0, sr);
            let mut peak = 0.0f32;
            for n in 0..9600 {
                let y = t.run((std::f32::consts::TAU * f * n as f32 / sr).sin(), &c).1;
                if n > 4800 {
                    peak = peak.max(y.abs());
                }
            }
            peak
        };
        assert!((gain(1000.0) - 1.0).abs() < 0.03, "{}", gain(1000.0));
        assert!(gain(100.0) < 0.1 && gain(10_000.0) < 0.15);
    }
}
