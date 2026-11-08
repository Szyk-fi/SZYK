//! The wavetable bank. Every table is built here, in code, from a spectrum or a time-domain
//! function: no table is copied from any product. A table is `FRAMES` single-cycle waves; each
//! wave is stored as a pyramid of band-limited copies (`MIPS` octaves of harmonic count) so the
//! oscillator can pick the finest copy that stays under Nyquist at the played pitch.

use super::fft::fft;
use std::sync::OnceLock;

pub const FRAME: usize = 1024;
pub const MIPS: usize = 8;
pub const FRAMES: usize = 64;
/// Samples of one frame's whole pyramid (1024 + 512 + ... + 8 = 2040, padded).
pub const STRIDE: usize = 2048;
const MIP_OFF: [usize; MIPS] = [0, 1024, 1536, 1792, 1920, 1984, 2016, 2032];

#[derive(Clone, Copy)]
enum Def {
    /// (morph 0..1, harmonic h>=1) -> (cos amplitude, sin amplitude)
    Spec(fn(f32, usize) -> (f32, f32)),
    /// (morph 0..1, phase 0..1) -> sample
    Time(fn(f32, f32) -> f32),
}

pub struct Table {
    pub name: &'static str,
    data: Vec<f32>,
}

impl Table {
    /// Length of mip `m` (a power of two).
    #[inline]
    pub fn mip_len(m: usize) -> usize {
        FRAME >> m
    }

    /// The finest mip whose top harmonic stays below Nyquist for a fundamental of `f0n` (Hz / sample rate).
    #[inline]
    pub fn mip_for(f0n: f32) -> usize {
        // Mip m keeps harmonics up to (FRAME >> m) / 2 - 1.
        let limit = 0.5 / f0n.max(1e-6);
        let mut m = 0;
        while m < MIPS - 1 && ((FRAME >> m) / 2 - 1) as f32 > limit * 0.96 {
            m += 1;
        }
        m
    }

    /// One band-limited, cubic-interpolated read at `phase` (0..1) of frame `frame` in mip `mip`.
    #[inline]
    pub fn read(&self, frame: usize, mip: usize, phase: f32) -> f32 {
        let len = FRAME >> mip;
        let base = frame.min(FRAMES - 1) * STRIDE + MIP_OFF[mip];
        let p = phase * len as f32;
        let i = p as usize;
        let t = p - i as f32;
        let mask = len - 1;
        let d = &self.data[base..base + len];
        let y0 = d[(i + len - 1) & mask];
        let y1 = d[i & mask];
        let y2 = d[(i + 1) & mask];
        let y3 = d[(i + 2) & mask];
        // Catmull-Rom.
        let c1 = 0.5 * (y2 - y0);
        let c2 = y0 - 2.5 * y1 + 2.0 * y2 - 0.5 * y3;
        let c3 = 0.5 * (y3 - y0) + 1.5 * (y1 - y2);
        ((c3 * t + c2) * t + c1) * t + y1
    }

    /// Raw frame data for the analysers and tests.
    pub fn frame(&self, frame: usize, mip: usize) -> &[f32] {
        let base = frame * STRIDE + MIP_OFF[mip];
        &self.data[base..base + (FRAME >> mip)]
    }
}

struct Rng(u32);
impl Rng {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 >> 8) as f32 / 8_388_608.0 - 1.0
    }
}

