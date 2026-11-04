//! The synthesis building blocks of the drum machine. Nothing here plays a
//! recording: every sound is made from the same few things an analog drum
//! machine is made from.
//!
//! * `Ring`: a two-pole resonator that is *pinged* by a short pulse and then
//!   rings on its own. This is what a bridged-T network does in a kick, tom,
//!   conga or clave: the trigger pulse excites a high-Q filter, nobody plays
//!   an oscillator. The resonator is a rotating phasor (`z = r e^{iw} z + x`),
//!   so its decay is exactly the pole radius and its frequency can glide while
//!   it rings (the pitch click of a kick).
//! * `Sine`/`Tri`/`Square`: a VCO with an RC (exponential) envelope and an
//!   optional pitch envelope (909-style kick, toms, snare tones).
//! * `Noise` through a state-variable filter with its own cutoff envelope.
//! * `Metal`: six detuned square oscillators (the hat/cymbal bank), or
//!   `Square2`, two squares at a ratio (the cowbell).
//! * Envelope re-strikes (`hits`/`gap`) for clap bursts, an amplitude
//!   modulator for the scraped guiro, and a digital stage (bit depth and a
//!   held sample rate) for the sample-based machines' character.
//!
//! Real-time rules: no allocation, no locking, no panics. Voices are plain
//! `Copy` data; a trigger copies a `Recipe` into the voice.

use std::f32::consts::{PI, TAU};

/// xorshift32: the noise source and the analog drift.
#[derive(Clone, Copy)]
pub struct Rng(u32);

impl Rng {
    pub fn new(seed: u32) -> Self {
        Rng(seed | 1)
    }
    #[inline]
    pub fn next_u32(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x
    }
    /// -1..1
    #[inline]
    pub fn white(&mut self) -> f32 {
        self.next_u32() as f32 / 2_147_483_648.0 - 1.0
    }
}

/// A zero-delay-feedback state-variable filter (Zavalishin), stable at any
/// cutoff below Nyquist and while the cutoff sweeps.
#[derive(Clone, Copy, Default)]
pub struct Svf {
    s1: f32,
    s2: f32,
}

