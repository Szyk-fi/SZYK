//! ORRERY's sound, its clock and its link to the screen.
//!
//! The rings turn on the app's `Transport` beat: ring `r` is at position `beat * 4p/q + offset` (in steps), and every
//! time that position crosses a whole number the ring's step plays if it is a hit. Positions are f64 and checked every
//! sample, so a hit starts on the exact sample its step begins (swing delays odd steps by a number of samples). Rings at
//! the same ratio stay locked; rings of different ratios drift apart and come back exactly together at the least common
//! multiple of their turns (`model::realign_beats`). A ratio change moves the offset so the ring's position is
//! continuous (no hit is skipped or doubled).
//!
//! Twelve synthesized voices (all original, all DSP from oscillators, noise and a state-variable filter):
//!
//! | sound | how it is made |
//! |---|---|
//! | KICK | a sine that falls from three times its pitch to the key's tonic, with a short click |
//! | SNARE | a falling sine and a fifth above it, plus high-passed noise |
//! | CLAP | band-passed noise in three quick bursts and a tail |
//! | HAT | high-passed noise, short (an accent rings longer) |
//! | SHAKER | band-passed noise with a soft attack |
//! | TOM | a falling sine on a scale note |
//! | CLAVE | two stiff sines and a click |
//! | CONGA | a short pitch drop, a body and a slap of noise on a scale note |
//! | BELL | two-operator FM with an inharmonic 3.5 : 1 modulator on a scale note |
//! | BASS | a saw and a sine an octave down through two one-pole low-passes, gated by the step |
//! | MARIMBA | a sine with a fast upper partial and a soft click on a scale note |
//! | LOG DRUM | a sine that settles from a third above, with an upper partial |
//!
//! Audio thread: nothing here allocates, locks or panics. `Shared` is the lock-free link: atomics only. The patterns
//! live in `Shared` (a ring's configuration and its pattern are one atomic word each) so the screen edits them and the
//! evolve engine edits them with the same compare-and-swap, and neither can undo the other.

use super::model::*;
use crate::clock::Snap;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

const TAU: f32 = std::f32::consts::TAU;
pub const VPR: usize = 3;
pub const NV: usize = RINGS * VPR;
/// Where each ring sits in the stereo field (0 left, 1 right).
pub const PAN: [f32; RINGS] = [0.5, 0.36, 0.64, 0.24, 0.76, 0.5];
/// The loudness of each sound at full velocity, matched by `engine_tests::the_sounds_are_loudness_matched`.
pub const LEVEL: [f32; N_SOUNDS] = [0.71, 0.9, 2.1, 0.95, 1.5, 0.86, 3.3, 0.95, 1.35, 0.71, 0.86, 0.81];

pub fn midi_hz(m: f32) -> f32 {
    440.0 * ((m - 69.0) / 12.0).exp2()
}

fn pan_gains(p: f32) -> (f32, f32) {
    let a = p.clamp(0.0, 1.0) * std::f32::consts::FRAC_PI_2;
    (a.cos() * 1.2, a.sin() * 1.2)
}

fn dec(sr: f32, secs: f32) -> f32 {
    (-1.0 / (sr * secs.max(1e-4))).exp()
}

#[inline]
fn flush(x: f32) -> f32 {
    if x.abs() < 1e-18 {
        0.0
    } else {
        x
    }
}

struct Noise(u32);
impl Noise {
    #[inline]
    fn next(&mut self) -> f32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        (x as f32 / 2_147_483_648.0) - 1.0
    }
}

/// A soft clip: linear to 0.6, then a smooth knee towards 1.
#[inline]
pub fn soft(x: f32) -> f32 {
    let a = x.abs();
    if a < 0.6 {
        x
    } else {
        (0.6 + 0.4 * ((a - 0.6) / 0.4).tanh()).copysign(x)
    }
}

// ---------------------------------------------------------------------------------------------------- one voice

#[derive(Clone, Copy, Default)]
struct Voice {
    on: bool,
    age: u32,
    n: u32,
    sr: f32,
    // the tone: a sine that can fall from above its pitch, with FM and one extra partial
    ph: f32,
    f_end: f32,
    f_ex: f32,
    f_dec: f32,
    amp: f32,
    a_dec: f32,
    ph2: f32,
    f2: f32,
    amp2: f32,
    a2_dec: f32,
    ph_m: f32,
    f_m: f32,
    idx: f32,
    idx_dec: f32,
    // the noise: a state-variable filter (mode 0 low, 1 band, 2 high) with its own envelope and optional bursts
    nz: f32,
    nz_dec: f32,
    nz_peak: f32,
    nz_att: f32,
    nz_env: f32,
    low: f32,
    band: f32,
    f1: f32,
    damp: f32,
    mode: u8,
    bursts: u8,
    gap: u32,
    next_burst: u32,
    nz_last_dec: f32,
    // the bass
    bass: bool,
    saw: f32,
    saw_inc: f32,
    sub: f32,
    sub_inc: f32,
    bl1: f32,
    bl2: f32,
    bc: f32,
    benv: f32,
    hold: i32,
    b_rel: f32,
    b_att: f32,
    gl: f32,
    gr: f32,
    gain: f32,
}

