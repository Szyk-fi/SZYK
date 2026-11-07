//! The acid bass line: a monophonic bass-line synth in the spirit of the classic x0x box, built from
//! its published behaviour (see docs/DRUMS_AUDIT.md for the sources), not from any recording.
//!
//! Signal path: saw / square oscillator (polyBLEP) + optional sub -> 4-pole diode-ladder-style
//! lowpass (zero-delay feedback, tanh in the loop, run at 2x) -> overdrive -> VCA (own envelope) ->
//! distortion -> muffler -> delay send. The filter has a cutoff, resonance, an envelope (normal and
//! accent decay), the accent sweep capacitor (charges on consecutive accents), filter FM and key
//! tracking. Slide glides the pitch and keeps the envelopes running (no retrigger) when two
//! notes overlap.
//!
//! Real-time rules: everything here is plain data, preallocated; no allocation, no locks.

use super::dsp::Rng;
use crate::util::AtomicF32;
use std::f32::consts::PI;
use std::sync::atomic::{AtomicBool, AtomicU16, AtomicU32, AtomicU8, Ordering::Relaxed};

pub const NP: usize = 23;
pub const P_TUNE: usize = 0;
pub const P_CUTOFF: usize = 1;
pub const P_RESO: usize = 2;
pub const P_ENVMOD: usize = 3;
pub const P_DECAY: usize = 4;
pub const P_ACCENT: usize = 5;
pub const P_WAVE: usize = 6;
pub const P_ACCDECAY: usize = 7;
pub const P_SOFT: usize = 8;
pub const P_VCADECAY: usize = 9;
pub const P_SLIDE: usize = 10;
pub const P_SWEEP: usize = 11;
pub const P_MUFFLER: usize = 12;
pub const P_FM: usize = 13;
pub const P_TRACK: usize = 14;
pub const P_OVERDRIVE: usize = 15;
pub const P_DIST: usize = 16;
pub const P_SUB: usize = 17;
pub const P_DLYSEND: usize = 18;
pub const P_DLYTIME: usize = 19;
pub const P_DLYFB: usize = 20;
pub const P_LEVEL: usize = 21;
pub const P_PAN: usize = 22;

pub const NAMES: [&str; NP] = ["TUNING", "CUT OFF", "RESO", "ENV MOD", "DECAY", "ACCENT", "WAVE", "ACC DECAY", "SOFT ATK", "VCA DECAY", "SLIDE", "SWEEP", "MUFFLER", "FILTER FM", "TRACKING", "OVERDRIVE", "DISTORT", "SUB OSC", "DLY SEND", "DLY TIME", "DLY FDBK", "LEVEL", "PAN"];
pub const DEFAULTS: [f32; NP] = [0.5, 0.35, 0.6, 0.65, 0.4, 0.6, 0.0, 0.3, 0.0, 0.85, 0.5, 0.5, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.5, 0.35, 0.8, 0.5];
/// The parameters that can be driven from the ModBus (as `Analog Drums: Bass <name>`).
pub const CV_PARAMS: [(usize, &str); 7] = [(P_TUNE, "Tune"), (P_CUTOFF, "Cutoff"), (P_RESO, "Reso"), (P_ENVMOD, "Env Mod"), (P_DECAY, "Decay"), (P_LEVEL, "Level"), (P_OVERDRIVE, "Overdrive")];
pub const DELAY_BEATS: [(&str, f32); 5] = [("1/16", 0.25), ("1/8", 0.5), ("D1/8", 0.75), ("1/4", 1.0), ("D1/4", 1.5)];
pub const SWEEPS: [&str; 3] = ["FAST", "NORM", "SLOW"];
pub const NOTE_NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];

// A step: bits 0-3 note (0 = C ... 11 = B), bits 4-5 octave (0 down, 1 normal, 2 up), 6 on, 7 accent,
// 8 slide (glide into the next note), 9 tie (hold the previous note through this step).
pub const S_ON: u16 = 1 << 6;
pub const S_ACC: u16 = 1 << 7;
pub const S_SLIDE: u16 = 1 << 8;
pub const S_TIE: u16 = 1 << 9;
pub const BASS_STEPS: usize = 16;
/// The MIDI note of C in the normal octave (C2).
pub const BASE_NOTE: i32 = 36;

pub fn step_note(s: u16) -> u16 {
    s & 15
}
pub fn step_oct(s: u16) -> u16 {
    ((s >> 4) & 3).min(2)
}
pub fn make_step(note: u16, oct: u16, flags: u16) -> u16 {
    (note % 12) | (oct.min(2) << 4) | flags
}
pub fn step_midi(s: u16) -> i32 {
    BASE_NOTE + (step_oct(s) as i32 - 1) * 12 + step_note(s) as i32
}
pub fn midi_name(m: i32) -> String {
    format!("{}{}", NOTE_NAMES[m.rem_euclid(12) as usize], m.div_euclid(12) - 1)
}
pub fn step_label(s: u16) -> String {
    if s & S_ON != 0 {
        format!("{}{}", NOTE_NAMES[step_note(s) as usize % 12], ["-", "", "+"][step_oct(s) as usize])
    } else if s & S_TIE != 0 {
        "TIE".into()
    } else {
        String::new()
    }
}

/// The shared (UI <-> audio) state of the bass line: atomics only.
pub struct BassShared {
    params: Vec<AtomicF32>,
    steps: Vec<AtomicU16>,
    plen: Vec<AtomicU8>,
    transpose: AtomicU8,
    pub mute: AtomicBool,
    pub meter: AtomicF32,
    /// Audition mailbox: seq << 16 | slide << 10 | accent << 9 | note (0..127).
    hit: AtomicU32,
    pub gate: AtomicBool,
    pub step_now: AtomicU8,
}

