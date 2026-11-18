//! Vantage's sound: six real voices, a ping-pong echo, a Freeverb-style reverb and an 8-band meter.
//! Nothing here allocates after `new`; everything is plain numbers the audio thread owns.
//!
//! Voices (all driven by one pitch, one brightness and one level per voice):
//! * SINE: a sine with a faint second harmonic and a quiet sub-octave, through a low-pass.
//! * SAW: three band-limited (PolyBLEP) saws a few cents apart through two 12 dB state-variable low-passes in series
//!   (24 dB per octave) with a little drive. A cascade of two SVFs, not a Moog ladder.
//! * BELL: two-operator FM (carrier : modulator = 1 : 3.5) plus a struck-bar partial at 2.76, the index and the level
//!   decaying after each strike, so a bell rings and fades.
//! * PULSE: a pulse made of two PolyBLEP saws, the width moved by a slow LFO, through a 12 dB low-pass.
//! * CHOIR: a PolyBLEP buzz with a breath of noise through three vowel resonators (voice_kit's `Formants`),
//!   brightness morphing the vowel from A (open, bright) to U (dark), a slightly different buzz each side.
//! * PLUCK: Karplus-Strong. A burst of filtered noise is fed into a delay line whose length is one period, with a
//!   two-point average and a damping one-pole in the loop, linear interpolation for the fractional length.

use crate::apps::voice_kit::{coef_for, slew, vowel_formants, Coef, Formants, Hiss, Tpt};
use std::f32::consts::TAU;

/// Frames the voices render at a time (the engine's control rate: 64 frames is 1.3 ms at 48 kHz).
pub const SUB: usize = 64;
/// The delay line of a plucked string (a power of two): the lowest pitch is `sr / 2040`, 23 Hz at 48 kHz.
pub const KS_LEN: usize = 2048;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Sine,
    Saw,
    Bell,
    Pulse,
    Choir,
    Pluck,
}
impl Kind {
    pub fn from_index(i: i32) -> Kind {
        match i {
            1 => Kind::Saw,
            2 => Kind::Bell,
            3 => Kind::Pulse,
            4 => Kind::Choir,
            5 => Kind::Pluck,
            _ => Kind::Sine,
        }
    }
    /// The voice rings by itself after a strike, and a steady hand does not hold it.
    pub fn percussive(self) -> bool {
        matches!(self, Kind::Bell | Kind::Pluck)
    }
    /// Level trims, found with `engine_tests::the_six_voices_are_matched_in_loudness`: each voice at the same note and
    /// brightness lands within 3 dB of the others.
    pub fn trim(self) -> f32 {
        match self {
            Kind::Sine => 0.22,
            Kind::Saw => 0.35,
            Kind::Bell => 0.46,
            Kind::Pulse => 0.19,
            Kind::Choir => 1.39,
            Kind::Pluck => 2.1,
        }
    }
}

#[inline]
fn blep(t: f32, dt: f32) -> f32 {
    if t < dt {
        let x = t / dt;
        2.0 * x - x * x - 1.0
    } else if t > 1.0 - dt {
        let x = (t - 1.0) / dt;
        x * x + 2.0 * x + 1.0
    } else {
        0.0
    }
}
/// A band-limited saw from a phase 0..1 and its increment.
#[inline]
fn saw(ph: f32, dt: f32) -> f32 {
    2.0 * ph - 1.0 - blep(ph, dt)
}

#[inline]
fn semis_to_hz(s: f32) -> f32 {
    440.0 * ((s - 69.0) * (1.0 / 12.0)).exp2()
}

/// What every voice is told for a chunk.
#[derive(Clone, Copy)]
pub struct Params {
    pub sr: f32,
    /// 0..1: how bright the voice is (the filter's cutoff, the FM index, the vowel).
    pub bright: f32,
    /// Vibrato depth in semitones and the LFO's phase for this chunk's first frame, with its step per frame.
    pub vib: f32,
    pub vib_ph: f32,
    pub vib_step: f32,
    pub glide: f32,
}

#[derive(Clone, Copy, Default)]
pub struct Plan {
    pub on: bool,
    pub semis: f32,
    pub amp: f32,
    /// A new note: strikes the percussive voices and restarts a glide from where the pitch is.
    pub trig: bool,
    /// -1 left .. 1 right.
    pub pan: f32,
}

