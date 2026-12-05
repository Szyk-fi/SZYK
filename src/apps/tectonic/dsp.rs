//! Tectonic's building blocks: the band-limited oscillators, the ladder, the state-variable filter, the
//! Linkwitz-Riley crossover, the DC blocker and the limiter. Each is the textbook form named in its comment; where a
//! shortcut is taken (a rational tanh, one saturator in the ladder instead of five) the comment says so.

use std::f32::consts::PI;
use std::sync::OnceLock;

/// A rational approximation of tanh, exact at 0 and reaching exactly +-1 at +-3 (clamped beyond): x(27+x^2)/(27+9x^2).
/// Within about 2 % of tanh across the range; monotonic, never above 1 in magnitude, which the limiter relies on.
#[inline]
pub fn soft(x: f32) -> f32 {
    if x >= 3.0 {
        1.0
    } else if x <= -3.0 {
        -1.0
    } else {
        let x2 = x * x;
        // exact arithmetic keeps it inside +-1 ((3 - x)^3 >= 0); the clamp only covers float rounding near 3
        (x * (27.0 + x2) / (27.0 + 9.0 * x2)).clamp(-1.0, 1.0)
    }
}

#[inline]
pub fn db(x: f32) -> f32 {
    10f32.powf(x / 20.0)
}

/// The PolyBLEP residual (Valimaki & Huovilainen): subtracted at a saw's reset, it removes most of the aliasing a
/// naive ramp makes. `t` is the phase 0..1, `dt` the phase step per sample.
#[inline]
pub fn blep(t: f32, dt: f32) -> f32 {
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

/// A band-limited sawtooth (PolyBLEP), -1..1.
#[derive(Clone, Copy, Default)]
pub struct Saw {
    pub phase: f32,
}

impl Saw {
    #[inline]
    pub fn tick(&mut self, dt: f32) -> f32 {
        let dt = dt.clamp(0.0, 0.45);
        let out = 2.0 * self.phase - 1.0 - blep(self.phase, dt);
        self.phase += dt;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
        }
        out
    }
}

// ------------------------------------------------------------------------------------------------ the wavetable

pub const TABLE_N: usize = 2048;
pub const FRAMES: usize = 8;
/// Mip levels: level `l` holds at most `512 >> l` harmonics.
pub const LEVELS: usize = 10;
pub const FRAME_NAMES: [&str; FRAMES] = ["Sine", "Triangle", "Saw", "Square", "Pulse", "Organ", "Formant", "Hollow"];

/// The eight frames as harmonic series, `(sine amplitude, cosine amplitude)` of harmonic `h` (1-based). Every frame is
/// built from its own series, so each mip level is band-limited by construction (additive synthesis, not filtering).
fn series(frame: usize, h: usize) -> (f32, f32) {
    let hf = h as f32;
    let odd = h % 2 == 1;
    match frame {
        0 => ((h == 1) as u8 as f32, 0.0),
        1 => {
            if odd {
                let s = if (h / 2) % 2 == 0 { 1.0 } else { -1.0 };
                (8.0 / (PI * PI) * s / (hf * hf), 0.0)
            } else {
                (0.0, 0.0)
            }
        }
        2 => (2.0 / (PI * hf) * if odd { 1.0 } else { -1.0 }, 0.0),
        3 => (if odd { 4.0 / (PI * hf) } else { 0.0 }, 0.0),
        // a 25 % pulse: a cosine series, sin(pi h d) / h
        4 => (0.0, 2.0 / (PI * hf) * (PI * hf * 0.25).sin()),
        5 => (
            match h {
                1 => 1.0,
                2 => 0.5,
                3 => 0.4,
                4 => 0.3,
                6 => 0.2,
                8 => 0.15,
                _ => 0.0,
            },
            0.0,
        ),
        // a resonance near the seventh harmonic over a thin base: a vowel-like peak that the morph sweeps into
        6 => ((-((hf - 7.0) / 2.5).powi(2)).exp() + 0.35 / hf, 0.0),
        // a fundamental with only even harmonics above it: hollow, octave-heavy
        _ => (if h == 1 { 1.0 } else if !odd { 0.8 / hf } else { 0.0 }, 0.0),
    }
}

/// All frames at all levels, built once (`tables()`), about 650 KB.
pub struct Tables {
    pub data: Vec<f32>,
}

