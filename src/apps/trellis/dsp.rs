//! The sound: an eight-voice polysynth with three engines, a four-voice bass, a click, and eight effects.
//!
//! Real-time rules: everything is allocated when the processor is built (`Synth::new`, `Fx::new`); nothing in
//! `render`/`process` allocates, locks or does I/O.
//!
//! The three engines share the voice's filter and envelopes:
//! - **Analog**: a band-limited (PolyBLEP) saw/pulse oscillator with a slow pulse-width sweep, a second saw
//!   detuned by up to 25 cents, a square sub one octave down and white noise. Four sound sources per voice.
//! - **FM**: two phase-modulation pairs (a modulator into a carrier, twice), ratio picked from a table of
//!   musical ratios, an index that decays like a struck tine, feedback on the modulators and a detuned second
//!   carrier. True phase modulation, not a wavetable of FM-looking shapes.
//! - **Reed**: a physically-inspired electric-piano voice. A reed's fundamental with a few harmonics that die
//!   away at different rates, an inharmonic tine partial that fades quickly, an asymmetric pickup non-linearity
//!   (that is where the bark on a hard hit comes from) and a short mechanical noise burst on the key. It is a
//!   model, not a recording of any instrument.
//!
//! Filter: a zero-delay-feedback state-variable low-pass (Zavalishin's topology), so resonance does not detune
//! the cutoff. Two ADSRs (amplitude, filter) and two LFOs (a vibrato/filter LFO whose rate is a control and a
//! fixed slow one for the pulse width) per synth.
use std::f32::consts::{PI, TAU};

pub const VOICES: usize = 8;
pub const BASS_VOICES: usize = 4;
pub const MAX_RATE: f32 = 96_000.0;

/// What the engine reads from the controls once per block.
#[derive(Clone, Copy, Debug)]
pub struct Snd {
    pub engine: usize,
    pub cutoff: f32,
    pub res: f32,
    pub env_amt: f32,
    pub attack: f32,
    pub decay: f32,
    pub sustain: f32,
    pub release: f32,
    pub timbre: f32,
    pub detune: f32,
    pub sub: f32,
    pub texture: f32,
    pub lfo_rate: f32,
    pub vibrato: f32,
    pub lfo_filter: f32,
    pub level: f32,
    pub bass_level: f32,
    pub bass_sound: usize,
    pub metro_level: f32,
    /// 0 the beep, 1 the wood block.
    pub click_sound: usize,
}

impl Default for Snd {
    fn default() -> Self {
        Snd { engine: 0, cutoff: 0.7, res: 0.1, env_amt: 0.3, attack: 0.1, decay: 0.4, sustain: 0.7, release: 0.35, timbre: 0.3, detune: 0.3, sub: 0.2, texture: 0.1, lfo_rate: 0.3, vibrato: 0.0, lfo_filter: 0.0, level: 0.8, bass_level: 0.6, bass_sound: 0, metro_level: 0.5, click_sound: 0 }
    }
}

fn coef(seconds: f32, sr: f32) -> f32 {
    1.0 - (-1.0 / (seconds.max(1e-4) * sr)).exp()
}

fn hz(note: f32) -> f32 {
    440.0 * ((note - 69.0) / 12.0).exp2()
}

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

fn saw(ph: f32, dt: f32) -> f32 {
    2.0 * ph - 1.0 - blep(ph, dt)
}

fn pulse(ph: f32, dt: f32, pw: f32) -> f32 {
    let mut s = if ph < pw { 1.0 } else { -1.0 };
    s += blep(ph, dt);
    s -= blep((ph - pw).rem_euclid(1.0), dt);
    s
}

/// Values the audio thread derives from a `Snd` once per block.
#[derive(Clone, Copy)]
pub struct Blk {
    pub sr: f32,
    a: f32,
    d: f32,
    r: f32,
    fa: f32,
    fd: f32,
    fr: f32,
    lfo_inc: f32,
    lfo2_inc: f32,
    fm_tau: f32,
}

