//! Encore's own lane voices: a synthesised drum kit of eight hits, and one subtractive synth in four timbres (bass,
//! keys, lead, pad). They are deliberately plain: a lane can play any installed instrument instead ("Plays"); these
//! are what makes the app work alone.
//!
//! The synth: two band-limited saws (polyBLEP) a few cents apart, a band-limited square, a sine an octave down, a
//! two-pole state-variable low-pass (the TPT form shared with other apps) with a decaying envelope on its cutoff, and
//! an attack / decay / sustain / release amplitude envelope. A note that starts again continues the oscillators'
//! phases and its envelope from where it is, so a retrigger (the loop coming round) cannot click.
//!
//! The kit: every hit is synthesised (sines with a falling pitch, filtered noise). A hit that is struck again while it
//! rings hands its last sample to a 2 ms decaying offset, so the restart is continuous.

use crate::apps::voice_kit::{Coef, Hiss, Tpt};
use std::f32::consts::TAU;

pub fn hz(note: f32) -> f32 {
    440.0 * 2f32.powf((note - 69.0) / 12.0)
}

/// The polyBLEP residual for a step at phase 0 (Valimaki and Huovilainen's two-sample polynomial).
#[inline]
fn blep(t: f32, dt: f32) -> f32 {
    if dt <= 0.0 {
        0.0
    } else if t < dt {
        let x = t / dt;
        2.0 * x - x * x - 1.0
    } else if t > 1.0 - dt {
        let x = (t - 1.0) / dt;
        x * x + 2.0 * x + 1.0
    } else {
        0.0
    }
}

#[derive(Clone, Copy)]
pub struct Timbre {
    pub voices: usize,
    pub saw: f32,
    pub square: f32,
    pub sub: f32,
    /// Cents between the two saws.
    pub detune: f32,
    pub attack: f32,
    pub decay: f32,
    pub sustain: f32,
    pub release: f32,
    pub cutoff: f32,
    /// Octaves the cutoff envelope opens the filter at a note's start.
    pub env_oct: f32,
    pub q: f32,
    pub glide: f32,
    /// Vibrato depth in cents (5.5 Hz).
    pub vibrato: f32,
    pub gain: f32,
}

/// BASS, KEYS, LEAD, PAD.
pub const TIMBRES: [Timbre; 4] = [
    Timbre { voices: 1, saw: 0.8, square: 0.0, sub: 0.7, detune: 6.0, attack: 0.003, decay: 0.25, sustain: 0.6, release: 0.09, cutoff: 380.0, env_oct: 2.2, q: 1.4, glide: 0.03, vibrato: 0.0, gain: 0.9 },
    Timbre { voices: 6, saw: 0.6, square: 0.3, sub: 0.0, detune: 9.0, attack: 0.004, decay: 0.7, sustain: 0.25, release: 0.25, cutoff: 900.0, env_oct: 2.5, q: 0.9, glide: 0.0, vibrato: 0.0, gain: 0.45 },
    Timbre { voices: 4, saw: 0.5, square: 0.5, sub: 0.2, detune: 12.0, attack: 0.006, decay: 0.3, sustain: 0.7, release: 0.15, cutoff: 1400.0, env_oct: 1.8, q: 1.6, glide: 0.02, vibrato: 8.0, gain: 0.5 },
    Timbre { voices: 6, saw: 0.8, square: 0.0, sub: 0.15, detune: 16.0, attack: 0.18, decay: 1.2, sustain: 0.8, release: 0.8, cutoff: 700.0, env_oct: 1.0, q: 0.8, glide: 0.0, vibrato: 4.0, gain: 0.4 },
];

pub const MAX_VOICES: usize = 6;

#[derive(Clone, Copy, Default)]
struct V {
    note: u8,
    /// 0 idle, 1 attack, 2 decay and sustain, 4 release.
    stage: u8,
    env: f32,
    fenv: f32,
    freq: f32,
    target: f32,
    ph: [f32; 3],
    vel: f32,
    age: u32,
    svf: Tpt,
}