pub struct Voice {
    /// The pitch as it sounds now (semitones, glided).
    pub pitch: f32,
    pub amp: f32,
    pub gate: bool,
    fresh: bool,
    ph: [f32; 6],
    svf: [Tpt; 4],
    c1: Coef,
    c2: Coef,
    formants: [Formants; 2],
    vowel: f32,
    perc: f32,
    ks: Vec<f32>,
    ks_w: usize,
    ks_prev: f32,
    exc: u32,
    exc_lp: f32,
    noise: Hiss,
    pw_ph: f32,
    pub pan: f32,
}

impl Voice {
    pub fn new(seed: u32) -> Voice {
        Voice {
            pitch: 60.0,
            amp: 0.0,
            gate: false,
            fresh: true,
            ph: [0.0; 6],
            svf: [Tpt::default(); 4],
            c1: Coef::default(),
            c2: Coef::default(),
            formants: [Formants::default(), Formants::default()],
            vowel: 0.0,
            perc: 0.0,
            ks: vec![0.0; KS_LEN],
            ks_w: 0,
            ks_prev: 0.0,
            exc: 0,
            exc_lp: 0.0,
            noise: Hiss::new(seed),
            pw_ph: (seed % 97) as f32 / 97.0,
            pan: 0.0,
        }
    }

    /// True when the voice makes no sound and will make none until it is planned on again.
    pub fn idle(&self) -> bool {
        !self.gate && self.amp < 1e-5
    }

    pub fn clear(&mut self) {
        self.amp = 0.0;
        self.gate = false;
        self.perc = 0.0;
        self.exc = 0;
        for s in self.svf.iter_mut() {
            s.clear();
        }
        self.ks.iter_mut().for_each(|v| *v = 0.0);
        self.ks_prev = 0.0;
        self.fresh = true;
    }

