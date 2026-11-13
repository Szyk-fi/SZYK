//! ACID LAB's building blocks, written from first principles: a band-limited oscillator, a four-pole saturating
//! ladder low-pass, the acid bass voice (glide that holds the gate, accent that builds on itself), a tempo-synced
//! stereo delay, a drive bus, a compressor with a kick side-chain and a limiter.
//!
//! Real-time rules: nothing here allocates or locks after construction (the delay allocates once in `new`).

use std::f32::consts::PI;

/// A finite number or zero; tiny values flushed so nothing sits in the denormal range.
#[inline]
pub fn clean(x: f32) -> f32 {
    if x.is_finite() {
        if x.abs() < 1e-20 {
            0.0
        } else {
            x
        }
    } else {
        0.0
    }
}

/// A smooth, odd, bounded rational approximation of tanh (exact +-1 beyond +-3).
#[inline]
pub fn tanh_fast(x: f32) -> f32 {
    let x = x.clamp(-3.0, 3.0);
    x * (27.0 + x * x) / (27.0 + 9.0 * x * x)
}

/// Linear below `th`, then a soft knee that never passes 1.0.
#[inline]
pub fn soft_clip(x: f32, th: f32) -> f32 {
    let a = x.abs();
    if a <= th {
        x
    } else {
        let room = 1.0 - th;
        x.signum() * (th + room * tanh_fast((a - th) / room))
    }
}

/// Small deterministic noise source (xorshift32).
#[derive(Clone, Copy)]
pub struct Noise(pub u32);
impl Noise {
    #[inline]
    pub fn next(&mut self) -> f32 {
        let mut x = self.0.max(1);
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        (x as i32) as f32 / 2_147_483_648.0
    }
}

#[inline]
pub fn midi_hz(m: f32) -> f32 {
    440.0 * ((m - 69.0) / 12.0).exp2()
}

/// One-pole smoothing coefficient for a time constant in seconds.
#[inline]
pub fn tau_coef(tau: f32, sr: f32) -> f32 {
    1.0 - (-1.0 / (tau.max(1e-5) * sr)).exp()
}

// ---------------------------------------------------------------- oscillator

#[inline]
fn blep(t: f64, dt: f64) -> f64 {
    if t < dt {
        let t = t / dt;
        t + t - t * t - 1.0
    } else if t > 1.0 - dt {
        let t = (t - 1.0) / dt;
        t * t + t + t + 1.0
    } else {
        0.0
    }
}

/// Saw or square with PolyBLEP edges. `phase` is kept in 0..1 as an f64 so pitch stays exact.
#[derive(Clone, Copy)]
pub struct Osc {
    pub phase: f64,
}
impl Osc {
    pub fn new() -> Osc {
        Osc { phase: 0.0 }
    }
    #[inline]
    pub fn next(&mut self, hz: f32, sr: f32, square: bool) -> f32 {
        let dt = (hz as f64 / sr as f64).clamp(1e-6, 0.45);
        let p = self.phase;
        let v = if square {
            let mut v = if p < 0.5 { 1.0 } else { -1.0 };
            v += blep(p, dt);
            v -= blep((p + 0.5).fract(), dt);
            v
        } else {
            2.0 * p - 1.0 - blep(p, dt)
        };
        self.phase += dt;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
        }
        v as f32
    }
}

// ---------------------------------------------------------------- ladder filter

/// Four one-pole stages in a feedback loop, solved for the loop in one step (zero-delay feedback), with a
/// saturating, slightly asymmetric input stage so the resonance squeals and then bends instead of exploding.
/// `k` is the feedback amount; about 4 is the point where the loop would sustain by itself.
#[derive(Clone, Copy)]
pub struct Ladder {
    s: [f32; 4],
}
impl Ladder {
    pub fn new() -> Ladder {
        Ladder { s: [0.0; 4] }
    }
    pub fn reset(&mut self) {
        self.s = [0.0; 4];
    }
    #[inline]
    pub fn process(&mut self, x: f32, fc: f32, k: f32, sr: f32) -> f32 {
        let fc = fc.clamp(15.0, sr * 0.42);
        let k = k.clamp(0.0, 4.2);
        let g = (PI * fc / sr).tan();
        let gg = g / (1.0 + g);
        let a = 1.0 - gg;
        let g2 = gg * gg;
        let g4 = g2 * g2;
        // y4 = g4*u + sg: the part of the output the states already decide
        let sg = gg * gg * gg * a * self.s[0] + g2 * a * self.s[1] + gg * a * self.s[2] + a * self.s[3];
        let x = x * (1.0 + 0.45 * k);
        let u = (x - k * sg) / (1.0 + k * g4);
        let bias = 0.12;
        let u = tanh_fast(u + bias) - tanh_fast(bias);
        let mut inp = u;
        for i in 0..4 {
            let y = gg * inp + a * self.s[i];
            self.s[i] = (2.0 * y - self.s[i]).clamp(-8.0, 8.0);
            inp = y;
        }
        clean(inp)
    }
}

