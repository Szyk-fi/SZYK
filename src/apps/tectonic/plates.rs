//! The plates: eight very slow modulators that move the sound, every one a pure function of the evolution clock
//! `t` (seconds) and the seed. Because nothing here keeps state, the platter can scrub the clock forward and back and
//! a note can restart it, and the same seed and the same clock give the same sound.
//!
//! - Three smooth random walks: a discrete Ornstein-Uhlenbeck process (AR(1), w[k] = a w[k-1] + noise[k]) on knots,
//!   truncated to its last 24 knots (a^24 < 0.005, so the cut is inaudible), joined by Catmull-Rom curves.
//! - Three LFOs (two sines, one triangle).
//! - The Lorenz attractor (sigma 10, rho 28, beta 8/3), integrated once with fourth-order Runge-Kutta into a table
//!   and read at the clock: its x and z are two plates. Chaotic, so it never settles into a period of its own.
//!
//! The periods are 8.4 s times powers of the golden ratio (8.4, 13.6, 22, 35.6, 57.6, 93, 151 s): no two are in a
//! whole-number ratio, so the plates never line up into one repeating cycle.

use std::sync::OnceLock;

pub const N: usize = 8;
pub const NAMES: [&str; N] = ["WALK I", "SINE II", "WALK III", "TRI IV", "LORENZ X", "WALK VI", "SINE VII", "LORENZ Z"];
const PHI: f64 = 1.618_033_988_749_895;
const BASE: f64 = 8.4;
pub const LORENZ: [usize; 2] = [4, 7];

/// Seconds of the plate's period (or, for a walk, five knots: about how long it takes to forget where it was).
pub fn period(k: usize) -> f64 {
    match k {
        4 | 7 => 0.0,
        _ => BASE * PHI.powi(k as i32),
    }
}