    /// Renders `n` frames (at most `SUB`) of `kind`, adding into `l` and `r`.
    pub fn render(&mut self, kind: Kind, plan: &Plan, p: &Params, n: usize, l: &mut [f32], r: &mut [f32]) {
        if plan.trig || (plan.on && !self.gate) {
            self.perc = 1.0;
            if self.fresh || !self.gate {
                self.pitch = plan.semis;
            }
            if kind == Kind::Pluck {
                self.exc = (p.sr / semis_to_hz(plan.semis)).clamp(16.0, (KS_LEN - 8) as f32) as u32;
            }
        }
        self.gate = plan.on;
        self.fresh = false;
        self.pan = plan.pan;
        if self.idle() {
            return;
        }
        let sr = p.sr;
        let glide = coef_for(p.glide.max(0.0) + 0.002, sr);
        let attack = coef_for(0.006, sr);
        let release = coef_for(if kind.percussive() { 0.25 } else { 0.09 }, sr);
        let target = if plan.on { plan.amp.clamp(0.0, 1.0) } else { 0.0 };
        let bright = p.bright.clamp(0.0, 1.0);
        // cutoffs, once per chunk
        let hz0 = semis_to_hz(self.pitch);
        let cut_sine = (600.0 * 2f32.powf(bright * 5.0)).min(sr * 0.45);
        let cut_saw = (220.0 * 2f32.powf(bright * 5.2)).min(sr * 0.45);
        let cut_pulse = (300.0 * 2f32.powf(bright * 5.0)).min(sr * 0.45);
        match kind {
            Kind::Sine => self.c1 = Coef::new(cut_sine, 0.707, sr),
            Kind::Saw => {
                self.c1 = Coef::new(cut_saw, 1.1, sr);
                self.c2 = Coef::new(cut_saw, 0.707, sr);
            }
            Kind::Pulse => self.c1 = Coef::new(cut_pulse, 0.9, sr),
            Kind::Choir => {
                let f = vowel_formants((1.0 - bright) * 4.0);
                self.formants[0].tune(f, sr);
                let f2 = [f[0] * 1.012, f[1] * 0.992, f[2] * 1.006];
                self.formants[1].tune(f2, sr);
                let _ = hz0;
            }
            _ => {}
        }
        let mut vph = p.vib_ph;
        for i in 0..n {
            slew(&mut self.pitch, plan.semis, glide);
            let rate = if target > self.amp { attack } else { release };
            slew(&mut self.amp, target, rate);
            let vib = p.vib * (vph * TAU).sin();
            vph = (vph + p.vib_step).fract();
            let hz = semis_to_hz(self.pitch + vib);
            let dt = (hz / sr).clamp(1e-5, 0.45);
            let (a, b) = match kind {
                Kind::Sine => {
                    self.ph[0] = (self.ph[0] + dt).fract();
                    self.ph[1] = (self.ph[1] + dt * 1.0009).fract();
                    self.ph[2] = (self.ph[2] + dt * 0.5).fract();
                    let sub = (self.ph[2] * TAU).sin() * 0.22;
                    // both sides share the fundamental; a slightly detuned partner is added to one and taken from the other, so
                    // the stereo has some life and a mono sum is exactly the fundamental (no beating, no cancelling)
                    let main = (self.ph[0] * TAU).sin() + 0.11 * (self.ph[0] * 2.0 * TAU + 0.4).sin() + sub;
                    let wob = 0.30 * (self.ph[1] * TAU).sin();
                    let (ya, yb) = (main + wob, main - wob);
                    (self.svf[0].run(ya, &self.c1).0, self.svf[1].run(yb, &self.c1).0)
                }
                Kind::Saw => {
                    let (d0, d1) = (dt * 0.99539, dt * 1.00463); // about -8 and +8 cents
                    self.ph[0] = (self.ph[0] + d0).fract();
                    self.ph[1] = (self.ph[1] + dt).fract();
                    self.ph[2] = (self.ph[2] + d1).fract();
                    let (s0, s1, s2) = (saw(self.ph[0], d0), saw(self.ph[1], dt), saw(self.ph[2], d1));
                    // the middle saw is on both sides and the detuned pair is added to one side and taken from the other: the stereo
                    // is wide and a mono sum is the middle saw alone (no beating)
                    let d = 0.5 * (s0 - s2);
                    let (xa, xb) = ((s1 + d) * 0.8, (s1 - d) * 0.8);
                    let (ya, yb) = ((xa * 1.2).tanh(), (xb * 1.2).tanh());
                    let (ya, yb) = (self.svf[0].run(ya, &self.c1).0, self.svf[1].run(yb, &self.c1).0);
                    (self.svf[2].run(ya, &self.c2).0, self.svf[3].run(yb, &self.c2).0)
                }
                Kind::Bell => {
                    self.perc *= 1.0 - 1.0 / (1.2 * sr);
                    let idx = (0.6 + 4.2 * bright) * self.perc * self.perc;
                    self.ph[0] = (self.ph[0] + dt).fract();
                    self.ph[1] = (self.ph[1] + dt * 3.5).fract();
                    self.ph[2] = (self.ph[2] + dt * 2.76).fract();
                    self.ph[3] = (self.ph[3] + dt * 1.0013).fract();
                    self.ph[4] = (self.ph[4] + dt * 3.5 * 1.0011).fract();
                    let m = (self.ph[1] * TAU).sin() * idx;
                    let m2 = (self.ph[4] * TAU).sin() * idx;
                    let bar = (self.ph[2] * TAU).sin() * 0.28 * self.perc * self.perc;
                    let ya = ((self.ph[0] * TAU + m).sin() + bar) * self.perc;
                    let yb = ((self.ph[3] * TAU + m2).sin() + bar) * self.perc;
                    (ya, yb)
                }
                Kind::Pulse => {
                    self.pw_ph = (self.pw_ph + 0.37 / sr).fract();
                    let wa = 0.5 + 0.3 * (self.pw_ph * TAU).sin();
                    let wb = 0.5 + 0.3 * (self.pw_ph * TAU + 1.9).sin();
                    self.ph[0] = (self.ph[0] + dt).fract();
                    let ph = self.ph[0];
                    let pa = saw(ph, dt) - saw((ph + wa).fract(), dt);
                    let pb = saw(ph, dt) - saw((ph + wb).fract(), dt);
                    (self.svf[0].run(pa, &self.c1).0, self.svf[1].run(pb, &self.c1).0)
                }
                Kind::Choir => {
                    let (da, db) = (dt * 0.9965, dt * 1.0035);
                    self.ph[0] = (self.ph[0] + da).fract();
                    self.ph[1] = (self.ph[1] + db).fract();
                    let breath = self.noise.next() * 0.035;
                    let (ba, bb) = (saw(self.ph[0], da) + breath, saw(self.ph[1], db) + breath);
                    (self.formants[0].run(ba), self.formants[1].run(bb))
                }
                Kind::Pluck => {
                    let period = (sr / hz).clamp(16.0, (KS_LEN - 8) as f32);
                    let pi = period.floor();
                    let fr = period - pi;
                    let i0 = (self.ks_w + KS_LEN - pi as usize) & (KS_LEN - 1);
                    let i1 = (i0 + KS_LEN - 1) & (KS_LEN - 1);
                    let x = self.ks[i0] + (self.ks[i1] - self.ks[i0]) * fr;
                    // the loop: damping (brighter keeps more of the top) and a touch under unity
                    let damp = 0.62 - 0.5 * bright;
                    let fb = x * (1.0 - damp) + self.ks_prev * damp;
                    self.ks_prev = x;
                    let mut input = 0.0;
                    if self.exc > 0 {
                        self.exc -= 1;
                        let k = 0.15 + 0.8 * bright;
                        self.exc_lp += (self.noise.next() - self.exc_lp) * k;
                        input = self.exc_lp * 0.9;
                    }
                    self.ks[self.ks_w] = fb * 0.9965 + input;
                    self.ks_w = (self.ks_w + 1) & (KS_LEN - 1);
                    (x, x)
                }
            };
            let g = self.amp * kind.trim();
            // a constant-power pan: both sides at 1.0 in the middle
            let pan = self.pan.clamp(-1.0, 1.0);
            let (gl, gr) = ((0.5 * (1.0 - pan)).sqrt() * std::f32::consts::SQRT_2, (0.5 * (1.0 + pan)).sqrt() * std::f32::consts::SQRT_2);
            l[i] += a * g * gl;
            r[i] += b * g * gr;
        }
    }
}