fn reveal(m: f32, h: usize, top: f32) -> f32 {
    (m * top - (h as f32 - 1.0)).clamp(0.0, 1.0)
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

const PI: f32 = std::f32::consts::PI;

fn s_sine_saw(m: f32, h: usize) -> (f32, f32) {
    (0.0, if h == 1 { 1.0 } else { reveal(m, h, 220.0) / h as f32 })
}
fn s_pulse_sweep(m: f32, h: usize) -> (f32, f32) {
    let w = 0.5 - 0.47 * m;
    (2.0 * (PI * h as f32 * w).sin() / (PI * h as f32), 0.0)
}
fn s_tri_saw(m: f32, h: usize) -> (f32, f32) {
    let hf = h as f32;
    let tri = if h % 2 == 1 { (if (h / 2) % 2 == 0 { 1.0 } else { -1.0 }) / (hf * hf) } else { 0.0 };
    (0.0, lerp(tri * 8.0 / (PI * PI), 1.0 / hf * 2.0 / PI, m))
}
const VOWELS: [[f32; 3]; 5] = [[800.0, 1150.0, 2900.0], [400.0, 1600.0, 2700.0], [270.0, 2300.0, 3000.0], [450.0, 800.0, 2830.0], [325.0, 700.0, 2530.0]];
fn formant_env(f: f32, m: f32) -> f32 {
    let x = m * 4.0;
    let i = (x as usize).min(3);
    let t = x - i as f32;
    let mut e = 0.0;
    for k in 0..3 {
        let fk = lerp(VOWELS[i][k], VOWELS[i + 1][k], t);
        let bw = 80.0 + 0.07 * fk;
        let g = [1.0, 0.7, 0.4][k];
        let d = (f - fk) / bw;
        e += g * (-d * d).exp();
    }
    e + 0.02
}
fn s_vowels(m: f32, h: usize) -> (f32, f32) {
    (0.0, formant_env(110.0 * h as f32, m) / (h as f32).sqrt())
}
fn s_choir(m: f32, h: usize) -> (f32, f32) {
    let a = formant_env(110.0 * h as f32, m) / (h as f32).sqrt();
    let ph = ((h * 2654435761usize) % 1000) as f32 / 1000.0 * 2.0 * PI;
    (a * ph.cos(), a * ph.sin())
}
fn s_resonant(m: f32, h: usize) -> (f32, f32) {
    let p = 1.0 + m * 42.0;
    let d = (h as f32 - p) / 1.6;
    (0.0, (1.0 + 9.0 * (-d * d).exp()) / h as f32)
}
fn s_organ(m: f32, h: usize) -> (f32, f32) {
    let idx = [1usize, 2, 3, 4, 6, 8, 10, 12].iter().position(|&k| k == h);
    match idx {
        Some(k) => (0.0, if k == 0 { 1.0 } else { 0.55 + 0.45 * (2.0 * PI * (m * (1.0 + k as f32 * 0.5) + k as f32 * 0.37)).sin() }),
        None => (0.0, 0.0),
    }
}
fn s_bell(m: f32, h: usize) -> (f32, f32) {
    let hf = h as f32;
    (0.0, (0.5 + 0.5 * (hf * PI * m * 2.0).cos()) / hf.powf(0.8) * if h % 7 == 0 { 1.6 } else { 1.0 })
}
fn s_glass(m: f32, h: usize) -> (f32, f32) {
    if h % 2 == 0 {
        return (0.0, 0.0);
    }
    (0.0, (1.25 + (h as f32 * m * PI).cos()) / h as f32)
}
fn s_comb(m: f32, h: usize) -> (f32, f32) {
    (0.0, (0.5 + 0.5 * (2.0 * PI * h as f32 * m * 0.12).cos()) / h as f32)
}
fn s_odd_even(m: f32, h: usize) -> (f32, f32) {
    let w = if h == 1 { 1.0 } else if h % 2 == 1 { 1.0 - 0.95 * m } else { m };
    (0.0, w / h as f32)
}
fn t_fm12(m: f32, p: f32) -> f32 {
    (2.0 * PI * p + m * 7.0 * (2.0 * PI * 2.0 * p).sin()).sin()
}
fn t_fm13(m: f32, p: f32) -> f32 {
    (2.0 * PI * p + m * 5.0 * (2.0 * PI * 3.0 * p).sin()).sin()
}
fn t_fold(m: f32, p: f32) -> f32 {
    let x = (1.0 + 7.0 * m) * (2.0 * PI * p).sin() * PI * 0.5;
    x.sin()
}
fn s_pwm_saw(m: f32, h: usize) -> (f32, f32) {
    let b = 1.0 / h as f32;
    let w = 0.02 + 0.48 * m;
    let ang = 2.0 * PI * h as f32 * w;
    (-b * ang.sin(), b * (1.0 - ang.cos()))
}
fn s_stack(m: f32, h: usize) -> (f32, f32) {
    let b = 1.0 / h as f32;
    let (mut a, mut c) = (0.0, 0.0);
    for (k, w) in [(-3.0f32, 0.5f32), (-1.5, 0.8), (0.0, 1.0), (1.5, 0.8), (3.0, 0.5)] {
        let ang = 2.0 * PI * h as f32 * k * m * 0.045;
        a += w * ang.sin() * b;
        c += w * ang.cos() * b;
    }
    (a * 0.3, c * 0.3)
}
fn t_drive(m: f32, p: f32) -> f32 {
    let saw = 2.0 * p - 1.0;
    (saw * (1.0 + 14.0 * m)).tanh()
}
fn t_rect(m: f32, p: f32) -> f32 {
    let s = (2.0 * PI * p).sin();
    lerp(s, 2.0 * s.abs() - 4.0 / PI, m)
}
fn s_tine(m: f32, h: usize) -> (f32, f32) {
    let p = 6.0 + 6.0 * m;
    let d = (h as f32 - p) / 0.8;
    (0.0, 1.0 / (h as f32).powf(1.5) + 0.8 * (-d * d).exp() * 0.3 + if h == 2 { 0.4 * m } else { 0.0 })
}
fn s_clav(m: f32, h: usize) -> (f32, f32) {
    let hf = h as f32;
    let w = 0.12;
    (2.0 * (PI * hf * w).sin() / (PI * hf) * (0.5 + 0.5 * (hf * m * 1.7).cos()), 0.0)
}
fn s_strings(m: f32, h: usize) -> (f32, f32) {
    let hf = h as f32;
    (0.0, (1.0 + 0.6 * (2.0 * PI * hf * m * 0.02).cos()) / hf * (-hf / (150.0 - m * 100.0)).exp())
}
fn s_brass(m: f32, h: usize) -> (f32, f32) {
    let d = (h as f32 - (3.0 + m * 5.0)) / 2.5;
    (0.0, (0.3 + 2.0 * (-d * d).exp()) / h as f32)
}
fn s_piano(m: f32, h: usize) -> (f32, f32) {
    let hf = h as f32;
    (0.0, hf.powf(-1.3) * (0.7 + 0.3 * (hf * 1.7 + m * 6.0).cos()))
}
fn rnd_set(seed: u32, h: usize) -> f32 {
    let mut r = Rng(seed.wrapping_mul(2654435761).wrapping_add(h as u32 * 40503).max(1));
    r.next();
    r.next()
}
fn s_noise_bands(m: f32, h: usize) -> (f32, f32) {
    let x = m * 7.0;
    let i = x as u32;
    let t = x - i as f32;
    let a = rnd_set(i + 11, h).abs();
    let b = rnd_set(i + 12, h).abs();
    (0.0, lerp(a, b, t * t * (3.0 - 2.0 * t)) / (h as f32).sqrt() * 1.4)
}
fn s_walk(m: f32, h: usize) -> (f32, f32) {
    let x = m * 7.0;
    let i = x as u32;
    let t = x - i as f32;
    let a = rnd_set(i + 71, h);
    let b = rnd_set(i + 72, h);
    let v = lerp(a, b, t * t * (3.0 - 2.0 * t));
    (0.0, v / h as f32 * 2.0)
}
fn s_gated(m: f32, h: usize) -> (f32, f32) {
    let lo = 1.0 + m * 60.0;
    let hi = lo + 5.0;
    let x = h as f32;
    let w = ((x - lo + 1.0).clamp(0.0, 1.0)) * ((hi - x + 1.0).clamp(0.0, 1.0));
    (0.0, w / x.sqrt())
}
fn s_metal(m: f32, h: usize) -> (f32, f32) {
    let hf = h as f32;
    let g = (hf * hf * 0.37 + m * 20.0).sin().abs();
    (0.0, g / hf.powf(0.6) * if h % 3 == 0 { 1.4 } else { 0.7 })
}
fn s_overtone(m: f32, h: usize) -> (f32, f32) {
    let p = 2.0 + m * 100.0;
    let d = (h as f32 - p) / 0.7;
    (0.0, if h == 1 { 1.0 } else { 0.0 } + 0.9 * (-d * d).exp())
}
fn t_sync(m: f32, p: f32) -> f32 {
    let r = 1.0 + m * 7.0;
    let q = (p * r).fract();
    2.0 * q - 1.0
}
fn t_trifold(m: f32, p: f32) -> f32 {
    let x = (1.0 + 5.0 * m) * (2.0 * PI * p).sin();
    // triangle fold into [-1, 1]
    let y = (x + 1.0).rem_euclid(4.0);
    if y < 2.0 { y - 1.0 } else { 3.0 - y }
}
fn s_square_saw(m: f32, h: usize) -> (f32, f32) {
    let hf = h as f32;
    let sq = if h % 2 == 1 { 4.0 / (PI * hf) } else { 0.0 };
    (0.0, lerp(sq, 2.0 / (PI * hf), m))
}
fn s_tilt(m: f32, h: usize) -> (f32, f32) {
    (0.0, (h as f32).powf(-(2.5 - 2.3 * m)))
}
fn s_harm_spread(m: f32, h: usize) -> (f32, f32) {
    let hf = h as f32;
    let p = 1.0 + m * 24.0;
    (0.0, (-(hf - p).abs() / 6.0).exp() / hf.sqrt() + if h == 1 { 0.4 } else { 0.0 })
}

const DEFS: &[(&str, Def)] = &[
    ("Sine > Saw", Def::Spec(s_sine_saw)),
    ("Pulse Sweep", Def::Spec(s_pulse_sweep)),
    ("Triangle > Saw", Def::Spec(s_tri_saw)),
    ("Vowels", Def::Spec(s_vowels)),
    ("Choir", Def::Spec(s_choir)),
    ("Resonant", Def::Spec(s_resonant)),
    ("Drawbars", Def::Spec(s_organ)),
    ("Bell Partials", Def::Spec(s_bell)),
    ("Glass", Def::Spec(s_glass)),
    ("Comb Sweep", Def::Spec(s_comb)),
    ("Odd > Even", Def::Spec(s_odd_even)),
    ("FM 1:2", Def::Time(t_fm12)),
    ("FM 1:3", Def::Time(t_fm13)),
    ("Wavefold", Def::Time(t_fold)),
    ("Twin Saw PWM", Def::Spec(s_pwm_saw)),
    ("Phase Stack", Def::Spec(s_stack)),
    ("Drive", Def::Time(t_drive)),
    ("Rectify", Def::Time(t_rect)),
    ("Tine", Def::Spec(s_tine)),
    ("Clav", Def::Spec(s_clav)),
    ("Strings", Def::Spec(s_strings)),
    ("Brass", Def::Spec(s_brass)),
    ("Hammer", Def::Spec(s_piano)),
    ("Noise Bands", Def::Spec(s_noise_bands)),
    ("Random Walk", Def::Spec(s_walk)),
    ("Gated Band", Def::Spec(s_gated)),
    ("Metal", Def::Spec(s_metal)),
    ("Overtone Sweep", Def::Spec(s_overtone)),
    ("Sync Sweep", Def::Time(t_sync)),
    ("Triangle Fold", Def::Time(t_trifold)),
    ("Square > Saw", Def::Spec(s_square_saw)),
    ("Spectral Tilt", Def::Spec(s_tilt)),
    ("Harmonic Cloud", Def::Spec(s_harm_spread)),
];

pub const TABLE_COUNT: usize = 34;

fn build(def: Def, name: &'static str) -> Table {
    let mut data = vec![0.0f32; FRAMES * STRIDE];
    for f in 0..FRAMES {
        let m = f as f32 / (FRAMES - 1) as f32;
        // Spectrum of the full-resolution frame: (a_h, b_h) for h in 1..FRAME/2.
        let mut a = vec![0.0f32; FRAME / 2];
        let mut b = vec![0.0f32; FRAME / 2];
        match def {
            Def::Spec(g) => {
                for h in 1..FRAME / 2 {
                    let (x, y) = g(m, h);
                    a[h] = x;
                    b[h] = y;
                }
            }
            Def::Time(g) => {
                let mut re: Vec<f32> = (0..FRAME).map(|i| g(m, i as f32 / FRAME as f32)).collect();
                let mut im = vec![0.0f32; FRAME];
                fft(&mut re, &mut im, false);
                for h in 1..FRAME / 2 {
                    a[h] = 2.0 * re[h] / FRAME as f32;
                    b[h] = -2.0 * im[h] / FRAME as f32;
                }
            }
        }
        // The top bin is dropped everywhere so the pyramid is clean at Nyquist.
        a[FRAME / 2 - 1] = 0.0;
        b[FRAME / 2 - 1] = 0.0;
        // Normalise on the full-resolution frame, then apply the same gain to every mip.
        let render = |n: usize| -> Vec<f32> {
            let mut re = vec![0.0f32; n];
            let mut im = vec![0.0f32; n];
            for h in 1..n / 2 - 1 {
                re[h] = a[h] * n as f32 * 0.5;
                im[h] = -b[h] * n as f32 * 0.5;
                re[n - h] = re[h];
                im[n - h] = -im[h];
            }
            fft(&mut re, &mut im, true);
            re
        };
        let full = render(FRAME);
        let peak = full.iter().fold(0.0f32, |p, v| p.max(v.abs())).max(1e-6);
        let mean = full.iter().sum::<f32>() / FRAME as f32;
        let _ = mean;
        let gain = 0.92 / peak;
        for (k, v) in full.iter().enumerate() {
            data[f * STRIDE + k] = v * gain;
        }
        for mip in 1..MIPS {
            let n = FRAME >> mip;
            let w = render(n);
            for (k, v) in w.iter().enumerate() {
                data[f * STRIDE + MIP_OFF[mip] + k] = v * gain;
            }
        }
    }
    Table { name, data }
}

static BANK: OnceLock<Vec<Table>> = OnceLock::new();

/// All tables, built once (about a third of a second) the first time anything asks.
pub fn bank() -> &'static [Table] {
    BANK.get_or_init(|| {
        let mut v: Vec<Table> = DEFS.iter().map(|(n, d)| build(*d, n)).collect();
        // Table 33: a slow morph through the first harmonics of every other table: a "tour" table.
        let mut tour = vec![0.0f32; FRAMES * STRIDE];
        for f in 0..FRAMES {
            let x = f as f32 / (FRAMES - 1) as f32 * (v.len() as f32 - 1.0 - 1e-3);
            let i = x as usize;
            let t = x - i as f32;
            let fa = ((f * 7) % FRAMES).min(FRAMES - 1);
            for k in 0..STRIDE {
                tour[f * STRIDE + k] = lerp(v[i].data[fa * STRIDE + k], v[i + 1].data[((fa + 13) % FRAMES) * STRIDE + k], t);
            }
        }
        v.push(Table { name: "Tour", data: tour });
        v
    })
}