pub struct Poly {
    sr: f32,
    v: [V; MAX_VOICES],
    /// How many holders each note has (a loop note and a live key can hold the same note).
    holds: [u8; 128],
    pub timbre: usize,
    /// Pitch bend in semitones.
    pub bend: f32,
    /// GLIDE mode: with this above 0 (seconds), a note that starts while another sounds takes that voice over and
    /// slides to the new pitch without starting the envelope again.
    pub legato: f32,
    lfo: f32,
    clock: u32,
}

impl Poly {
    pub fn new(sr: f32) -> Poly {
        Poly { sr, v: [V::default(); MAX_VOICES], holds: [0; 128], timbre: 0, bend: 0.0, legato: 0.0, lfo: 0.0, clock: 0 }
    }
    pub fn set_rate(&mut self, sr: f32) {
        self.sr = sr;
    }
    pub fn idle(&self) -> bool {
        self.v.iter().all(|v| v.stage == 0)
    }
    pub fn sounding(&self) -> usize {
        self.v.iter().filter(|v| v.stage != 0).count()
    }

    pub fn note_on(&mut self, note: u8, vel: u8) {
        let t = TIMBRES[self.timbre.min(3)];
        let n = note.min(127);
        self.holds[n as usize] = self.holds[n as usize].saturating_add(1);
        let voices = t.voices.clamp(1, MAX_VOICES);
        self.clock = self.clock.wrapping_add(1);
        if self.legato > 0.0 {
            if let Some(i) = (0..voices).filter(|i| matches!(self.v[*i].stage, 1 | 2)).max_by_key(|i| self.v[*i].age) {
                let v = &mut self.v[i];
                v.note = n;
                v.target = hz(n as f32);
                v.age = self.clock;
                return;
            }
        }
        let i = (0..voices)
            .find(|i| self.v[*i].stage != 0 && self.v[*i].note == n)
            .or_else(|| (0..voices).find(|i| self.v[*i].stage == 0))
            .unwrap_or_else(|| (0..voices).min_by_key(|i| self.v[*i].age).unwrap_or(0));
        let v = &mut self.v[i];
        let was_idle = v.stage == 0;
        v.note = n;
        v.target = hz(n as f32);
        if was_idle || (t.glide <= 0.0 && self.legato <= 0.0) {
            v.freq = v.target;
        }
        if was_idle {
            v.svf.clear();
            v.env = 0.0;
        }
        v.stage = 1;
        v.fenv = 1.0;
        v.vel = 0.35 + 0.65 * (vel.clamp(1, 127) as f32 / 127.0);
        v.age = self.clock;
    }

    pub fn note_off(&mut self, note: u8) {
        let n = note.min(127);
        self.holds[n as usize] = self.holds[n as usize].saturating_sub(1);
        if self.holds[n as usize] > 0 {
            return;
        }
        for v in self.v.iter_mut() {
            if v.stage != 0 && v.note == n {
                v.stage = 4;
            }
        }
    }

    /// Lets every note go (they fade with their release).
    pub fn all_off(&mut self) {
        self.holds = [0; 128];
        for v in self.v.iter_mut() {
            if v.stage != 0 {
                v.stage = 4;
            }
        }
    }