/// A feedback delay line pair that ping-pongs (left feeds right, right feeds left) with a low-pass in the loop.
pub struct Echo {
    l: Vec<f32>,
    r: Vec<f32>,
    w: usize,
    lp: [f32; 2],
}
pub const ECHO_MAX: usize = 100_000;
impl Echo {
    pub fn new() -> Echo {
        Echo { l: vec![0.0; ECHO_MAX], r: vec![0.0; ECHO_MAX], w: 0, lp: [0.0; 2] }
    }
    pub fn clear(&mut self) {
        self.l.iter_mut().for_each(|v| *v = 0.0);
        self.r.iter_mut().for_each(|v| *v = 0.0);
        self.lp = [0.0; 2];
    }
    /// One frame: returns the echoes (wet only).
    #[inline]
    pub fn run(&mut self, il: f32, ir: f32, delay: usize, fb: f32, lpk: f32) -> (f32, f32) {
        let d = delay.clamp(64, ECHO_MAX - 2);
        let rp = (self.w + ECHO_MAX - d) % ECHO_MAX;
        let (el, er) = (self.l[rp], self.r[rp]);
        self.lp[0] += (er - self.lp[0]) * lpk;
        self.lp[1] += (el - self.lp[1]) * lpk;
        self.l[self.w] = il + self.lp[0] * fb;
        self.r[self.w] = ir + self.lp[1] * fb;
        self.w = (self.w + 1) % ECHO_MAX;
        (el, er)
    }
}

const COMB: [usize; 8] = [1116, 1188, 1277, 1356, 1422, 1491, 1557, 1617];
const ALLP: [usize; 4] = [556, 441, 341, 225];
const SPREAD: usize = 23;
/// The longest buffer is for a 96 kHz device.
const REV_SCALE_MAX: f32 = 96_000.0 / 44_100.0;

struct Comb {
    buf: Vec<f32>,
    len: usize,
    i: usize,
    store: f32,
}
impl Comb {
    fn new(n: usize) -> Comb {
        Comb { buf: vec![0.0; (n as f32 * REV_SCALE_MAX) as usize + 8], len: n, i: 0, store: 0.0 }
    }
    #[inline]
    fn run(&mut self, x: f32, fb: f32, damp: f32) -> f32 {
        let y = self.buf[self.i];
        self.store = y * (1.0 - damp) + self.store * damp;
        self.buf[self.i] = x + self.store * fb;
        self.i += 1;
        if self.i >= self.len {
            self.i = 0;
        }
        y
    }
}
struct Allpass {
    buf: Vec<f32>,
    len: usize,
    i: usize,
}
impl Allpass {
    fn new(n: usize) -> Allpass {
        Allpass { buf: vec![0.0; (n as f32 * REV_SCALE_MAX) as usize + 8], len: n, i: 0 }
    }
    #[inline]
    fn run(&mut self, x: f32) -> f32 {
        let b = self.buf[self.i];
        let y = -x + b;
        self.buf[self.i] = x + b * 0.5;
        self.i += 1;
        if self.i >= self.len {
            self.i = 0;
        }
        y
    }
}

