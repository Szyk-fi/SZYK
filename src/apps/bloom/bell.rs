//! Anemone's temple bell: one soft strike, built by additive synthesis (nothing sampled).
//!
//! A large bronze bell is not a harmonic sound. Its partials sit at the inharmonic ratios of the hum, prime, minor
//! third (tierce), fifth, octave (nominal) and the higher modes; the low ones ring for ten seconds and more, the high
//! ones die within a second or two, and because no real bell is perfectly round every partial is a close pair of
//! modes that beat slowly against each other. That is what this makes:
//!
//! - 9 partials at the ratios `RATIOS` (hum 0.5, prime 1, tierce 1.183, quint 1.506, nominal 2, then 2.514, 2.662,
//!   3.011, 4.166), each a pair of modes a fraction of a hertz apart (`BEAT`): a slow, shallow shimmer, never a tremolo;
//! - each partial decays by its own exponential, 12 s down to 1.2 s to reach -60 dB (`T60`), so the sound thins out
//!   from bright to a bare hum;
//! - a soft strike: a 6 ms swell instead of a click, an upper partial tilt that is steeper for a gentle strike, and a
//!   gentle one-pole low-pass that opens with how hard it is struck;
//! - done when every partial is below -100 dB: then `render_add` does nothing at all and the output is exactly zero.
//!
//! Real time: the state is a fixed set of arrays, `strike` and `render_add` never allocate or lock, and the sine of
//! each mode is a rotating phasor (4 multiplies per sample), renormalised every 2048 samples against drift.
//! Nothing here was heard by ear; the tests measure level, decay, silence and allocation.

use std::f32::consts::TAU;

/// Partials of the bell.
pub const PARTIALS: usize = 9;
/// Frequency of each partial as a ratio of the prime.
pub const RATIOS: [f32; PARTIALS] = [0.5, 1.0, 1.183, 1.506, 2.0, 2.514, 2.662, 3.011, 4.166];
/// How strong each partial is at the strike (before the tilt).
const GAINS: [f32; PARTIALS] = [0.55, 1.0, 0.55, 0.42, 0.42, 0.20, 0.16, 0.10, 0.06];
/// Seconds for each partial to fall 60 dB.
pub const T60: [f32; PARTIALS] = [12.0, 10.0, 7.0, 5.5, 4.5, 3.0, 2.5, 1.8, 1.2];
/// Hertz between the two modes of each partial: the slow beating (a period of 1 to 5 seconds).
pub const BEAT: [f32; PARTIALS] = [0.18, 0.31, 0.47, 0.26, 0.62, 0.38, 0.77, 0.93, 1.13];
/// How much of a partial the second mode carries (the first carries the rest): a shallow beat.
const TWIN: f32 = 0.35;
/// Below this (relative to a full strike) a partial is gone and the bell is done (-100 dB).
const DONE: f32 = 1.0e-5;
/// The bell's own gain, set so a normal strike (velocity 0.65) peaks near the notes of Anemone's own voices.
pub const OUT_GAIN: f32 = 0.10;
/// The strike of the greeting: soft.
pub const GREETING_VELOCITY: f32 = 0.65;

/// One bell. Not `Clone`: it is the audio thread's.
pub struct Bell {
    sr: f32,
    /// Phasor of each mode: cosine and sine.
    c: [[f32; 2]; PARTIALS],
    s: [[f32; 2]; PARTIALS],
    /// Rotation per sample of each mode.
    cw: [[f32; 2]; PARTIALS],
    sw: [[f32; 2]; PARTIALS],
    /// Amplitude of each mode (gain, tilt, share and velocity folded in).
    amp: [[f32; 2]; PARTIALS],
    /// Decay envelope of each partial, and its per-sample factor.
    env: [f32; PARTIALS],
    dec: [f32; PARTIALS],
    /// The soft strike's swell (0 to 1) and its rate.
    swell: f32,
    swell_k: f32,
    /// The gentle low-pass.
    lp: f32,
    lp_k: f32,
    since_norm: u32,
    alive: bool,
}

impl Bell {
    pub fn new(sample_rate: f32) -> Bell {
        Bell {
            sr: sample_rate.max(8000.0),
            c: [[1.0; 2]; PARTIALS],
            s: [[0.0; 2]; PARTIALS],
            cw: [[1.0; 2]; PARTIALS],
            sw: [[0.0; 2]; PARTIALS],
            amp: [[0.0; 2]; PARTIALS],
            env: [0.0; PARTIALS],
            dec: [1.0; PARTIALS],
            swell: 1.0,
            swell_k: 1.0,
            lp: 0.0,
            lp_k: 1.0,
            since_norm: 0,
            alive: false,
        }
    }