// ---------------------------------------------------------------- the bass voice

#[derive(Clone, Copy, Debug)]
pub struct BassParams {
    pub square: bool,
    /// semitones
    pub tune: f32,
    /// base cutoff in Hz
    pub cutoff: f32,
    /// ladder feedback, 0..4
    pub reso: f32,
    /// envelope depth in octaves
    pub envmod: f32,
    /// filter envelope decay in seconds
    pub decay: f32,
    /// 0..1 how much an accented step adds
    pub accent: f32,
    /// 0..1 drive after the filter
    pub dist: f32,
    /// seconds to cover most of a slide
    pub slide: f32,
}

/// A monophonic acid voice: oscillator, ladder, filter envelope, amplifier, drive.
pub struct Bass {
    osc: Osc,
    ladder: Ladder,
    sr: f32,
    /// the pitch now, in semitones (a MIDI number with a fraction)
    pitch: f32,
    target: f32,
    gate: bool,
    amp: f32,
    fenv: f32,
    acc_cap: f32,
    accented: bool,
    dc_x: f32,
    dc_y: f32,
    /// samples since the last hard (non-legato) start
    pub age: u64,
}

impl Bass {
    pub fn new(sr: f32) -> Bass {
        Bass { osc: Osc::new(), ladder: Ladder::new(), sr, pitch: 48.0, target: 48.0, gate: false, amp: 0.0, fenv: 0.0, acc_cap: 0.0, accented: false, dc_x: 0.0, dc_y: 0.0, age: 0 }
    }
    pub fn set_sr(&mut self, sr: f32) {
        self.sr = sr;
    }
    pub fn gate_open(&self) -> bool {
        self.gate
    }
    pub fn pitch(&self) -> f32 {
        self.pitch
    }
    /// Starts a note. `slide` with the gate still open glides to it without restarting the envelopes.
    pub fn note_on(&mut self, note: f32, accent: bool, slide: bool) {
        if slide && self.gate {
            self.target = note;
            // an accent on a slid note still lifts the loudness, but the sweep is not restarted
            if accent {
                self.accented = true;
            }
        } else {
            self.pitch = note;
            self.target = note;
            self.fenv = 1.0;
            self.accented = accent;
            if accent {
                self.acc_cap += (1.0 - self.acc_cap) * 0.45;
            }
            self.age = 0;
        }
        self.gate = true;
    }
    pub fn gate_off(&mut self) {
        self.gate = false;
    }
    /// Silences the voice at once (transport stop).
    pub fn kill(&mut self) {
        self.gate = false;
        self.amp = 0.0;
    }
    pub fn idle(&self) -> bool {
        !self.gate && self.amp < 1e-4
    }
    #[inline]
    pub fn render(&mut self, p: &BassParams) -> f32 {
        let sr = self.sr;
        // glide in semitones, so equal time per interval whatever the distance
        let gl = if p.slide > 0.0005 { tau_coef(p.slide / 3.0, sr) } else { 1.0 };
        self.pitch += (self.target - self.pitch) * gl;
        let hz = midi_hz(self.pitch + p.tune);
        let o = self.osc.next(hz, sr, p.square);
        // envelopes
        let dec = if self.accented { (p.decay * 0.4).max(0.03) } else { p.decay.max(0.03) };
        self.fenv *= (-1.0 / (dec * sr * 0.45)).exp();
        self.acc_cap *= (-1.0 / (0.6 * sr)).exp();
        let (a_att, a_rel) = (tau_coef(0.0006, sr), tau_coef(if self.accented { 0.004 } else { 0.007 }, sr));
        let a_target = if self.gate { 1.0 } else { 0.0 };
        self.amp += (a_target - self.amp) * if self.gate { a_att } else { a_rel };
        let acc = if self.accented { p.accent } else { 0.0 };
        let oct = p.envmod * self.fenv * (1.0 + 0.7 * acc) + acc * 1.6 * (0.35 + self.acc_cap);
        let fc = p.cutoff * oct.min(9.0).exp2();
        let mut y = self.ladder.process(o * 0.9, fc, p.reso, sr);
        // drive
        if p.dist > 0.001 {
            let d = 1.0 + 16.0 * p.dist * p.dist;
            let shaped = tanh_fast(y * d) / tanh_fast(d.min(3.0)).max(0.5);
            let mix = (p.dist * 2.5).min(1.0);
            y += (shaped * 0.7 - y) * mix;
        }
        let gain = 1.0 + 0.55 * acc;
        let v = y * self.amp * gain;
        // keep DC out (asymmetric stages, square waves)
        let out = v - self.dc_x + 0.9985 * self.dc_y;
        self.dc_x = v;
        self.dc_y = clean(out);
        self.age += 1;
        soft_clip(out, 0.8)
    }
}