impl Voice {
    fn tone(&mut self, f_end: f32, f_ex: f32, ex_secs: f32, amp: f32, secs: f32) {
        self.f_end = f_end;
        self.f_ex = f_ex;
        self.f_dec = dec(self.sr, ex_secs);
        self.amp = amp;
        self.a_dec = dec(self.sr, secs);
    }
    fn tone2(&mut self, f: f32, amp: f32, secs: f32) {
        self.f2 = f;
        self.amp2 = amp;
        self.a2_dec = dec(self.sr, secs);
    }
    fn noise(&mut self, peak: f32, secs: f32, mode: u8, fc: f32, damp: f32, att: f32) {
        self.nz = peak;
        self.nz_peak = peak;
        self.nz_dec = dec(self.sr, secs);
        self.mode = mode;
        self.damp = damp;
        self.f1 = 2.0 * (std::f32::consts::PI * fc.min(self.sr * 0.4) / self.sr).sin();
        if att > 0.0 {
            self.nz_env = 0.0;
            self.nz_att = 1.0 / (att * self.sr);
        } else {
            self.nz_env = 1.0;
            self.nz_att = 1.0;
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn start(&mut self, snd: Sound, hz: f32, vel: f32, accent: bool, pan: f32, sr: f32, age: u32, hold: u32) {
        let legato = snd == Sound::Bass && self.on && self.bass;
        let keep = (self.benv, self.bl1, self.bl2, self.saw, self.sub);
        *self = Voice::default();
        if legato {
            self.benv = keep.0;
            self.bl1 = keep.1;
            self.bl2 = keep.2;
            self.saw = keep.3;
            self.sub = keep.4;
        }
        self.on = true;
        self.age = age;
        self.sr = sr;
        let (gl, gr) = pan_gains(pan);
        self.gl = gl;
        self.gr = gr;
        self.gain = LEVEL[snd.index()];
        let v = vel;
        match snd {
            Sound::Kick => {
                self.tone(hz, hz * 3.0, 0.03, 1.0 * v, if accent { 0.36 } else { 0.30 });
                self.noise(0.45 * v, 0.004, 1, 2200.0, 0.8, 0.0);
            }
            Sound::Snare => {
                self.tone(185.0, 55.0, 0.02, 0.5 * v, 0.10);
                self.tone2(330.0, 0.3 * v, 0.07);
                self.noise(0.85 * v, 0.17, 2, 2000.0, 0.8, 0.0);
            }
            Sound::Clap => {
                self.noise(1.0 * v, 0.011, 1, 1400.0, 0.6, 0.0);
                self.bursts = 2;
                self.gap = (0.0095 * sr) as u32;
                self.next_burst = self.gap;
                self.nz_last_dec = dec(sr, 0.15);
            }
            Sound::Hat => {
                self.noise(0.7 * v, if accent { 0.09 } else { 0.04 }, 2, 7500.0, 0.9, 0.0);
            }
            Sound::Shaker => {
                self.noise(0.8 * v, if accent { 0.11 } else { 0.07 }, 1, 6200.0, 0.6, 0.009);
            }
            Sound::Tom => {
                self.tone(hz, hz * 0.8, 0.045, 0.9 * v, 0.25);
                self.noise(0.15 * v, 0.006, 1, 1800.0, 0.8, 0.0);
            }
            Sound::Clave => {
                self.tone(2350.0, 0.0, 0.01, 0.6 * v, 0.035);
                self.tone2(3470.0, 0.25 * v, 0.018);
                self.noise(0.1 * v, 0.002, 1, 4000.0, 0.8, 0.0);
            }
            Sound::Conga => {
                self.tone(hz, hz * 0.2, 0.02, 0.85 * v, 0.2);
                self.noise(0.35 * v, 0.018, 1, 1700.0, 0.7, 0.0);
            }
            Sound::Bell => {
                self.tone(hz, 0.0, 0.01, 0.45 * v, 0.9);
                self.idx = if accent { 2.8 } else { 2.1 };
                self.f_m = hz * 3.5;
                self.idx_dec = dec(sr, 0.45);
                self.tone2(hz * 2.0, 0.12 * v, 0.8);
            }
            Sound::Bass => {
                self.bass = true;
                self.saw_inc = hz / sr;
                self.sub_inc = hz * 0.5 / sr;
                let fc = if accent { 900.0 } else { 520.0 };
                self.bc = 1.0 - (-TAU * fc / sr).exp();
                self.b_att = 1.0 - (-1.0 / (0.003 * sr)).exp();
                self.b_rel = dec(sr, 0.05);
                self.hold = hold.max(64) as i32;
                self.gain *= 0.45 + 0.55 * v;
            }
            Sound::Marimba => {
                self.tone(hz, 0.0, 0.01, 0.8 * v, 0.4);
                self.tone2(hz * 4.0, 0.22 * v, 0.07);
                self.noise(0.2 * v, 0.002, 1, 3200.0, 0.8, 0.0);
            }
            Sound::Log => {
                self.tone(hz, hz * 0.3, 0.03, 0.9 * v, 0.3);
                self.tone2(hz * 2.76, 0.15 * v, 0.11);
            }
        }
    }

    #[inline]
    fn tick(&mut self, noise: f32) -> f32 {
        self.n = self.n.wrapping_add(1);
        let mut o = 0.0f32;
        if self.amp > 2e-4 {
            let f = self.f_end + self.f_ex;
            self.f_ex = flush(self.f_ex * self.f_dec);
            self.ph += f / self.sr;
            if self.ph >= 1.0 {
                self.ph -= 1.0;
            }
            let s = if self.idx > 1e-4 {
                self.ph_m += self.f_m / self.sr;
                if self.ph_m >= 1.0 {
                    self.ph_m -= 1.0;
                }
                let m = (TAU * self.ph_m).sin() * self.idx;
                self.idx *= self.idx_dec;
                (TAU * self.ph + m).sin()
            } else {
                (TAU * self.ph).sin()
            };
            o += s * self.amp;
            self.amp *= self.a_dec;
        }
        if self.amp2 > 2e-4 {
            self.ph2 += self.f2 / self.sr;
            if self.ph2 >= 1.0 {
                self.ph2 -= 1.0;
            }
            o += (TAU * self.ph2).sin() * self.amp2;
            self.amp2 *= self.a2_dec;
        }
        if self.bursts > 0 && self.n >= self.next_burst {
            self.nz = self.nz_peak;
            self.next_burst += self.gap;
            self.bursts -= 1;
            if self.bursts == 0 {
                self.nz_dec = self.nz_last_dec;
            }
        }
        if self.nz > 2e-4 {
            self.nz_env = (self.nz_env + self.nz_att).min(1.0);
            self.low = flush(self.low + self.f1 * self.band);
            let high = noise - self.low - self.damp * self.band;
            self.band = flush(self.band + self.f1 * high);
            let y = match self.mode {
                0 => self.low,
                1 => self.band,
                _ => high,
            };
            o += y * self.nz * self.nz_env;
            self.nz *= self.nz_dec;
        }
        if self.bass {
            self.saw += self.saw_inc;
            if self.saw >= 1.0 {
                self.saw -= 1.0;
            }
            self.sub += self.sub_inc;
            if self.sub >= 1.0 {
                self.sub -= 1.0;
            }
            let raw = (self.saw * 2.0 - 1.0) * 0.55 + (TAU * self.sub).sin() * 0.7;
            self.bl1 = flush(self.bl1 + self.bc * (raw - self.bl1));
            self.bl2 = flush(self.bl2 + self.bc * (self.bl1 - self.bl2));
            if self.hold > 0 {
                self.benv += (1.0 - self.benv) * self.b_att;
                self.hold -= 1;
            } else {
                self.benv = flush(self.benv * self.b_rel);
            }
            o += self.bl2 * self.benv;
        }
        let alive = self.amp > 2e-4 || self.amp2 > 2e-4 || self.nz > 2e-4 || self.bursts > 0 || (self.bass && (self.benv > 1e-4 || self.hold > 0));
        if !alive {
            self.on = false;
        }
        o * self.gain
    }
}

// ---------------------------------------------------------------------------------------------------- the engine

/// One note that sounded, for the tests (only recorded while `Engine::log_on`).
#[derive(Clone, Copy, Debug)]
pub struct Played {
    pub at: u64,
    pub ring: usize,
    pub step: usize,
    pub vel: f32,
    pub note: u8,
}

pub struct Engine {
    sr: f32,
    v: [Voice; NV],
    noise: Noise,
    age: u32,
    last: [i64; RINGS],
    off: [f64; RINGS],
    ratio: [u8; RINGS],
    spb: [f64; RINGS],
    was_on: [bool; RINGS],
    pend: [i32; RINGS],
    pend_step: [u8; RINGS],
    pend_vel: [f32; RINGS],
    step_len: [f64; RINGS],
    played: [u32; RINGS],
    want_ratio: [u8; RINGS],
    epoch: u64,
    prev_beat: f64,
    next_evolve: f64,
    evolving: bool,
    evo_n: u32,
    resync_seen: u32,
    kill_seen: u32,
    aud_seen: u32,
    g: [f32; RINGS],
    g_t: [f32; RINGS],
    norm: f32,
    gate_left: [i32; RINGS],
    gate_hit: [bool; RINGS],
    gate_level: [f32; RINGS],
    hit_n: [u32; RINGS],
    tonic: u8,
    minor: bool,
    pub peak: f32,
    pub nan_hits: u32,
    /// The last note each ring played (tuned sounds).
    pub notes: [u8; RINGS],
    pub triggered: u32,
    pub evolved: u32,
    pub log_on: bool,
    pub log: Vec<Played>,
    clock: u64,
}

/// Beats between evolve events at an evolve amount (0 to 1): eight bars at the bottom, two beats at the top.
pub fn evolve_period(amount: f32) -> f64 {
    32.0 / (1.0 + 15.0 * amount.clamp(0.0, 1.0) as f64)
}

impl Engine {
    pub fn new(sr: f32) -> Box<Engine> {
        Box::new(Engine {
            sr,
            v: [Voice::default(); NV],
            noise: Noise(0x2F6E_2B1D),
            age: 0,
            last: [0; RINGS],
            off: [0.0; RINGS],
            ratio: [RATIO_ONE as u8; RINGS],
            spb: [4.0; RINGS],
            was_on: [false; RINGS],
            pend: [0; RINGS],
            pend_step: [0; RINGS],
            pend_vel: [0.0; RINGS],
            step_len: [6000.0; RINGS],
            played: [0; RINGS],
            want_ratio: [255; RINGS],
            epoch: 0,
            prev_beat: 0.0,
            next_evolve: 0.0,
            evolving: false,
            evo_n: 0,
            resync_seen: 0,
            kill_seen: 0,
            aud_seen: 0,
            g: [0.0; RINGS],
            g_t: [0.0; RINGS],
            norm: 0.3,
            gate_left: [0; RINGS],
            gate_hit: [false; RINGS],
            gate_level: [0.0; RINGS],
            hit_n: [0; RINGS],
            tonic: 0,
            minor: false,
            peak: 0.0,
            nan_hits: 0,
            notes: [0; RINGS],
            triggered: 0,
            evolved: 0,
            log_on: false,
            log: Vec::new(),
            clock: 0,
        })
    }

    pub fn set_rate(&mut self, sr: f32) {
        self.sr = sr;
    }

    pub fn voices_on(&self) -> usize {
        self.v.iter().filter(|v| v.on).count()
    }

    pub fn kill_voices(&mut self) {
        for v in self.v.iter_mut() {
            v.on = false;
        }
    }

    /// The gate level of ring `r` as of the end of the last block (0 when closed).
    pub fn gate(&self, r: usize) -> f32 {
        if self.gate_hit[r] || self.gate_left[r] > 0 {
            self.gate_level[r]
        } else {
            0.0
        }
    }

    #[cfg(test)]
    pub fn poison(&mut self) {
        self.v[0].on = true;
        self.v[0].sr = 48_000.0;
        self.v[0].bass = true;
        self.v[0].saw_inc = f32::NAN;
        self.v[0].hold = 1_000_000;
        self.v[0].benv = 1.0;
        self.v[0].gain = 1.0;
        self.v[0].gl = 1.0;
        self.v[0].gr = 1.0;
    }

    fn rebase(&mut self, r: usize, beat: f64, to: u8) {
        let pos = beat * self.spb[r] + self.off[r];
        let spb = steps_per_beat(to as usize);
        self.off[r] = pos - beat * spb;
        self.ratio[r] = to;
        self.spb[r] = spb;
    }

    fn restart(&mut self, beat: f64) {
        for r in 0..RINGS {
            self.pend[r] = 0;
            self.want_ratio[r] = 255;
            if beat < 1e-6 {
                self.off[r] = 0.0;
                self.last[r] = -1;
                self.played[r] = 0;
            } else {
                self.last[r] = (beat * self.spb[r] + self.off[r] + 1e-9).floor() as i64;
            }
        }
        if beat < 1e-6 {
            self.evo_n = 0;
        }
        self.evolving = false;
    }

    fn begin(&mut self, sh: &Shared, snap: &Snap) {
        let kill = sh.kill.load(Relaxed);
        if kill != self.kill_seen {
            self.kill_seen = kill;
            self.kill_voices();
            self.pend = [0; RINGS];
        }
        if snap.running {
            if snap.epoch != self.epoch {
                self.epoch = snap.epoch;
                self.restart(snap.beat);
            } else if snap.beat + 1e-6 < self.prev_beat {
                for r in 0..RINGS {
                    self.last[r] = (snap.beat * self.spb[r] + self.off[r] + 1e-9).floor() as i64;
                }
            }
        }
        for r in 0..RINGS {
            let ring = sh.ring(r);
            self.g_t[r] = if ring.on { ring.mix as f32 / 100.0 } else { 0.0 };
            if ring.on && !self.was_on[r] {
                self.was_on[r] = true;
                self.ratio[r] = ring.ratio;
                self.spb[r] = steps_per_beat(ring.ratio as usize);
                self.off[r] = 0.0;
                self.last[r] = (snap.beat * self.spb[r] + 1e-9).floor() as i64;
                self.want_ratio[r] = 255;
                self.pend[r] = 0;
            } else if !ring.on && self.was_on[r] {
                self.was_on[r] = false;
                self.pend[r] = 0;
            } else if ring.on && ring.ratio != self.ratio[r] {
                self.rebase(r, snap.beat, ring.ratio);
                self.want_ratio[r] = 255;
            }
        }
        let rs = sh.resync.load(Relaxed);
        if rs != self.resync_seen {
            self.resync_seen = rs;
            for r in 0..RINGS {
                let ring = sh.ring(r);
                self.ratio[r] = ring.ratio;
                self.spb[r] = steps_per_beat(ring.ratio as usize);
                self.off[r] = 0.0;
                self.last[r] = (snap.beat * self.spb[r] + 1e-9).floor() as i64;
                self.want_ratio[r] = 255;
                self.pend[r] = 0;
            }
            self.evo_n = 0;
            self.evolving = false;
        }
        let (t, m) = key_of(sh.key.load(Relaxed).min(24) as u8);
        self.tonic = t;
        self.minor = m;
        let aq = sh.aud_seq.load(Relaxed);
        if aq != self.aud_seen {
            self.aud_seen = aq;
            let w = sh.aud_what.load(Relaxed);
            let (r, step, acc) = ((w & 15) as usize % RINGS, (w >> 4 & 15) as usize, w >> 8 & 1 == 1);
            if sh.ring(r).on {
                self.step_len[r] = self.sr as f64 * 60.0 / snap.bpm.max(1.0) as f64 / self.spb[r];
                self.fire(sh, r, step, if acc { 1.0 } else { 0.62 });
            }
        }
    }

    fn fire(&mut self, sh: &Shared, r: usize, step: usize, vel: f32) {
        let ring = sh.ring(r);
        let snd = ring.sound();
        let hz = if snd.tuned() {
            let note = note_of(snd, step, ring.degree, self.tonic, self.minor);
            self.notes[r] = note;
            midi_hz(note as f32)
        } else {
            0.0
        };
        let accent = vel > 0.9;
        let hold = (self.step_len[r] * 0.85).min(0.22 * self.sr as f64).max(0.0) as u32;
        let base = r * VPR;
        let mut slot = base;
        let mut found = false;
        let mut oldest = base;
        for k in 0..snd.poly().min(VPR) {
            if !self.v[base + k].on {
                slot = base + k;
                found = true;
                break;
            }
            if self.v[base + k].age < self.v[oldest].age {
                oldest = base + k;
            }
        }
        if !found {
            slot = oldest;
        }
        self.age = self.age.wrapping_add(1);
        let age = self.age;
        let sr = self.sr;
        self.v[slot].start(snd, hz, vel, accent, PAN[r], sr, age, hold);
        self.hit_n[r] = self.hit_n[r].wrapping_add(1);
        sh.hit_step[r].store(step as u32, Relaxed);
        sh.hit_vel[r].store(vel.to_bits(), Relaxed);
        self.gate_hit[r] = true;
        self.gate_left[r] = (0.03 * sr) as i32;
        self.gate_level[r] = vel;
        self.triggered += 1;
        if self.log_on {
            self.log.push(Played { at: self.clock, ring: r, step, vel, note: if snd.tuned() { self.notes[r] } else { 0 } });
        }
    }

    fn trigger_step(&mut self, sh: &Shared, r: usize, step: usize, swing: f32, bpm: f32) {
        let ring = sh.ring(r);
        if !ring.on || ring.mask >> step & 1 == 0 {
            return;
        }
        let anchored = ring.sound().anchors() >> step & 1 == 1;
        self.played[r] = self.played[r].wrapping_add(1);
        if ring.chance < 100 && !anchored && roll(sh.seed(), r, self.played[r]) * 100.0 >= ring.chance as f32 {
            return;
        }
        let vel = if ring.accent >> step & 1 == 1 { 1.0 } else { 0.62 };
        self.step_len[r] = self.sr as f64 * 60.0 / bpm.max(1.0) as f64 / self.spb[r];
        if step & 1 == 1 && swing > 0.0 {
            let d = (swing as f64 * 0.33 * self.step_len[r]) as i32;
            if d > 0 {
                if self.pend[r] > 0 {
                    let (ps, pv) = (self.pend_step[r] as usize, self.pend_vel[r]);
                    self.pend[r] = 0;
                    self.fire(sh, r, ps, pv);
                }
                self.pend[r] = d;
                self.pend_step[r] = step as u8;
                self.pend_vel[r] = vel;
                return;
            }
        }
        self.fire(sh, r, step, vel);
    }

    fn evolve(&mut self, sh: &Shared, amount: f32, drift: f32) {
        let mut rings = [Ring::OFF; RINGS];
        for (i, r) in rings.iter_mut().enumerate() {
            *r = sh.ring(i);
        }
        let before = rings;
        let n = 1 + (amount > 0.55) as u32 + (amount > 0.85) as u32;
        let mut d = Draw::new(sh.seed(), self.evo_n, 7);
        self.evo_n = self.evo_n.wrapping_add(1);
        let mut last = None;
        for _ in 0..n {
            if let Some(ch) = evolve_once(&mut rings, amount, drift, &mut d) {
                if ch.kind == Move::Ratio {
                    self.want_ratio[ch.ring] = rings[ch.ring].ratio;
                    rings[ch.ring].ratio = before[ch.ring].ratio;
                }
                last = Some(ch);
            }
        }
        for i in 0..RINGS {
            if rings[i].mask != before[i].mask || rings[i].accent != before[i].accent {
                // a failed swap means the screen edited the ring at the same moment: its edit wins
                let _ = sh.pat[i].compare_exchange(before[i].pat(), rings[i].pat(), Relaxed, Relaxed);
            }
        }
        if let Some(ch) = last {
            self.evolved += 1;
            sh.mut_ring.store(ch.ring as u32, Relaxed);
            sh.mut_kind.store(ch.kind as u32, Relaxed);
            sh.mut_n.fetch_add(1, Relaxed);
        }
    }

    fn advance(&mut self, sh: &Shared, beat: f64, swing: f32, amount: f32, drift: f32, bpm: f32) {
        for r in 0..RINGS {
            if self.pend[r] > 0 {
                self.pend[r] -= 1;
                if self.pend[r] == 0 {
                    let (ps, pv) = (self.pend_step[r] as usize, self.pend_vel[r]);
                    self.fire(sh, r, ps, pv);
                }
            }
            if !self.was_on[r] {
                continue;
            }
            let pos = beat * self.spb[r] + self.off[r];
            let idx = (pos + 1e-9).floor() as i64;
            if idx != self.last[r] {
                let from = if idx < self.last[r] || idx - self.last[r] > 2 { idx } else { self.last[r] + 1 };
                let mut k = from;
                while k <= idx {
                    let step = k.rem_euclid(16) as usize;
                    if step == 0 && self.want_ratio[r] != 255 {
                        let to = self.want_ratio[r];
                        self.want_ratio[r] = 255;
                        self.rebase(r, beat, to);
                        let _ = sh.cfg[r].fetch_update(Relaxed, Relaxed, |c| Some((c & !(15 << 6)) | (to as u32) << 6));
                    }
                    self.trigger_step(sh, r, step, swing, bpm);
                    k += 1;
                }
                self.last[r] = idx;
            }
        }
        if amount > 0.001 {
            if !self.evolving {
                self.evolving = true;
                self.next_evolve = beat + evolve_period(amount);
            } else if beat >= self.next_evolve {
                self.evolve(sh, amount, drift);
                self.next_evolve = beat + evolve_period(amount);
            }
        } else {
            self.evolving = false;
        }
    }

    /// Renders `l.len()` samples of the block `snap` describes (its `beat` is the first sample's).
    pub fn render(&mut self, sh: &Shared, snap: &Snap, sr: f32, l: &mut [f32], r: &mut [f32]) {
        if (sr - self.sr).abs() > 1.0 && sr > 8000.0 {
            self.sr = sr;
        }
        let n = l.len().min(r.len());
        self.begin(sh, snap);
        let amount = (sh.evolve_pct() as f32 / 100.0 + Shared::get_f(&sh.mod_evolve).clamp(0.0, 1.0) + Shared::get_f(&sh.hand).clamp(0.0, 1.0) * 0.5).clamp(0.0, 1.0);
        let swing = (sh.swing_pct() as f32 / 100.0 + Shared::get_f(&sh.mod_swing).clamp(0.0, 1.0)).clamp(0.0, 1.0);
        let drift = sh.drift() as f32 / 100.0;
        let active = self.was_on.iter().filter(|b| **b).count().max(2);
        let want = sh.volume_pct() as f32 / 100.0 * 1.6 / (active as f32).sqrt();
        let bps = snap.beats_per_sample(self.sr);
        for i in 0..n {
            self.clock += 1;
            if snap.running {
                let beat = snap.beat + i as f64 * bps;
                self.advance(sh, beat, swing, amount, drift, snap.bpm);
            } else {
                for r in 0..RINGS {
                    if self.pend[r] > 0 {
                        self.pend[r] -= 1;
                        if self.pend[r] == 0 {
                            let (ps, pv) = (self.pend_step[r] as usize, self.pend_vel[r]);
                            self.fire(sh, r, ps, pv);
                        }
                    }
                }
            }
            self.norm += (want - self.norm) * 0.001;
            let nz = self.noise.next();
            let (mut a, mut b) = (0.0f32, 0.0f32);
            for ring in 0..RINGS {
                self.g[ring] += (self.g_t[ring] - self.g[ring]) * 0.002;
                let g = self.g[ring];
                for v in self.v[ring * VPR..(ring + 1) * VPR].iter_mut() {
                    if v.on {
                        let s = v.tick(nz) * g;
                        a += s * v.gl;
                        b += s * v.gr;
                    }
                }
            }
            let (mut x, mut y) = (soft(a * self.norm).clamp(-1.0, 1.0), soft(b * self.norm).clamp(-1.0, 1.0));
            if !x.is_finite() || !y.is_finite() {
                self.nan_hits += 1;
                self.kill_voices();
                x = 0.0;
                y = 0.0;
                self.norm = 0.2;
            }
            l[i] = x;
            r[i] = y;
            self.peak = self.peak.max(x.abs()).max(y.abs());
        }
        // end of block: the gates, then the picture
        for k in 0..RINGS {
            if !self.gate_hit[k] {
                self.gate_left[k] = (self.gate_left[k] - n as i32).max(0);
            }
        }
        let end = snap.beat + n as f64 * bps;
        for k in 0..RINGS {
            let pos = end * self.spb[k] + self.off[k];
            let ph = (pos / 16.0).rem_euclid(1.0) as f32;
            sh.phase[k].store(ph.to_bits(), Relaxed);
            sh.hit_n[k].store(self.hit_n[k], Relaxed);
            sh.gate[k].store(self.gate(k).to_bits(), Relaxed);
        }
        sh.running.store(snap.running, Relaxed);
        sh.beat.store(((end / 4.0).rem_euclid(1.0) as f32).to_bits(), Relaxed);
        sh.bars.store((end / 4.0).max(0.0) as u32, Relaxed);
        sh.peak.store(self.peak.to_bits(), Relaxed);
        sh.ringing.store(self.voices_on() > 0, Relaxed);
        self.prev_beat = if snap.running { end } else { snap.beat };
        for k in 0..RINGS {
            self.gate_hit[k] = false;
        }
    }
}

// ---------------------------------------------------------------------------------------------------- the link

/// What the screen thread and the audio thread share. Everything is an atomic: no lock, no allocation.
pub struct Shared {
    /// A ring's configuration (`Ring::cfg`) and pattern (`Ring::pat`).
    pub cfg: [AtomicU32; RINGS],
    pub pat: [AtomicU32; RINGS],
    pub evolve: AtomicU32,
    /// Drift plus 100 (0 to 200).
    pub drift: AtomicU32,
    pub swing: AtomicU32,
    pub seed: AtomicU32,
    pub key: AtomicU32,
    pub volume: AtomicU32,
    /// Bumped to put every ring back on the beat grid and restart the evolve sequence (a preset or a moment loaded).
    pub resync: AtomicU32,
    /// Bumped to silence every voice now.
    pub kill: AtomicU32,
    pub aud_seq: AtomicU32,
    pub aud_what: AtomicU32,
    pub mod_evolve: AtomicU32,
    pub mod_swing: AtomicU32,
    pub hand: AtomicU32,
    // the picture
    pub phase: [AtomicU32; RINGS],
    pub hit_n: [AtomicU32; RINGS],
    pub hit_step: [AtomicU32; RINGS],
    pub hit_vel: [AtomicU32; RINGS],
    pub gate: [AtomicU32; RINGS],
    pub mut_n: AtomicU32,
    pub mut_ring: AtomicU32,
    pub mut_kind: AtomicU32,
    pub running: AtomicBool,
    pub beat: AtomicU32,
    pub bars: AtomicU32,
    pub peak: AtomicU32,
    pub ringing: AtomicBool,
}

fn arr() -> [AtomicU32; RINGS] {
    std::array::from_fn(|_| AtomicU32::new(0))
}

impl Shared {
    pub fn new() -> Shared {
        Shared {
            cfg: std::array::from_fn(|_| AtomicU32::new(Ring::OFF.cfg())),
            pat: arr(),
            evolve: AtomicU32::new(0),
            drift: AtomicU32::new(100),
            swing: AtomicU32::new(0),
            seed: AtomicU32::new(0),
            key: AtomicU32::new(1),
            volume: AtomicU32::new(DEFAULT_VOLUME as u32),
            resync: AtomicU32::new(0),
            kill: AtomicU32::new(0),
            aud_seq: AtomicU32::new(0),
            aud_what: AtomicU32::new(0),
            mod_evolve: AtomicU32::new(0),
            mod_swing: AtomicU32::new(0),
            hand: AtomicU32::new(0),
            phase: arr(),
            hit_n: arr(),
            hit_step: arr(),
            hit_vel: arr(),
            gate: arr(),
            mut_n: AtomicU32::new(0),
            mut_ring: AtomicU32::new(0),
            mut_kind: AtomicU32::new(0),
            running: AtomicBool::new(false),
            beat: AtomicU32::new(0),
            bars: AtomicU32::new(0),
            peak: AtomicU32::new(0),
            ringing: AtomicBool::new(false),
        }
    }

    pub fn set_f(a: &AtomicU32, v: f32) {
        a.store(if v.is_finite() { v } else { 0.0 }.to_bits(), Relaxed);
    }
    pub fn get_f(a: &AtomicU32) -> f32 {
        let v = f32::from_bits(a.load(Relaxed));
        if v.is_finite() {
            v
        } else {
            0.0
        }
    }

    pub fn ring(&self, i: usize) -> Ring {
        let i = i.min(RINGS - 1);
        Ring::from_bits(self.cfg[i].load(Relaxed), self.pat[i].load(Relaxed))
    }
    pub fn set_ring(&self, i: usize, r: &Ring) {
        let i = i.min(RINGS - 1);
        self.cfg[i].store(r.cfg(), Relaxed);
        self.pat[i].store(r.pat(), Relaxed);
    }
    /// Edits a ring's pattern in one atomic step (so the evolve engine's swap and this one cannot lose each other).
    pub fn edit_pat(&self, i: usize, f: impl Fn(u16, u16) -> (u16, u16)) {
        let i = i.min(RINGS - 1);
        let _ = self.pat[i].fetch_update(Relaxed, Relaxed, |p| {
            let (m, a) = f((p & 0xFFFF) as u16, (p >> 16) as u16);
            Some(((a & m) as u32) << 16 | m as u32)
        });
    }
    pub fn edit_cfg(&self, i: usize, f: impl Fn(&mut Ring)) {
        let i = i.min(RINGS - 1);
        let _ = self.cfg[i].fetch_update(Relaxed, Relaxed, |c| {
            let mut r = Ring::from_bits(c, 0);
            f(&mut r);
            Some(r.cfg())
        });
    }
    pub fn evolve_pct(&self) -> u8 {
        self.evolve.load(Relaxed).min(100) as u8
    }
    pub fn drift(&self) -> i32 {
        self.drift.load(Relaxed).min(200) as i32 - 100
    }
    pub fn swing_pct(&self) -> u8 {
        self.swing.load(Relaxed).min(100) as u8
    }
    pub fn seed(&self) -> u32 {
        self.seed.load(Relaxed).min(1023)
    }
    pub fn volume_pct(&self) -> u8 {
        self.volume.load(Relaxed).min(100) as u8
    }

    /// The music as it is now (tempo and the transport mode are the transport's, so they are passed in).
    pub fn state(&self, bpm: u32, follow: bool) -> Orrery {
        let mut o = Orrery::default();
        for i in 0..RINGS {
            o.rings[i] = self.ring(i);
        }
        o.bpm = bpm;
        o.evolve = self.evolve_pct();
        o.drift = self.drift() as i8;
        o.swing = self.swing_pct();
        o.seed = self.seed() as u16;
        o.key = self.key.load(Relaxed).min(24) as u8;
        o.volume = self.volume_pct();
        o.follow = follow;
        o.sanitise();
        o
    }

    /// Writes `o` (everything but the tempo and the transport mode, which are the app's).
    pub fn load(&self, o: &Orrery) {
        for i in 0..RINGS {
            self.set_ring(i, &o.rings[i]);
        }
        self.evolve.store(o.evolve as u32, Relaxed);
        self.drift.store((o.drift as i32 + 100).clamp(0, 200) as u32, Relaxed);
        self.swing.store(o.swing as u32, Relaxed);
        self.seed.store(o.seed as u32, Relaxed);
        self.key.store(o.key as u32, Relaxed);
        self.volume.store(o.volume as u32, Relaxed);
    }

    pub fn view(&self) -> View {
        let mut v = View::default();
        for i in 0..RINGS {
            v.rings[i] = RingView {
                ring: self.ring(i),
                phase: Shared::get_f(&self.phase[i]).clamp(0.0, 1.0),
                hit_n: self.hit_n[i].load(Relaxed),
                hit_step: (self.hit_step[i].load(Relaxed) & 15) as usize,
                hit_vel: Shared::get_f(&self.hit_vel[i]).clamp(0.0, 1.0),
                gate: Shared::get_f(&self.gate[i]),
            };
        }
        v.mut_n = self.mut_n.load(Relaxed);
        v.mut_ring = (self.mut_ring.load(Relaxed) as usize).min(RINGS - 1);
        v.mut_kind = MOVES[(self.mut_kind.load(Relaxed) as usize).min(7)];
        v.running = self.running.load(Relaxed);
        v.beat = Shared::get_f(&self.beat).clamp(0.0, 1.0);
        v.bars = self.bars.load(Relaxed);
        v.peak = Shared::get_f(&self.peak);
        v.ringing = self.ringing.load(Relaxed);
        v
    }
}

impl Default for Shared {
    fn default() -> Self {
        Shared::new()
    }
}

#[derive(Clone, Copy)]
pub struct RingView {
    pub ring: Ring,
    /// How far round the ring the hand is, 0 to 1 (0 is the top).
    pub phase: f32,
    pub hit_n: u32,
    pub hit_step: usize,
    pub hit_vel: f32,
    pub gate: f32,
}

#[derive(Clone)]
pub struct View {
    pub rings: [RingView; RINGS],
    pub mut_n: u32,
    pub mut_ring: usize,
    pub mut_kind: Move,
    pub running: bool,
    /// Where in the bar, 0 to 1.
    pub beat: f32,
    pub bars: u32,
    pub peak: f32,
    pub ringing: bool,
}

impl Default for View {
    fn default() -> View {
        let rv = RingView { ring: Ring::OFF, phase: 0.0, hit_n: 0, hit_step: 0, hit_vel: 0.0, gate: 0.0 };
        View { rings: [rv; RINGS], mut_n: 0, mut_ring: 0, mut_kind: Move::Shift, running: false, beat: 0.0, bars: 0, peak: 0.0, ringing: false }
    }
}