fn hash(seed: u32, k: i64, salt: u32) -> f32 {
    let mut x = (k as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ ((seed as u64) << 32) ^ (salt as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
    x ^= x >> 33;
    x = x.wrapping_mul(0xff51_afd7_ed55_8ccd);
    x ^= x >> 33;
    x = x.wrapping_mul(0xc4ce_b9fe_1a85_ec53);
    x ^= x >> 33;
    (x >> 40) as f32 / (1u64 << 24) as f32 * 2.0 - 1.0
}

const AR: f32 = 0.8;
const MEMORY: i64 = 24;

/// The walk's value at knot `k`: the last `MEMORY` noises, each worth `AR` less per knot it is old.
fn knot(seed: u32, salt: u32, k: i64) -> f32 {
    let mut w = 0.0;
    let mut a = 1.0;
    for j in 0..MEMORY {
        w += a * hash(seed, k - j, salt);
        a *= AR;
    }
    // AR(1) on uniform noise: std = sqrt((1/3) / (1 - a^2)) ~ 0.96; scaled so most of it lies inside -1..1
    w * 0.75
}

fn walk(seed: u32, salt: u32, t: f64, spacing: f64) -> f32 {
    let x = t / spacing;
    let k = x.floor() as i64;
    let f = (x - k as f64) as f32;
    let (p0, p1, p2, p3) = (knot(seed, salt, k - 1), knot(seed, salt, k), knot(seed, salt, k + 1), knot(seed, salt, k + 2));
    // Catmull-Rom through the four knots
    let v = 0.5 * (2.0 * p1 + (-p0 + p2) * f + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * f * f + (-p0 + 3.0 * p1 - 3.0 * p2 + p3) * f * f * f);
    crate::apps::tectonic::dsp::soft(v)
}

// ------------------------------------------------------------------------------------------------ Lorenz

/// Lorenz time per second of evolution: one lobe change every twenty seconds or so.
const LZ_RATE: f64 = 0.05;
const LZ_H: f64 = 0.005;
const LZ_EVERY: usize = 4;
/// Lorenz time units in the table (about 2.2 hours of evolution).
const LZ_SPAN: f64 = 400.0;

struct Lorenz {
    x: Vec<f32>,
    z: Vec<f32>,
}

fn lorenz() -> &'static Lorenz {
    static L: OnceLock<Lorenz> = OnceLock::new();
    L.get_or_init(|| {
        let f = |s: [f64; 3]| [10.0 * (s[1] - s[0]), s[0] * (28.0 - s[2]) - s[1], s[0] * s[1] - 8.0 / 3.0 * s[2]];
        let add = |a: [f64; 3], b: [f64; 3], h: f64| [a[0] + b[0] * h, a[1] + b[1] * h, a[2] + b[2] * h];
        let mut s = [1.0, 1.0, 20.0];
        // run off the transient so the table starts on the attractor
        let steps = (LZ_SPAN / LZ_H) as usize;
        let (mut xs, mut zs) = (Vec::with_capacity(steps / LZ_EVERY + 1), Vec::with_capacity(steps / LZ_EVERY + 1));
        for i in 0..steps + 2000 {
            let k1 = f(s);
            let k2 = f(add(s, k1, LZ_H / 2.0));
            let k3 = f(add(s, k2, LZ_H / 2.0));
            let k4 = f(add(s, k3, LZ_H));
            for d in 0..3 {
                s[d] += LZ_H / 6.0 * (k1[d] + 2.0 * k2[d] + 2.0 * k3[d] + k4[d]);
            }
            if i >= 2000 && (i - 2000) % LZ_EVERY == 0 {
                xs.push(s[0] as f32);
                zs.push(s[2] as f32);
            }
        }
        Lorenz { x: xs, z: zs }
    })
}

/// Builds the shared tables now (call from the UI thread; the audio thread must never be first).
pub fn warm() {
    let _ = lorenz();
}

fn lorenz_at(t: f64, seed: u32) -> (f32, f32) {
    let l = lorenz();
    let n = l.x.len();
    let step = LZ_H * LZ_EVERY as f64;
    // each seed starts somewhere else on the attractor
    let pos = ((t * LZ_RATE + seed as f64 * 37.3) / step).rem_euclid(n as f64 - 1.0);
    let i = pos as usize;
    let f = (pos - i as f64) as f32;
    let j = (i + 1).min(n - 1);
    let x = l.x[i] + (l.x[j] - l.x[i]) * f;
    let z = l.z[i] + (l.z[j] - l.z[i]) * f;
    // x lies within about +-20, z within about 5..48
    ((x / 18.0).clamp(-1.0, 1.0), ((z - 25.0) / 18.0).clamp(-1.0, 1.0))
}

/// All eight plates at evolution time `t` (seconds) for `seed`, each -1..1.
pub fn at(t: f64, seed: u32) -> [f32; N] {
    let ph = |k: usize| (hash(seed, k as i64, 99) as f64 + 1.0) * 0.5;
    let sine = |k: usize| ((t / period(k) + ph(k)) * std::f64::consts::TAU).sin() as f32;
    let tri = |k: usize| {
        let u = (t / period(k) + ph(k)).rem_euclid(1.0) as f32;
        4.0 * (u - 0.5).abs() - 1.0
    };
    let (lx, lz) = lorenz_at(t, seed);
    [walk(seed, 1, t, period(0) / 5.0), sine(1), walk(seed, 3, t, period(2) / 5.0), tri(3), lx, walk(seed, 6, t, period(5) / 5.0), sine(6), lz]
}

/// Destinations the plates move.
pub const D_WAVE: usize = 0;
pub const D_CUTOFF: usize = 1;
pub const D_RESO: usize = 2;
pub const D_SPREAD: usize = 3;
pub const D_DRIVE: usize = 4;
pub const D_SUB: usize = 5;
pub const D_WIDTH: usize = 6;
pub const D_VOWEL: usize = 7;
pub const ND: usize = 8;
pub const DEST_NAMES: [&str; ND] = ["WAVE", "CUTOFF", "RESO", "SPREAD", "DRIVE", "SUB", "WIDTH", "VOWEL"];

/// Which plates move which destination: each destination hears its own mix, so no two move in step.
pub const MATRIX: [[f32; N]; ND] = [
    [0.5, 0.0, 0.3, 0.0, 0.6, 0.0, 0.4, 0.0],
    [0.0, 0.4, 0.5, 0.0, 0.3, 0.3, 0.0, 0.4],
    [0.3, 0.0, 0.0, 0.5, 0.0, 0.0, 0.3, 0.5],
    [0.0, 0.5, 0.0, 0.3, 0.4, 0.3, 0.0, 0.0],
    [0.4, 0.0, 0.0, 0.3, 0.0, 0.5, 0.0, 0.4],
    [0.0, 0.3, 0.4, 0.0, 0.0, 0.0, 0.5, 0.3],
    [0.3, 0.0, 0.3, 0.0, 0.5, 0.0, 0.0, 0.3],
    [0.0, 0.0, 0.0, 0.6, 0.5, 0.0, 0.4, 0.0],
];

/// Each destination's movement, -1..1: a weighted mean of the plates, the two Lorenz plates weighted by `chaos`
/// (0..1) against the walks and LFOs.
pub fn destinations(p: &[f32; N], chaos: f32) -> [f32; ND] {
    let mut out = [0.0; ND];
    for (d, row) in MATRIX.iter().enumerate() {
        let (mut sum, mut wsum) = (0.0, 0.0);
        for k in 0..N {
            let w = row[k] * if LORENZ.contains(&k) { chaos * 2.0 } else { 1.0 - 0.5 * chaos };
            sum += w * p[k];
            wsum += w;
        }
        // a mean of three or four plates that rarely agree swings less than any one of them: 1.6 brings its usual
        // range back to about that of a single plate (the clamp only bites when they do agree)
        out[d] = if wsum > 0.0 { (1.6 * sum / wsum).clamp(-1.0, 1.0) } else { 0.0 };
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plates_are_smooth_bounded_and_a_function_of_the_clock() {
        warm();
        let mut last = at(0.0, 7);
        for i in 1..20_000 {
            let t = i as f64 * 0.05;
            let p = at(t, 7);
            for k in 0..N {
                assert!(p[k].abs() <= 1.0);
                assert!((p[k] - last[k]).abs() < 0.08, "plate {k} jumps at {t}");
            }
            last = p;
        }
        assert_eq!(at(123.4, 7), at(123.4, 7));
        assert_ne!(at(123.4, 7), at(123.4, 8), "the seed matters");
    }

    #[test]
    fn every_plate_moves_over_a_few_minutes() {
        for k in 0..N {
            let (mut lo, mut hi) = (1.0f32, -1.0f32);
            for i in 0..3000 {
                let v = at(i as f64 * 0.2, 3)[k];
                lo = lo.min(v);
                hi = hi.max(v);
            }
            assert!(hi - lo > 0.4, "plate {k} ({}) spans only {lo}..{hi} in ten minutes", NAMES[k]);
        }
    }
}
