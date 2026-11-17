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

use super::gains;
use super::model::*;
use crate::apps::analog_drums::bass::{self, AcidP, AcidVoice, BassShared};
use crate::apps::analog_drums::dsp::{Rng as DrumRng, Voice as DrumVoice};
use crate::apps::analog_drums::kits;
use crate::clock::Snap;
use crate::note_bus::NoteOut;
use crate::plaits_ffi::{PlaitsParams, PlaitsVoice};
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

/// The most samples one block of the engine renders (a longer block is rendered in pieces).
pub const EMAX: usize = 512;
/// Drum voices a ring can have sounding at once (a retrigger rings over the tail of the one before, never cutting it).
pub const DPR: usize = 2;
/// Words of one scene in `Shared`: four per ring, then evolve, drift, swing, key, humanize, seed.
pub const SCN_WORDS: usize = RINGS * 4 + 6;
/// Events the audio thread can queue for the MIDI sender before the sender must have caught up.
pub const MIDI_Q: usize = 256;

/// One note that sounded, for the tests (only recorded while `Engine::log_on`).
#[derive(Clone, Copy, Debug)]
pub struct Played {
    pub at: u64,
    pub ring: usize,
    pub step: usize,
    pub vel: f32,
    pub note: u8,
}

/// One hit on its way to a voice.
#[derive(Clone, Copy)]
struct Hit {
    step: u8,
    vel: f32,
    acc: bool,
}
const NO_HIT: Hit = Hit { step: 0, vel: 0.0, acc: false };

/// A MIDI event as one word: on, ring, channel (1 to 16), note, velocity.
pub fn midi_event(on: bool, ring: usize, ch: u8, note: u8, vel: u8) -> u32 {
    on as u32 | (ring as u32 & 7) << 1 | (ch as u32 & 31) << 4 | (note as u32 & 127) << 9 | (vel as u32 & 127) << 16
}
/// (on, ring, channel, note, velocity) of `midi_event`.
pub fn midi_decode(w: u32) -> (bool, usize, u8, u8, u8) {
    (w & 1 == 1, (w >> 1 & 7) as usize, (w >> 4 & 31) as u8, (w >> 9 & 127) as u8, (w >> 16 & 127) as u8)
}

/// Bars between evolve events at an evolve amount (0 to 1): a phrase of eight bars at the bottom of the dial, then
/// four, two and one at the top. Evolve only ever acts on the downbeat of such a bar.
pub fn evolve_bars(amount: f32) -> u32 {
    let a = amount.clamp(0.0, 1.0);
    if a <= 0.25 {
        8
    } else if a <= 0.5 {
        4
    } else if a <= 0.8 {
        2
    } else {
        1
    }
}

/// Beats between evolve events (`evolve_bars` of four beats).
pub fn evolve_period(amount: f32) -> f64 {
    4.0 * evolve_bars(amount) as f64
}

/// What a Plaits-played voice asks of the engine: (engine, harmonics, timbre, morph, decay, low-pass-gate colour,
/// seconds it may ring). Mallets are the modal resonator and the string; chords are the chord engine, whose harmonics
/// pick the chord from its table, timbre its inversion and morph its waveform.
fn plaits_voice(fam: u8, voice: u8, chord: usize) -> (i32, f32, f32, f32, f32, f32, f32) {
    if fam == FAM_MALLET {
        match voice {
            0 => (20, 0.30, 0.55, 0.42, 0.55, 0.5, 2.5),
            1 => (20, 0.36, 0.62, 0.78, 0.70, 0.6, 4.0),
            2 => (19, 0.30, 0.55, 0.45, 0.50, 0.5, 3.0),
            _ => (20, 0.62, 0.38, 0.14, 0.30, 0.3, 1.2),
        }
    } else {
        // the middle of the chord's bin of the engine's 11, undoing the 1.02 of its quantiser
        let h = (chord as f32 + 0.5) / 11.0 / 1.02;
        match voice {
            0 => (14, h, 0.30, 0.18, 0.35, 0.4, 2.0),
            1 => (14, h, 0.40, 0.22, 0.40, 0.5, 2.5),
            2 => (14, h, 0.65, 0.30, 0.45, 0.5, 2.5),
            _ => (14, h, 0.45, 0.12, 0.90, 0.7, 4.5),
        }
    }
}

/// The four acid bass voices, as the Analog Drums bass line's own parameters set them.
fn acid_voices() -> [AcidP; 4] {
    use bass::*;
    let mk = |f: &dyn Fn(&BassShared)| {
        let b = BassShared::new(1);
        f(&b);
        AcidP::read(&b, &[0.0; 7])
    };
    [
        mk(&|_| {}),
        mk(&|b| {
            b.set_param(P_CUTOFF, 0.22);
            b.set_param(P_RESO, 0.35);
            b.set_param(P_ENVMOD, 0.35);
            b.set_param(P_DECAY, 0.55);
            b.set_param(P_SUB, 0.6);
        }),
        mk(&|b| {
            b.set_param(P_CUTOFF, 0.35);
            b.set_param(P_RESO, 0.85);
            b.set_param(P_ENVMOD, 0.85);
            b.set_param(P_DECAY, 0.30);
            b.set_param(P_OVERDRIVE, 0.30);
        }),
        mk(&|b| {
            b.set_param(P_WAVE, 1.0);
            b.set_param(P_CUTOFF, 0.30);
            b.set_param(P_RESO, 0.20);
            b.set_param(P_ENVMOD, 0.30);
            b.set_param(P_DECAY, 0.50);
            b.set_param(P_SUB, 0.4);
        }),
    ]
}