impl Svf {
    /// (low, band, high) for one sample.
    #[inline]
    pub fn run(&mut self, x: f32, cutoff: f32, q: f32, sr: f32) -> (f32, f32, f32) {
        let g = (PI * cutoff.clamp(20.0, sr * 0.45) / sr).tan();
        let k = 1.0 / q.max(0.3);
        let a1 = 1.0 / (1.0 + g * (g + k));
        let a2 = g * a1;
        let a3 = g * a2;
        let v3 = x - self.s2;
        let v1 = a1 * self.s1 + a2 * v3;
        let v2 = self.s2 + a2 * self.s1 + a3 * v3;
        self.s1 = 2.0 * v1 - self.s1;
        self.s2 = 2.0 * v2 - self.s2;
        (v2, v1, x - k * v1 - v2)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Src {
    Off,
    Sine,
    Tri,
    Square,
    Noise,
    /// Six detuned squares (`Recipe::metal` times the layer's `f` ratio).
    Metal,
    /// Two squares, the second at `ratio` times the first (cowbell).
    Square2,
    /// A resonator pinged by a pulse (bridged-T).
    Ring,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Filt {
    Off,
    Lp,
    Bp,
    Hp,
}

/// One sound-making path: source, filter, envelope.
#[derive(Clone, Copy, Debug)]
pub struct Layer {
    pub src: Src,
    /// Frequency at the strike (Hz; a ratio for `Metal`).
    pub f: f32,
    /// Frequency it settles to.
    pub f_end: f32,
    /// Time constant of the glide from `f` to `f_end`, seconds (0 = none).
    pub f_tau: f32,
    pub amp: f32,
    /// Amplitude decay time constant, seconds (a ring's decay, too).
    pub tau: f32,
    /// Linear attack, seconds.
    pub atk: f32,
    pub filt: Filt,
    pub cut: f32,
    pub cut_end: f32,
    pub cut_tau: f32,
    pub q: f32,
    /// The envelope is struck `hits` times, `gap` seconds apart (the clap).
    pub hits: u8,
    pub gap: f32,
    /// Seconds before the layer starts.
    pub delay: f32,
    pub ratio: f32,
    pub width: f32,
    /// tanh drive on this layer (0 = clean).
    pub drive: f32,
    /// Amplitude modulation by a falling saw, Hz and depth (the guiro's ridges).
    pub am_hz: f32,
    pub am_depth: f32,
    /// Length of the pulse that pings a `Ring`, seconds.
    pub pulse: f32,
}

impl Layer {
    pub const OFF: Layer = Layer {
        src: Src::Off,
        f: 0.0,
        f_end: 0.0,
        f_tau: 0.0,
        amp: 0.0,
        tau: 0.1,
        atk: 0.0,
        filt: Filt::Off,
        cut: 1000.0,
        cut_end: 1000.0,
        cut_tau: 0.0,
        q: 0.7,
        hits: 1,
        gap: 0.0,
        delay: 0.0,
        ratio: 1.5,
        width: 0.5,
        drive: 0.0,
        am_hz: 0.0,
        am_depth: 0.0,
        pulse: 0.0006,
    };

    /// A tone source resting at `f_end` Hz.
    pub fn tone(src: Src, f_end: f32, tau: f32, amp: f32) -> Layer {
        Layer { src, f: f_end, f_end, tau, amp, ..Layer::OFF }
    }
    pub fn noise(tau: f32, amp: f32) -> Layer {
        Layer { src: Src::Noise, tau, amp, ..Layer::OFF }
    }
    /// `ratio` scales the recipe's six metal frequencies.
    pub fn metal(ratio: f32, tau: f32, amp: f32) -> Layer {
        Layer { src: Src::Metal, f: ratio, f_end: ratio, tau, amp, ..Layer::OFF }
    }
    pub fn pair(f: f32, ratio: f32, tau: f32, amp: f32) -> Layer {
        Layer { src: Src::Square2, f, f_end: f, ratio, tau, amp, ..Layer::OFF }
    }
    pub fn ring(f_end: f32, tau: f32, amp: f32) -> Layer {
        Layer { src: Src::Ring, f: f_end, f_end, tau, amp, ..Layer::OFF }
    }
    /// Start `f` Hz and glide down to the resting pitch with time constant `tau`.
    pub fn sweep(mut self, f_start: f32, tau: f32) -> Layer {
        self.f = f_start;
        self.f_tau = tau;
        self
    }
    pub fn filter(mut self, filt: Filt, cut: f32, q: f32) -> Layer {
        self.filt = filt;
        self.cut = cut;
        self.cut_end = cut;
        self.q = q;
        self
    }
    pub fn cut_sweep(mut self, from: f32, tau: f32) -> Layer {
        self.cut = from;
        self.cut_tau = tau;
        self
    }
    pub fn attack(mut self, s: f32) -> Layer {
        self.atk = s;
        self
    }
    pub fn burst(mut self, hits: u8, gap: f32) -> Layer {
        self.hits = hits.max(1);
        self.gap = gap;
        self
    }
    pub fn after(mut self, s: f32) -> Layer {
        self.delay = s;
        self
    }
    pub fn drive(mut self, d: f32) -> Layer {
        self.drive = d;
        self
    }
    pub fn pulse(mut self, s: f32) -> Layer {
        self.pulse = s;
        self
    }
    pub fn scrape(mut self, hz: f32, depth: f32) -> Layer {
        self.am_hz = hz;
        self.am_depth = depth;
        self
    }
    pub fn duty(mut self, w: f32) -> Layer {
        self.width = w;
        self
    }
}

pub const LAYERS: usize = 4;

/// Everything a voice needs to make one hit. Built by `kits::recipe` from the
/// kit, the voice and the panel dials, then copied into the voice.
#[derive(Clone, Copy, Debug)]
pub struct Recipe {
    pub layers: [Layer; LAYERS],
    /// The six metal oscillator frequencies, Hz.
    pub metal: [f32; 6],
    pub gain: f32,
    /// tanh drive on the whole voice (0 = clean).
    pub drive: f32,
    /// One-pole low-pass on the output, Hz (0 = open).
    pub lp: f32,
    /// Bit depth of the digital stage (0 = analog), and how many samples each is held.
    pub bits: u8,
    pub hold: u8,
}

impl Recipe {
    pub const SILENT: Recipe = Recipe { layers: [Layer::OFF; LAYERS], metal: [0.0; 6], gain: 0.0, drive: 0.0, lp: 0.0, bits: 0, hold: 1 };
}

#[derive(Clone, Copy, Default)]
struct LState {
    ph: [f32; 6],
    env: f32,
    t: u32,
    delay_n: u32,
    atk_n: u32,
    gap_n: u32,
    strike: u8,
    dec: f32,
    dec_burst: f32,
    sweep: f32,
    sweep_dec: f32,
    cutm: f32,
    cut_dec: f32,
    am_ph: f32,
    zr: f32,
    zi: f32,
    pulse_n: u32,
    svf: Svf,
    alive: bool,
}

/// One drum voice: four layers, a drive stage and the digital stage.
#[derive(Clone, Copy)]
pub struct Voice {
    rec: Recipe,
    st: [LState; LAYERS],
    pub active: bool,
    vel: f32,
    drift: f32,
    lp_s: f32,
    held: f32,
    hold_n: u8,
    choke: f32,
    choke_rate: f32,
    rng: Rng,
    walk: f32,
}

#[inline]
fn blep(t: f32, dt: f32) -> f32 {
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

#[inline]
fn square(ph: f32, dt: f32, width: f32) -> f32 {
    let mut y = if ph < width { 1.0 } else { -1.0 };
    y += blep(ph, dt);
    let mut t2 = ph - width;
    if t2 < 0.0 {
        t2 += 1.0;
    }
    y -= blep(t2, dt);
    y
}

#[inline]
fn tanh_drive(x: f32, d: f32) -> f32 {
    if d <= 0.01 {
        x
    } else {
        (x * d).tanh() / d.tanh()
    }
}

fn coef(tau: f32, sr: f32) -> f32 {
    if tau <= 1e-5 {
        0.0
    } else {
        (-1.0 / (tau * sr)).exp()
    }
}

impl Voice {
    pub fn new(seed: u32) -> Voice {
        Voice { rec: Recipe::SILENT, st: [LState::default(); LAYERS], active: false, vel: 1.0, drift: 1.0, lp_s: 0.0, held: 0.0, hold_n: 0, choke: 1.0, choke_rate: 0.0, rng: Rng::new(seed), walk: 0.0 }
    }

    /// Strike the voice. `drift_cents` is how far the analog tolerance wanders
    /// (0 = perfectly in tune); the offset random-walks from hit to hit.
    pub fn trigger(&mut self, rec: &Recipe, vel: f32, drift_cents: f32, sr: f32) {
        self.rec = *rec;
        self.vel = vel.clamp(0.0, 2.0);
        self.walk = (self.walk * 0.8 + self.rng.white() * 0.6).clamp(-1.0, 1.0);
        self.drift = 2f32.powf(self.walk * drift_cents / 1200.0);
        self.choke = 1.0;
        self.choke_rate = 0.0;
        self.lp_s = 0.0;
        self.hold_n = 0;
        for (i, l) in rec.layers.iter().enumerate() {
            let phases = self.st[i].ph;
            let s = &mut self.st[i];
            *s = LState::default();
            // The metal oscillators run free in the machines: keep their phase.
            s.ph = phases;
            if l.src == Src::Off || l.amp == 0.0 {
                continue;
            }
            s.alive = true;
            s.env = 1.0;
            s.delay_n = (l.delay * sr) as u32;
            s.atk_n = (l.atk * sr) as u32;
            s.gap_n = (l.gap * sr) as u32;
            s.dec = coef(l.tau, sr);
            s.dec_burst = coef((l.gap * 0.35).max(0.0015), sr);
            s.sweep = 1.0;
            s.sweep_dec = if l.f_tau > 0.0 { coef(l.f_tau, sr) } else { 0.0 };
            s.cutm = 1.0;
            s.cut_dec = if l.cut_tau > 0.0 { coef(l.cut_tau, sr) } else { 0.0 };
            s.pulse_n = ((l.pulse * sr) as u32).max(1);
            s.strike = if l.hits > 1 { 1 } else { 0 };
        }
        self.active = true;
    }

    /// Fade the voice out in a few milliseconds (open hat choked by the closed).
    pub fn choke(&mut self, sr: f32) {
        if self.active {
            self.choke_rate = 1.0 / (0.004 * sr);
        }
    }

    #[inline]
    pub fn tick(&mut self, sr: f32, rng_noise: &mut Rng) -> f32 {
        if !self.active {
            return 0.0;
        }
        let dt_s = 1.0 / sr;
        let mut sum = 0.0f32;
        let mut any = false;
        for i in 0..LAYERS {
            let l = &self.rec.layers[i];
            let s = &mut self.st[i];
            if !s.alive {
                continue;
            }
            any = true;
            if s.t < s.delay_n {
                s.t += 1;
                continue;
            }
            let age = s.t - s.delay_n;
            // Clap-style re-strikes of the envelope.
            if l.hits > 1 && s.strike < l.hits && age >= s.strike as u32 * s.gap_n {
                s.env = 1.0;
                s.strike += 1;
            }
            let main = l.hits <= 1 || s.strike >= l.hits;
            let f_cur = (l.f_end + (l.f - l.f_end) * s.sweep) * self.drift;
            let dt = (f_cur * dt_s).min(0.45);
            let mut x = match l.src {
                Src::Off => 0.0,
                Src::Sine => {
                    s.ph[0] = (s.ph[0] + dt).fract();
                    (s.ph[0] * TAU).sin()
                }
                Src::Tri => {
                    s.ph[0] = (s.ph[0] + dt).fract();
                    4.0 * (s.ph[0] - 0.5).abs() - 1.0
                }
                Src::Square => {
                    s.ph[0] = (s.ph[0] + dt).fract();
                    square(s.ph[0], dt, l.width)
                }
                Src::Noise => rng_noise.white(),
                Src::Metal => {
                    let mut acc = 0.0;
                    for k in 0..6 {
                        let d = (self.rec.metal[k] * l.f * self.drift * dt_s).min(0.45);
                        s.ph[k] = (s.ph[k] + d).fract();
                        acc += square(s.ph[k], d, 0.5);
                    }
                    acc * (1.0 / 6.0)
                }
                Src::Square2 => {
                    let d2 = (f_cur * l.ratio * dt_s).min(0.45);
                    s.ph[0] = (s.ph[0] + dt).fract();
                    s.ph[1] = (s.ph[1] + d2).fract();
                    0.5 * (square(s.ph[0], dt, 0.5) + square(s.ph[1], d2, 0.5))
                }
                Src::Ring => {
                    let w = TAU * (f_cur * dt_s).min(0.45);
                    let r = s.dec;
                    let (sn, cs) = w.sin_cos();
                    let (zr, zi) = (s.zr * r, s.zi * r);
                    s.zr = zr * cs - zi * sn;
                    s.zi = zr * sn + zi * cs;
                    if age < s.pulse_n {
                        s.zr += 1.0 / s.pulse_n as f32;
                    }
                    s.zi
                }
            };
            s.sweep *= s.sweep_dec;
            if l.filt != Filt::Off {
                let cut = l.cut_end + (l.cut - l.cut_end) * s.cutm;
                s.cutm *= s.cut_dec;
                let (lo, bp, hi) = s.svf.run(x, cut, l.q, sr);
                x = match l.filt {
                    Filt::Lp => lo,
                    Filt::Bp => bp,
                    _ => hi,
                };
            }
            if l.drive > 0.01 {
                x = tanh_drive(x, l.drive);
            }
            let ag = if s.atk_n > 0 && age < s.atk_n { age as f32 / s.atk_n as f32 } else { 1.0 };
            let am = if l.am_hz > 0.0 {
                s.am_ph = (s.am_ph + l.am_hz * dt_s).fract();
                1.0 - l.am_depth * s.am_ph
            } else {
                1.0
            };
            // A ring decays inside its resonator; its envelope only tells us when it is over.
            let amp_env = if l.src == Src::Ring { 1.0 } else { s.env };
            sum += x * amp_env * ag * am * l.amp;
            s.env *= if main { s.dec } else { s.dec_burst };
            s.t += 1;
            if main && s.env < 1e-4 {
                s.alive = false;
            }
        }
        if !any {
            self.active = false;
            return 0.0;
        }
        let mut y = sum * self.rec.gain * self.vel;
        if self.rec.drive > 0.01 {
            y = tanh_drive(y, self.rec.drive);
        }
        if self.rec.lp > 0.0 {
            let a = 1.0 - (-TAU * self.rec.lp / sr).exp();
            self.lp_s += (y - self.lp_s) * a;
            y = self.lp_s;
        }
        if self.rec.hold > 1 {
            if self.hold_n == 0 {
                self.held = y;
            }
            self.hold_n = (self.hold_n + 1) % self.rec.hold;
            y = self.held;
        }
        if self.rec.bits > 0 {
            let q = (1u32 << (self.rec.bits.min(16) - 1)) as f32;
            y = (y * q).round() / q;
        }
        if self.choke_rate > 0.0 {
            self.choke -= self.choke_rate;
            if self.choke <= 0.0 {
                self.choke = 0.0;
                self.active = false;
                return 0.0;
            }
            y *= self.choke;
        }
        y
    }
}

/// A feed-forward peak compressor for the mix (the "glue" control). Gain
/// computer in dB, attack and release smoothing, make-up gain.
#[derive(Clone, Copy)]
pub struct Compressor {
    env: f32,
    gain: f32,
}

impl Compressor {
    pub fn new() -> Self {
        Compressor { env: 0.0, gain: 1.0 }
    }
    /// `amount` 0..1: threshold falls from 0 dB to -24 dB and the ratio rises to 6:1.
    #[inline]
    pub fn run(&mut self, x: f32, amount: f32, sr: f32) -> f32 {
        if amount < 0.005 {
            self.gain += (1.0 - self.gain) * 0.01;
            return x * self.gain;
        }
        let a = x.abs();
        let atk = 1.0 - (-1.0 / (0.003 * sr)).exp();
        let rel = 1.0 - (-1.0 / (0.12 * sr)).exp();
        self.env += (a - self.env) * if a > self.env { atk } else { rel };
        let db = 20.0 * self.env.max(1e-6).log10();
        let thr = -24.0 * amount;
        let ratio = 1.0 + 5.0 * amount;
        let over = db - thr;
        let red = if over <= 0.0 { 0.0 } else { over * (1.0 - 1.0 / ratio) };
        let target = 10f32.powf(-red / 20.0) * (1.0 + 0.5 * amount);
        self.gain += (target - self.gain) * 0.02;
        x * self.gain
    }
}