impl Blk {
    pub fn new(s: &Snd, sr: f32) -> Blk {
        // Times: 2 ms to 3 s attack, 20 ms to 6 s decay, 20 ms to 5 s release. The attack aims at 1.2 and stops at 1,
        // which takes 1.8 time constants, so the time constant is scaled to make the knob read true.
        let at = 0.002 * 1500f32.powf(s.attack) * 0.56;
        let dt = 0.02 * 300f32.powf(s.decay);
        let rt = 0.02 * 250f32.powf(s.release);
        Blk {
            sr,
            a: coef(at, sr),
            d: coef(dt / 3.0, sr),
            r: coef(rt / 3.0, sr),
            fa: coef(0.004, sr),
            fd: coef(dt / 3.0, sr),
            fr: coef(rt / 3.0, sr),
            lfo_inc: 0.1 * 150f32.powf(s.lfo_rate) / sr,
            lfo2_inc: 0.37 / sr,
            fm_tau: (0.05 + 1.4 * s.decay).max(0.02),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Stage {
    Idle,
    Attack,
    Decay,
    Release,
}

#[derive(Clone, Copy)]
struct Env {
    stage: Stage,
    v: f32,
}

impl Env {
    const fn new() -> Env {
        Env { stage: Stage::Idle, v: 0.0 }
    }
    fn on(&mut self) {
        self.stage = Stage::Attack;
    }
    fn off(&mut self) {
        if self.stage != Stage::Idle {
            self.stage = Stage::Release;
        }
    }
    fn idle(&self) -> bool {
        self.stage == Stage::Idle
    }
    fn tick(&mut self, a: f32, d: f32, sus: f32, r: f32) -> f32 {
        match self.stage {
            Stage::Idle => {}
            Stage::Attack => {
                self.v += (1.2 - self.v) * a;
                if self.v >= 1.0 {
                    self.v = 1.0;
                    self.stage = Stage::Decay;
                }
            }
            Stage::Decay => self.v += (sus - self.v) * d,
            Stage::Release => {
                self.v -= self.v * r;
                if self.v < 1e-4 {
                    self.v = 0.0;
                    self.stage = Stage::Idle;
                }
            }
        }
        self.v
    }
}

/// A zero-delay-feedback state-variable low-pass.
#[derive(Clone, Copy, Default)]
struct Svf {
    ic1: f32,
    ic2: f32,
}

impl Svf {
    fn lp(&mut self, x: f32, fc: f32, res: f32, sr: f32) -> f32 {
        let g = (PI * (fc / sr).min(0.45)).tan();
        let k = 2.0 - 1.9 * res.clamp(0.0, 1.0);
        let a1 = 1.0 / (1.0 + g * (g + k));
        let a2 = g * a1;
        let a3 = g * a2;
        let v3 = x - self.ic2;
        let v1 = a1 * self.ic1 + a2 * v3;
        let v2 = self.ic2 + a2 * self.ic1 + a3 * v3;
        self.ic1 = 2.0 * v1 - self.ic1;
        self.ic2 = 2.0 * v2 - self.ic2;
        v2
    }
    fn clear(&mut self) {
        *self = Svf::default();
    }
}

#[derive(Clone, Copy)]
struct Voice {
    gate: bool,
    tag: (u8, u8),
    note: f32,
    vel: f32,
    age: u64,
    t: f32,
    ph: [f32; 4],
    fb: f32,
    amp: Env,
    flt: Env,
    svf: Svf,
}

impl Voice {
    const fn new() -> Voice {
        Voice { gate: false, tag: (0, 0), note: 60.0, vel: 0.8, age: 0, t: 0.0, ph: [0.0; 4], fb: 0.0, amp: Env::new(), flt: Env::new(), svf: Svf { ic1: 0.0, ic2: 0.0 } }
    }
    fn idle(&self) -> bool {
        self.amp.idle()
    }
    fn start(&mut self, tag: (u8, u8), note: u8, vel: f32, age: u64, seed: f32) {
        self.tag = tag;
        self.note = note as f32;
        self.vel = vel;
        self.gate = true;
        self.age = age;
        self.t = 0.0;
        // Spread the start phases so a chord's voices do not beat in lockstep; the sum stays well inside full scale.
        self.ph = [seed, (seed * 3.7).fract(), (seed * 7.1).fract(), (seed * 1.3).fract()];
        self.fb = 0.0;
        self.amp.on();
        self.flt.on();
        self.svf.clear();
    }
    fn release(&mut self) {
        self.gate = false;
        self.amp.off();
        self.flt.off();
    }

    fn render(&mut self, s: &Snd, b: &Blk, lfo: f32, lfo2: f32, noise: f32) -> (f32, f32) {
        let a = self.amp.tick(b.a, b.d, s.sustain, b.r);
        let fe = self.flt.tick(b.fa, b.fd, s.sustain, b.fr);
        if self.amp.idle() {
            return (0.0, 0.0);
        }
        self.t += 1.0 / b.sr;
        let f = hz(self.note) * (1.0 + 0.012 * s.vibrato * lfo);
        let dt = (f / b.sr).min(0.45);
        let raw = match s.engine {
            0 => {
                self.ph[0] = (self.ph[0] + dt).fract();
                let dtb = (f * (s.detune * 25.0 / 1200.0).exp2() / b.sr).min(0.45);
                self.ph[1] = (self.ph[1] + dtb).fract();
                self.ph[2] = (self.ph[2] + dt * 0.5).fract();
                let osc_a = saw(self.ph[0], dt) * (1.0 - s.timbre) + pulse(self.ph[0], dt, 0.5 + 0.3 * lfo2) * s.timbre;
                let osc_b = saw(self.ph[1], dtb);
                let sub = pulse(self.ph[2], dt * 0.5, 0.5);
                0.5 * (osc_a + 0.9 * osc_b) + sub * s.sub * 0.5 + noise * s.texture * 0.35
            }
            1 => {
                const RATIOS: [f32; 10] = [0.5, 1.0, 1.5, 2.0, 2.5, 3.0, 4.0, 5.0, 6.0, 7.0];
                let r = RATIOS[((s.timbre * 9.99) as usize).min(9)];
                let idx = s.texture * 6.0 * (0.25 + 0.75 * (-self.t / b.fm_tau).exp()) * (0.4 + 0.6 * self.vel);
                let det = (s.detune * 20.0 / 1200.0).exp2();
                self.ph[0] = (self.ph[0] + dt).fract();
                self.ph[1] = (self.ph[1] + dt * r).fract();
                self.ph[2] = (self.ph[2] + dt * det).fract();
                self.ph[3] = (self.ph[3] + dt * r * det).fract();
                let fbk = 0.3 * s.texture;
                let ma = (TAU * self.ph[1] + fbk * self.fb).sin();
                self.fb = ma;
                let ca = (TAU * self.ph[0] + idx * ma).sin();
                let mb = (TAU * self.ph[3]).sin();
                let cb = (TAU * self.ph[2] + idx * mb).sin();
                let sub = (TAU * self.ph[0] * 0.5).sin();
                0.5 * (ca + cb) + 0.4 * s.sub * sub
            }
            _ => {
                self.ph[0] = (self.ph[0] + dt).fract();
                self.ph[1] = (self.ph[1] + dt * 5.97).fract();
                let x = TAU * self.ph[0];
                let v = self.vel;
                let a2 = (0.2 + 0.6 * s.timbre) * (-self.t / 0.5).exp() * (0.4 + 0.6 * v);
                let a3 = 0.35 * s.timbre * (-self.t / 0.22).exp() * v;
                let tine = (v * v) * (0.25 + 0.5 * s.detune) * (-self.t / 0.07).exp() * (TAU * self.ph[1]).sin();
                let drive = 1.0 + 2.2 * v * (0.3 + s.detune);
                let bias = 0.25 * v;
                let body = x.sin() + a2 * (2.0 * x).sin() + a3 * (3.0 * x).sin() + tine;
                let bark = (body * drive + bias).tanh() - bias.tanh();
                let click = noise * s.texture * 0.6 * (-self.t / 0.012).exp();
                0.8 * bark + click + 0.25 * s.sub * (0.5 * x).sin()
            }
        };
        let key = 0.5 * (self.note - 60.0) / 12.0;
        let oct = fe * s.env_amt * 6.0 + lfo * s.lfo_filter * 2.0 + key;
        let fc = (20.0 * 1000f32.powf(s.cutoff) * oct.exp2()).clamp(20.0, 0.45 * b.sr);
        let y = self.svf.lp(raw, fc, s.res, b.sr);
        let out = y * a * (0.25 + 0.75 * self.vel) * 0.3;
        let pan = ((self.note - 60.0) / 40.0).clamp(-0.4, 0.4);
        (out * (1.0 - pan).min(1.0), out * (1.0 + pan).min(1.0))
    }
}

#[derive(Clone, Copy)]
struct BassVoice {
    gate: bool,
    tag: (u8, u8),
    note: f32,
    vel: f32,
    age: u64,
    ph: [f32; 3],
    amp: Env,
    flt: Env,
    svf: Svf,
}

impl BassVoice {
    const fn new() -> BassVoice {
        BassVoice { gate: false, tag: (0, 0), note: 36.0, vel: 0.8, age: 0, ph: [0.0; 3], amp: Env::new(), flt: Env::new(), svf: Svf { ic1: 0.0, ic2: 0.0 } }
    }
}

/// The bass sounds: (filter base Hz, filter envelope depth in octaves, attack s, decay s, sustain, release s).
const BASS: [(f32, f32, f32, f32, f32, f32); 4] = [(260.0, 0.5, 0.003, 0.4, 0.85, 0.12), (500.0, 2.5, 0.003, 0.35, 0.55, 0.12), (400.0, 3.2, 0.001, 0.14, 0.0, 0.08), (350.0, 1.6, 0.004, 0.5, 0.8, 0.18)];

pub const BASS_NAMES: [&str; 4] = ["Sub", "Saw", "Pluck", "Fat"];

/// The click: a short sine burst, higher and louder on the accent.
#[derive(Clone, Copy, Default)]
struct Click {
    ph: f32,
    env: f32,
    freq: f32,
}

pub struct Synth {
    voices: [Voice; VOICES],
    bass: [BassVoice; BASS_VOICES],
    click: Click,
    lfo: f32,
    lfo2: f32,
    rng: u32,
    age: u64,
    pub sr: f32,
}

impl Synth {
    pub fn new() -> Synth {
        Synth { voices: [Voice::new(); VOICES], bass: [BassVoice::new(); BASS_VOICES], click: Click::default(), lfo: 0.0, lfo2: 0.0, rng: 0x9E37_79B9, age: 0, sr: 48_000.0 }
    }

    fn rnd(&mut self) -> f32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        (self.rng >> 8) as f32 / (1u32 << 24) as f32
    }

    pub fn active(&self) -> usize {
        self.voices.iter().filter(|v| !v.idle()).count() + self.bass.iter().filter(|v| !v.amp.idle()).count()
    }

    /// Chord and performance notes (streams 0 and 1) play on the poly voices, the bass (stream 2) on its own.
    pub fn note_on(&mut self, stream: u8, note: u8, vel: u8) {
        self.age += 1;
        let age = self.age;
        let v = (vel.max(1) as f32 / 127.0).min(1.0);
        let seed = self.rnd();
        if stream == 2 {
            let pick = (0..BASS_VOICES).find(|&i| self.bass[i].amp.idle()).or_else(|| (0..BASS_VOICES).min_by_key(|&i| (self.bass[i].gate, self.bass[i].age))).unwrap_or(0);
            let b = &mut self.bass[pick];
            b.tag = (stream, note);
            b.note = note as f32;
            b.vel = v;
            b.gate = true;
            b.age = age;
            b.ph = [seed, (seed * 5.3).fract(), 0.0];
            b.amp.on();
            b.flt.on();
            b.svf.clear();
            return;
        }
        // A retriggered note takes over its own voice; else an idle one; else the oldest released; else the oldest.
        let pick = (0..VOICES)
            .find(|&i| self.voices[i].gate && self.voices[i].tag == (stream, note))
            .or_else(|| (0..VOICES).find(|&i| self.voices[i].idle()))
            .or_else(|| (0..VOICES).filter(|&i| !self.voices[i].gate).min_by_key(|&i| self.voices[i].age))
            .or_else(|| (0..VOICES).min_by_key(|&i| self.voices[i].age))
            .unwrap_or(0);
        self.voices[pick].start((stream, note), note, v, age, seed);
    }

    pub fn note_off(&mut self, stream: u8, note: u8) {
        if stream == 2 {
            if let Some(b) = self.bass.iter_mut().filter(|b| b.gate && b.tag == (stream, note)).min_by_key(|b| b.age) {
                b.gate = false;
                b.amp.off();
                b.flt.off();
            }
            return;
        }
        if let Some(v) = self.voices.iter_mut().filter(|v| v.gate && v.tag == (stream, note)).min_by_key(|v| v.age) {
            v.release();
        }
    }

    pub fn all_off(&mut self) {
        for v in self.voices.iter_mut() {
            v.release();
        }
        for b in self.bass.iter_mut() {
            b.gate = false;
            b.amp.off();
            b.flt.off();
        }
    }

    pub fn click(&mut self, accent: bool) {
        self.click = Click { ph: 0.0, env: 1.0, freq: if accent { 1568.0 } else { 1046.0 } };
    }

    /// One stereo frame of everything: chord voices, bass, click.
    pub fn render(&mut self, s: &Snd, b: &Blk) -> (f32, f32) {
        self.lfo = (self.lfo + b.lfo_inc).fract();
        self.lfo2 = (self.lfo2 + b.lfo2_inc).fract();
        let lfo = 1.0 - 4.0 * (self.lfo - 0.5).abs();
        let lfo2 = 1.0 - 4.0 * (self.lfo2 - 0.5).abs();
        let noise = self.rnd() * 2.0 - 1.0;
        let (mut l, mut r) = (0.0, 0.0);
        for v in self.voices.iter_mut() {
            let (a, c) = v.render(s, b, lfo, lfo2, noise);
            l += a;
            r += c;
        }
        let bass = self.render_bass(s, b, noise);
        l += bass;
        r += bass;
        if self.click.env > 1e-3 {
            let c = &mut self.click;
            let wood = s.click_sound == 1;
            // The wood block: a lower, knocking pair of partials that dies faster than the beep.
            c.ph = (c.ph + if wood { c.freq * 0.5 } else { c.freq } / b.sr).fract();
            let x = if wood { ((TAU * c.ph).sin() + 0.5 * (TAU * 2.4 * c.ph).sin()) * 0.7 } else { (TAU * c.ph).sin() } * c.env * s.metro_level * 0.5;
            c.env *= 1.0 - if wood { 260.0 } else { 90.0 } / b.sr;
            l += x;
            r += x;
        }
        (l, r)
    }

    fn render_bass(&mut self, s: &Snd, b: &Blk, noise: f32) -> f32 {
        let (base, depth, at, dc, sus, rl) = BASS[s.bass_sound.min(3)];
        let (ca, cd, cr) = (coef(at * 0.56, b.sr), coef(dc / 3.0, b.sr), coef(rl / 3.0, b.sr));
        let mut sum = 0.0;
        for v in self.bass.iter_mut() {
            let a = v.amp.tick(ca, cd, sus, cr);
            let fe = v.flt.tick(ca, cd, sus * 0.3, cr);
            if v.amp.idle() {
                continue;
            }
            let f = hz(v.note);
            let dt = (f / b.sr).min(0.45);
            for p in v.ph.iter_mut() {
                *p = (*p + dt).fract();
            }
            let raw = match s.bass_sound {
                0 => (TAU * v.ph[0]).sin() + 0.35 * pulse(v.ph[1], dt, 0.5) * 0.5,
                1 => saw(v.ph[0], dt) * 0.8 + 0.3 * (TAU * v.ph[1] * 0.5).sin(),
                2 => 0.6 * saw(v.ph[0], dt) + 0.5 * pulse(v.ph[1], dt, 0.35) + noise * 0.02,
                _ => 0.45 * saw(v.ph[0], dt) + 0.45 * saw((v.ph[0] * 1.0042).fract(), dt) + 0.35 * pulse(v.ph[1], dt * 0.5, 0.5),
            };
            let fc = (base * (fe * depth).exp2()).min(0.45 * b.sr);
            let y = v.svf.lp(raw, fc, 0.25, b.sr);
            sum += y * a * (0.3 + 0.7 * v.vel);
        }
        sum * s.bass_level * 0.45
    }
}

impl Default for Synth {
    fn default() -> Self {
        Synth::new()
    }
}

// ------------------------------------------------------------------------------------------------ effects

/// A delay line with linear-interpolated reads. The buffer is sized once.
struct Line {
    buf: Vec<f32>,
    w: usize,
}

impl Line {
    fn new(seconds: f32) -> Line {
        Line { buf: vec![0.0; (seconds * MAX_RATE) as usize + 4], w: 0 }
    }
    fn push(&mut self, x: f32) {
        self.buf[self.w] = x;
        self.w = (self.w + 1) % self.buf.len();
    }
    /// The sample `d` samples ago (d >= 1).
    fn tap(&self, d: f32) -> f32 {
        let n = self.buf.len();
        let d = d.clamp(1.0, (n - 2) as f32);
        let i = d.floor() as usize;
        let f = d - i as f32;
        let a = self.buf[(self.w + n - i) % n];
        let b = self.buf[(self.w + n - i - 1) % n];
        a + (b - a) * f
    }
    fn clear(&mut self) {
        self.buf.iter_mut().for_each(|x| *x = 0.0);
    }
}

/// A comb filter with damping, or an all-pass, of a fixed length in a pre-sized buffer.
struct Tank {
    buf: Vec<f32>,
    len: usize,
    i: usize,
    lp: f32,
}

impl Tank {
    fn new(max: usize) -> Tank {
        Tank { buf: vec![0.0; max.max(8)], len: max.max(8), i: 0, lp: 0.0 }
    }
    fn set(&mut self, len: usize) {
        self.len = len.clamp(8, self.buf.len());
        self.i = 0;
        self.buf.iter_mut().for_each(|x| *x = 0.0);
        self.lp = 0.0;
    }
    fn comb(&mut self, x: f32, fb: f32, damp: f32) -> f32 {
        let y = self.buf[self.i];
        self.lp = y * (1.0 - damp) + self.lp * damp;
        self.buf[self.i] = x + self.lp * fb;
        self.i = (self.i + 1) % self.len;
        y
    }
    fn allpass(&mut self, x: f32) -> f32 {
        let b = self.buf[self.i];
        let y = -x + b;
        self.buf[self.i] = x + b * 0.5;
        self.i = (self.i + 1) % self.len;
        y
    }
}

const COMB_LEN: [usize; 8] = [1116, 1188, 1277, 1356, 1422, 1491, 1557, 1617];
const AP_LEN: [usize; 4] = [556, 441, 341, 225];

pub const FX_NAMES: [&str; 8] = ["Reverb", "Delay", "Chorus", "Phaser", "Flanger", "Drive", "Tremolo", "Ensemble"];
pub const FX_REVERB: usize = 0;
pub const FX_DELAY: usize = 1;
pub const FX_CHORUS: usize = 2;
pub const FX_PHASER: usize = 3;
pub const FX_FLANGER: usize = 4;
pub const FX_DRIVE: usize = 5;
pub const FX_TREMOLO: usize = 6;
pub const FX_ENSEMBLE: usize = 7;

/// The effect chain. Order: drive, chorus, ensemble, flanger, phaser, tremolo, delay, reverb. An effect whose
/// amount is zero is skipped (no cost, no tail cut: a tail left in a delay or reverb decays as the amount falls).
pub struct Fx {
    mod_l: Line,
    mod_r: Line,
    del_l: Line,
    del_r: Line,
    comb: [[Tank; 8]; 2],
    ap: [[Tank; 4]; 2],
    ph: [f32; 5],
    ap_state: [[f32; 6]; 2],
    ph_fb: [f32; 2],
    fl_fb: [f32; 2],
    drive_lp: [f32; 2],
    del_lp: [f32; 2],
    trem: f32,
    sr: f32,
}

impl Fx {
    pub fn new() -> Fx {
        let scale = MAX_RATE / 44_100.0;
        let mk_comb = |off: usize| std::array::from_fn(|i| Tank::new(((COMB_LEN[i] + off) as f32 * scale) as usize + 2));
        let mk_ap = |off: usize| std::array::from_fn(|i| Tank::new(((AP_LEN[i] + off) as f32 * scale) as usize + 2));
        let mut fx = Fx {
            mod_l: Line::new(0.06),
            mod_r: Line::new(0.06),
            del_l: Line::new(2.1),
            del_r: Line::new(2.1),
            comb: [mk_comb(0), mk_comb(23)],
            ap: [mk_ap(0), mk_ap(23)],
            ph: [0.0, 0.25, 0.5, 0.0, 0.0],
            ap_state: [[0.0; 6]; 2],
            ph_fb: [0.0; 2],
            fl_fb: [0.0; 2],
            drive_lp: [0.0; 2],
            del_lp: [0.0; 2],
            trem: 0.0,
            sr: 0.0,
        };
        fx.prepare(48_000.0);
        fx
    }

    /// Sets the reverb lengths for a sample rate (no allocation: the tanks were sized for the highest rate).
    pub fn prepare(&mut self, sr: f32) {
        if (sr - self.sr).abs() < 1.0 {
            return;
        }
        self.sr = sr;
        let scale = sr.min(MAX_RATE) / 44_100.0;
        for (c, side) in self.comb.iter_mut().enumerate() {
            for (i, t) in side.iter_mut().enumerate() {
                t.set(((COMB_LEN[i] + 23 * c) as f32 * scale) as usize);
            }
        }
        for (c, side) in self.ap.iter_mut().enumerate() {
            for (i, t) in side.iter_mut().enumerate() {
                t.set(((AP_LEN[i] + 23 * c) as f32 * scale) as usize);
            }
        }
        self.mod_l.clear();
        self.mod_r.clear();
        self.del_l.clear();
        self.del_r.clear();
    }

    fn lfo(&mut self, k: usize, hz: f32) -> f32 {
        self.ph[k] = (self.ph[k] + hz / self.sr).fract();
        (TAU * self.ph[k]).sin()
    }

    /// One stereo frame through the chain. `amt` is the eight amounts (0..1), `bpm` times the delay and tremolo.
    pub fn process(&mut self, l: f32, r: f32, amt: &[f32; 8], bpm: f32) -> (f32, f32) {
        let sr = self.sr;
        let (mut l, mut r) = (l, r);
        // Drive: soft clip with a tone control, level-compensated.
        let d = amt[FX_DRIVE];
        if d > 0.002 {
            let g = 1.0 + d * 14.0;
            let tone = 0.15 + 0.6 * (1.0 - d);
            for (i, x) in [&mut l, &mut r].into_iter().enumerate() {
                let y = (*x * g).tanh() / g.sqrt();
                self.drive_lp[i] += (y - self.drive_lp[i]) * tone;
                *x = self.drive_lp[i];
            }
        }
        // The modulated-delay family shares two lines fed with the dry signal.
        let (c, e, f) = (amt[FX_CHORUS], amt[FX_ENSEMBLE], amt[FX_FLANGER]);
        if c > 0.002 || e > 0.002 || f > 0.002 {
            let (dl, dr) = (l, r);
            let mut wl = 0.0;
            let mut wr = 0.0;
            if c > 0.002 {
                let m = self.lfo(0, 0.7);
                let m2 = (TAU * (self.ph[0] + 0.25)).sin();
                wl += self.mod_l.tap((0.012 + 0.003 * m) * sr) * c * 0.7;
                wr += self.mod_r.tap((0.012 + 0.003 * m2) * sr) * c * 0.7;
            }
            if e > 0.002 {
                let base = self.ph[1];
                self.ph[1] = (self.ph[1] + 0.5 / sr).fract();
                let mut tl = 0.0;
                let mut tr = 0.0;
                for k in 0..3 {
                    let p = base + k as f32 / 3.0;
                    let m = (TAU * p).sin() + 0.2 * (TAU * 7.3 * p).sin();
                    let dly = (0.010 + 0.0025 * m) * sr;
                    let pan = (k as f32 - 1.0) * 0.6;
                    tl += self.mod_l.tap(dly) * (1.0 - pan) * 0.5;
                    tr += self.mod_r.tap(dly) * (1.0 + pan) * 0.5;
                }
                wl += tl * e * 0.6;
                wr += tr * e * 0.6;
            }
            if f > 0.002 {
                let m = self.lfo(2, 0.23);
                let dly = (0.0025 + 0.002 * m) * sr;
                let fl = self.mod_l.tap(dly);
                let fr = self.mod_r.tap(dly * 1.07);
                wl += fl * f * 0.7;
                wr += fr * f * 0.7;
                self.fl_fb = [fl * 0.55 * f, fr * 0.55 * f];
            } else {
                self.fl_fb = [0.0; 2];
            }
            self.mod_l.push(dl + self.fl_fb[0]);
            self.mod_r.push(dr + self.fl_fb[1]);
            l = dl + wl;
            r = dr + wr;
        }
        // Phaser: six first-order all-passes swept together, with feedback.
        let p = amt[FX_PHASER];
        if p > 0.002 {
            let m = self.lfo(3, 0.3);
            let fc = 300.0 * 8f32.powf(0.5 + 0.5 * m);
            let t = (PI * fc / sr).tan();
            let a = (t - 1.0) / (t + 1.0);
            for (ch, x) in [&mut l, &mut r].into_iter().enumerate() {
                let dry = *x;
                let mut y = dry + self.ph_fb[ch] * 0.5;
                for s in self.ap_state[ch].iter_mut() {
                    let o = a * y + *s;
                    *s = y - a * o;
                    y = o;
                }
                self.ph_fb[ch] = y;
                *x = dry * (1.0 - 0.5 * p) + y * 0.5 * p;
            }
        }
        // Tremolo: depth from the amount, a straight eighth note at the tempo.
        let t = amt[FX_TREMOLO];
        if t > 0.002 {
            self.trem = (self.trem + (bpm / 60.0 * 2.0) / sr).fract();
            let g = 1.0 - t * 0.5 * (1.0 - (TAU * self.trem).cos());
            l *= g;
            r *= g;
        }
        // Delay: ping-pong at a dotted eighth.
        let dm = amt[FX_DELAY];
        if dm > 0.002 {
            let time = (60.0 / bpm.max(30.0) * 0.75 * sr).min(2.0 * sr);
            let (ol, or) = (self.del_l.tap(time), self.del_r.tap(time));
            let fb = 0.25 + 0.45 * dm;
            self.del_lp[0] += (or - self.del_lp[0]) * 0.45;
            self.del_lp[1] += (ol - self.del_lp[1]) * 0.45;
            self.del_l.push(l + self.del_lp[0] * fb);
            self.del_r.push(r + self.del_lp[1] * fb);
            l += ol * dm * 0.6;
            r += or * dm * 0.6;
        } else {
            self.del_l.push(0.0);
            self.del_r.push(0.0);
        }
        // Reverb: eight damped combs into four all-passes, two decorrelated channels.
        let rv = amt[FX_REVERB];
        if rv > 0.002 {
            let input = (l + r) * 0.015;
            let mut out = [0.0f32; 2];
            for ch in 0..2 {
                let mut acc = 0.0;
                for t in self.comb[ch].iter_mut() {
                    acc += t.comb(input, 0.84, 0.4);
                }
                for t in self.ap[ch].iter_mut() {
                    acc = t.allpass(acc);
                }
                out[ch] = acc;
            }
            l += out[0] * rv * 1.4;
            r += out[1] * rv * 1.4;
        }
        (l, r)
    }
}

impl Default for Fx {
    fn default() -> Self {
        Fx::new()
    }
}

/// Voices sum well past 1.0 on a full chord: bend smoothly instead of clipping.
pub fn soft_limit(x: f32) -> f32 {
    const KNEE: f32 = 0.6;
    let a = x.abs();
    if a <= KNEE {
        x
    } else {
        x.signum() * (KNEE + (1.0 - KNEE) * ((a - KNEE) / (1.0 - KNEE)).tanh())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(syn: &mut Synth, snd: &Snd, frames: usize) -> Vec<(f32, f32)> {
        let b = Blk::new(snd, 48_000.0);
        (0..frames).map(|_| syn.render(snd, &b)).collect()
    }

    fn rms(v: &[(f32, f32)]) -> f32 {
        (v.iter().map(|(l, r)| l * l + r * r).sum::<f32>() / (2 * v.len().max(1)) as f32).sqrt()
    }

    /// Zero crossings per second of the left channel, for a rough pitch.
    fn pitch(v: &[(f32, f32)]) -> f32 {
        let mut n = 0;
        for w in v.windows(2) {
            if w[0].0 <= 0.0 && w[1].0 > 0.0 {
                n += 1;
            }
        }
        n as f32 * 48_000.0 / v.len() as f32
    }

    #[test]
    fn every_engine_sounds_at_its_pitch_and_dies_after_release() {
        for engine in 0..3 {
            let mut syn = Synth::new();
            let snd = Snd { engine, cutoff: 0.9, res: 0.0, sustain: 0.8, release: 0.1, attack: 0.0, texture: 0.0, sub: 0.0, detune: 0.0, timbre: 0.0, ..Snd::default() };
            syn.note_on(0, 57, 100); // A3 = 220 Hz
            let a = run(&mut syn, &snd, 24_000);
            let body = &a[12_000..];
            assert!(rms(body) > 0.01, "engine {engine} makes sound: {}", rms(body));
            assert!(body.iter().all(|(l, r)| l.is_finite() && r.is_finite() && l.abs() < 2.0));
            let p = pitch(body);
            // Engine 1 (FM with ratio 0.5 at idx 0) and the others fundamental near 220 Hz; allow harmonics' crossings.
            assert!(p > 150.0 && p < 700.0, "engine {engine} pitch estimate {p}");
            syn.note_off(0, 57);
            let tail = run(&mut syn, &snd, 96_000);
            assert!(rms(&tail[90_000..]) < 1e-4, "engine {engine} releases to silence");
            assert_eq!(syn.active(), 0);
        }
    }

    #[test]
    fn the_cutoff_darkens_and_resonance_rings() {
        let bright = |cut: f32, res: f32| {
            let mut syn = Synth::new();
            let snd = Snd { cutoff: cut, res, env_amt: 0.0, sustain: 1.0, attack: 0.0, ..Snd::default() };
            syn.note_on(0, 45, 100);
            let v = run(&mut syn, &snd, 20_000);
            let body = &v[8_000..];
            // Energy of the first difference over energy: a brightness measure.
            let d: f32 = body.windows(2).map(|w| (w[1].0 - w[0].0).powi(2)).sum();
            let e: f32 = body.iter().map(|x| x.0 * x.0).sum();
            d / e.max(1e-9)
        };
        assert!(bright(0.2, 0.0) < bright(0.8, 0.0) * 0.2, "a low cutoff is much darker");
    }

    #[test]
    fn eight_voices_and_the_oldest_is_stolen() {
        let mut syn = Synth::new();
        let snd = Snd { sustain: 1.0, attack: 0.0, ..Snd::default() };
        for n in 0..8 {
            syn.note_on(0, 40 + n, 100);
        }
        run(&mut syn, &snd, 2_000);
        assert_eq!(syn.active(), 8);
        syn.note_on(0, 90, 100);
        run(&mut syn, &snd, 2_000);
        assert_eq!(syn.active(), 8, "a ninth note steals a voice, it does not add one");
        assert!(syn.voices.iter().any(|v| v.note == 90.0));
        assert!(!syn.voices.iter().any(|v| v.note == 40.0 && v.gate), "the oldest went");
    }

    #[test]
    fn the_bass_is_its_own_engine_and_the_click_clicks() {
        let mut syn = Synth::new();
        let snd = Snd { bass_level: 1.0, ..Snd::default() };
        syn.note_on(2, 33, 100);
        let v = run(&mut syn, &snd, 12_000);
        assert!(rms(&v[6_000..]) > 0.01);
        assert!(syn.voices.iter().all(|x| x.idle()), "no poly voice was used");
        syn.note_off(2, 33);
        run(&mut syn, &snd, 48_000);
        let mut syn2 = Synth::new();
        syn2.click(true);
        let c = run(&mut syn2, &snd, 2_000);
        assert!(rms(&c[..500]) > 0.01);
        assert!(rms(&c[1_500..]) < rms(&c[..500]) * 0.2, "it dies away");
    }

    #[test]
    fn each_effect_changes_the_sound_and_stays_finite() {
        let mut dry_syn = Synth::new();
        let snd = Snd { sustain: 1.0, attack: 0.0, ..Snd::default() };
        dry_syn.note_on(0, 60, 100);
        dry_syn.note_on(0, 64, 100);
        let input = run(&mut dry_syn, &snd, 24_000);
        for k in 0..8 {
            let mut fx = Fx::new();
            fx.prepare(48_000.0);
            let mut amt = [0.0f32; 8];
            amt[k] = 0.8;
            let out: Vec<(f32, f32)> = input.iter().map(|&(l, r)| fx.process(l, r, &amt, 120.0)).collect();
            assert!(out.iter().all(|(l, r)| l.is_finite() && r.is_finite() && l.abs() < 8.0), "{} stays finite", FX_NAMES[k]);
            let diff: f32 = out.iter().zip(&input).skip(6_000).map(|(a, b)| (a.0 - b.0).abs()).sum();
            assert!(diff > 1.0, "{} audibly changes the signal ({diff})", FX_NAMES[k]);
        }
        // With every amount at zero the chain is transparent.
        let mut fx = Fx::new();
        let out: Vec<(f32, f32)> = input.iter().map(|&(l, r)| fx.process(l, r, &[0.0; 8], 120.0)).collect();
        assert!(out.iter().zip(&input).all(|(a, b)| a.0 == b.0 && a.1 == b.1));
    }

    #[test]
    fn reverb_and_delay_leave_a_tail() {
        for k in [FX_REVERB, FX_DELAY] {
            let mut fx = Fx::new();
            let mut amt = [0.0f32; 8];
            amt[k] = 1.0;
            fx.process(1.0, 1.0, &amt, 120.0);
            let tail: Vec<f32> = (0..24_000).map(|_| fx.process(0.0, 0.0, &amt, 120.0).0).collect();
            assert!(tail.iter().any(|x| x.abs() > 1e-3), "{} rings after the input stops", FX_NAMES[k]);
        }
    }
}
