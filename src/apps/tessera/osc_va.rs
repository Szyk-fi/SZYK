//! The waveform oscillator: a band-limited virtual-analogue core (sine, triangle, saw, pulse and
//! the morph between them) with hard sync, a sub oscillator and up to eight "kernels" (unison
//! copies). The first four kernels are tuned by interval, the others spread by detune and pan.
//!
//! Generic parameters: 0 shape, 1 pulse width, 2 sub level, 3 sync ratio, 4 sync on, 5 kernels (1..8),
//! 6 detune, 7 stereo spread, 8..11 intervals of kernels 1-4, 12 start-phase randomness, 13 kernel level tilt.
//!
//! Aliasing: saw and pulse edges carry PolyBLEP corrections, the triangle's corners PolyBLAMP. Hard
//! sync and the sub oscillator apply the same correction to the reset they cause, on both sides of
//! the sample it lands in (the output runs one sample late to allow that).

use super::common::*;
use super::osc::OscIn;

pub struct Va {
    ph: [f32; 8],
    sph: [f32; 8],
    sq: [f32; 8],
    pend: [f32; 8],
    rng: Rng,
}

const DET_PATTERN: [f32; 8] = [0.0, 1.0, -1.0, 0.5, -0.5, 0.75, -0.75, 0.25];
const PAN_PATTERN: [f32; 8] = [0.0, -1.0, 1.0, -0.5, 0.5, -0.8, 0.8, 0.25];

pub fn tri_naive_pub(t: f32) -> f32 { tri_naive(t) }

#[inline]
fn tri_naive(t: f32) -> f32 {
    if t < 0.25 {
        4.0 * t
    } else if t < 0.75 {
        2.0 - 4.0 * t
    } else {
        4.0 * t - 4.0
    }
}

#[inline]
fn tri(t: f32, dt: f32) -> f32 {
    let mut y = tri_naive(t);
    // Slope changes at t = 0.25 (-8) and t = 0.75 (+8), each softened by a BLAMP.
    let a = (t - 0.25).rem_euclid(1.0);
    let b = (t - 0.75).rem_euclid(1.0);
    y += -8.0 * dt * 0.5 * blamp(a, dt) + 8.0 * dt * 0.5 * blamp(b, dt);
    y
}

/// The two-sided BLAMP residual for a slope change at phase 0 (t = phase since the corner).
#[inline]
fn blamp(t: f32, dt: f32) -> f32 {
    if t < dt {
        let x = t / dt - 1.0;
        -(x * x * x) / 3.0
    } else if t > 1.0 - dt {
        let x = (t - 1.0) / dt + 1.0;
        (x * x * x) / 3.0
    } else {
        0.0
    }
}

#[inline]
fn saw_naive(t: f32) -> f32 {
    2.0 * t - 1.0
}

#[inline]
fn pulse_naive(t: f32, w: f32) -> f32 {
    if t < w { 1.0 } else { -1.0 }
}

#[inline]
fn naive(shape: f32, t: f32, w: f32) -> f32 {
    if shape < 1.0 / 3.0 {
        lerp((TAU * t).sin(), tri_naive(t), shape * 3.0)
    } else if shape < 2.0 / 3.0 {
        lerp(tri_naive(t), saw_naive(t), shape * 3.0 - 1.0)
    } else {
        lerp(saw_naive(t), pulse_naive(t, w), shape * 3.0 - 2.0)
    }
}

#[inline]
fn wave(shape: f32, t: f32, dt: f32, w: f32) -> f32 {
    let saw = |t: f32| 2.0 * t - 1.0 - poly_blep(t, dt);
    let pulse = |t: f32| {
        let mut y = pulse_naive(t, w);
        y += poly_blep(t, dt);
        let t2 = (t - w).rem_euclid(1.0);
        y - poly_blep(t2, dt)
    };
    if shape < 1.0 / 3.0 {
        let x = shape * 3.0;
        let s = (TAU * t).sin();
        if x < 0.001 { s } else { lerp(s, tri(t, dt), x) }
    } else if shape < 2.0 / 3.0 {
        lerp(tri(t, dt), saw(t), shape * 3.0 - 1.0)
    } else {
        let x = shape * 3.0 - 2.0;
        if x < 0.001 { saw(t) } else { lerp(saw(t), pulse(t), x) }
    }
}