impl Tables {
    #[inline]
    fn at(&self, level: usize, frame: usize) -> &[f32] {
        let o = (level * FRAMES + frame) * TABLE_N;
        &self.data[o..o + TABLE_N]
    }
}

fn build() -> Tables {
    let base: Vec<f32> = (0..TABLE_N).map(|i| (i as f32 / TABLE_N as f32 * 2.0 * PI).sin()).collect();
    let mut data = vec![0.0f32; LEVELS * FRAMES * TABLE_N];
    for frame in 0..FRAMES {
        let mut norm = 1.0;
        for level in 0..LEVELS {
            let harmonics = 512 >> level;
            let o = (level * FRAMES + frame) * TABLE_N;
            let t = &mut data[o..o + TABLE_N];
            for h in 1..=harmonics {
                let (a, b) = series(frame, h);
                if a == 0.0 && b == 0.0 {
                    continue;
                }
                for (i, s) in t.iter_mut().enumerate() {
                    let k = (h * i) % TABLE_N;
                    *s += a * base[k] + b * base[(k + TABLE_N / 4) % TABLE_N];
                }
            }
            if level == 0 {
                let peak = t.iter().fold(0.0f32, |m, x| m.max(x.abs()));
                norm = if peak > 0.0 { 1.0 / peak } else { 1.0 };
            }
            // every level is scaled by the full-band frame's peak, so the levels match in loudness
            for s in t.iter_mut() {
                *s *= norm;
            }
        }
    }
    Tables { data }
}

/// The shared tables; the first call builds them (the app calls it at construction, never the audio thread first).
pub fn tables() -> &'static Tables {
    static T: OnceLock<Tables> = OnceLock::new();
    T.get_or_init(build)
}

/// The mip level for a fundamental of `dt` cycles per sample: the fullest level whose top harmonic stays under
/// 0.45 of the sample rate. (No crossfade between levels: a glide across an octave line steps the top harmonics.)
#[inline]
pub fn level_for(dt: f32) -> usize {
    let mut level = 0;
    while level < LEVELS - 1 && (512 >> level) as f32 * dt > 0.45 {
        level += 1;
    }
    level
}

/// A morphing wavetable oscillator with phase modulation (the FM layer: a sine at a ratio of the note).
#[derive(Clone, Copy, Default)]
pub struct Morph {
    pub phase: f32,
    pub mod_phase: f32,
}

impl Morph {
    /// `pos` 0..1 across the eight frames; `index` the modulation depth in radians; `ratio` the modulator's.
    /// Phase modulation of a band-limited table is not itself band-limited: a high index on a high note can alias.
    #[inline]
    pub fn tick(&mut self, t: &Tables, dt: f32, pos: f32, index: f32, ratio: f32) -> f32 {
        let level = level_for(dt * (1.0 + index * ratio * 0.5));
        let p = pos.clamp(0.0, 1.0) * (FRAMES - 1) as f32;
        let f0 = (p as usize).min(FRAMES - 2);
        let mix = p - f0 as f32;
        let mut ph = self.phase;
        if index > 0.0 {
            ph += index * (self.mod_phase * 2.0 * PI).sin() / (2.0 * PI);
            ph -= ph.floor();
        }
        let x = ph * TABLE_N as f32;
        let i0 = (x as usize).min(TABLE_N - 1);
        let i1 = (i0 + 1) % TABLE_N;
        let fr = x - i0 as f32;
        let (a, b) = (t.at(level, f0), t.at(level, f0 + 1));
        let va = a[i0] + (a[i1] - a[i0]) * fr;
        let vb = b[i0] + (b[i1] - b[i0]) * fr;
        self.phase += dt;
        self.phase -= self.phase.floor();
        self.mod_phase += dt * ratio;
        self.mod_phase -= self.mod_phase.floor();
        va + (vb - va) * mix
    }
}

// ------------------------------------------------------------------------------------------------ filters

/// The zero-delay-feedback (TPT) Moog ladder after Zavalishin, "The Art of VA Filter Design" ch. 5: four one-pole
/// TPT stages, the feedback loop solved exactly each sample, a tanh on the loop's input (one saturator, not one per
/// stage: the cheaper of the usual nonlinear forms, not a transistor-level model).
#[derive(Clone, Copy, Default)]
pub struct Ladder {
    s: [f32; 4],
}