impl BassShared {
    pub fn new(patterns: usize) -> BassShared {
        BassShared {
            params: DEFAULTS.iter().map(|d| AtomicF32::new(*d)).collect(),
            steps: (0..patterns * BASS_STEPS).map(|_| AtomicU16::new(0)).collect(),
            plen: (0..patterns).map(|_| AtomicU8::new(16)).collect(),
            transpose: AtomicU8::new(12),
            mute: AtomicBool::new(false),
            meter: AtomicF32::new(0.0),
            hit: AtomicU32::new(0),
            gate: AtomicBool::new(false),
            step_now: AtomicU8::new(255),
        }
    }
    pub fn param(&self, i: usize) -> f32 {
        self.params[i.min(NP - 1)].get()
    }
    pub fn set_param(&self, i: usize, x: f32) {
        self.params[i.min(NP - 1)].set(if x.is_finite() { x.clamp(0.0, 1.0) } else { DEFAULTS[i.min(NP - 1)] });
    }
    pub fn reset_params(&self) {
        for i in 0..NP {
            self.set_param(i, DEFAULTS[i]);
        }
    }
    fn patterns(&self) -> usize {
        self.plen.len()
    }
    pub fn step(&self, pat: usize, s: usize) -> u16 {
        self.steps[pat.min(self.patterns() - 1) * BASS_STEPS + s.min(BASS_STEPS - 1)].load(Relaxed)
    }
    pub fn set_step(&self, pat: usize, s: usize, v: u16) {
        self.steps[pat.min(self.patterns() - 1) * BASS_STEPS + s.min(BASS_STEPS - 1)].store(v, Relaxed);
    }
    pub fn plen(&self, pat: usize) -> usize {
        (self.plen[pat.min(self.patterns() - 1)].load(Relaxed) as usize).clamp(1, BASS_STEPS)
    }
    pub fn set_plen(&self, pat: usize, n: usize) {
        self.plen[pat.min(self.patterns() - 1)].store(n.clamp(1, BASS_STEPS) as u8, Relaxed);
    }
    /// Semitones, -12..=12.
    pub fn transpose(&self) -> i32 {
        self.transpose.load(Relaxed) as i32 - 12
    }
    pub fn set_transpose(&self, t: i32) {
        self.transpose.store((t.clamp(-12, 12) + 12) as u8, Relaxed);
    }
    pub fn clear(&self, pat: usize) {
        for s in 0..BASS_STEPS {
            self.set_step(pat, s, 0);
        }
        self.set_plen(pat, 16);
    }
    pub fn used(&self, pat: usize) -> bool {
        (0..BASS_STEPS).any(|s| self.step(pat, s) & S_ON != 0)
    }
    pub fn copy_pattern(&self, from: usize, to: usize) {
        for s in 0..BASS_STEPS {
            self.set_step(to, s, self.step(from, s));
        }
        self.set_plen(to, self.plen(from));
    }
    /// Audition / live note: the audio thread plays it at the next block.
    pub fn play(&self, midi: i32, acc: bool, slide: bool) {
        let m = midi.clamp(0, 127) as u32;
        let _ = self.hit.try_update(Relaxed, Relaxed, |old| {
            let mut seq = ((old >> 16) + 1) & 0xffff;
            if seq == 0 {
                seq = 1;
            }
            Some(seq << 16 | (slide as u32) << 10 | (acc as u32) << 9 | m)
        });
    }
    pub fn take_play(&self, seen: &mut u16) -> Option<(i32, bool, bool)> {
        let h = self.hit.load(Relaxed);
        let seq = (h >> 16) as u16;
        if seq == *seen {
            return None;
        }
        *seen = seq;
        Some(((h & 127) as i32, h & 0x200 != 0, h & 0x400 != 0))
    }
}

/// A snapshot of the knobs in physical units, taken once per block.
#[derive(Clone, Copy, Debug)]
pub struct AcidP {
    pub tune_st: f32,
    pub cutoff: f32,
    pub reso_k: f32,
    pub reso: f32,
    pub envmod: f32,
    pub decay_s: f32,
    pub accent: f32,
    pub square: bool,
    pub acc_decay_s: f32,
    pub soft_s: f32,
    pub vca_s: f32,
    pub slide_s: f32,
    pub sweep: usize,
    pub muffler: f32,
    pub fm: f32,
    pub track: f32,
    pub overdrive: f32,
    pub dist: f32,
    pub sub: f32,
    pub send: f32,
    pub dly_beats: f32,
    pub dly_fb: f32,
    pub level: f32,
    pub pan: f32,
}

impl AcidP {
    /// `cv` are added to the matching knob (see `CV_PARAMS`), 0 when unpatched.
    pub fn read(sh: &BassShared, cv: &[f32; 7]) -> AcidP {
        let g = |i: usize| -> f32 {
            let c = CV_PARAMS.iter().position(|(p, _)| *p == i).map_or(0.0, |k| cv[k]);
            (sh.param(i) + c).clamp(0.0, 1.0)
        };
        AcidP {
            tune_st: (g(P_TUNE) - 0.5) * 4.0,
            cutoff: g(P_CUTOFF),
            reso: g(P_RESO),
            reso_k: 4.2 * g(P_RESO),
            envmod: g(P_ENVMOD),
            decay_s: 0.1 * 20f32.powf(g(P_DECAY)),
            accent: g(P_ACCENT),
            square: g(P_WAVE) >= 0.5,
            acc_decay_s: 0.04 * 16f32.powf(g(P_ACCDECAY)),
            soft_s: 0.0005 + 0.03 * g(P_SOFT) * g(P_SOFT),
            vca_s: 0.016 * 250f32.powf(g(P_VCADECAY)),
            slide_s: 0.01 * 30f32.powf(g(P_SLIDE)),
            sweep: ((g(P_SWEEP) * 2.999) as usize).min(2),
            muffler: g(P_MUFFLER),
            fm: g(P_FM),
            track: g(P_TRACK),
            overdrive: g(P_OVERDRIVE),
            dist: g(P_DIST),
            sub: g(P_SUB),
            send: g(P_DLYSEND),
            dly_beats: DELAY_BEATS[((g(P_DLYTIME) * 4.999) as usize).min(4)].1,
            dly_fb: 0.9 * g(P_DLYFB),
            level: g(P_LEVEL),
            pan: g(P_PAN) * 2.0 - 1.0,
        }
    }
}

/// The text a knob shows for value `x` (0..1).
pub fn param_text(i: usize, x: f32) -> String {
    let p = AcidP::read(&one(i, x), &[0.0; 7]);
    let pct = format!("{:.0}%", x * 100.0);
    let ms = |s: f32| if s >= 1.0 { format!("{s:.1}s") } else { format!("{:.0}ms", s * 1000.0) };
    match i {
        P_TUNE => format!("{:+.0}c", p.tune_st * 100.0),
        P_CUTOFF => format!("{:.0}Hz", 60.0 * 2f32.powf(7.2 * x)),
        P_DECAY => ms(p.decay_s),
        P_ACCDECAY => ms(p.acc_decay_s),
        P_SOFT => ms(p.soft_s),
        P_VCADECAY => ms(p.vca_s),
        P_SLIDE => ms(p.slide_s),
        P_WAVE => (if p.square { "SQUARE" } else { "SAW" }).into(),
        P_SWEEP => SWEEPS[p.sweep].into(),
        P_DLYTIME => DELAY_BEATS[((x * 4.999) as usize).min(4)].0.into(),
        P_PAN => {
            if (x - 0.5).abs() < 0.02 {
                "C".into()
            } else if x < 0.5 {
                format!("L{:.0}", (0.5 - x) * 200.0)
            } else {
                format!("R{:.0}", (x - 0.5) * 200.0)
            }
        }
        _ => pct,
    }
}