    /// Adds the synth's output to `out`.
    pub fn render(&mut self, out: &mut [f32]) {
        if self.idle() {
            return;
        }
        let t = TIMBRES[self.timbre.min(3)];
        let sr = self.sr.max(1000.0);
        self.lfo = (self.lfo + TAU * 5.5 * out.len() as f32 / sr) % TAU;
        let ratio = 2f32.powf((self.bend + t.vibrato * 0.01 * self.lfo.sin()) / 12.0);
        let det = 2f32.powf(t.detune / 1200.0);
        let arate = 1.0 / (t.attack.max(0.0005) * sr);
        let dcoef = 1.0 - (-1.0 / (t.decay.max(0.001) * sr)).exp();
        let rcoef = (-1.0 / (t.release.max(0.001) * sr)).exp();
        let fcoef = (-1.0 / (t.decay.max(0.001) * 0.6 * sr)).exp();
        let slide = if self.legato > 0.0 { self.legato } else { t.glide };
        let glide = if slide > 0.0 { 1.0 - (-1.0 / (slide * sr)).exp() } else { 1.0 };
        for v in self.v.iter_mut() {
            if v.stage == 0 {
                continue;
            }
            let track = 2f32.powf((v.note as f32 - 60.0) / 24.0);
            let cutoff = (t.cutoff * track * 2f32.powf(t.env_oct * v.fenv * v.vel)).clamp(40.0, sr * 0.45);
            let coef = Coef::new(cutoff, t.q, sr);
            for o in out.iter_mut() {
                v.freq += (v.target - v.freq) * glide;
                let dt1 = (v.freq * ratio / sr).min(0.45);
                let dt2 = (dt1 * det).min(0.45);
                let saw1 = 2.0 * v.ph[0] - 1.0 - blep(v.ph[0], dt1);
                let saw2 = 2.0 * v.ph[1] - 1.0 - blep(v.ph[1], dt2);
                let half = (v.ph[0] + 0.5) % 1.0;
                let sq = if v.ph[0] < 0.5 { 1.0 } else { -1.0 } + blep(v.ph[0], dt1) - blep(half, dt1);
                let sub = (TAU * v.ph[2]).sin();
                let x = t.saw * (saw1 + saw2) * 0.5 + t.square * sq + t.sub * sub;
                v.ph[0] = (v.ph[0] + dt1) % 1.0;
                v.ph[1] = (v.ph[1] + dt2) % 1.0;
                v.ph[2] = (v.ph[2] + dt1 * 0.5) % 1.0;
                match v.stage {
                    1 => {
                        v.env += arate;
                        if v.env >= 1.0 {
                            v.env = 1.0;
                            v.stage = 2;
                        }
                    }
                    2 => v.env += (t.sustain - v.env) * dcoef,
                    _ => {
                        v.env *= rcoef;
                        if v.env < 1e-4 {
                            v.env = 0.0;
                            v.stage = 0;
                        }
                    }
                }
                v.fenv *= fcoef;
                *o += v.svf.run(x, &coef).0 * v.env * v.vel * t.gain;
                if v.stage == 0 {
                    break;
                }
            }
        }
    }

    /// Everything stops at once (PANIC).
    pub fn kill(&mut self) {
        self.holds = [0; 128];
        for v in self.v.iter_mut() {
            *v = V::default();
        }
    }
}

pub const HITS: usize = 8;
/// How long each hit can ring, in seconds; after that it is switched off.
const HIT_SECS: [f32; HITS] = [1.2, 0.8, 0.3, 1.2, 0.8, 1.0, 0.15, 3.0];

pub struct Kit {
    sr: f32,
    /// Seconds since each hit was struck (negative: not ringing).
    t: [f32; HITS],
    vel: [f32; HITS],
    ph: [[f32; 3]; HITS],
    last: [f32; HITS],
    lp: [f32; HITS],
    clap: Tpt,
    /// The decaying offset that makes a restruck hit continuous.
    dc: f32,
    noise: Hiss,
}

impl Kit {
    pub fn new(sr: f32) -> Kit {
        Kit { sr, t: [-1.0; HITS], vel: [0.0; HITS], ph: [[0.0; 3]; HITS], last: [0.0; HITS], lp: [0.0; HITS], clap: Tpt::default(), dc: 0.0, noise: Hiss::new(0x51ED_270B) }
    }
    pub fn set_rate(&mut self, sr: f32) {
        self.sr = sr;
    }
    pub fn idle(&self) -> bool {
        self.t.iter().all(|t| *t < 0.0) && self.dc.abs() < 1e-5
    }

    pub fn trigger(&mut self, hit: usize, vel: u8) {
        let h = hit % HITS;
        self.dc += self.last[h];
        self.last[h] = 0.0;
        self.t[h] = 0.0;
        self.ph[h] = [0.0; 3];
        self.lp[h] = 0.0;
        self.vel[h] = 0.3 + 0.7 * (vel.clamp(1, 127) as f32 / 127.0);
        // a closed hat stops the open one, as a real hi-hat does
        if h == 2 && self.t[3] >= 0.0 {
            self.dc += self.last[3];
            self.last[3] = 0.0;
            self.t[3] = -1.0;
        }
    }