// ---------------------------------------------------------------- effects

/// A tempo-synced stereo delay: two lines (the right one can be offset for width), feedback through a low-pass
/// and a high-pass, a soft limit in the loop so it can never run away.
pub struct Delay {
    l: Vec<f32>,
    r: Vec<f32>,
    w: usize,
    cur: [f32; 2],
    primed: bool,
    lp: [f32; 2],
    hp: [f32; 2],
    hp_in: [f32; 2],
}
impl Delay {
    pub fn new(max_samples: usize) -> Delay {
        let n = max_samples.max(1024);
        Delay { l: vec![0.0; n], r: vec![0.0; n], w: 0, cur: [1.0; 2], primed: false, lp: [0.0; 2], hp: [0.0; 2], hp_in: [0.0; 2] }
    }
    pub fn capacity(&self) -> usize {
        self.l.len()
    }
    pub fn clear(&mut self) {
        self.l.iter_mut().for_each(|x| *x = 0.0);
        self.r.iter_mut().for_each(|x| *x = 0.0);
        self.lp = [0.0; 2];
        self.hp = [0.0; 2];
        self.hp_in = [0.0; 2];
    }
    #[inline]
    fn read(buf: &[f32], w: usize, d: f32) -> f32 {
        let n = buf.len();
        let d = d.clamp(1.0, (n - 2) as f32);
        let di = d.floor();
        let fr = d - di;
        let i0 = (w + n - di as usize) % n;
        let i1 = (i0 + n - 1) % n;
        buf[i0] * (1.0 - fr) + buf[i1] * fr
    }
    /// One stereo frame. `time` in samples for each line, `fb` 0..0.92, `tone` the feedback low-pass coefficient.
    #[inline]
    pub fn process(&mut self, in_l: f32, in_r: f32, time: [f32; 2], fb: f32, tone: f32) -> (f32, f32) {
        if !self.primed {
            self.cur = time;
            self.primed = true;
        }
        for i in 0..2 {
            let d = time[i] - self.cur[i];
            self.cur[i] = if d.abs() < 0.02 { time[i] } else { self.cur[i] + d * 0.0006 };
        }
        let out_l = Self::read(&self.l, self.w, self.cur[0]);
        let out_r = Self::read(&self.r, self.w, self.cur[1]);
        let outs = [out_l, out_r];
        let ins = [in_l, in_r];
        let mut writes = [0.0f32; 2];
        for i in 0..2 {
            let mut f = tanh_fast(outs[i] * fb);
            self.lp[i] += (f - self.lp[i]) * tone;
            f = self.lp[i];
            // high-pass at about 60 Hz
            let hp = f - self.hp_in[i] + 0.992 * self.hp[i];
            self.hp_in[i] = f;
            self.hp[i] = clean(hp);
            writes[i] = clean(ins[i] + hp);
        }
        self.l[self.w] = writes[0];
        self.r[self.w] = writes[1];
        self.w = (self.w + 1) % self.l.len();
        (out_l, out_r)
    }
}