/// Freeverb's layout: eight damped combs in parallel into four all-passes, once for each side (the right side's
/// delays a little longer for width).
pub struct Reverb {
    combs: [[Comb; 8]; 2],
    allp: [[Allpass; 4]; 2],
}
impl Reverb {
    pub fn new(sr: f32) -> Reverb {
        let mut r = Reverb {
            combs: std::array::from_fn(|s| std::array::from_fn(|i| Comb::new(COMB[i] + s * SPREAD))),
            allp: std::array::from_fn(|s| std::array::from_fn(|i| Allpass::new(ALLP[i] + s * SPREAD))),
        };
        r.set_rate(sr);
        r
    }
    pub fn set_rate(&mut self, sr: f32) {
        let k = (sr / 44_100.0).clamp(0.5, REV_SCALE_MAX);
        for s in 0..2 {
            for i in 0..8 {
                let c = &mut self.combs[s][i];
                c.len = (((COMB[i] + s * SPREAD) as f32 * k) as usize).clamp(8, c.buf.len() - 1);
                c.i = 0;
            }
            for i in 0..4 {
                let a = &mut self.allp[s][i];
                a.len = (((ALLP[i] + s * SPREAD) as f32 * k) as usize).clamp(8, a.buf.len() - 1);
                a.i = 0;
            }
        }
        self.clear();
    }
    pub fn clear(&mut self) {
        for s in 0..2 {
            for c in self.combs[s].iter_mut() {
                c.buf.iter_mut().for_each(|v| *v = 0.0);
                c.store = 0.0;
            }
            for a in self.allp[s].iter_mut() {
                a.buf.iter_mut().for_each(|v| *v = 0.0);
            }
        }
    }
    #[inline]
    pub fn run(&mut self, x: f32) -> (f32, f32) {
        let x = x * 0.015;
        let mut out = [0.0f32; 2];
        for s in 0..2 {
            let mut acc = 0.0;
            for c in self.combs[s].iter_mut() {
                acc += c.run(x, 0.86, 0.22);
            }
            for a in self.allp[s].iter_mut() {
                acc = a.run(acc);
            }
            out[s] = acc;
        }
        (out[0], out[1])
    }
}

/// Eight octave-wide bands of the output as smoothed levels: the picture's real spectrum (a bank of one-pole splits).
pub struct Meter {
    lp: [f32; 8],
    pub band: [f32; 8],
    k: [f32; 8],
    pub level: f32,
}
impl Meter {
    pub fn new(sr: f32) -> Meter {
        let mut m = Meter { lp: [0.0; 8], band: [0.0; 8], k: [0.0; 8], level: 0.0 };
        m.set_rate(sr);
        m
    }
    pub fn set_rate(&mut self, sr: f32) {
        for i in 0..8 {
            let f = 110.0 * 2f32.powi(i as i32);
            self.k[i] = (1.0 - (-TAU * f.min(sr * 0.45) / sr).exp()).clamp(0.0001, 0.99);
        }
    }
    pub fn clear(&mut self) {
        self.lp = [0.0; 8];
        self.band = [0.0; 8];
        self.level = 0.0;
    }
    #[inline]
    pub fn run(&mut self, x: f32) {
        let mut prev = 0.0;
        for i in 0..8 {
            self.lp[i] += (x - self.lp[i]) * self.k[i];
            // the band is what this low-pass passes and the one below it does not
            let b = self.lp[i] - prev;
            prev = self.lp[i];
            let e = b.abs();
            self.band[i] += (e - self.band[i]) * if e > self.band[i] { 0.02 } else { 0.0008 };
        }
        let a = x.abs();
        self.level += (a - self.level) * if a > self.level { 0.2 } else { 0.0004 };
    }
}