impl Va {
    pub fn new(seed: u32) -> Va {
        Va { ph: [0.0; 8], sph: [0.0; 8], sq: [1.0; 8], pend: [0.0; 8], rng: Rng::new(seed) }
    }

    pub fn render(&mut self, i: &OscIn, l: &mut [f32], r: &mut [f32]) {
        let n = l.len();
        let shape = i.p[0];
        let w = 0.5 - 0.47 * i.p[1];
        let sub_lvl = i.p[2] * 0.7;
        let sync_on = i.p[4] > 0.5;
        let ratio = 1.0 + i.p[3] * 7.0;
        let kc = ((i.p[5] * 7.0) + 0.5) as usize + 1;
        let det = i.p[6] * 0.6;
        let spread = i.p[7];
        let tilt = i.p[13];
        if i.trigger {
            for k in 0..8 {
                self.ph[k] = if i.p[12] > 0.001 { self.rng.uni() * i.p[12] } else { 0.0 };
                self.sph[k] = 0.0;
                self.sq[k] = 1.0;
            }
        }
        let norm = 1.0 / (kc as f32).sqrt();
        for k in 0..kc {
            let interval = (i.p[8 + (k % 4)] * 2.0 - 1.0) * 24.0;
            let st = interval.round() + det * DET_PATTERN[k] * if k >= 4 { 1.4 } else { 1.0 };
            let f = i.freq * st_ratio(st);
            let dt = (f / i.sr).clamp(1e-6, 0.45);
            let sdt = (dt * ratio).min(0.45);
            let pan = PAN_PATTERN[k] * spread;
            let (gl, gr) = ((0.5 - 0.5 * pan).sqrt(), (0.5 + 0.5 * pan).sqrt());
            let lvl = norm * (1.0 - tilt * 0.5 * (k as f32 / 8.0));
            let (mut ph, mut sph, mut sq, mut pend) = (self.ph[k], self.sph[k], self.sq[k], self.pend[k]);
            for s in 0..n {
                ph += dt;
                let mut wrapped = false;
                let mut frac = 0.0;
                if ph >= 1.0 {
                    ph -= 1.0;
                    wrapped = true;
                    frac = (ph / dt).min(1.0);
                }
                let mut cur;
                let mut corr_prev = 0.0;
                let mut corr_cur = 0.0;
                if sync_on {
                    sph += sdt;
                    if sph >= 1.0 {
                        sph -= 1.0;
                    }
                    if wrapped {
                        let at_event = (sph - frac * sdt).rem_euclid(1.0);
                        let before = naive(shape, at_event, w);
                        sph = frac * sdt;
                        let after = naive(shape, 0.0, w);
                        let jump = (after - before) * 0.5 * lvl;
                        cur = naive(shape, sph, w);
                        corr_prev += jump * frac * frac;
                        corr_cur -= jump * (1.0 - frac) * (1.0 - frac);
                    } else {
                        cur = wave(shape, sph, sdt, w);
                    }
                } else {
                    cur = wave(shape, ph, dt, w);
                }
                cur *= lvl;
                if sub_lvl > 0.001 {
                    if wrapped {
                        let jump = sub_lvl * 0.5 * (-2.0 * sq) * 0.5 * lvl;
                        sq = -sq;
                        corr_prev += jump * frac * frac;
                        corr_cur -= jump * (1.0 - frac) * (1.0 - frac);
                    }
                    cur += sub_lvl * 0.5 * sq * lvl;
                }
                cur += corr_cur;
                let out = pend + corr_prev;
                pend = cur;
                l[s] += out * gl;
                r[s] += out * gr;
            }
            self.ph[k] = ph;
            self.sph[k] = sph;
            self.sq[k] = sq;
            self.pend[k] = pend;
        }
    }
}