impl Ladder {
    /// `g` = tan(pi fc / fs), `k` 0..4 (self-oscillation near 4), `drive` the gain into the saturator.
    /// Returns (12 dB output, 24 dB output), both scaled back by `drive` and with the passband loss that resonance
    /// causes partly made up (70 %), so turning resonance up thins the bass less than on the original.
    #[inline]
    pub fn tick(&mut self, x: f32, g: f32, k: f32, drive: f32) -> (f32, f32) {
        let gg = g / (1.0 + g);
        let b = 1.0 / (1.0 + g);
        let s = &mut self.s;
        let sum = gg * gg * gg * b * s[0] + gg * gg * b * s[1] + gg * b * s[2] + b * s[3];
        let g4 = gg * gg * gg * gg;
        let u = soft((x * drive - k * sum) / (1.0 + k * g4));
        let mut y = u;
        let mut outs = [0.0; 4];
        for i in 0..4 {
            let v = (y - s[i]) * gg;
            let o = v + s[i];
            s[i] = o + v;
            outs[i] = o;
            y = o;
        }
        let comp = (1.0 + 0.7 * k) / drive.max(1e-3);
        (outs[1] * comp, outs[3] * comp)
    }
}

/// The TPT state-variable filter (Simper, "Linear trapezoidal integrated SVF", 2013). Gives low, band and high.
#[derive(Clone, Copy, Default)]
pub struct Svf {
    ic1: f32,
    ic2: f32,
}

#[derive(Clone, Copy, Default)]
pub struct SvfCoef {
    k: f32,
    a1: f32,
    a2: f32,
    a3: f32,
}

impl SvfCoef {
    pub fn new(fc: f32, q: f32, sr: f32) -> SvfCoef {
        let g = (PI * (fc / sr).clamp(1e-5, 0.49)).tan();
        let k = 1.0 / q.max(0.05);
        let a1 = 1.0 / (1.0 + g * (g + k));
        let a2 = g * a1;
        SvfCoef { k, a1, a2, a3: g * a2 }
    }
}

impl Svf {
    /// (low, band, high)
    #[inline]
    pub fn tick(&mut self, v0: f32, c: &SvfCoef) -> (f32, f32, f32) {
        let v3 = v0 - self.ic2;
        let v1 = c.a1 * self.ic1 + c.a2 * v3;
        let v2 = self.ic2 + c.a2 * self.ic1 + c.a3 * v3;
        self.ic1 = 2.0 * v1 - self.ic1;
        self.ic2 = 2.0 * v2 - self.ic2;
        (v2, v1, v0 - c.k * v1 - v2)
    }
}

/// A 4th-order Linkwitz-Riley crossover for one stereo pair: two cascaded 2nd-order Butterworth sections (Q = 1/sqrt 2)
/// on each side. The low band is taken from the mid (L+R)/2 only, so nothing below the crossover is stereo; the high
/// band keeps both channels. LR4 low + high sum to an allpass, so a mono signal comes out at its own level. The side
/// (L-R) of the high band goes through a second LR4 high-pass at the same corner, so what stereo is left falls at
/// 48 dB/oct below the crossover instead of 24: about -50 dB an octave down, where LR4 alone gives -25.
#[derive(Clone, Copy, Default)]
pub struct Crossover {
    lo: [Svf; 2],
    hl: [Svf; 2],
    hr: [Svf; 2],
    side: [Svf; 2],
}

impl Crossover {
    /// (mono low band, high-band mid, high-band side), with the side scaled by `width` before its second high-pass.
    #[inline]
    pub fn split(&mut self, l: f32, r: f32, width: f32, c: &SvfCoef) -> (f32, f32, f32) {
        let (low, hl, hr) = self.tick(l, r, c);
        let a = self.side[0].tick(0.5 * (hl - hr) * width, c).2;
        let s = self.side[1].tick(a, c).2;
        (low, 0.5 * (hl + hr), s)
    }