    pub fn kill(&mut self) {
        self.t = [-1.0; HITS];
        self.last = [0.0; HITS];
        self.dc = 0.0;
    }

    /// Adds the kit's output to `out`.
    pub fn render(&mut self, out: &mut [f32]) {
        if self.idle() {
            return;
        }
        let sr = self.sr.max(1000.0);
        let dt = 1.0 / sr;
        let dck = (-1.0 / (0.002 * sr)).exp();
        let a = |fc: f32| 1.0 - (-TAU * fc / sr).exp();
        let (a_snare, a_hat, a_open, a_rim, a_crash) = (a(1800.0), a(7000.0), a(6500.0), a(3000.0), a(4500.0));
        let clap_coef = Coef::new(1300.0, 1.2, sr);
        for o in out.iter_mut() {
            let nz = self.noise.next();
            let mut sum = 0.0;
            for h in 0..HITS {
                let t = self.t[h];
                if t < 0.0 {
                    continue;
                }
                let ph = &mut self.ph[h];
                let hp = |lp: &mut f32, a: f32| {
                    *lp += a * (nz - *lp);
                    nz - *lp
                };
                let s = match h {
                    0 => {
                        ph[0] = (ph[0] + (47.0 + 120.0 * (-t / 0.03).exp()) * dt) % 1.0;
                        (TAU * ph[0]).sin() * (-t / 0.26).exp() + nz * 0.2 * (-t / 0.002).exp()
                    }
                    1 => {
                        ph[0] = (ph[0] + 190.0 * dt) % 1.0;
                        ph[1] = (ph[1] + 340.0 * dt) % 1.0;
                        ((TAU * ph[0]).sin() + 0.6 * (TAU * ph[1]).sin()) * 0.5 * (-t / 0.08).exp() + hp(&mut self.lp[h], a_snare) * 0.75 * (-t / 0.13).exp()
                    }
                    2 => hp(&mut self.lp[h], a_hat) * 0.5 * (-t / 0.03).exp(),
                    3 => hp(&mut self.lp[h], a_open) * 0.45 * (-t / 0.22).exp(),
                    4 => {
                        let env = if t < 0.03 { (-(t % 0.01) / 0.004).exp() } else { (-(t - 0.03) / 0.11).exp() };
                        self.clap.run(nz, &clap_coef).1 * 1.2 * env
                    }
                    5 => {
                        ph[0] = (ph[0] + (105.0 + 70.0 * (-t / 0.06).exp()) * dt) % 1.0;
                        (TAU * ph[0]).sin() * 0.8 * (-t / 0.2).exp()
                    }
                    6 => {
                        ph[0] = (ph[0] + 1750.0 * dt) % 1.0;
                        ph[1] = (ph[1] + 470.0 * dt) % 1.0;
                        ((TAU * ph[0]).sin() + (TAU * ph[1]).sin()) * 0.5 * (-t / 0.012).exp() + hp(&mut self.lp[h], a_rim) * 0.3 * (-t / 0.006).exp()
                    }
                    _ => {
                        ph[0] = (ph[0] + 3117.0 * dt) % 1.0;
                        ph[1] = (ph[1] + 4331.0 * dt) % 1.0;
                        ph[2] = (ph[2] + 5953.0 * dt) % 1.0;
                        hp(&mut self.lp[h], a_crash) * 0.4 * (-t / 0.7).exp() + ((TAU * ph[0]).sin() + (TAU * ph[1]).sin() + (TAU * ph[2]).sin()) * 0.05 * (-t / 0.45).exp()
                    }
                };
                // 0.8 ms fade in, so noise never starts as a step
                let s = s * (t / 0.0008).min(1.0) * self.vel[h];
                self.last[h] = s;
                sum += s;
                self.t[h] = t + dt;
                if self.t[h] > HIT_SECS[h] {
                    self.t[h] = -1.0;
                    self.dc += s;
                    self.last[h] = 0.0;
                }
            }
            *o += (sum + self.dc) * 0.8;
            self.dc *= dck;
        }
        if self.dc.abs() < 1e-6 {
            self.dc = 0.0;
        }
    }
}