fn one(i: usize, x: f32) -> BassShared {
    let b = BassShared::new(1);
    b.set_param(i, x);
    b
}

/// The bass line's output limiter: transparent below about 0.5, never above 1.
#[inline]
pub fn soft(x: f32) -> f32 {
    tanh_fast(x)
}

/// The master limiter: the signal passes untouched up to 0.8, then bends smoothly towards 1 and never exceeds it,
/// so a loud preset (drums plus acid line) cannot clip the output. Stateless, so it costs nothing on the audio thread.
#[inline]
pub fn limit(x: f32) -> f32 {
    let a = x.abs();
    if a <= 0.8 {
        x
    } else {
        (0.8 + 0.2 * tanh_fast((a - 0.8) * 5.0)).copysign(x)
    }
}

#[inline]
fn tanh_fast(x: f32) -> f32 {
    if x > 3.0 {
        1.0
    } else if x < -3.0 {
        -1.0
    } else {
        let x2 = x * x;
        x * (27.0 + x2) / (27.0 + 9.0 * x2)
    }
}

#[inline]
fn blep(t: f32, dt: f32) -> f32 {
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

#[inline]
fn flush(x: f32) -> f32 {
    if x.abs() < 1e-20 {
        0.0
    } else {
        x
    }
}

/// The voice: one note at a time.
#[derive(Clone, Copy)]
pub struct AcidVoice {
    ph: f32,
    sub_ph: f32,
    pitch: f32,
    target: f32,
    gate: bool,
    amp: f32,
    peaked: bool,
    fenv: f32,
    acc_cap: f32,
    acc_now: bool,
    acc_lvl: f32,
    s: [f32; 4],
    x1: f32,
    last_y: f32,
    k: u32,
    g: f32,
    cutoff_fc: f32,
    mufl: f32,
    dc_x: f32,
    dc_y: f32,
    pub rng_state: u32,
    sliding: bool,
}

impl AcidVoice {
    pub fn new() -> AcidVoice {
        AcidVoice { ph: 0.0, sub_ph: 0.0, pitch: 36.0, target: 36.0, gate: false, amp: 0.0, peaked: false, fenv: 0.0, acc_cap: 0.0, acc_now: false, acc_lvl: 0.0, s: [0.0; 4], x1: 0.0, last_y: 0.0, k: 0, g: 0.1, cutoff_fc: 1000.0, mufl: 0.0, dc_x: 0.0, dc_y: 0.0, rng_state: 1, sliding: false }
    }
    pub fn gate_open(&self) -> bool {
        self.gate
    }
    pub fn pitch(&self) -> f32 {
        self.pitch
    }
    /// A note. `legato` (an overlapping note, i.e. a slide): glide to it and keep the envelopes running.
    pub fn note_on(&mut self, midi: f32, acc: bool, legato: bool, p: &AcidP) {
        let m = midi + p.tune_st;
        self.target = m;
        if legato && self.gate {
            self.sliding = true;
            self.acc_now = acc;
            return;
        }
        self.sliding = false;
        self.pitch = m;
        self.gate = true;
        self.peaked = false;
        self.fenv = 1.0;
        self.acc_now = acc;
        if acc {
            let charge = [0.6, 0.45, 0.22][p.sweep];
            self.acc_cap += (1.0 - self.acc_cap) * charge;
        }
    }
    pub fn gate_off(&mut self) {
        self.gate = false;
        self.sliding = false;
    }
    pub fn silent(&self) -> bool {
        !self.gate && self.amp < 1e-4
    }

    /// One sample. `sr` is the real sample rate.
    #[inline]
    pub fn tick(&mut self, p: &AcidP, sr: f32) -> f32 {
        // pitch glide (exponential in semitones)
        let gl = if self.sliding { 1.0 - (-1.0 / (p.slide_s * sr)).exp() } else { 1.0 };
        self.pitch += (self.target - self.pitch) * if self.gate { gl } else { 1.0 };
        let f = 440.0 * ((self.pitch - 69.0) / 12.0).exp2();
        let dt = (f / sr).clamp(1e-5, 0.45);
        // envelopes
        let acc = self.acc_now && self.gate;
        let fdecay = if self.acc_now { p.acc_decay_s } else { p.decay_s };
        self.fenv *= (-1.0 / (fdecay * sr)).exp();
        let sweep_tau = [0.12, 0.35, 2.5][p.sweep];
        self.acc_cap *= (-1.0 / (sweep_tau * sr)).exp();
        self.acc_lvl += ((acc as u8 as f32) - self.acc_lvl) * 0.01;
        if self.gate {
            if !self.peaked {
                let tau = if self.acc_now { 0.0005 } else { p.soft_s };
                self.amp += (1.0 - self.amp) * (1.0 - (-1.0 / (tau * sr)).exp());
                if self.amp > 0.985 {
                    self.peaked = true;
                }
            } else {
                self.amp *= (-1.0 / (p.vca_s * sr)).exp();
            }
        } else {
            self.amp *= (-1.0 / (0.010 * sr)).exp();
        }
        self.amp = flush(self.amp);
        if self.amp < 1e-6 && !self.gate {
            // idle: keep the filter state quiet and skip the work
            self.s = [0.0; 4];
            self.last_y *= 0.99;
            return 0.0;
        }
        // oscillator
        self.ph += dt;
        if self.ph >= 1.0 {
            self.ph -= 1.0;
        }
        let osc = if p.square {
            let mut v = if self.ph < 0.5 { 1.0 } else { -1.0 };
            v += blep(self.ph, dt);
            v -= blep((self.ph + 0.5) % 1.0, dt);
            v * 0.8
        } else {
            (2.0 * self.ph - 1.0) - blep(self.ph, dt)
        };
        self.sub_ph += dt * 0.5;
        if self.sub_ph >= 1.0 {
            self.sub_ph -= 1.0;
        }
        let sub = (self.sub_ph * 2.0 * PI).sin();
        // filter coefficients every 8 samples
        if self.k & 7 == 0 {
            let pitch_oct = (self.pitch - BASE_NOTE as f32 - 12.0) / 12.0;
            let sweep = p.accent * self.acc_cap * (0.5 + 1.5 * p.reso) * 2.2;
            let env_depth = p.envmod * (1.0 + 0.8 * p.accent * self.acc_lvl);
            let oct = 7.2 * p.cutoff + env_depth * self.fenv * 4.5 + sweep + p.track * pitch_oct * 1.0 + p.fm * self.last_y * 2.0;
            let fc = (60.0 * oct.clamp(-2.0, 11.0).exp2()).clamp(18.0, 0.42 * sr);
            self.cutoff_fc = fc;
            self.g = (PI * fc / (2.0 * sr)).tan();
        }
        self.k = self.k.wrapping_add(1);
        // 2x oversampled ladder
        let x = osc * 0.9;
        let xm = 0.5 * (x + self.x1);
        self.x1 = x;
        let y0 = self.ladder(xm, p.reso_k);
        let y1 = self.ladder(x, p.reso_k);
        let mut y = 0.5 * (y0 + y1) * 1.6;
        self.last_y = y;
        y += p.sub * sub * 0.6;
        if p.overdrive > 0.001 {
            y = tanh_fast(y * (1.0 + 7.0 * p.overdrive)) / (1.0 + 0.5 * p.overdrive);
        }
        let vca = self.amp * (1.0 + 0.7 * p.accent * self.acc_lvl);
        let mut o = y * vca;
        if p.dist > 0.001 {
            let gd = 1.0 + 25.0 * p.dist * p.dist;
            let bias = 0.25 * p.dist;
            o = (tanh_fast(gd * o + bias) - tanh_fast(bias)) * (0.8 / (1.0 + 0.6 * p.dist));
        }
        if p.muffler > 0.001 {
            let fcm = 700.0 + 14000.0 * (1.0 - p.muffler) * (1.0 - p.muffler);
            let a = 1.0 - (-2.0 * PI * fcm / sr).exp();
            self.mufl += (o - self.mufl) * a;
            o = self.mufl;
        } else {
            self.mufl = o;
        }
        // DC blocker
        let out = o - self.dc_x + 0.995 * self.dc_y;
        self.dc_x = o;
        self.dc_y = flush(out);
        if !out.is_finite() {
            *self = AcidVoice::new();
            return 0.0;
        }
        out
    }

    #[inline]
    fn ladder(&mut self, x: f32, k: f32) -> f32 {
        let g = self.g;
        let gg = g / (1.0 + g);
        let inv = 1.0 / (1.0 + g);
        let sigma = gg * gg * gg * self.s[0] * inv + gg * gg * self.s[1] * inv + gg * self.s[2] * inv + self.s[3] * inv;
        let u = (x - k * sigma) / (1.0 + k * gg * gg * gg * gg);
        let mut inp = tanh_fast(u * 1.2) / 1.2;
        let mut y3 = 0.0;
        for i in 0..4 {
            let v = (inp - self.s[i]) * gg;
            let y = v + self.s[i];
            self.s[i] = flush(y + v);
            inp = y;
            if i == 2 {
                y3 = y;
            }
        }
        0.5 * (inp + y3)
    }
}

/// A ping-pong delay with preallocated lines (the bass line's send).
pub struct PingPong {
    l: Vec<f32>,
    r: Vec<f32>,
    w: usize,
    time: f32,
    lp: [f32; 2],
}

const DLEN: usize = 1 << 17;

impl PingPong {
    pub fn new() -> PingPong {
        PingPong { l: vec![0.0; DLEN], r: vec![0.0; DLEN], w: 0, time: 12000.0, lp: [0.0; 2] }
    }
    #[inline]
    fn tap(buf: &[f32], w: usize, d: f32) -> f32 {
        let d = d.clamp(2.0, (DLEN - 4) as f32);
        let i = d.floor() as usize;
        let fr = d - i as f32;
        let a = buf[(w + DLEN - i) % DLEN];
        let b = buf[(w + DLEN - i - 1) % DLEN];
        a + (b - a) * fr
    }
    /// A mono send in, the wet stereo pair out.
    #[inline]
    pub fn run(&mut self, x: f32, p: &AcidP, bpm: f32, sr: f32) -> (f32, f32) {
        let want = (p.dly_beats * 60.0 / bpm.max(20.0) * sr).clamp(8.0, (DLEN - 8) as f32);
        self.time += (want - self.time) * 0.0005;
        let dl = Self::tap(&self.l, self.w, self.time);
        let dr = Self::tap(&self.r, self.w, self.time);
        // a darker repeat each time round
        self.lp[0] += (dr - self.lp[0]) * 0.45;
        self.lp[1] += (dl - self.lp[1]) * 0.45;
        self.lp[0] = flush(self.lp[0]);
        self.lp[1] = flush(self.lp[1]);
        self.l[self.w] = tanh_fast(x + self.lp[0] * p.dly_fb);
        self.r[self.w] = tanh_fast(self.lp[1] * p.dly_fb);
        self.w = (self.w + 1) % DLEN;
        (dl, dr)
    }
}

/// What the sequencer step did to the note output (for MIDI out).
#[derive(Clone, Copy, Default, Debug)]
pub struct StepOut {
    pub on: Option<(u8, u8)>,
    pub off: Option<u8>,
}

/// The sequencer-side state around a voice: gate lengths, the held note, tie and slide.
pub struct AcidRun {
    pub voice: AcidVoice,
    pub delay: PingPong,
    gate_left: f32,
    held: Option<u8>,
    /// the previous step asked for a glide into the next note
    glide_next: bool,
    live: bool,
    pub rng: Rng,
}

pub const GATE_FRAC: f32 = 0.6;

impl AcidRun {
    pub fn new() -> AcidRun {
        AcidRun { voice: AcidVoice::new(), delay: PingPong::new(), gate_left: 0.0, held: None, glide_next: false, live: false, rng: Rng::new(0xACD1) }
    }
    pub fn stop(&mut self) -> Option<u8> {
        self.voice.gate_off();
        self.gate_left = 0.0;
        self.glide_next = false;
        self.held.take()
    }
    /// A note from the screen: sounds for `gate_samples`.
    pub fn audition(&mut self, midi: i32, acc: bool, legato: bool, gate_samples: f32, p: &AcidP) {
        self.voice.note_on(midi as f32, acc, legato, p);
        self.gate_left = gate_samples;
        self.glide_next = false;
        self.live = false;
        self.held = None;
    }
    /// A key held on the note bus: monophonic, an overlapping key glides (slide).
    pub fn live_on(&mut self, midi: i32, acc: bool, legato: bool, p: &AcidP) {
        self.voice.note_on(midi as f32, acc, legato, p);
        self.gate_left = 0.0;
        self.live = true;
        self.held = None;
    }
    pub fn live_off(&mut self) {
        if self.live {
            self.voice.gate_off();
            self.live = false;
        }
    }
    /// A sequencer step. `next` is the step after it (for the gate length of a slide / tie).
    pub fn on_step(&mut self, st: u16, next: u16, transpose: i32, step_len: f32, p: &AcidP, muted: bool) -> StepOut {
        let mut out = StepOut::default();
        let long = |this: u16| -> f32 {
            if this & S_SLIDE != 0 && (next & (S_ON | S_TIE) != 0) || next & S_TIE != 0 && next & S_ON == 0 {
                1.02
            } else {
                GATE_FRAC
            }
        };
        if st & S_ON != 0 {
            let midi = step_midi(st) + transpose;
            let legato = self.glide_next && self.voice.gate_open();
            let acc = st & S_ACC != 0;
            if !muted {
                self.voice.note_on(midi as f32, acc, legato, p);
            }
            let vel = if acc { 127 } else { 96 };
            let m = midi.clamp(0, 127) as u8;
            out.on = Some((m, vel));
            if let Some(old) = self.held.replace(m) {
                out.off = Some(old);
            }
            self.gate_left = step_len * long(st);
            self.glide_next = st & S_SLIDE != 0;
        } else if st & S_TIE != 0 && self.voice.gate_open() {
            self.gate_left = step_len * long(st);
            self.glide_next = st & S_SLIDE != 0;
        } else {
            self.glide_next = false;
        }
        out
    }
    /// Counts the gate down by one sample; returns the note that just ended.
    #[inline]
    pub fn countdown(&mut self) -> Option<u8> {
        if self.gate_left > 0.0 {
            self.gate_left -= 1.0;
            if self.gate_left <= 0.0 {
                self.voice.gate_off();
                self.glide_next = false;
                return self.held.take();
            }
        }
        None
    }
}

// ---- notation, presets, the pattern generator (UI side: may allocate) ------------------------------

/// Parses a line of tokens: `-` rest, `=` tie, `A2`, `C#3`: note + octave digit (1 down, 2 normal, 3 up),
/// a trailing `!` accents and `~` slides into the next note.
pub fn parse_line(s: &str) -> Vec<u16> {
    s.split_whitespace()
        .take(BASS_STEPS)
        .map(|t| {
            if t == "-" {
                return 0;
            }
            if t == "=" {
                return S_TIE;
            }
            let b: Vec<char> = t.chars().collect();
            let mut i = 0;
            let mut note = match b.first() {
                Some('C') => 0,
                Some('D') => 2,
                Some('E') => 4,
                Some('F') => 5,
                Some('G') => 7,
                Some('A') => 9,
                Some('B') => 11,
                _ => return 0,
            };
            i += 1;
            if b.get(i) == Some(&'#') {
                note += 1;
                i += 1;
            }
            let oct = b.get(i).and_then(|c| c.to_digit(10)).unwrap_or(2).clamp(1, 3) as u16 - 1;
            let mut flags = S_ON;
            if t.contains('!') {
                flags |= S_ACC;
            }
            if t.contains('~') {
                flags |= S_SLIDE;
            }
            make_step(note % 12, oct, flags)
        })
        .collect()
}

pub struct Preset {
    pub name: &'static str,
    pub bpm: f32,
    /// kit index: 3 = 808-style, 4 = 909-style
    pub kit: u8,
    pub line: &'static str,
    pub params: &'static [(usize, f32)],
    /// (voice, 16 chars: x hit, X accent, . off)
    pub drums: &'static [(usize, &'static str)],
}

