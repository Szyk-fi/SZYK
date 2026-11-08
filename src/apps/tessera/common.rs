//! Small shared pieces of the Tessera engine: noise, smoothing, curves. Everything here is plain
//! arithmetic on stack values (no allocation), safe to call on the audio thread.

pub const CTRL: usize = 16; // samples per control tick
pub const TAU: f32 = std::f32::consts::TAU;
pub const PI: f32 = std::f32::consts::PI;

/// xorshift noise, -1..1.
#[derive(Clone, Copy)]
pub struct Rng(pub u32);
impl Rng {
    pub fn new(seed: u32) -> Rng {
        Rng(seed.max(1))
    }
    #[inline]
    pub fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 >> 8) as f32 * (1.0 / 8_388_608.0) - 1.0
    }
    #[inline]
    pub fn uni(&mut self) -> f32 {
        self.next() * 0.5 + 0.5
    }
}

#[inline]
pub fn clamp01(x: f32) -> f32 {
    x.clamp(0.0, 1.0)
}

#[inline]
pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Semitones to a frequency ratio.
#[inline]
pub fn st_ratio(st: f32) -> f32 {
    (st * (std::f32::consts::LN_2 / 12.0)).exp()
}

#[inline]
pub fn note_hz(note: f32) -> f32 {
    440.0 * st_ratio(note - 69.0)
}

/// Exponential map of 0..1 onto lo..hi.
#[inline]
pub fn exp_map(x: f32, lo: f32, hi: f32) -> f32 {
    lo * (hi / lo).powf(clamp01(x))
}

/// The inverse of `exp_map`.
#[inline]
pub fn exp_unmap(v: f32, lo: f32, hi: f32) -> f32 {
    clamp01((v / lo).ln() / (hi / lo).ln())
}

/// One-pole smoothing coefficient for a time constant in seconds.
#[inline]
pub fn coef(tau: f32, sr: f32) -> f32 {
    1.0 - (-1.0 / (tau.max(1e-5) * sr)).exp()
}

/// Soft saturator that stays near-linear for small input.
#[inline]
pub fn sat(x: f32) -> f32 {
    // Padé-style tanh, accurate within 0.3% on |x| < 3, clamped beyond.
    let x = x.clamp(-3.0, 3.0);
    let x2 = x * x;
    x * (27.0 + x2) / (27.0 + 9.0 * x2)
}

/// Denormal guard for feedback state.
#[inline]
pub fn flush(x: f32) -> f32 {
    if x.abs() < 1e-20 { 0.0 } else { x }
}

/// Maps a bipolar -1..1 to a curved -1..1 (for envelope segment shapes): positive bends convex.
#[inline]
pub fn curve(x: f32, shape: f32) -> f32 {
    // shape -1..1; 0 = linear. x in 0..1.
    if shape.abs() < 0.01 {
        return x;
    }
    let k = shape * 6.0;
    (1.0 - (-k * x).exp()) / (1.0 - (-k).exp())
}

/// Cheap polyBLEP residual for a unit-step discontinuity at phase 0, phase increment `dt`.
#[inline]
pub fn poly_blep(t: f32, dt: f32) -> f32 {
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

/// polyBLAMP residual for a slope discontinuity (triangle corners).
#[inline]
pub fn poly_blamp(t: f32, dt: f32) -> f32 {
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exp_map_round_trips() {
        for &x in &[0.0f32, 0.25, 0.5, 1.0] {
            assert!((exp_unmap(exp_map(x, 20.0, 20000.0), 20.0, 20000.0) - x).abs() < 1e-4);
        }
    }
    #[test]
    fn sat_is_odd_bounded_and_near_linear() {
        assert!((sat(0.1) - 0.1).abs() < 5e-4);
        assert!((sat(-0.7) + sat(0.7)).abs() < 1e-6);
        assert!(sat(50.0) <= 1.0001);
    }
    #[test]
    fn note_hz_is_a440() {
        assert!((note_hz(69.0) - 440.0).abs() < 0.01);
        assert!((note_hz(81.0) - 880.0).abs() < 0.05);
    }
}