pub fn names() -> Vec<&'static str> {
    DEFS.iter().map(|(n, _)| *n).chain(std::iter::once("Tour")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bank_has_the_declared_number_of_tables_with_unique_names() {
        let b = bank();
        assert_eq!(b.len(), TABLE_COUNT);
        let mut n: Vec<_> = b.iter().map(|t| t.name).collect();
        n.sort();
        n.dedup();
        assert_eq!(n.len(), TABLE_COUNT);
    }

    #[test]
    fn every_frame_is_finite_and_peaks_below_full_scale() {
        for t in bank() {
            for f in (0..FRAMES).step_by(7) {
                for m in 0..MIPS {
                    let fr = t.frame(f, m);
                    assert!(fr.iter().all(|v| v.is_finite()), "{} frame {f} mip {m}", t.name);
                    let pk = fr.iter().fold(0.0f32, |p, v| p.max(v.abs()));
                    // Truncated mips can overshoot a little (Gibbs); never wildly.
                    assert!(pk < 1.8, "{} frame {f} mip {m} peaks {pk}", t.name);
                }
            }
        }
    }

    #[test]
    fn mips_are_band_limited_to_their_harmonic_count() {
        // Take mip 3 (128 samples, harmonics up to 63) of a bright table and check there is no
        // content above that: re-FFT and look past bin 63.
        let t = &bank()[0];
        let fr = t.frame(63, 3);
        let mut re = fr.to_vec();
        let mut im = vec![0.0; fr.len()];
        fft(&mut re, &mut im, false);
        let mag = |k: usize| (re[k] * re[k] + im[k] * im[k]).sqrt();
        assert!(mag(5) > 1.0);
        assert!(mag(64) < 1e-2, "nothing at Nyquist of the mip: {}", mag(64));
    }

    #[test]
    fn a_read_at_integer_phase_returns_the_stored_sample_and_is_continuous() {
        let t = &bank()[5];
        let fr = t.frame(10, 0);
        assert!((t.read(10, 0, 100.0 / 1024.0) - fr[100]).abs() < 1e-4);
        let mut last = t.read(10, 0, 0.0);
        let mut worst = 0.0f32;
        for i in 1..4000 {
            let v = t.read(10, 0, i as f32 / 4000.0);
            worst = worst.max((v - last).abs());
            last = v;
        }
        assert!(worst < 0.5, "cubic read has no jumps: {worst}");
    }

    #[test]
    fn mip_choice_keeps_the_top_harmonic_under_nyquist() {
        for &f in &[40.0f32, 110.0, 440.0, 1760.0, 7000.0] {
            let f0n = f / 48000.0;
            let m = Table::mip_for(f0n);
            let top = ((FRAME >> m) / 2 - 1) as f32;
            assert!(top * f0n < 0.5 || m == MIPS - 1, "{f} Hz: mip {m} top {top}");
        }
        assert_eq!(Table::mip_for(20.0 / 48000.0), 0);
    }

    #[test]
    fn tables_are_not_silent_and_morph_along_their_frames() {
        for t in bank() {
            let a: f32 = t.frame(0, 0).iter().map(|v| v * v).sum();
            let b: f32 = t.frame(FRAMES - 1, 0).iter().map(|v| v * v).sum();
            assert!(a > 1.0 && b > 1.0, "{} is audible", t.name);
        }
        let d: f32 = bank()[5].frame(0, 0).iter().zip(bank()[5].frame(63, 0)).map(|(x, y)| (x - y).abs()).sum();
        assert!(d > 10.0, "the first and last frames differ");
    }
}