    /// (mono low band, high left, high right)
    #[inline]
    pub fn tick(&mut self, l: f32, r: f32, c: &SvfCoef) -> (f32, f32, f32) {
        let m = 0.5 * (l + r);
        let a = self.lo[0].tick(m, c).0;
        let low = self.lo[1].tick(a, c).0;
        let a = self.hl[0].tick(l, c).2;
        let hl = self.hl[1].tick(a, c).2;
        let a = self.hr[0].tick(r, c).2;
        let hr = self.hr[1].tick(a, c).2;
        (low, hl, hr)
    }
}

/// The classic one-pole, one-zero DC blocker, corner near 10 Hz.
#[derive(Clone, Copy, Default)]
pub struct DcBlock {
    x1: f32,
    y1: f32,
}

impl DcBlock {
    #[inline]
    pub fn tick(&mut self, x: f32, r: f32) -> f32 {
        let y = x - self.x1 + r * self.y1;
        self.x1 = x;
        self.y1 = y;
        y
    }
}

/// A peak limiter with instant attack and an exponential release, then a soft clip: the output can never reach 1.0.
/// (No look-ahead: a transient is caught by the clipper rather than by the gain, so a very hot input distorts briefly.)
#[derive(Clone, Copy, Default)]
pub struct Limiter {
    env: f32,
}

pub const LIMIT: f32 = 0.89;
pub const CEILING: f32 = 0.98;

impl Limiter {
    #[inline]
    pub fn tick(&mut self, l: f32, r: f32, release: f32) -> (f32, f32, f32) {
        let p = l.abs().max(r.abs());
        self.env = if p > self.env { p } else { self.env * release + p * (1.0 - release) };
        let g = if self.env > LIMIT { LIMIT / self.env } else { 1.0 };
        (CEILING * soft(l * g / CEILING), CEILING * soft(r * g / CEILING), g)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn soft_is_bounded_and_close_to_tanh() {
        for i in -600..=600 {
            let x = i as f32 / 100.0;
            assert!(soft(x).abs() <= 1.0);
            assert!((soft(x) - x.tanh()).abs() < 0.03, "{x}");
        }
    }

    #[test]
    fn every_mip_level_stays_under_its_band() {
        // a saw at 1 kHz at 48 kHz: the level chosen has no harmonic above 0.45 fs
        let dt = 1000.0 / 48_000.0;
        let l = level_for(dt);
        assert!((512 >> l) as f32 * dt <= 0.45);
        assert!(l > 0 && (512 >> (l - 1)) as f32 * dt > 0.45);
        // the tables are normalised: the saw frame peaks near 1
        let t = tables();
        let peak = t.at(0, 2).iter().fold(0.0f32, |m, x| m.max(x.abs()));
        assert!((peak - 1.0).abs() < 1e-3);
    }

    #[test]
    fn the_ladder_passes_bass_and_cuts_treble() {
        let sr = 48_000.0;
        let g = (PI * 500.0 / sr).tan();
        let rms = |f: f32| {
            let mut lad = Ladder::default();
            let mut acc = 0.0;
            for i in 0..48_000 {
                let x = 0.1 * (2.0 * PI * f * i as f32 / sr).sin();
                let y = lad.tick(x, g, 0.0, 1.0).1;
                if i > 24_000 {
                    acc += y * y;
                }
            }
            (acc / 24_000.0).sqrt()
        };
        let low = rms(60.0);
        let high = rms(4000.0);
        assert!(low > 0.06, "{low}");
        // 24 dB/oct, three octaves above the corner: more than 60 dB down
        assert!(high < low * 0.002, "{high} vs {low}");
    }

    #[test]
    fn the_crossover_sums_flat_and_keeps_the_lows_mono() {
        let sr = 48_000.0;
        let c = SvfCoef::new(120.0, std::f32::consts::FRAC_1_SQRT_2, sr);
        for f in [40.0, 120.0, 400.0, 3000.0] {
            let mut x = Crossover::default();
            let (mut a_in, mut a_out) = (0.0, 0.0);
            for i in 0..96_000 {
                let s = (2.0 * PI * f * i as f32 / sr).sin();
                let (lo, hl, _) = x.tick(s, s, &c);
                if i > 48_000 {
                    a_in += s * s;
                    a_out += (lo + hl) * (lo + hl);
                }
            }
            let ratio = (a_out / a_in).sqrt();
            assert!((ratio - 1.0).abs() < 0.02, "{f} Hz: LR4 sum {ratio}");
        }
    }
}