const FOUR: &str = "x...x...x...x...";
const OFFB: &str = "..x...x...x...x.";
const SIX: &str = "xxxxxxxxxxxxxxxx";

pub const PRESETS: [Preset; 12] = [
    Preset {
        name: "SQUELCH",
        bpm: 126.0,
        kit: 4,
        line: "A1 - A1 A2! - A1 C2~ D2 - A1 - E2! A1~ A2 - G1",
        params: &[(P_CUTOFF, 0.28), (P_RESO, 0.78), (P_ENVMOD, 0.8), (P_DECAY, 0.35), (P_ACCENT, 0.8), (P_WAVE, 0.0), (P_DIST, 0.15)],
        drums: &[(0, FOUR), (7, OFFB), (6, "....x.......x..."), (8, "..x...x...x...x.")],
    },
    Preset {
        name: "RUBBER",
        bpm: 122.0,
        kit: 4,
        line: "C2~ D#2 - C2 F2~ G2! - D#2 C2 - C3~ A#2 - G2! C2 -",
        params: &[(P_CUTOFF, 0.4), (P_RESO, 0.55), (P_ENVMOD, 0.55), (P_DECAY, 0.5), (P_ACCENT, 0.6), (P_WAVE, 1.0), (P_SLIDE, 0.6)],
        drums: &[(0, FOUR), (7, SIX), (6, "....x.......x..."), (8, OFFB)],
    },
    Preset {
        name: "WAP WAP",
        bpm: 130.0,
        kit: 4,
        line: "E2! E2 - E2! - E2! G2~ A2 - E2! - A2 E2! B2 - E2",
        params: &[(P_CUTOFF, 0.22), (P_RESO, 0.88), (P_ENVMOD, 0.7), (P_DECAY, 0.25), (P_ACCENT, 1.0), (P_SWEEP, 0.95), (P_ACCDECAY, 0.5), (P_OVERDRIVE, 0.25)],
        drums: &[(0, FOUR), (7, "x.x.x.x.x.x.x.x."), (6, "....x.......x..."), (8, OFFB)],
    },
    Preset {
        name: "DEEP TUNNEL",
        bpm: 118.0,
        kit: 3,
        line: "F1 = - F1 - - F2! G1~ A#1 - F1 = - C2 - D#1",
        params: &[(P_CUTOFF, 0.18), (P_RESO, 0.5), (P_ENVMOD, 0.5), (P_DECAY, 0.7), (P_ACCENT, 0.5), (P_SUB, 0.45), (P_DLYSEND, 0.3), (P_DLYFB, 0.45)],
        drums: &[(0, "x..x..x...x..x.."), (7, "x.x.x.x.x.x.x.x."), (1, "....x.......x..."), (8, "......x.......x.")],
    },
    Preset {
        name: "BLEEP TECHNO",
        bpm: 135.0,
        kit: 4,
        line: "A2 A2 A3! - A2 A2 - A3 G2 A2 A3! - A2 - C3~ D3",
        params: &[(P_CUTOFF, 0.5), (P_RESO, 0.7), (P_ENVMOD, 0.4), (P_DECAY, 0.15), (P_ACCENT, 0.7), (P_WAVE, 1.0), (P_DLYSEND, 0.2)],
        drums: &[(0, FOUR), (7, SIX), (1, "....x.......x..."), (8, OFFB)],
    },
    Preset {
        name: "ELECTRO",
        bpm: 110.0,
        kit: 3,
        line: "C2 - - C2! - C2 - D#2~ G1 - G1 - G1! - A#1 -",
        params: &[(P_CUTOFF, 0.45), (P_RESO, 0.4), (P_ENVMOD, 0.45), (P_DECAY, 0.3), (P_ACCENT, 0.5), (P_WAVE, 1.0), (P_DIST, 0.2)],
        drums: &[(0, "x.....x..x...x.."), (1, "....x.......x..."), (6, "....x.......x..."), (7, "x.x.x.x.x.x.x.x."), (13, "..x...x...x...x.")],
    },
    // The second half of the library: grooves of the two machines' own families, written for this app (nothing here
    // is taken from a recording or a published pattern book).
    Preset {
        name: "BOOM BAP",
        bpm: 92.0,
        kit: 3,
        line: "C2! - - C2 - D#2~ - G1 C2! - - C2 A#1~ - G1 -",
        params: &[(P_CUTOFF, 0.35), (P_RESO, 0.3), (P_ENVMOD, 0.4), (P_DECAY, 0.4), (P_ACCENT, 0.6), (P_WAVE, 1.0), (P_SUB, 0.4)],
        drums: &[(0, "x..x.....x.x...."), (1, "....x.......x..."), (7, "x.x.x.x.x.x.x.x.")],
    },
    Preset {
        name: "FLOOR FILLER",
        bpm: 124.0,
        kit: 4,
        line: "G1 G1! - G1 - G2~ G1 - G1! - G1 A#1~ - G1 C2 -",
        params: &[(P_CUTOFF, 0.3), (P_RESO, 0.6), (P_ENVMOD, 0.6), (P_DECAY, 0.3), (P_ACCENT, 0.7), (P_WAVE, 0.0)],
        drums: &[(0, FOUR), (7, "x.x.x.x.x.x.x.x."), (6, "....x.......x..."), (8, OFFB)],
    },
    Preset {
        name: "FUNKTRON",
        bpm: 108.0,
        kit: 3,
        line: "E2 - E2! - - G2~ E2 A2! - E2 - D2~ - E2 B1 -",
        params: &[(P_CUTOFF, 0.42), (P_RESO, 0.5), (P_ENVMOD, 0.5), (P_DECAY, 0.3), (P_ACCENT, 0.65), (P_WAVE, 1.0), (P_DIST, 0.1)],
        drums: &[(0, "x..x..x...x.x..."), (1, "....x.......x..x"), (7, SIX), (13, "x.x.x.x.x.x.x.x.")],
    },
    Preset {
        name: "DRIVER",
        bpm: 140.0,
        kit: 4,
        line: "D2! D2 D2 - D2! D2~ F2 - D2! D2 - D2 A2~ - C3! -",
        params: &[(P_CUTOFF, 0.45), (P_RESO, 0.65), (P_ENVMOD, 0.5), (P_DECAY, 0.2), (P_ACCENT, 0.8), (P_WAVE, 0.0), (P_OVERDRIVE, 0.2)],
        drums: &[(0, FOUR), (7, SIX), (6, "....x.......x..."), (9, "...............x")],
    },
    Preset {
        name: "BROKEN BEAT",
        bpm: 98.0,
        kit: 3,
        line: "A1! - - A1 - - C2~ D2 - A1 - - A1! E2~ - A1",
        params: &[(P_CUTOFF, 0.38), (P_RESO, 0.45), (P_ENVMOD, 0.45), (P_DECAY, 0.35), (P_ACCENT, 0.6), (P_WAVE, 0.0), (P_SLIDE, 0.4)],
        drums: &[(0, "x.....x...x....."), (1, "....x..x.x..x..."), (7, "x.x.x.x.x.x.x.x.")],
    },
    Preset {
        name: "SLOW BURN",
        bpm: 100.0,
        kit: 4,
        line: "F1! - - F1 - F2~ - F1 - - C2! - F1~ G1 - F1",
        params: &[(P_CUTOFF, 0.25), (P_RESO, 0.55), (P_ENVMOD, 0.55), (P_DECAY, 0.55), (P_ACCENT, 0.6), (P_WAVE, 0.0), (P_DLYSEND, 0.25), (P_DLYFB, 0.4)],
        drums: &[(0, "x.....x.x......."), (1, "....x.......x..."), (7, "..x...x...x...x."), (8, "..............x.")],
    },
];