pub struct Engine {
    sr: f32,
    v: [Voice; NV],
    drum: [[DrumVoice; DPR]; RINGS],
    drum_gain: [[f32; DPR]; RINGS],
    drum_next: [u8; RINGS],
    drum_rng: DrumRng,
    acid: [AcidVoice; RINGS],
    acid_p: [AcidP; 4],
    acid_voice: [u8; RINGS],
    acid_hold: [i32; RINGS],
    acid_amp: [f32; RINGS],
    pl: Vec<PlaitsVoice>,
    pl_eng: [i32; RINGS],
    pl_note: [f32; RINGS],
    pl_par: [[f32; 5]; RINGS],
    pl_alive: [i32; RINGS],
    pl_trig: [i32; RINGS],
    pl_at: [i32; RINGS],
    pl_amp: [f32; RINGS],
    pl_buf: [[f32; EMAX]; RINGS],
    mix_l: [f32; EMAX],
    mix_r: [f32; EMAX],
    cur_i: i32,
    noise: Noise,
    age: u32,
    last: [i64; RINGS],
    off: [f64; RINGS],
    ratio: [u8; RINGS],
    micro: [i8; RINGS],
    spb: [f64; RINGS],
    was_on: [bool; RINGS],
    pend: [i32; RINGS],
    pend_hit: [Hit; RINGS],
    step_len: [f64; RINGS],
    played: [u32; RINGS],
    epoch: u64,
    prev_beat: f64,
    last_bar: i64,
    armed_bar: i64,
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
    outs: Vec<NoteOut>,
    midi_off: [i32; RINGS],
    midi_note: [u8; RINGS],
    midi_ch: [u8; RINGS],
    pub peak: f32,
    pub nan_hits: u32,
    /// The last note each ring played.
    pub notes: [u8; RINGS],
    pub triggered: u32,
    pub evolved: u32,
    pub log_on: bool,
    pub log: Vec<Played>,
    clock: u64,
}