/// The second aux bus: a drive with a high-pass in front and a tone low-pass behind.
#[derive(Clone, Copy)]
pub struct DriveBus {
    hp: [f32; 2],
    hp_in: [f32; 2],
    lp: [f32; 2],
}
impl DriveBus {
    pub fn new() -> DriveBus {
        DriveBus { hp: [0.0; 2], hp_in: [0.0; 2], lp: [0.0; 2] }
    }
    #[inline]
    pub fn process(&mut self, l: f32, r: f32, gain: f32, tone: f32) -> (f32, f32) {
        let ins = [l, r];
        let mut o = [0.0f32; 2];
        for i in 0..2 {
            let hp = ins[i] - self.hp_in[i] + 0.985 * self.hp[i];
            self.hp_in[i] = ins[i];
            self.hp[i] = clean(hp);
            let y = tanh_fast(hp * gain) * 0.8;
            self.lp[i] += (y - self.lp[i]) * tone;
            o[i] = self.lp[i];
        }
        (o[0], o[1])
    }
}

/// A feed-forward compressor. The detector is an input of its own, so a kick can drive the gain.
#[derive(Clone, Copy)]
pub struct Comp {
    env: f32,
    pub gr_db: f32,
}
impl Comp {
    pub fn new() -> Comp {
        Comp { env: 0.0, gr_db: 0.0 }
    }
    /// Gain to apply for detector level `det` (linear, >= 0).
    #[inline]
    pub fn gain(&mut self, det: f32, thresh_db: f32, ratio: f32, att: f32, rel: f32) -> f32 {
        let c = if det > self.env { att } else { rel };
        self.env += (det - self.env) * c;
        let db = 20.0 * self.env.max(1e-6).log10();
        let over = db - thresh_db;
        // a 6 dB soft knee
        let red = if over <= -3.0 {
            0.0
        } else if over < 3.0 {
            let t = over + 3.0;
            (1.0 - 1.0 / ratio) * t * t / 12.0
        } else {
            (1.0 - 1.0 / ratio) * over
        };
        self.gr_db = red;
        10f32.powf(-red / 20.0)
    }
}

/// A limiter that never lets a sample past `ceil`: instant attack, smooth release, a hard clamp as the last word.
#[derive(Clone, Copy)]
pub struct Limiter {
    g: f32,
}
impl Limiter {
    pub fn new() -> Limiter {
        Limiter { g: 1.0 }
    }
    #[inline]
    pub fn process(&mut self, l: f32, r: f32, ceil: f32, rel: f32) -> (f32, f32) {
        let pk = l.abs().max(r.abs());
        let need = if pk > ceil { ceil / pk } else { 1.0 };
        if need < self.g {
            self.g = need;
        } else {
            self.g += (1.0 - self.g) * rel;
        }
        ((l * self.g).clamp(-ceil, ceil), (r * self.g).clamp(-ceil, ceil))
    }
    pub fn reduction(&self) -> f32 {
        self.g
    }
}

// ---------------------------------------------------------------- state variable filter (for the drums)

#[derive(Clone, Copy, Default)]
pub struct Svf {
    ic1: f32,
    ic2: f32,
}
impl Svf {
    /// Returns (low, band, high). `g` = tan(pi f / sr), `k` = 1/Q.
    #[inline]
    pub fn run(&mut self, x: f32, g: f32, k: f32) -> (f32, f32, f32) {
        let a1 = 1.0 / (1.0 + g * (g + k));
        let a2 = g * a1;
        let a3 = g * a2;
        let v3 = x - self.ic2;
        let v1 = a1 * self.ic1 + a2 * v3;
        let v2 = self.ic2 + a2 * self.ic1 + a3 * v3;
        self.ic1 = clean(2.0 * v1 - self.ic1);
        self.ic2 = clean(2.0 * v2 - self.ic2);
        (v2, v1, x - k * v1 - v2)
    }
    pub fn reset(&mut self) {
        *self = Svf::default();
    }
}

#[inline]
pub fn svf_g(f: f32, sr: f32) -> f32 {
    (PI * f.clamp(10.0, sr * 0.45) / sr).tan()
}