/// Writes bass line `line` into pattern `pat` of `sh`'s bass line.
pub fn write_line(b: &BassShared, pat: usize, line: &[u16]) {
    for s in 0..BASS_STEPS {
        b.set_step(pat, s, line.get(s).copied().unwrap_or(0));
    }
    b.set_plen(pat, 16);
}

/// The pattern generator: a random acid line in a scale. `seed` makes it repeatable.
pub fn randomise(b: &BassShared, pat: usize, seed: u32, scale: usize, density: f32) {
    const SCALES: [&[u16]; 4] = [&[0, 3, 5, 7, 10], &[0, 1, 3, 5, 7, 8, 10], &[0, 2, 3, 5, 7, 8, 10], &[0, 3, 7, 10, 12, 15]];
    let sc = SCALES[scale % SCALES.len()];
    let mut r = Rng::new(seed ^ 0x9E37_79B9);
    let mut f = || (r.next_u32() >> 8) as f32 / 16_777_216.0;
    let root = (f() * 4.0) as u16 + 7; // E..G
    let len = b.plen(pat);
    let mut prev_on = false;
    for s in 0..BASS_STEPS {
        if s >= len {
            b.set_step(pat, s, 0);
            continue;
        }
        let on = if s == 0 { f() < 0.9 } else { f() < density };
        if !on {
            // an occasional tie keeps a note ringing across a gap
            let tie = prev_on && f() < 0.12;
            b.set_step(pat, s, if tie { S_TIE } else { 0 });
            prev_on = tie;
            continue;
        }
        let deg = sc[(f() * sc.len() as f32) as usize % sc.len()];
        let deg = if f() < 0.4 { sc[0] } else { deg };
        let n = (root + deg) % 12;
        let up = f();
        let oct = if up < 0.18 { 2 } else if up < 0.3 { 0 } else { 1 };
        let mut fl = S_ON;
        if f() < 0.28 {
            fl |= S_ACC;
        }
        if f() < 0.2 {
            fl |= S_SLIDE;
        }
        b.set_step(pat, s, make_step(n, oct, fl));
        prev_on = true;
    }
}