    pub fn set_rate(&mut self, sample_rate: f32) {
        if (sample_rate - self.sr).abs() > 1.0 && sample_rate >= 8000.0 {
            self.sr = sample_rate;
            // a ringing bell keeps its old rotation otherwise: end it rather than detune it
            self.alive = false;
        }
    }

    /// True while there is anything left to hear.
    pub fn alive(&self) -> bool {
        self.alive
    }

    /// Ends the bell at once (STOP): the next block is silent.
    pub fn kill(&mut self) {
        self.alive = false;
        self.lp = 0.0;
    }

    /// Strikes the bell once: `prime_hz` is the prime (the bell's pitch), `velocity` 0 to 1 how hard (a gentle strike
    /// is darker and has a longer swell). A bell already ringing is restarted (the same bell struck again).
    pub fn strike(&mut self, prime_hz: f32, velocity: f32) {
        let v = velocity.clamp(0.05, 1.0);
        let tilt = 0.78 + 0.17 * v;
        let ln1000 = 6.907_755_3_f32; // ln(10^3): -60 dB
        for k in 0..PARTIALS {
            let f = prime_hz * RATIOS[k];
            let usable = f > 20.0 && f < 0.42 * self.sr;
            let a = if usable { GAINS[k] * tilt.powi(k as i32) * v * OUT_GAIN } else { 0.0 };
            for m in 0..2 {
                let fm = (f + if m == 0 { -0.5 } else { 0.5 } * BEAT[k]).max(1.0);
                let w = TAU * fm / self.sr;
                self.cw[k][m] = w.cos();
                self.sw[k][m] = w.sin();
                self.c[k][m] = 1.0;
                self.s[k][m] = 0.0;
                self.amp[k][m] = a * if m == 0 { 1.0 - TWIN } else { TWIN };
            }
            self.env[k] = 1.0;
            self.dec[k] = (-ln1000 / (T60[k] * self.sr)).exp();
        }
        self.swell = 0.0;
        self.swell_k = 1.0 - (-1.0 / (0.006 * self.sr)).exp();
        let fc = 1800.0 + 2400.0 * v;
        self.lp_k = 1.0 - (-TAU * fc / self.sr).exp();
        self.lp = 0.0;
        self.since_norm = 0;
        self.alive = true;
    }

    /// Adds the next `out.len()` samples of the bell to `out`.
    pub fn render_add(&mut self, out: &mut [f32]) {
        if !self.alive {
            return;
        }
        for o in out.iter_mut() {
            let mut sum = 0.0f32;
            for k in 0..PARTIALS {
                let e = self.env[k];
                let mut p = 0.0f32;
                for m in 0..2 {
                    let (c, s) = (self.c[k][m], self.s[k][m]);
                    p += s * self.amp[k][m];
                    self.c[k][m] = c * self.cw[k][m] - s * self.sw[k][m];
                    self.s[k][m] = s * self.cw[k][m] + c * self.sw[k][m];
                }
                sum += p * e;
                self.env[k] = e * self.dec[k];
            }
            self.swell += (1.0 - self.swell) * self.swell_k;
            self.lp += (sum * self.swell - self.lp) * self.lp_k;
            *o += self.lp;
            self.since_norm += 1;
            if self.since_norm >= 2048 {
                self.since_norm = 0;
                self.renormalise();
            }
        }
        // done when the loudest partial is below -100 dB of a full strike
        let mut left = 0.0f32;
        for k in 0..PARTIALS {
            left = left.max(self.env[k] * (self.amp[k][0] + self.amp[k][1]) / OUT_GAIN);
        }
        if left < DONE {
            self.alive = false;
            self.lp = 0.0;
        }
    }

    fn renormalise(&mut self) {
        for k in 0..PARTIALS {
            for m in 0..2 {
                let n = (self.c[k][m] * self.c[k][m] + self.s[k][m] * self.s[k][m]).sqrt();
                if n > 0.0 {
                    let g = 1.0 / n;
                    self.c[k][m] *= g;
                    self.s[k][m] *= g;
                }
            }
        }
    }
}

/// The prime of the greeting bell for a shape whose root is `root` (0 = C): the bell sits in the key, in the octave
/// of G3 to F#4 (196 to 370 Hz), so its hum is half that.
pub fn prime_midi_for_root(root: u32) -> u32 {
    55 + ((root % 12) + 5) % 12
}

pub fn midi_to_hz(n: u32) -> f32 {
    440.0 * 2.0f32.powf((n as f32 - 69.0) / 12.0)
}