impl Engine {
    pub fn new(sr: f32) -> Box<Engine> {
        Box::new(Engine {
            sr,
            v: [Voice::default(); NV],
            drum: std::array::from_fn(|r| std::array::from_fn(|k| DrumVoice::new(0x9E37_79B9u32.wrapping_mul((r * DPR + k) as u32 + 1)))),
            drum_gain: [[1.0; DPR]; RINGS],
            drum_next: [0; RINGS],
            drum_rng: DrumRng::new(0x1234_5678),
            acid: [AcidVoice::new(); RINGS],
            acid_p: acid_voices(),
            acid_voice: [0; RINGS],
            acid_hold: [0; RINGS],
            acid_amp: [1.0; RINGS],
            pl: (0..RINGS).map(|_| PlaitsVoice::new()).collect(),
            pl_eng: [20; RINGS],
            pl_note: [60.0; RINGS],
            pl_par: [[0.3, 0.5, 0.4, 0.5, 0.5]; RINGS],
            pl_alive: [0; RINGS],
            pl_trig: [0; RINGS],
            pl_at: [-1; RINGS],
            pl_amp: [1.0; RINGS],
            pl_buf: [[0.0; EMAX]; RINGS],
            mix_l: [0.0; EMAX],
            mix_r: [0.0; EMAX],
            cur_i: 0,
            noise: Noise(0x2F6E_2B1D),
            age: 0,
            last: [0; RINGS],
            off: [0.0; RINGS],
            ratio: [RATIO_ONE as u8; RINGS],
            micro: [0; RINGS],
            spb: [4.0; RINGS],
            was_on: [false; RINGS],
            pend: [0; RINGS],
            pend_hit: [NO_HIT; RINGS],
            step_len: [6000.0; RINGS],
            played: [0; RINGS],
            epoch: 0,
            prev_beat: 0.0,
            last_bar: -1,
            armed_bar: 0,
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
            outs: Vec::new(),
            midi_off: [0; RINGS],
            midi_note: [0; RINGS],
            midi_ch: [1; RINGS],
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

    /// The note outputs of the six rings (to the note bus): made on the UI side, used here without a lock.
    pub fn set_outs(&mut self, outs: Vec<NoteOut>) {
        self.outs = outs;
    }

    /// Voices still sounding: ORRERY's own, the drum voices, the bass notes and the Plaits voices.
    pub fn voices_on(&self) -> usize {
        self.v.iter().filter(|v| v.on).count()
            + self.drum.iter().flatten().filter(|d| d.active).count()
            + self.acid.iter().filter(|a| !a.silent()).count()
            + self.pl_alive.iter().filter(|a| **a > 0).count()
    }

    pub fn kill_voices(&mut self) {
        for v in self.v.iter_mut() {
            v.on = false;
        }
        for r in 0..RINGS {
            for d in self.drum[r].iter_mut() {
                *d = DrumVoice::new(0x51ED_270B ^ r as u32);
            }
            self.acid[r] = AcidVoice::new();
            self.acid_hold[r] = 0;
            self.pl_alive[r] = 0;
            self.pl_trig[r] = 0;
            self.pl_at[r] = -1;
            self.midi_off[r] = 0;
            if let Some(o) = self.outs.get_mut(r) {
                o.all_off();
            }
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

    /// Where a ring's hand is at `beat`, in steps, with its micro-timing taken off (a ring pulled late is read earlier).
    fn pos(&self, r: usize, beat: f64) -> f64 {
        beat * self.spb[r] + self.off[r] - self.micro[r] as f64 / TICKS_PER_STEP
    }

    fn restart(&mut self, beat: f64) {
        for r in 0..RINGS {
            self.pend[r] = 0;
            if beat < 1e-6 {
                self.off[r] = 0.0;
                self.last[r] = -1;
                self.played[r] = 0;
            } else {
                self.last[r] = (self.pos(r, beat) + 1e-9).floor() as i64;
            }
        }
        self.last_bar = if beat < 1e-6 { -1 } else { (beat / 4.0).floor() as i64 };
        if beat < 1e-6 {
            self.evo_n = 0;
        }
        self.evolving = false;
    }

    /// Brings ring `r`'s clock into line with its settings: a ring just switched on starts turning (its step 0 plays at
    /// once when `boundary`, a scene arriving on a downbeat); a changed ratio keeps the hand where it is; a changed
    /// micro-timing moves the boundary of the steps without playing one twice.
    fn sync_ring(&mut self, sh: &Shared, r: usize, beat: f64, boundary: bool) {
        let ring = sh.ring(r);
        self.g_t[r] = if ring.on { ring.mix as f32 / 100.0 } else { 0.0 };
        if ring.on && !self.was_on[r] {
            self.was_on[r] = true;
            self.ratio[r] = ring.ratio;
            self.micro[r] = ring.micro;
            self.spb[r] = steps_per_beat(ring.ratio as usize);
            self.off[r] = 0.0;
            self.last[r] = (self.pos(r, beat) + 1e-9).floor() as i64 - boundary as i64;
            self.pend[r] = 0;
        } else if !ring.on && self.was_on[r] {
            self.was_on[r] = false;
            self.pend[r] = 0;
        } else if ring.on {
            if ring.ratio != self.ratio[r] {
                self.rebase(r, beat, ring.ratio);
            }
            if ring.micro != self.micro[r] {
                self.micro[r] = ring.micro;
                let idx = (self.pos(r, beat) + 1e-9).floor() as i64;
                if idx < self.last[r] {
                    self.last[r] = idx;
                }
            }
        }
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
                    self.last[r] = (self.pos(r, snap.beat) + 1e-9).floor() as i64;
                }
                self.last_bar = if snap.beat < 1e-6 { -1 } else { (snap.beat / 4.0).floor() as i64 };
            }
        }
        for r in 0..RINGS {
            self.sync_ring(sh, r, snap.beat, false);
        }
        let rs = sh.resync.load(Relaxed);
        if rs != self.resync_seen {
            self.resync_seen = rs;
            for r in 0..RINGS {
                let ring = sh.ring(r);
                self.ratio[r] = ring.ratio;
                self.micro[r] = ring.micro;
                self.spb[r] = steps_per_beat(ring.ratio as usize);
                self.off[r] = 0.0;
                self.last[r] = (self.pos(r, snap.beat) + 1e-9).floor() as i64;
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
                self.cur_i = 0;
                self.step_len[r] = self.sr as f64 * 60.0 / snap.bpm.max(1.0) as f64 / self.spb[r];
                self.fire(sh, r, Hit { step: step as u8, vel: if acc { 1.0 } else { 0.62 }, acc });
            }
        }
    }

    /// Sounds one hit of ring `r`: on the instrument the ring plays, and out to the ring's note output and MIDI.
    fn fire(&mut self, sh: &Shared, r: usize, h: Hit) {
        let ring = sh.ring(r);
        let step = h.step as usize;
        let note = ring_note(&ring, step, self.tonic, self.minor);
        self.notes[r] = note;
        let sr = self.sr;
        let gain = gains::voice_gain(ring.fam, ring.sound);
        match ring.fam {
            FAM_ORRERY => {
                let snd = Sound::from_index(ring.sound as usize);
                let hz = if snd.tuned() { midi_hz(note as f32) } else { 0.0 };
                let hold = (self.step_len[r] * 0.85).min(0.22 * sr as f64).max(0.0) as u32;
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
                self.v[slot].start(snd, hz, h.vel, h.acc, PAN[r], sr, age, hold);
            }
            FAM_MIDI => {}
            f if is_drums(f) => {
                let kit = kits::KITS[kit_of(f)];
                let voice = ring.sound as usize % 16;
                let rec = kits::recipe(kit, voice, [0.5, 0.5, 0.5, 0.5], if h.acc { 0.7 } else { 0.0 });
                let k = self.drum_next[r] as usize % DPR;
                self.drum_next[r] = ((k + 1) % DPR) as u8;
                // the Analog Drums' own hit curve and analog drift (14 cents at its default of 0.25)
                self.drum[r][k].trigger(&rec, h.vel * (0.4 + 0.6 * h.vel.min(1.0)), 3.5, sr);
                self.drum_gain[r][k] = gain;
            }
            FAM_BASS => {
                let p = self.acid_p[(ring.sound as usize).min(3)];
                self.acid_voice[r] = ring.sound.min(3);
                self.acid[r].note_on(note as f32, h.acc, false, &p);
                self.acid_hold[r] = (self.step_len[r] * 0.85).clamp(64.0, 0.22 * sr as f64) as i32;
                self.acid_amp[r] = gain * (0.45 + 0.55 * h.vel) * p.level * 0.9;
            }
            _ => {
                let minor_chord = chord_is_minor(step, ring.degree, self.minor);
                let chord = chord_index(ring.sound, minor_chord);
                let (eng, hh, tt, mm, dd, ll, secs) = plaits_voice(ring.fam, ring.sound, chord);
                self.pl_eng[r] = eng;
                self.pl_note[r] = note as f32;
                self.pl_par[r] = [hh, tt, mm, dd, ll];
                self.pl_amp[r] = gain * (0.5 + 0.5 * h.vel);
                self.pl_at[r] = self.cur_i;
                self.pl_trig[r] = (40.0 * sr / 48_000.0).ceil() as i32 + 8;
                self.pl_alive[r] = (secs * sr) as i32;
            }
        }
        self.hit_n[r] = self.hit_n[r].wrapping_add(1);
        sh.hit_step[r].store(step as u32, Relaxed);
        sh.hit_vel[r].store(h.vel.to_bits(), Relaxed);
        self.gate_hit[r] = true;
        self.gate_left[r] = (0.03 * sr) as i32;
        self.gate_level[r] = h.vel;
        self.triggered += 1;
        self.send_note(sh, r, &ring, note, h.vel);
        if self.log_on {
            self.log.push(Played { at: self.clock, ring: r, step, vel: h.vel, note });
        }
    }

    /// The note out: to the ring's note output on the note bus, and when the ring sends MIDI, to the MIDI sender.
    fn send_note(&mut self, sh: &Shared, r: usize, ring: &Ring, note: u8, vel: f32) {
        let v7 = ((vel * 127.0).round() as i32).clamp(1, 127) as u8;
        let gate = (self.step_len[r] * 0.5).clamp(0.012 * self.sr as f64, 0.25 * self.sr as f64) as u32;
        if let Some(o) = self.outs.get_mut(r) {
            o.trigger(note, v7, gate);
        }
        if ring.sends_midi() {
            let ch = ring.midi_ch.max(1);
            let n = if ring.midi_note > 0 { ring.midi_note } else { note };
            if self.midi_off[r] > 0 {
                sh.midi_push(midi_event(false, r, self.midi_ch[r], self.midi_note[r], 0));
            }
            sh.midi_push(midi_event(true, r, ch, n, v7));
            self.midi_off[r] = gate as i32;
            self.midi_note[r] = n;
            self.midi_ch[r] = ch;
        }
    }

    fn trigger_step(&mut self, sh: &Shared, r: usize, step: usize, swing: f32, bpm: f32, hum: f32, hold: bool) {
        let ring = sh.ring(r);
        if !ring.on || ring.mask >> step & 1 == 0 {
            return;
        }
        let anchored = ring.sound().anchors() >> step & 1 == 1;
        self.played[r] = self.played[r].wrapping_add(1);
        if !hold && ring.chance < 100 && !anchored && roll(sh.seed(), r, self.played[r]) * 100.0 >= ring.chance as f32 {
            return;
        }
        let (mut vel, acc) = match ring.step_state(step) {
            2 => (1.0, true),
            3 => (GHOST_VEL, false),
            _ => (0.62, false),
        };
        self.step_len[r] = self.sr as f64 * 60.0 / bpm.max(1.0) as f64 / self.spb[r];
        let mut delay = 0i32;
        if step & 1 == 1 && swing > 0.0 {
            delay = (swing as f64 * 0.33 * self.step_len[r]) as i32;
        }
        if hum > 0.0 {
            // a looseness that is the same every time the music is played: drawn from the seed and the hit's number
            let mut d = Draw::new(sh.seed(), self.played[r], 300 + r as u32);
            vel = (vel * (1.0 + (d.unit() - 0.5) * 0.5 * hum)).clamp(0.05, 1.0);
            delay += (d.unit() * 0.15 * hum * self.step_len[r] as f32) as i32;
        }
        let hit = Hit { step: step as u8, vel, acc };
        if delay > 0 {
            if self.pend[r] > 0 {
                let p = self.pend_hit[r];
                self.pend[r] = 0;
                self.fire(sh, r, p);
            }
            self.pend[r] = delay;
            self.pend_hit[r] = hit;
            return;
        }
        self.fire(sh, r, hit);
    }

    /// One small, rule-keeping change to one ring (see `model::evolve_once`), kept so UNDO can put it back.
    fn evolve(&mut self, sh: &Shared, amount: f32, drift: f32) {
        let mut rings = [Ring::OFF; RINGS];
        for (i, r) in rings.iter_mut().enumerate() {
            *r = sh.ring(i);
        }
        let before = rings;
        let mut d = Draw::new(sh.seed(), self.evo_n, 7);
        self.evo_n = self.evo_n.wrapping_add(1);
        let Some(ch) = evolve_once(&mut rings, amount, drift, &mut d) else { return };
        let i = ch.ring;
        if rings[i].mask == before[i].mask && rings[i].accent == before[i].accent {
            return;
        }
        // a failed swap means the screen edited the ring at the same moment: its edit wins
        if sh.pat[i].compare_exchange(before[i].pat(), rings[i].pat(), Relaxed, Relaxed).is_ok() {
            sh.evo_pat.store(before[i].pat(), Relaxed);
            sh.evo_ghost.store(before[i].ghost as u32, Relaxed);
            sh.evo_ring.store(i as u32, Relaxed);
            sh.ghost[i].fetch_and(rings[i].mask as u32 & !(rings[i].accent as u32), Relaxed);
            self.evolved += 1;
            sh.mut_ring.store(i as u32, Relaxed);
            sh.mut_kind.store(ch.kind as u32, Relaxed);
            sh.mut_n.fetch_add(1, Relaxed);
        }
    }

    /// The downbeat of bar `bar`: a queued scene arrives, then, if EVOLVE is on and this is a bar it acts on, one ring
    /// takes one small step. Nothing else in the engine ever changes the music by itself.
    fn on_bar(&mut self, sh: &Shared, bar: i64, beat: f64, amount: f32, drift: f32) {
        let q = sh.scene_q.swap(0, Relaxed);
        if q > 0 && sh.apply_scene((q - 1) as usize) {
            for r in 0..RINGS {
                self.sync_ring(sh, r, beat, true);
            }
        }
        if amount > 0.001 {
            if !self.evolving {
                self.evolving = true;
                self.armed_bar = bar;
            } else if bar > self.armed_bar && bar % evolve_bars(amount) as i64 == 0 {
                self.evolve(sh, amount, drift);
            }
        } else {
            self.evolving = false;
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn advance(&mut self, sh: &Shared, beat: f64, swing: f32, amount: f32, drift: f32, bpm: f32, hum: f32, hold: bool) {
        let bar = (beat / 4.0 + 1e-12).floor() as i64;
        if bar != self.last_bar {
            self.last_bar = bar;
            self.on_bar(sh, bar, beat, amount, drift);
        }
        for r in 0..RINGS {
            if self.pend[r] > 0 {
                self.pend[r] -= 1;
                if self.pend[r] == 0 {
                    let p = self.pend_hit[r];
                    self.fire(sh, r, p);
                }
            }
            if !self.was_on[r] {
                continue;
            }
            let pos = self.pos(r, beat);
            let idx = (pos + 1e-9).floor() as i64;
            if idx != self.last[r] {
                let from = if idx < self.last[r] || idx - self.last[r] > 2 { idx } else { self.last[r] + 1 };
                let mut k = from;
                while k <= idx {
                    self.trigger_step(sh, r, k.rem_euclid(16) as usize, swing, bpm, hum, hold);
                    k += 1;
                }
                self.last[r] = idx;
            }
        }
    }

    /// Renders ring `r`'s Plaits voice for `n` samples into `pl_buf[r]`: the new note's strike lands on the sample it was
    /// fired on (to within the voice's 32-frame refill, under a millisecond).
    fn render_plaits(&mut self, r: usize, n: usize, sr: f32) {
        let at = self.pl_at[r];
        self.pl_at[r] = -1;
        let mk = |this: &Engine, trig: bool| PlaitsParams {
            engine: this.pl_eng[r],
            note: this.pl_note[r],
            harmonics: this.pl_par[r][0],
            timbre: this.pl_par[r][1],
            morph: this.pl_par[r][2],
            decay: this.pl_par[r][3],
            lpg_colour: this.pl_par[r][4],
            trigger: trig,
        };
        let mut pos = 0usize;
        if at > 0 {
            let at = (at as usize).min(n);
            if self.pl_alive[r] > 0 {
                let p = mk(self, false);
                self.pl[r].render(&mut self.pl_buf[r][..at], sr, &p);
            } else {
                self.pl_buf[r][..at].iter_mut().for_each(|x| *x = 0.0);
            }
            pos = at;
        }
        while pos < n {
            let trig = self.pl_trig[r] > 0;
            let seg = if trig { (self.pl_trig[r] as usize).min(n - pos) } else { n - pos };
            let p = mk(self, trig);
            self.pl[r].render(&mut self.pl_buf[r][pos..pos + seg], sr, &p);
            if trig {
                self.pl_trig[r] -= seg as i32;
            }
            pos += seg;
        }
        if self.pl_buf[r][..n].iter().any(|x| !x.is_finite()) {
            self.nan_hits += 1;
            self.pl_buf[r][..n].iter_mut().for_each(|x| *x = 0.0);
            self.pl_alive[r] = 0;
        }
        self.pl_alive[r] = (self.pl_alive[r] - n as i32).max(0);
    }

    /// Renders `l.len()` samples of the block `snap` describes (its `beat` is the first sample's).
    pub fn render(&mut self, sh: &Shared, snap: &Snap, sr: f32, l: &mut [f32], r: &mut [f32]) {
        if (sr - self.sr).abs() > 1.0 && sr > 8000.0 {
            self.sr = sr;
        }
        let n = l.len().min(r.len());
        if n > EMAX {
            let bps = snap.beats_per_sample(self.sr);
            let (l1, l2) = l.split_at_mut(EMAX);
            let (r1, r2) = r.split_at_mut(EMAX);
            self.render(sh, snap, sr, l1, r1);
            let next = Snap { beat: snap.beat + EMAX as f64 * bps, ..*snap };
            self.render(sh, &next, sr, l2, r2);
            return;
        }
        self.begin(sh, snap);
        // HOLD freezes everything that moves by itself: no evolve, no chance, no looseness, no hand or patched amount
        let hold = sh.hold.load(Relaxed);
        let amount = if hold { 0.0 } else { (sh.evolve_pct() as f32 / 100.0 + Shared::get_f(&sh.mod_evolve).clamp(0.0, 1.0) + Shared::get_f(&sh.hand).clamp(0.0, 1.0) * 0.5).clamp(0.0, 1.0) };
        let swing = (sh.swing_pct() as f32 / 100.0 + if hold { 0.0 } else { Shared::get_f(&sh.mod_swing).clamp(0.0, 1.0) }).clamp(0.0, 1.0);
        let drift = sh.drift() as f32 / 100.0;
        let hum = if hold { 0.0 } else { sh.humanize_pct() as f32 / 100.0 };
        let active = self.was_on.iter().filter(|b| **b).count().max(2);
        let want = sh.volume_pct() as f32 / 100.0 * MASTER / (active as f32).sqrt();
        let bps = snap.beats_per_sample(self.sr);
        let sr = self.sr;
        let pans: [(f32, f32); RINGS] = std::array::from_fn(|k| pan_gains(PAN[k]));
        self.pl_at = [-1; RINGS];
        for i in 0..n {
            self.cur_i = i as i32;
            self.clock += 1;
            if snap.running {
                let beat = snap.beat + i as f64 * bps;
                self.advance(sh, beat, swing, amount, drift, snap.bpm, hum, hold);
            } else {
                for ring in 0..RINGS {
                    if self.pend[ring] > 0 {
                        self.pend[ring] -= 1;
                        if self.pend[ring] == 0 {
                            let p = self.pend_hit[ring];
                            self.fire(sh, ring, p);
                        }
                    }
                }
            }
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
                let mut m = 0.0f32;
                for k in 0..DPR {
                    if self.drum[ring][k].active {
                        m += self.drum[ring][k].tick(sr, &mut self.drum_rng) * self.drum_gain[ring][k];
                    }
                }
                if self.acid_hold[ring] > 0 {
                    self.acid_hold[ring] -= 1;
                    if self.acid_hold[ring] == 0 {
                        self.acid[ring].gate_off();
                    }
                }
                if !self.acid[ring].silent() {
                    let p = self.acid_p[self.acid_voice[ring] as usize];
                    m += bass::soft(self.acid[ring].tick(&p, sr) * 0.7) * self.acid_amp[ring];
                }
                if self.midi_off[ring] > 0 {
                    self.midi_off[ring] -= 1;
                    if self.midi_off[ring] == 0 {
                        sh.midi_push(midi_event(false, ring, self.midi_ch[ring], self.midi_note[ring], 0));
                    }
                }
                if m != 0.0 {
                    a += m * g * pans[ring].0;
                    b += m * g * pans[ring].1;
                }
            }
            self.mix_l[i] = a;
            self.mix_r[i] = b;
        }
        for ring in 0..RINGS {
            if self.pl_alive[ring] > 0 || self.pl_at[ring] >= 0 {
                self.render_plaits(ring, n, sr);
                let g = self.g[ring] * self.pl_amp[ring];
                let (pl, pr) = pans[ring];
                for i in 0..n {
                    let s = self.pl_buf[ring][i] * g;
                    self.mix_l[i] += s * pl;
                    self.mix_r[i] += s * pr;
                }
            }
        }
        for i in 0..n {
            self.norm += (want - self.norm) * 0.001;
            let (mut x, mut y) = (soft(self.mix_l[i] * self.norm).clamp(-1.0, 1.0), soft(self.mix_r[i] * self.norm).clamp(-1.0, 1.0));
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
        // end of block: the note outputs' gates, the gates, then the picture
        for o in self.outs.iter_mut() {
            o.advance(n as u32);
        }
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

/// The master gain before the per-ring normalisation (1 / the square root of the rings that are on).
pub const MASTER: f32 = 3.2;

// ---------------------------------------------------------------------------------------------------- the link

/// What the screen thread and the audio thread share. Everything is an atomic: no lock, no allocation.
pub struct Shared {
    /// A ring's configuration (`Ring::cfg`), pattern (`Ring::pat`), extras (`Ring::ext`) and ghost notes.
    pub cfg: [AtomicU32; RINGS],
    pub pat: [AtomicU32; RINGS],
    pub ext: [AtomicU32; RINGS],
    pub ghost: [AtomicU32; RINGS],
    pub evolve: AtomicU32,
    /// Drift plus 100 (0 to 200).
    pub drift: AtomicU32,
    pub swing: AtomicU32,
    pub humanize: AtomicU32,
    pub seed: AtomicU32,
    pub key: AtomicU32,
    pub volume: AtomicU32,
    /// Everything that moves by itself is frozen (hand edits and scenes still work).
    pub hold: AtomicBool,
    /// Bumped to put every ring back on the beat grid and restart the evolve sequence (a preset or a moment loaded).
    pub resync: AtomicU32,
    /// Bumped to silence every voice now.
    pub kill: AtomicU32,
    pub aud_seq: AtomicU32,
    pub aud_what: AtomicU32,
    pub mod_evolve: AtomicU32,
    pub mod_swing: AtomicU32,
    pub hand: AtomicU32,
    // scenes: SCENES slots of SCN_WORDS words each, recalled on a bar downbeat
    pub scn: Vec<AtomicU32>,
    pub scn_has: [AtomicBool; SCENES],
    /// 0 none, k + 1 the scene k waits for the next downbeat.
    pub scene_q: AtomicU32,
    /// The scene last recalled or kept (0 to SCENES - 1), or SCENES for none.
    pub scene_now: AtomicU32,
    // the last evolve step, for UNDO (`evo_ring` is RINGS for none)
    pub evo_ring: AtomicU32,
    pub evo_pat: AtomicU32,
    pub evo_ghost: AtomicU32,
    // notes for the MIDI sender: a single-producer single-consumer ring of packed events
    pub midi_q: Vec<AtomicU32>,
    pub midi_w: AtomicU32,
    pub midi_r: AtomicU32,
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
            ext: std::array::from_fn(|_| AtomicU32::new(Ring::OFF.ext())),
            ghost: arr(),
            evolve: AtomicU32::new(0),
            drift: AtomicU32::new(100),
            swing: AtomicU32::new(0),
            humanize: AtomicU32::new(0),
            seed: AtomicU32::new(0),
            key: AtomicU32::new(1),
            volume: AtomicU32::new(DEFAULT_VOLUME as u32),
            hold: AtomicBool::new(false),
            resync: AtomicU32::new(0),
            kill: AtomicU32::new(0),
            aud_seq: AtomicU32::new(0),
            aud_what: AtomicU32::new(0),
            mod_evolve: AtomicU32::new(0),
            mod_swing: AtomicU32::new(0),
            hand: AtomicU32::new(0),
            scn: (0..SCENES * SCN_WORDS).map(|_| AtomicU32::new(0)).collect(),
            scn_has: std::array::from_fn(|_| AtomicBool::new(false)),
            scene_q: AtomicU32::new(0),
            scene_now: AtomicU32::new(SCENES as u32),
            evo_ring: AtomicU32::new(RINGS as u32),
            evo_pat: AtomicU32::new(0),
            evo_ghost: AtomicU32::new(0),
            midi_q: (0..MIDI_Q).map(|_| AtomicU32::new(0)).collect(),
            midi_w: AtomicU32::new(0),
            midi_r: AtomicU32::new(0),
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
        Ring::from_words(self.cfg[i].load(Relaxed), self.pat[i].load(Relaxed), self.ext[i].load(Relaxed), self.ghost[i].load(Relaxed))
    }
    pub fn set_ring(&self, i: usize, r: &Ring) {
        let i = i.min(RINGS - 1);
        let mut r = *r;
        r.sanitise();
        self.cfg[i].store(r.cfg(), Relaxed);
        self.pat[i].store(r.pat(), Relaxed);
        self.ext[i].store(r.ext(), Relaxed);
        self.ghost[i].store(r.ghost as u32, Relaxed);
    }
    /// Edits a ring's pattern in one atomic step (so the evolve engine's swap and this one cannot lose each other).
    pub fn edit_pat(&self, i: usize, f: impl Fn(u16, u16) -> (u16, u16)) {
        let i = i.min(RINGS - 1);
        let mut now = (0u16, 0u16);
        let _ = self.pat[i].fetch_update(Relaxed, Relaxed, |p| {
            let (m, a) = f((p & 0xFFFF) as u16, (p >> 16) as u16);
            now = (m, a & m);
            Some(((a & m) as u32) << 16 | m as u32)
        });
        let keep = (now.0 & !now.1) as u32;
        self.ghost[i].fetch_and(keep, Relaxed);
    }
    /// Edits mask, accent and ghost notes together.
    pub fn edit_pat3(&self, i: usize, f: impl Fn(u16, u16, u16) -> (u16, u16, u16)) {
        let i = i.min(RINGS - 1);
        let g = self.ghost[i].load(Relaxed) as u16;
        let mut gh = 0u16;
        let _ = self.pat[i].fetch_update(Relaxed, Relaxed, |p| {
            let (m, a, g2) = f((p & 0xFFFF) as u16, (p >> 16) as u16, g);
            let a = a & m;
            gh = g2 & m & !a;
            Some((a as u32) << 16 | m as u32)
        });
        self.ghost[i].store(gh as u32, Relaxed);
    }
    pub fn edit_cfg(&self, i: usize, f: impl Fn(&mut Ring)) {
        let i = i.min(RINGS - 1);
        let _ = self.cfg[i].fetch_update(Relaxed, Relaxed, |c| {
            let mut r = Ring::from_bits(c, 0);
            f(&mut r);
            Some(r.cfg())
        });
    }
    pub fn edit_ext(&self, i: usize, f: impl Fn(&mut Ring)) {
        let i = i.min(RINGS - 1);
        let _ = self.ext[i].fetch_update(Relaxed, Relaxed, |e| {
            let mut r = Ring::from_words(0, 0, e, 0);
            f(&mut r);
            Some(r.ext())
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
    pub fn humanize_pct(&self) -> u8 {
        self.humanize.load(Relaxed).min(100) as u8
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
        o.humanize = self.humanize_pct();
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
        self.humanize.store(o.humanize as u32, Relaxed);
        self.seed.store(o.seed as u32, Relaxed);
        self.key.store(o.key as u32, Relaxed);
        self.volume.store(o.volume as u32, Relaxed);
        self.evo_ring.store(RINGS as u32, Relaxed);
    }

    // ---- scenes
    /// Keeps the music as it is now in scene slot `k`.
    pub fn store_scene(&self, k: usize, bpm: u32) {
        let o = self.state(bpm, false);
        self.put_scene(k, &o);
    }
    /// Puts `o` into scene slot `k`.
    pub fn put_scene(&self, k: usize, o: &Orrery) {
        let k = k.min(SCENES - 1);
        let b = k * SCN_WORDS;
        for i in 0..RINGS {
            let r = &o.rings[i];
            self.scn[b + i * 4].store(r.cfg(), Relaxed);
            self.scn[b + i * 4 + 1].store(r.pat(), Relaxed);
            self.scn[b + i * 4 + 2].store(r.ext(), Relaxed);
            self.scn[b + i * 4 + 3].store(r.ghost as u32, Relaxed);
        }
        let t = b + RINGS * 4;
        self.scn[t].store(o.evolve as u32, Relaxed);
        self.scn[t + 1].store((o.drift as i32 + 100) as u32, Relaxed);
        self.scn[t + 2].store(o.swing as u32, Relaxed);
        self.scn[t + 3].store(o.key as u32, Relaxed);
        self.scn[t + 4].store(o.humanize as u32, Relaxed);
        self.scn[t + 5].store(o.seed as u32, Relaxed);
        self.scn_has[k].store(true, Relaxed);
        self.scene_now.store(k as u32, Relaxed);
    }
    pub fn clear_scene(&self, k: usize) {
        self.scn_has[k.min(SCENES - 1)].store(false, Relaxed);
    }
    pub fn has_scene(&self, k: usize) -> bool {
        self.scn_has[k.min(SCENES - 1)].load(Relaxed)
    }
    /// Reads scene `k` as music (the tempo is not part of it); None when the slot is empty.
    pub fn read_scene(&self, k: usize) -> Option<Orrery> {
        let k = k.min(SCENES - 1);
        if !self.has_scene(k) {
            return None;
        }
        let b = k * SCN_WORDS;
        let mut o = Orrery::default();
        for i in 0..RINGS {
            o.rings[i] = Ring::from_words(self.scn[b + i * 4].load(Relaxed), self.scn[b + i * 4 + 1].load(Relaxed), self.scn[b + i * 4 + 2].load(Relaxed), self.scn[b + i * 4 + 3].load(Relaxed));
        }
        let t = b + RINGS * 4;
        o.evolve = self.scn[t].load(Relaxed).min(100) as u8;
        o.drift = (self.scn[t + 1].load(Relaxed).min(200) as i32 - 100) as i8;
        o.swing = self.scn[t + 2].load(Relaxed).min(100) as u8;
        o.key = self.scn[t + 3].load(Relaxed).min(24) as u8;
        o.humanize = self.scn[t + 4].load(Relaxed).min(100) as u8;
        o.seed = self.scn[t + 5].load(Relaxed).min(1023) as u16;
        o.sanitise();
        Some(o)
    }
    /// Makes scene `k` the music (audio thread, on a downbeat). False for an empty slot.
    pub fn apply_scene(&self, k: usize) -> bool {
        match self.read_scene(k) {
            Some(o) => {
                self.load(&o);
                self.scene_now.store(k as u32, Relaxed);
                true
            }
            None => false,
        }
    }

    // ---- the MIDI queue (audio thread pushes, the sender thread pops)
    pub fn midi_push(&self, ev: u32) {
        let w = self.midi_w.load(Relaxed);
        let r = self.midi_r.load(Relaxed);
        if w.wrapping_sub(r) as usize >= MIDI_Q {
            return;
        }
        self.midi_q[w as usize % MIDI_Q].store(ev, Relaxed);
        self.midi_w.store(w.wrapping_add(1), std::sync::atomic::Ordering::Release);
    }
    pub fn midi_pop(&self) -> Option<u32> {
        let r = self.midi_r.load(Relaxed);
        let w = self.midi_w.load(std::sync::atomic::Ordering::Acquire);
        if r == w {
            return None;
        }
        let ev = self.midi_q[r as usize % MIDI_Q].load(Relaxed);
        self.midi_r.store(r.wrapping_add(1), Relaxed);
        Some(ev)
    }

    /// The last evolve step, if it has not been undone: (ring, mask+accent word, ghost).
    pub fn take_evo(&self) -> Option<(usize, u32, u32)> {
        let r = self.evo_ring.swap(RINGS as u32, Relaxed) as usize;
        if r >= RINGS {
            return None;
        }
        Some((r, self.evo_pat.load(Relaxed), self.evo_ghost.load(Relaxed)))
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
        v.hold = self.hold.load(Relaxed);
        v.scene_now = (self.scene_now.load(Relaxed) as usize).min(SCENES);
        let q = self.scene_q.load(Relaxed) as usize;
        v.scene_q = if q > 0 && q <= SCENES { Some(q - 1) } else { None };
        for k in 0..SCENES {
            v.scene_has[k] = self.scn_has[k].load(Relaxed);
        }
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
    /// Whole bars played since the transport started (the first bar is 0).
    pub bars: u32,
    pub peak: f32,
    pub ringing: bool,
    pub hold: bool,
    /// The scene last recalled or kept (`SCENES` for none).
    pub scene_now: usize,
    pub scene_q: Option<usize>,
    pub scene_has: [bool; SCENES],
}

impl Default for View {
    fn default() -> View {
        let rv = RingView { ring: Ring::OFF, phase: 0.0, hit_n: 0, hit_step: 0, hit_vel: 0.0, gate: 0.0 };
        View { rings: [rv; RINGS], mut_n: 0, mut_ring: 0, mut_kind: Move::Shift, running: false, beat: 0.0, bars: 0, peak: 0.0, ringing: false, hold: false, scene_now: SCENES, scene_q: None, scene_has: [false; SCENES] }
    }
}