/// Transposes the whole line by `d` semitones, wrapping the octave (the line stays inside three octaves).
pub fn transpose_line(b: &BassShared, pat: usize, d: i32) {
    for s in 0..BASS_STEPS {
        let st = b.step(pat, s);
        if st & S_ON == 0 {
            continue;
        }
        let m = step_midi(st) + d;
        let m = m.clamp(BASE_NOTE - 12, BASE_NOTE + 23);
        let rel = m - (BASE_NOTE - 12);
        b.set_step(pat, s, make_step((rel % 12) as u16, (rel / 12) as u16, st & !0x3F & !0x0F));
    }
}

/// Rotates the line by `d` steps (positive = later).
pub fn rotate_line(b: &BassShared, pat: usize, d: i32) {
    let len = b.plen(pat) as i32;
    let old: Vec<u16> = (0..len as usize).map(|s| b.step(pat, s)).collect();
    for s in 0..len {
        b.set_step(pat, ((s + d).rem_euclid(len)) as usize, old[s as usize]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;

    fn params(f: impl FnOnce(&mut [f32; NP])) -> AcidP {
        let mut a = DEFAULTS;
        f(&mut a);
        let b = BassShared::new(1);
        for (i, x) in a.iter().enumerate() {
            b.set_param(i, *x);
        }
        AcidP::read(&b, &[0.0; 7])
    }
    /// Plays (midi, accent, legato, samples long) notes with a 60% gate; returns the audio.
    fn play(p: &AcidP, notes: &[(f32, bool, bool, usize)]) -> Vec<f32> {
        let mut v = AcidVoice::new();
        let mut out = Vec::new();
        for (m, acc, leg, n) in notes {
            v.note_on(*m, *acc, *leg, p);
            let gate = (*n as f32 * GATE_FRAC) as usize;
            for i in 0..*n {
                if i == gate {
                    v.gate_off();
                }
                out.push(v.tick(p, SR));
            }
        }
        out
    }
    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|s| s * s).sum::<f32>() / x.len().max(1) as f32).sqrt()
    }
    fn peak(x: &[f32]) -> f32 {
        x.iter().fold(0.0f32, |a, s| a.max(s.abs()))
    }
    /// Level of one frequency (Goertzel), normalised.
    fn at(x: &[f32], hz: f32) -> f32 {
        let w = 2.0 * PI * hz / SR;
        let (mut s1, mut s2) = (0.0f32, 0.0f32);
        for v in x {
            let s = v + 2.0 * w.cos() * s1 - s2;
            s2 = s1;
            s1 = s;
        }
        ((s1 * s1 + s2 * s2 - 2.0 * w.cos() * s1 * s2).max(0.0)).sqrt() / x.len() as f32
    }
    fn hf_ratio(x: &[f32]) -> f32 {
        let d: Vec<f32> = x.windows(2).map(|w| w[1] - w[0]).collect();
        rms(&d) / rms(x).max(1e-9)
    }

    #[test]
    fn every_extreme_setting_stays_finite_bounded_and_free_of_denormals() {
        for k in 0..400u32 {
            let mut r = Rng::new(k * 7919 + 1);
            let p = params(|a| {
                for x in a.iter_mut() {
                    *x = if r.next_u32() % 3 == 0 { (r.next_u32() % 2) as f32 } else { r.next_u32() as f32 / u32::MAX as f32 };
                }
                a[P_RESO] = 1.0;
            });
            let x = play(&p, &[(33.0, true, false, 6000), (45.0, false, true, 6000), (57.0, true, false, 6000), (30.0, true, true, 6000)]);
            assert!(x.iter().all(|s| s.is_finite()), "NaN at set {k}");
            assert!(peak(&x) < 6.0, "set {k} peaks at {}", peak(&x));
            assert!(x.iter().all(|s| *s == 0.0 || s.abs() > 1e-30), "denormal at set {k}");
        }
    }

    #[test]
    fn full_resonance_rings_but_stays_bounded() {
        let p = params(|a| {
            a[P_RESO] = 1.0;
            a[P_ENVMOD] = 0.0;
            a[P_CUTOFF] = 0.5;
            a[P_VCADECAY] = 1.0;
        });
        let mut v = AcidVoice::new();
        v.note_on(36.0, false, false, &p);
        let x: Vec<f32> = (0..96_000).map(|_| v.tick(&p, SR)).collect();
        let tail = &x[48_000..];
        assert!(rms(tail) > 0.01, "a filter at full resonance rings: {}", rms(tail));
        assert!(peak(&x) < 3.0, "but it is bounded: {}", peak(&x));
        // the ring sits near the cutoff (60 Hz * 2^(7.2*0.5) = 725 Hz): the strongest component is there
        let mut best = (0.0f32, 0.0f32);
        let mut hz = 150.0;
        while hz < 3000.0 {
            let l = at(tail, hz);
            if l > best.0 {
                best = (l, hz);
            }
            hz += 5.0;
        }
        assert!(best.1 > 480.0 && best.1 < 1100.0, "ring at {} Hz", best.1);
    }

    #[test]
    fn the_filter_opens_with_cutoff_and_closes_with_decay() {
        let dull = play(&params(|a| { a[P_CUTOFF] = 0.1; a[P_ENVMOD] = 0.0; a[P_RESO] = 0.2; }), &[(36.0, false, false, 12_000)]);
        let bright = play(&params(|a| { a[P_CUTOFF] = 0.8; a[P_ENVMOD] = 0.0; a[P_RESO] = 0.2; }), &[(36.0, false, false, 12_000)]);
        assert!(hf_ratio(&bright) > 3.0 * hf_ratio(&dull), "{} vs {}", hf_ratio(&bright), hf_ratio(&dull));
        // the envelope sweeps: bright at the start of a note, darker at its end
        let sweep = play(&params(|a| { a[P_CUTOFF] = 0.15; a[P_ENVMOD] = 0.9; a[P_DECAY] = 0.1; a[P_RESO] = 0.3; a[P_VCADECAY] = 1.0; }), &[(36.0, false, false, 40_000)]);
        let (a, b) = (hf_ratio(&sweep[500..4000]), hf_ratio(&sweep[28_000..38_000]));
        assert!(a > 1.5 * b, "env mod sweeps the cutoff down: {a} {b}");
        // more env mod = a brighter start
        let low = play(&params(|a| { a[P_CUTOFF] = 0.15; a[P_ENVMOD] = 0.1; }), &[(36.0, false, false, 12_000)]);
        let high = play(&params(|a| { a[P_CUTOFF] = 0.15; a[P_ENVMOD] = 0.9; }), &[(36.0, false, false, 12_000)]);
        assert!(hf_ratio(&high[200..3000]) > hf_ratio(&low[200..3000]));
    }

    #[test]
    fn saw_has_all_harmonics_square_only_the_odd_ones() {
        let open = |sq: f32| params(move |a| { a[P_CUTOFF] = 0.95; a[P_ENVMOD] = 0.0; a[P_RESO] = 0.0; a[P_WAVE] = sq; a[P_VCADECAY] = 1.0; });
        let f0 = 440.0 * ((45.0f32 - 69.0) / 12.0).exp2();
        let mut ratios = [0.0f32; 2];
        for (k, sq) in [0.0f32, 1.0].iter().enumerate() {
            let x = play(&open(*sq), &[(45.0, false, false, 30_000)]);
            let x = &x[4000..24_000];
            ratios[k] = at(x, 2.0 * f0) / at(x, f0).max(1e-9);
        }
        assert!(ratios[0] > 0.35, "saw second harmonic {}", ratios[0]);
        assert!(ratios[1] < 0.1, "square second harmonic {}", ratios[1]);
    }

    #[test]
    fn accent_is_louder_and_sweeps_up_with_each_accent() {
        let base = params(|a| { a[P_ACCENT] = 0.9; a[P_RESO] = 0.7; a[P_CUTOFF] = 0.2; a[P_ENVMOD] = 0.5; a[P_SWEEP] = 0.5; });
        let n = 7000;
        let plain = play(&base, &[(36.0, false, false, n)]);
        let acc = play(&base, &[(36.0, true, false, n)]);
        assert!(peak(&acc) > 1.15 * peak(&plain), "{} vs {}", peak(&acc), peak(&plain));
        // the sweep capacitor charges: the third accent in a row is brighter than the first
        let seq = play(&base, &[(36.0, true, false, n), (36.0, true, false, n), (36.0, true, false, n)]);
        let (a, c) = (hf_ratio(&seq[200..3000]), hf_ratio(&seq[2 * n + 200..2 * n + 3000]));
        assert!(c > 1.1 * a, "accent sweep builds: {a} -> {c}");
        // and it drains when the accents stop
        let gap = play(&base, &[(36.0, true, false, n), (36.0, false, false, 96_000), (36.0, true, false, n)]);
        let after = hf_ratio(&gap[n + 96_000 + 200..n + 96_000 + 3000]);
        assert!(after < c, "the sweep has drained: {after} vs {c}");
    }

    #[test]
    fn slide_glides_the_pitch_and_keeps_the_envelope_running() {
        let p = params(|a| { a[P_SLIDE] = 0.5; });
        let mut v = AcidVoice::new();
        v.note_on(36.0, false, false, &p);
        for _ in 0..4000 {
            v.tick(&p, SR);
        }
        let env_before = v.fenv;
        v.note_on(48.0, false, true, &p);
        assert!((v.fenv - env_before).abs() < 1e-6, "a slid note does not retrigger the filter envelope");
        for _ in 0..(0.03 * SR) as usize {
            v.tick(&p, SR);
        }
        assert!(v.pitch() > 36.5 && v.pitch() < 47.5, "mid-glide {}", v.pitch());
        for _ in 0..(0.5 * SR) as usize {
            v.tick(&p, SR);
        }
        assert!((v.pitch() - 48.0).abs() < 0.05, "arrived: {}", v.pitch());
        // without legato it jumps and retriggers
        v.note_on(40.0, false, false, &p);
        assert!((v.pitch() - 40.0).abs() < 1e-4 && v.fenv > 0.99);
    }

    #[test]
    fn the_sequencer_overlaps_slid_notes_and_ties_hold_the_gate() {
        let p = params(|_| {});
        let mut run = AcidRun::new();
        let len = 6000.0;
        let line = parse_line("A1~ C2 - D2 = E2");
        assert_eq!(line.len(), 6);
        // step 0 slides into step 1: the gate must still be open when step 1 arrives
        run.on_step(line[0], line[1], 0, len, &p, false);
        for _ in 0..len as usize {
            run.countdown();
            run.voice.tick(&p, SR);
        }
        assert!(run.voice.gate_open(), "the gate stays up through a slide");
        let before = run.voice.fenv;
        run.on_step(line[1], line[2], 0, len, &p, false);
        assert!(run.voice.fenv <= before + 1e-6, "no retrigger into a slid note");
        // step 1 (no slide): its gate ends at 60% of the step
        for _ in 0..(len * 0.7) as usize {
            run.countdown();
            run.voice.tick(&p, SR);
        }
        assert!(!run.voice.gate_open());
        // a note followed by a tie holds across both steps
        run.on_step(line[3], line[4], 0, len, &p, false);
        for _ in 0..len as usize {
            run.countdown();
        }
        assert!(run.voice.gate_open(), "the gate is held into the tie step");
        run.on_step(line[4], line[5], 0, len, &p, false);
        for _ in 0..(len * 0.7) as usize {
            run.countdown();
        }
        assert!(!run.voice.gate_open());
    }

    #[test]
    fn notation_and_presets_parse() {
        let l = parse_line("A1 - C#3! D2~ =");
        assert_eq!(l[0], make_step(9, 0, S_ON));
        assert_eq!(l[1], 0);
        assert_eq!(l[2], make_step(1, 2, S_ON | S_ACC));
        assert_eq!(l[3], make_step(2, 1, S_ON | S_SLIDE));
        assert_eq!(l[4], S_TIE);
        assert_eq!(step_midi(make_step(9, 0, S_ON)), 33);
        for p in PRESETS.iter() {
            let l = parse_line(p.line);
            assert_eq!(l.len(), 16, "{}", p.name);
            assert!(l.iter().filter(|s| **s & S_ON != 0).count() >= 7, "{}", p.name);
            assert!(l.iter().any(|s| *s & S_ACC != 0) && l.iter().any(|s| *s & S_SLIDE != 0), "{} has accents and slides", p.name);
        }
    }

    #[test]
    fn the_generator_makes_playable_repeatable_lines() {
        let b = BassShared::new(2);
        randomise(&b, 0, 1234, 0, 0.62);
        let first: Vec<u16> = (0..16).map(|s| b.step(0, s)).collect();
        randomise(&b, 1, 1234, 0, 0.62);
        let again: Vec<u16> = (0..16).map(|s| b.step(1, s)).collect();
        assert_eq!(first, again, "same seed, same line");
        assert!(first.iter().filter(|s| **s & S_ON != 0).count() >= 5);
        randomise(&b, 1, 99, 1, 0.62);
        assert_ne!((0..16).map(|s| b.step(1, s)).collect::<Vec<_>>(), first);
        transpose_line(&b, 0, 12);
        rotate_line(&b, 0, 3);
    }

    #[test]
    fn the_delay_is_stable_at_full_feedback() {
        let p = params(|a| { a[P_DLYFB] = 1.0; a[P_DLYSEND] = 1.0; a[P_DLYTIME] = 1.0; });
        let mut d = PingPong::new();
        let mut m = 0.0f32;
        for i in 0..400_000 {
            let (l, r) = d.run(if i < 100 { 0.9 } else { 0.0 }, &p, 120.0, SR);
            assert!(l.is_finite() && r.is_finite());
            m = m.max(l.abs()).max(r.abs());
        }
        assert!(m < 1.5, "{m}");
    }
}

#[cfg(test)]
mod limit_tests {
    #[test]
    fn the_master_limiter_is_transparent_below_the_knee_and_never_exceeds_one() {
        for x in [-0.8f32, -0.3, 0.0, 0.5, 0.8] { assert_eq!(super::limit(x), x); }
        let mut last = 0.8;
        for k in 0..200 {
            let y = super::limit(0.8 + k as f32 * 0.1);
            assert!(y >= last && y <= 1.0, "monotonic and bounded: {y}");
            last = y;
        }
        assert!(super::limit(-9.0) >= -1.0 && super::limit(-9.0) < -0.99);
    }
}
