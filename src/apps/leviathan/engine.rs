//! Leviathan's sound engine: six voices of five layers each, a riser, a score clock and the master chain.
//!
//! Signal flow (one voice):
//!   SUB    sine / triangle at the note, a detuned twin for beating (Dread), its own pitch fall and the 808 boom
//!   BRAAM  7-16 PolyBLEP saws at the note + Body oct, spread in pitch and across the stereo field, into a ZDF ladder
//!          per side whose cutoff opens over Open seconds
//!   GRIT   sub + body through drive, a soft clipper and a triangle wavefolder (mono, high-passed on the bus)
//!   AIR    the voice's swell envelope, applied on the bus to band-passed stereo noise
//!   IMPACT a sine thump whose pitch falls from 4x Thump to Thump in about 35 ms, and a 12 ms noise crack
//! Bus: the body sum through the vowel formants (three band-passes, the brass "bark"), the grit high-pass, the riser.
//! Master: reverb (an FDN fed through a 180 Hz high-pass so the sub never reaches it) -> Linkwitz-Riley crossover (low
//! band summed to mono, high band through the ensemble) -> 8th-order Butterworth safety high-pass at Floor -> DC
//! blocker -> Output -> glue compressor -> true-peak look-ahead limiter at -1 dBTP.
//!
//! Every control-rate update happens on a global sample count (every `CR` samples), never on a block boundary, so the
//! output does not depend on the host's block size. Nothing here allocates after `new`.

use super::dsp::*;
use super::params::*;
use crate::apps::szyk_kit::Audio;
use std::f32::consts::{PI, TAU};

pub const MAXV: usize = 6;
pub const MAXU: usize = 16;
/// Control rate: coefficients and pitches are recomputed every this many samples.
const CR: u64 = 16;
/// The notes of a held pad are a scale from Root, ranked bottom-left to top-right (`pad_order`).
pub const PADS: usize = 16;

// what the audio thread publishes for the screens (`Host::scope` slots)
pub const S_LEVEL: usize = 0;
pub const S_GLUE: usize = 1;
pub const S_LIMIT: usize = 2;
pub const S_PEAK: usize = 3;
pub const S_RISER: usize = 4;
pub const S_STEP: usize = 5;
pub const S_VOICES: usize = 6;
pub const S_SPEED: usize = 7;
pub const S_SUBHZ: usize = 8;
pub const S_FENV: usize = 9;
pub const S_LOW: usize = 10;
pub const S_HIGH: usize = 11;
pub const S_SIDE: usize = 12;
/// Six layer meters: sub, braam, grit, air, impact, riser.
pub const S_LAYERS: usize = 13;
/// The last `WAVE` output samples, one every `WAVE_STEP` frames.
pub const S_WAVE: usize = 19;
pub const WAVE: usize = 96;
pub const WAVE_STEP: usize = 8;
pub const SCOPE_LEN: usize = S_WAVE + WAVE;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Src {
    Pad(u8),
    Key(u8),
    Score,
    Shot,
}

#[derive(Clone, Copy)]
struct Voice {
    on: bool,
    gate: bool,
    src: Src,
    note: f32,
    age: u64,
    rel: f32,
    /// A one-shot (the hit at the end of a pre-roll) lets go by itself after this many samples.
    shot_left: u64,
    n_uni: usize,
    saws: [Saw; MAXU],
    det: [f32; MAXU],
    pan: [(f32, f32); MAXU],
    drift: [f32; MAXU],
    dt: [f32; MAXU],
    sub_ph: f32,
    twin_ph: f32,
    sub_dt: f32,
    twin_dt: f32,
    ladder: [Ladder; 2],
    thump_ph: f32,
    thump_dt: f32,
    thump_amp: f32,
    thump_sweep: f32,
    crack: f32,
    kick: f32,
    sub_dec: f32,
    drop_age: Option<u64>,
    drop_oct: f32,
    pressure: f32,
    fenv: f32,
    /// What it put out last (for stealing the quietest).
    level: f32,
    sub_hz: f32,
}

impl Voice {
    fn idle() -> Voice {
        Voice {
            on: false,
            gate: false,
            src: Src::Shot,
            note: 0.0,
            age: 0,
            rel: 0.0,
            shot_left: 0,
            n_uni: 9,
            saws: [Saw::default(); MAXU],
            det: [0.0; MAXU],
            pan: [(0.7, 0.7); MAXU],
            drift: [0.0; MAXU],
            dt: [0.0; MAXU],
            sub_ph: 0.0,
            twin_ph: 0.0,
            sub_dt: 0.0,
            twin_dt: 0.0,
            ladder: [Ladder::default(); 2],
            thump_ph: 0.0,
            thump_dt: 0.0,
            thump_amp: 0.0,
            thump_sweep: 0.0,
            crack: 0.0,
            kick: 0.0,
            sub_dec: 1.0,
            drop_age: None,
            drop_oct: 0.0,
            pressure: 0.0,
            fenv: 0.0,
            level: 0.0,
            sub_hz: 0.0,
        }
    }
}

/// The settings as this block sees them (macros with their modulation and the stick applied), in plain units.
#[derive(Clone, Copy, Default)]
pub struct Block {
    pub size: f32,
    pub dread: f32,
    pub impact: f32,
    pub rise: f32,
    pub drop: f32,
    pub sub: f32,
    pub sub_shape: f32,
    pub boom: f32,
    pub sub_fall: f32,
    pub fall_time: f32,
    pub body: f32,
    pub voices: usize,
    pub spread: f32,
    pub body_oct: f32,
    pub attack: f32,
    pub cutoff: f32,
    pub reso: f32,
    pub open: f32,
    pub env_amt: f32,
    pub vowel: f32,
    pub bark: f32,
    pub grit: f32,
    pub drive: f32,
    pub fold: f32,
    pub grit_hp: f32,
    pub air: f32,
    pub air_tone: f32,
    pub swell: f32,
    pub rise_len: f32,
    pub hit: f32,
    pub thump: f32,
    pub hit_decay: f32,
    pub crack: f32,
    pub reverb: f32,
    pub decay: f32,
    pub width: f32,
    pub xover: f32,
    pub floor: f32,
    pub score: bool,
    pub prog: usize,
    pub step: f32,
    pub chord: usize,
    pub root: f32,
    pub scale: usize,
    pub release: f32,
    pub pressure: f32,
    pub output: f32,
}

impl Block {
    /// Reads every setting. `m` holds the five macros after modulation (0..1).
    pub fn read(p: &crate::apps::szyk_kit::Params, m: [f32; 5]) -> Block {
        let n = |i| p.norm(i);
        let g = |i| p.get(i);
        Block {
            size: m[0],
            dread: m[1],
            impact: m[2],
            rise: m[3],
            drop: m[4] * 3.0,
            sub: n(SUB),
            sub_shape: n(SUB_SHAPE),
            boom: n(BOOM),
            sub_fall: g(SUB_FALL),
            fall_time: g(FALL_TIME),
            body: n(BODY),
            voices: g(VOICES).round() as usize,
            spread: g(SPREAD),
            body_oct: g(BODY_OCT),
            attack: g(ATTACK),
            cutoff: n(CUTOFF),
            reso: n(RESO),
            open: g(OPEN),
            env_amt: n(ENV_AMT),
            vowel: n(VOWEL),
            bark: n(BARK),
            grit: n(GRIT),
            drive: n(DRIVE),
            fold: n(FOLD),
            grit_hp: g(GRIT_HP),
            air: n(AIR),
            air_tone: g(AIR_TONE),
            swell: g(SWELL),
            rise_len: g(RISE_LEN),
            hit: n(HIT),
            thump: g(THUMP),
            hit_decay: g(HIT_DECAY),
            crack: n(CRACK),
            reverb: n(REVERB),
            decay: g(DECAY),
            width: n(WIDTH),
            xover: g(XOVER),
            floor: g(FLOOR),
            score: g(SCORE) >= 0.5,
            prog: (g(PROG).round() as usize).min(PROGRESSIONS.len() - 1),
            step: g(STEP),
            chord: (g(CHORD).round() as usize).min(2),
            root: g(ROOT),
            scale: g(SCALE).round() as usize,
            release: g(RELEASE),
            pressure: n(PRESSURE),
            output: n(OUTPUT),
        }
    }
    /// Size slows every envelope: x0.5 at none, x2 at full.
    fn time_scale(&self) -> f32 {
        0.5 + 1.5 * self.size
    }
}

#[inline]
fn mtof(n: f32) -> f32 {
    440.0 * 2f32.powf((n - 69.0) / 12.0)
}

/// The shape of a fall: eases out, reaching the bottom at x = 1.
#[inline]
fn fall_curve(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    1.0 - (1.0 - x) * (1.0 - x)
}

/// The vowel formants (Hz, relative level) of A, O and U for a male voice (Peterson and Barney's averages, rounded):
/// a brass section's "bark" sits in the same regions.
const VOWELS: [[(f32, f32); 3]; 3] = [[(730.0, 1.0), (1090.0, 0.5), (2440.0, 0.25)], [(570.0, 1.0), (840.0, 0.45), (2410.0, 0.12)], [(300.0, 1.0), (870.0, 0.25), (2240.0, 0.1)]];

fn formant(v: f32, k: usize) -> (f32, f32) {
    let v = v.clamp(0.0, 1.0) * 2.0;
    let (a, b, t) = if v < 1.0 { (0, 1, v) } else { (1, 2, v - 1.0) };
    let (fa, ga) = VOWELS[a][k];
    let (fb, gb) = VOWELS[b][k];
    (fa * (fb / fa).powf(t), ga + (gb - ga) * t)
}

/// The Q of the eight-pole Butterworth high-pass's four sections: 1 / (2 cos((2k - 1) pi / 16)).
const BW8_Q: [f32; 4] = [0.509_795_6, 0.601_344_9, 0.899_976_2, 2.562_915_4];

pub struct Riser {
    pub active: bool,
    t: f32,
    len: f32,
    note: f32,
    hit_at_end: bool,
    fade: f32,
    saw: Saw,
    bp: [Svf; 2],
}

pub struct Engine {
    fs: f32,
    n: u64,
    voices: [Voice; MAXV],
    rng: Rng,
    noise_l: Rng,
    noise_r: Rng,
    // the score
    held: [bool; 128],
    pads_down: [bool; PADS],
    l1: bool,
    score_on: bool,
    score_step: usize,
    score_pos: u64,
    score_root: f32,
    last_note: f32,
    pub riser: Riser,
    // bus filters
    formant: [[Svf; 3]; 2],
    formant_g: [f32; 3],
    air_bp: [Svf; 2],
    crack_hp: Svf,
    grit_hp: [Svf; 2],
    grit_lp: Svf,
    send_hp: [[Svf; 2]; 2],
    fdn: Fdn,
    fdn_set: (f32, f32),
    xo_lp: [Svf; 2],
    xo_hp: [[Svf; 2]; 2],
    ens: Ensemble,
    safety: [[Svf; 4]; 2],
    dc: [DcBlock; 2],
    glue: Glue,
    pub limiter: Limiter,
    speed: f32,
    speed_target: f32,
    /// The firmest pad pressure of this block (a score chord takes it).
    max_pressure_now: f32,
    // smoothed bus values
    size_s: f32,
    width_s: f32,
    send_s: f32,
    out_s: f32,
    // meters
    meter: [f32; 6],
    low_m: f32,
    high_m: f32,
    side_m: f32,
    peak: f32,
    anti: f32,
}

impl Engine {
    pub fn new(fs: f32) -> Engine {
        let mut e = Engine {
            fs,
            n: 0,
            voices: [Voice::idle(); MAXV],
            rng: Rng(0x2545_F491),
            noise_l: Rng(0x9E37_79B9),
            noise_r: Rng(0x7F4A_7C15),
            held: [false; 128],
            pads_down: [false; PADS],
            l1: false,
            score_on: false,
            score_step: 0,
            score_pos: 0,
            score_root: 28.0,
            last_note: 28.0,
            riser: Riser { active: false, t: 0.0, len: 3.0, note: 40.0, hit_at_end: false, fade: 0.0, saw: Saw::default(), bp: [Svf::default(); 2] },
            formant: [[Svf::default(); 3]; 2],
            formant_g: [0.0; 3],
            air_bp: [Svf::default(); 2],
            crack_hp: Svf::new(1200.0, 0.7, fs),
            grit_hp: [Svf::default(); 2],
            grit_lp: Svf::new(5000.0, 0.7, fs),
            send_hp: [[Svf::new(180.0, 0.707, fs); 2]; 2],
            fdn: Fdn::new(fs),
            fdn_set: (0.0, 0.0),
            xo_lp: [Svf::default(); 2],
            xo_hp: [[Svf::default(); 2]; 2],
            ens: Ensemble::new(),
            safety: [[Svf::default(); 4]; 2],
            dc: [DcBlock::default(); 2],
            glue: Glue::default(),
            limiter: Limiter::new(),
            speed: 1.0,
            speed_target: 1.0,
            max_pressure_now: 0.0,
            size_s: 0.5,
            width_s: 0.6,
            send_s: 0.3,
            out_s: 0.0,
            meter: [0.0; 6],
            low_m: 0.0,
            high_m: 0.0,
            side_m: 0.0,
            peak: 0.0,
            anti: 1.0e-18,
        };
        e.set_rate(fs);
        e
    }

    /// A new host rate: every coefficient again, no allocation (the buffers are sized for 192 kHz).
    pub fn set_rate(&mut self, fs: f32) {
        self.fs = fs;
        self.fdn.set_rate(fs);
        self.fdn_set = (0.0, 0.0);
        self.crack_hp.set(1200.0, 0.7, fs);
        self.grit_lp.set(5000.0, 0.7, fs);
        for ch in self.send_hp.iter_mut() {
            for s in ch.iter_mut() {
                s.set(180.0, 0.707, fs);
            }
        }
    }

    pub fn sounding(&self) -> usize {
        self.voices.iter().filter(|v| v.on).count()
    }

    fn note_on(&mut self, src: Src, note: f32, pressure: f32, b: &Block) {
        // a free voice, else the quietest released one, else the oldest
        let pick = self.voices.iter().position(|v| !v.on).or_else(|| {
            let mut best: Option<(usize, f32)> = None;
            for (i, v) in self.voices.iter().enumerate() {
                if !v.gate && best.is_none_or(|(_, l)| v.level * v.rel < l) {
                    best = Some((i, v.level * v.rel));
                }
            }
            best.map(|b| b.0)
        });
        let k = pick.unwrap_or_else(|| {
            let mut oldest = 0;
            for (i, v) in self.voices.iter().enumerate() {
                if v.age > self.voices[oldest].age {
                    oldest = i;
                }
            }
            oldest
        });
        let n_uni = (b.voices + (b.size * 4.0).round() as usize).clamp(7, MAXU);
        let mut v = Voice::idle();
        v.on = true;
        v.gate = true;
        v.src = src;
        v.note = note;
        v.rel = 1.0;
        v.n_uni = n_uni;
        v.pressure = pressure;
        v.thump_amp = 1.0;
        v.thump_sweep = 1.0;
        v.crack = 1.0;
        v.kick = 1.0;
        v.sub_dec = 1.0;
        for j in 0..n_uni {
            let x = j as f32 / (n_uni - 1) as f32 * 2.0 - 1.0;
            v.det[j] = x;
            // pan alternates with detune so the left side is not simply the flat half of the stack
            let p = x * if j % 2 == 0 { 0.9 } else { -0.9 };
            let a = (p + 1.0) * PI * 0.25;
            v.pan[j] = (a.cos(), a.sin());
            v.saws[j].phase = self.rng.unit();
            v.drift[j] = self.rng.unit();
        }
        v.sub_ph = 0.0;
        v.twin_ph = 0.25;
        self.voices[k] = v;
        self.last_note = note;
    }

    fn note_off(&mut self, src: Src) {
        for v in self.voices.iter_mut() {
            if v.on && v.gate && v.src == src {
                v.gate = false;
            }
        }
    }

    fn release_score(&mut self) {
        self.note_off(Src::Score);
    }

    fn score_chord(&mut self, b: &Block) {
        self.release_score();
        let (off, minor) = PROGRESSIONS[b.prog].1[self.score_step % 8];
        let (notes, count) = chord_notes(self.score_root + off as f32, minor, b.chord);
        let pressure = self.max_pressure_now;
        for n in notes.iter().take(count) {
            self.note_on(Src::Score, *n, pressure, b);
        }
    }

    pub fn start_riser(&mut self, b: &Block, len: f32, note: f32, hit_at_end: bool) {
        self.riser.active = true;
        self.riser.t = 0.0;
        self.riser.len = len.max(0.2);
        self.riser.note = note;
        self.riser.hit_at_end = hit_at_end;
        self.riser.fade = 1.0;
        let _ = b;
    }

    /// The events of one block: pads, routed notes, L1 (DROP) and the stick click (PRE-ROLL). `edges` are the routed
    /// notes that started (velocity > 0) or ended since the last block.
    pub fn events(&mut self, b: &Block, pads: &[f32; PADS], edges: &[(u8, u8)], l1: bool, click: bool, transpose: f32) {
        self.max_pressure_now = pads.iter().fold(0.0f32, |m, p| m.max(*p));
        for (i, p) in pads.iter().enumerate() {
            let down = *p > 0.02;
            let note = b.root + crate::app::music_scales::degree(b.scale, crate::pad_order::rank(i)) as f32 + transpose;
            let key = (note.round() as i32).clamp(0, 127) as usize;
            if down && !self.pads_down[i] {
                self.held[key] = true;
                if !b.score {
                    self.note_on(Src::Pad(i as u8), note, *p, b);
                }
            } else if !down && self.pads_down[i] {
                self.held[key] = false;
                self.note_off(Src::Pad(i as u8));
            }
            self.pads_down[i] = down;
            if down {
                for v in self.voices.iter_mut() {
                    if v.gate && v.src == Src::Pad(i as u8) {
                        v.pressure = *p;
                    }
                }
            }
        }
        for (n, vel) in edges {
            let note = *n as f32 + transpose;
            if *vel > 0 {
                self.held[*n as usize] = true;
                if !b.score {
                    self.note_on(Src::Key(*n), note, *vel as f32 / 127.0, b);
                }
            } else {
                self.held[*n as usize] = false;
                self.note_off(Src::Key(*n));
            }
        }
        // the score follows the lowest held note
        let lowest = self.held.iter().position(|h| *h).map(|n| n as f32);
        match (b.score, lowest) {
            (true, Some(root)) => {
                if !self.score_on {
                    self.score_on = true;
                    self.score_step = 0;
                    self.score_pos = 0;
                    self.score_root = root;
                    self.score_chord(b);
                } else {
                    self.score_root = root; // taken up at the next step
                }
            }
            _ => {
                if self.score_on {
                    self.score_on = false;
                    self.release_score();
                }
            }
        }
        if !b.score {
            self.release_score();
        }
        if l1 && !self.l1 {
            for v in self.voices.iter_mut() {
                if v.on {
                    v.drop_age = Some(0);
                    v.drop_oct = b.drop;
                }
            }
        }
        self.l1 = l1;
        if click {
            let note = self.last_note;
            self.start_riser(b, b.rise_len * b.time_scale().min(1.5), note, true);
        }
    }

    /// The platter's speed against its nominal 33 1/3 rpm (1 = in tune, 0 = stopped), from the UI thread.
    pub fn set_speed_target(&mut self, s: f32) {
        self.speed_target = if s.is_finite() { s.clamp(0.0, 2.0) } else { 1.0 };
    }

    fn control(&mut self, b: &Block) {
        let fs = self.fs;
        let cr = CR as f32;
        self.speed += (self.speed_target - self.speed) * coef(0.02, fs / cr);
        let r = self.speed;
        let ts = b.time_scale();
        let dark = 2f32.powf(-2.5 * b.dread);
        let spread = b.spread * (1.0 + 1.5 * b.dread);
        let drift_ct = 8.0 * b.dread;
        let beat_hz = 0.25 + 1.0 * b.dread;
        for v in self.voices.iter_mut() {
            if !v.on {
                continue;
            }
            let t = v.age as f32 / fs;
            let mut semis = 0.0;
            if let Some(a) = v.drop_age {
                semis -= 12.0 * v.drop_oct * fall_curve(a as f32 / fs / b.fall_time.max(0.05));
            }
            let fnote = mtof(v.note + semis);
            // SUB: its own fall and the boom's kick (+1 octave at full Boom, gone in about 30 ms)
            let sub_semis = -12.0 * b.sub_fall * fall_curve(t / b.fall_time.max(0.05)) + 12.0 * b.boom * v.kick;
            let sub_hz = (fnote * 2f32.powf(sub_semis / 12.0) * r).max(b.floor);
            v.sub_hz = sub_hz;
            v.sub_dt = sub_hz / fs;
            v.twin_dt = (sub_hz + beat_hz * b.dread.min(1.0)) / fs;
            // BRAAM
            let fb = fnote * 2f32.powf(b.body_oct / 12.0) * r;
            for j in 0..v.n_uni {
                v.drift[j] += (0.05 + 0.017 * j as f32) * cr / fs;
                if v.drift[j] >= 1.0 {
                    v.drift[j] -= 1.0;
                }
                let ct = spread * v.det[j] + drift_ct * (v.drift[j] * TAU).sin();
                v.dt[j] = (fb * 2f32.powf(ct / 1200.0)).max(b.floor) / fs;
            }
            let open = b.open * ts;
            v.fenv = fall_curve(t / open.max(0.01));
            let cut = cutoff_hz(b.cutoff) * dark * (fb.max(20.0) / 110.0).sqrt() * 2f32.powf(b.env_amt * 7.0 * v.fenv + v.pressure * b.pressure * 3.0) * r.max(0.05);
            let cut = cut.clamp(20.0, 18_000.0);
            for l in v.ladder.iter_mut() {
                l.set(cut, b.reso, fs);
            }
            // IMPACT: the thump's pitch
            v.thump_dt = (b.thump * (1.0 + 3.0 * v.thump_sweep) * r).max(b.floor) / fs;
        }
        // the bus filters
        let vowel = (b.vowel + 0.5 * b.dread).min(1.0);
        for k in 0..3 {
            let (f, g) = formant(vowel, k);
            self.formant_g[k] = g;
            for ch in 0..2 {
                self.formant[ch][k].set((f * r.max(0.05)).max(40.0), 5.0 + 2.0 * k as f32, fs);
            }
        }
        for ch in 0..2 {
            self.air_bp[ch].set(b.air_tone * (0.6 + 0.4 * r), 1.2, fs);
            self.grit_hp[ch].set(b.grit_hp, if ch == 0 { 0.541 } else { 1.307 }, fs);
            self.xo_lp[ch].set(b.xover, 0.707, fs);
            for k in 0..2 {
                self.xo_hp[ch][k].set(b.xover, 0.707, fs);
            }
            for k in 0..4 {
                self.safety[ch][k].set(b.floor, BW8_Q[k], fs);
            }
        }
        if self.riser.active {
            let x = (self.riser.t / self.riser.len).min(1.0);
            let f = 150.0 * 2f32.powf(5.3 * x);
            for s in self.riser.bp.iter_mut() {
                s.set(f, 2.0, fs);
            }
        }
        let decay = b.decay * (0.6 + 0.8 * b.size);
        let damp = 6500.0 * 2f32.powf(-1.5 * b.dread);
        if (decay - self.fdn_set.0).abs() > 0.01 || (damp - self.fdn_set.1).abs() > 1.0 {
            self.fdn.set(decay, damp, fs);
            self.fdn_set = (decay, damp);
        }
    }

    /// Renders one block into `l` and `r` (each `frames` long).
    pub fn render(&mut self, b: &Block, l: &mut [f32], r: &mut [f32]) {
        let fs = self.fs;
        let ts = b.time_scale();
        let rel_k = (-6.9 / (b.release.max(0.05) * fs)).exp();
        let attack = (b.attack * ts).max(0.002);
        let swell = (b.swell * ts).max(0.01);
        let sub_tau = 0.2 + 2.5 * b.boom;
        let sub_k = (-1.0 / (sub_tau * fs)).exp();
        let sub_sus = 1.0 - b.boom;
        let kick_k = (-1.0 / (0.03 * fs)).exp();
        let sweep_k = (-1.0 / (0.035 * fs)).exp();
        let thump_k = (-1.0 / (b.hit_decay.max(0.02) * fs)).exp();
        let crack_k = (-1.0 / (0.012 * fs)).exp();
        let imp = 0.25 + 1.5 * b.impact;
        let boom_drive = 1.0 + 2.0 * b.boom;
        let boom_norm = 1.0 / soft(boom_drive);
        let twin = 0.9 * b.dread;
        let grit_pre = 1.0 + 15.0 * b.drive;
        let fold_pre = 0.5 * (1.0 + 3.0 * b.fold);
        let sm = coef(0.05, fs);
        let size_t = b.size;
        let width_t = (b.width * (0.6 + 0.8 * b.size)).min(1.0);
        let send_t = (b.reverb * (0.4 + 1.2 * b.size)).min(1.0);
        // Output: silent at 0, unity at 50 %, +6 dB at full; the glue and the limiter keep it safe
        let out_t = 2.0 * b.output;
        let thr = -10.0 - 10.0 * b.impact;
        let ratio = 1.5 + 3.0 * b.impact;
        let lim_rel = coef(0.15, fs);
        let dc_r = 1.0 - 2.0 * PI * 5.0 / fs;
        let shot_len = (2.0 * fs) as u64;
        let step_len = (b.step * fs) as u64;
        let rise_pre = ((b.rise_len * ts.min(1.5)).min(b.step * 0.9) * fs) as u64;
        for i in 0..l.len() {
            if self.n % CR == 0 {
                self.control(b);
            }
            self.n += 1;
            // the score clock
            if self.score_on {
                self.score_pos += 1;
                if b.rise > 0.0 && step_len > rise_pre && self.score_pos == step_len - rise_pre {
                    let note = self.score_root + PROGRESSIONS[b.prog].1[(self.score_step + 1) % 8].0 as f32;
                    self.start_riser(b, rise_pre as f32 / fs, note, false);
                }
                if self.score_pos >= step_len {
                    self.score_pos = 0;
                    self.score_step = (self.score_step + 1) % 8;
                    self.score_chord(b);
                }
            }
            self.size_s += (size_t - self.size_s) * sm;
            self.width_s += (width_t - self.width_s) * sm;
            self.send_s += (send_t - self.send_s) * sm;
            self.out_s += (out_t - self.out_s) * sm;
            let tape = {
                let x = (self.speed / 0.15).clamp(0.0, 1.0);
                x * x * (3.0 - 2.0 * x)
            };
            let (mut bl, mut br, mut sub_bus, mut grit_bus, mut air_amp, mut crack_amp) = (0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32);
            let mut lay = [0.0f32; 6];
            for v in self.voices.iter_mut() {
                if !v.on {
                    continue;
                }
                let t = v.age as f32 / fs;
                v.age += 1;
                if let Some(a) = v.drop_age.as_mut() {
                    *a += 1;
                }
                if v.src == Src::Shot && v.gate {
                    v.shot_left += 1;
                    if v.shot_left >= shot_len {
                        v.gate = false;
                    }
                }
                if !v.gate {
                    v.rel *= rel_k;
                }
                let g = v.rel * tape;
                // SUB
                let s1 = sub_wave(v.sub_ph, b.sub_shape);
                let s2 = sub_wave(v.twin_ph, b.sub_shape);
                v.sub_ph += v.sub_dt;
                if v.sub_ph >= 1.0 {
                    v.sub_ph -= 1.0;
                }
                v.twin_ph += v.twin_dt;
                if v.twin_ph >= 1.0 {
                    v.twin_ph -= 1.0;
                }
                v.kick *= kick_k;
                v.sub_dec *= sub_k;
                let sub_env = (t / 0.004).min(1.0) * (sub_sus + (1.0 - sub_sus) * v.sub_dec);
                let mut s = (s1 + twin * s2) / (1.0 + twin);
                if b.boom > 0.0 {
                    s = soft(s * boom_drive) * boom_norm;
                }
                let sub = s * sub_env * b.sub * 0.55;
                // BRAAM
                let (mut xl, mut xr) = (0.0, 0.0);
                for j in 0..v.n_uni {
                    let w = v.saws[j].next(v.dt[j]);
                    xl += w * v.pan[j].0;
                    xr += w * v.pan[j].1;
                }
                let norm = 1.0 / (v.n_uni as f32).sqrt();
                let body_env = (t / attack).min(1.0);
                let yl = v.ladder[0].tick(soft(xl * norm * 0.8));
                let yr = v.ladder[1].tick(soft(xr * norm * 0.8));
                let body_g = body_env * b.body * 0.45;
                let (yl, yr) = (yl * body_g, yr * body_g);
                // GRIT
                let gi = (sub + 0.5 * (yl + yr)) * grit_pre;
                let gr = soft(gi) * (1.0 - b.fold) + fold(gi * fold_pre) * b.fold;
                let grit = gr * b.grit * 0.3 * body_env.max(sub_env);
                // AIR (the envelope; the noise is shared on the bus)
                let air = (t / swell).min(1.0) * b.air;
                // IMPACT
                v.thump_sweep *= sweep_k;
                v.thump_amp *= thump_k;
                v.crack *= crack_k;
                let thump = (v.thump_ph * TAU).sin() * v.thump_amp * b.hit * imp * 0.7;
                v.thump_ph += v.thump_dt;
                if v.thump_ph >= 1.0 {
                    v.thump_ph -= 1.0;
                }
                sub_bus += (sub + thump) * g;
                bl += yl * g;
                br += yr * g;
                grit_bus += grit * g;
                air_amp += air * g;
                crack_amp += v.crack * b.crack * imp * g;
                lay[0] = lay[0].max((sub * g).abs());
                lay[1] = lay[1].max((yl * g).abs().max((yr * g).abs()));
                lay[2] = lay[2].max((grit * g).abs());
                lay[3] = lay[3].max(air * g * 0.3);
                lay[4] = lay[4].max((thump * g).abs());
                v.level = v.level.max((sub + yl).abs()) * 0.9995;
                if !v.gate && v.rel < 1.0e-4 {
                    v.on = false;
                    v.ladder[0].reset();
                    v.ladder[1].reset();
                }
            }
            // the bus
            self.anti = -self.anti;
            let nl = self.noise_l.bipolar();
            let nr = self.noise_r.bipolar();
            let nm = self.rng.bipolar();
            // the brass bark: the vowel formants of the body
            let mut barkl = 0.0;
            let mut barkr = 0.0;
            for k in 0..3 {
                barkl += self.formant[0][k].bp(bl + self.anti) * self.formant_g[k];
                barkr += self.formant[1][k].bp(br + self.anti) * self.formant_g[k];
            }
            let bodyl = bl + 2.0 * b.bark * barkl;
            let bodyr = br + 2.0 * b.bark * barkr;
            let mut grit = { let t = self.grit_hp[0].hp(grit_bus + self.anti); self.grit_hp[1].hp(t) };
            grit = self.grit_lp.lp(grit);
            let airl = self.air_bp[0].bp(nl) * air_amp * 0.3;
            let airr = self.air_bp[1].bp(nr) * air_amp * 0.3;
            let crack = self.crack_hp.hp(nm) * crack_amp * 0.3;
            // the riser: band-passed noise and a rising saw under a time-reversed decay, so it swells into the hit
            let (mut rl, mut rr) = (0.0, 0.0);
            if self.riser.active {
                let x = self.riser.t / self.riser.len;
                let amp = if x <= 1.0 {
                    b.rise.max(0.15) * 0.6 * ((x - 1.0) * 4.0).exp()
                } else {
                    self.riser.fade *= (-1.0 / (0.004 * fs)).exp();
                    b.rise.max(0.15) * 0.6 * self.riser.fade
                };
                let tone = self.riser.saw.next(mtof(self.riser.note + 12.0 + 24.0 * x.min(1.0)) * self.speed / fs);
                rl = self.riser.bp[0].bp(0.8 * nl + 0.3 * tone) * amp * tape;
                rr = self.riser.bp[1].bp(0.8 * nr + 0.3 * tone) * amp * tape;
                lay[5] = amp;
                self.riser.t += 1.0 / fs;
                if x > 1.0 && self.riser.hit_at_end {
                    self.riser.hit_at_end = false;
                    let note = self.riser.note;
                    self.note_on(Src::Shot, note, 0.0, b);
                }
                if x > 1.0 && self.riser.fade < 1.0e-3 {
                    self.riser.active = false;
                }
            }
            let dl = sub_bus + bodyl + grit + airl + crack + rl;
            let dr = sub_bus + bodyr + grit + airr + crack + rr;
            // reverb, sent through 180 Hz so the sub stays dry
            let sl = { let t = self.send_hp[0][0].hp(dl); self.send_hp[0][1].hp(t) };
            let sr = { let t = self.send_hp[1][0].hp(dr); self.send_hp[1][1].hp(t) };
            let (wl, wr) = self.fdn.tick(sl * self.send_s, sr * self.send_s);
            let ml = dl + wl + self.anti;
            let mr = dr + wr + self.anti;
            // the Linkwitz-Riley crossover: two cascaded Butterworth halves each way
            let mid = 0.5 * (ml + mr);
            let low = { let t = self.xo_lp[0].lp(mid); self.xo_lp[1].lp(t) };
            let hl = { let t = self.xo_hp[0][0].hp(ml); self.xo_hp[0][1].hp(t) };
            let hr = { let t = self.xo_hp[1][0].hp(mr); self.xo_hp[1][1].hp(t) };
            let (el, er) = self.ens.tick(0.5 * (hl + hr), fs);
            let w = self.width_s;
            let hl2 = hl * (1.0 - 0.5 * w) + w * el;
            let hr2 = hr * (1.0 - 0.5 * w) + w * er;
            let mut ol = low + hl2;
            let mut or = low + hr2;
            // the safety floor
            for k in 0..4 {
                ol = self.safety[0][k].hp(ol);
                or = self.safety[1][k].hp(or);
            }
            ol = self.dc[0].tick(ol, dc_r) * self.out_s;
            or = self.dc[1].tick(or, dc_r) * self.out_s;
            let gg = self.glue.tick(ol, or, thr, ratio, fs);
            let (ll, lr) = self.limiter.tick(ol * gg, or * gg, lim_rel);
            let ll = ll.clamp(-0.98, 0.98);
            let lr = lr.clamp(-0.98, 0.98);
            l[i] = if ll.is_finite() { ll } else { 0.0 };
            r[i] = if lr.is_finite() { lr } else { 0.0 };
            // meters
            self.low_m = self.low_m.max(low.abs());
            self.high_m = self.high_m.max(hl2.abs().max(hr2.abs()));
            self.side_m = self.side_m.max((0.5 * (hl2 - hr2)).abs());
            self.peak = self.peak.max(l[i].abs().max(r[i].abs()));
            for k in 0..6 {
                self.meter[k] = self.meter[k].max(lay[k]);
            }
        }
    }

    /// Publishes the meters for the screens, then lets them fall.
    pub fn publish(&mut self, scope: &[crate::util::AtomicF32]) {
        let fall = |slot: &crate::util::AtomicF32, v: f32| slot.set(v.max(slot.get() * 0.85).min(4.0));
        scope[S_GLUE].set((self.glue.reduction_db() / 24.0).clamp(0.0, 1.0));
        scope[S_LIMIT].set(1.0 - self.limiter.gain());
        fall(&scope[S_PEAK], self.peak);
        scope[S_RISER].set(if self.riser.active { (self.riser.t / self.riser.len).min(1.0) } else { 0.0 });
        scope[S_STEP].set(if self.score_on { self.score_step as f32 } else { -1.0 });
        scope[S_VOICES].set(self.sounding() as f32);
        scope[S_SPEED].set(self.speed);
        // the sub of the lowest held note (a released tail is not what is being played); the newest voice when none is held
        let held = self.voices.iter().filter(|v| v.on && v.gate).fold(None::<&Voice>, |m, v| match m {
            Some(m) if m.note <= v.note => Some(m),
            _ => Some(v),
        });
        let newest = self.voices.iter().filter(|v| v.on).fold(None::<&Voice>, |m, v| match m {
            Some(m) if m.age <= v.age => Some(m),
            _ => Some(v),
        });
        let sub = held.or(newest).map(|v| v.sub_hz).unwrap_or(0.0);
        scope[S_SUBHZ].set(sub);
        scope[S_FENV].set(self.voices.iter().filter(|v| v.on).map(|v| v.fenv).fold(0.0, f32::max));
        fall(&scope[S_LOW], self.low_m);
        fall(&scope[S_HIGH], self.high_m);
        fall(&scope[S_SIDE], self.side_m);
        for k in 0..6 {
            fall(&scope[S_LAYERS + k], self.meter[k]);
        }
        self.meter = [0.0; 6];
        self.low_m = 0.0;
        self.high_m = 0.0;
        self.side_m = 0.0;
        self.peak = 0.0;
    }
}

/// The sub's wave at `ph`: a pure sine, blended toward a triangle by `shape` (a triangle's harmonics fall at 12 dB an
/// octave, so at sub pitches its aliasing is negligible without band-limiting).
#[inline]
fn sub_wave(ph: f32, shape: f32) -> f32 {
    let s = (ph * TAU).sin();
    if shape <= 0.0 {
        return s;
    }
    let tri = if ph < 0.25 {
        4.0 * ph
    } else if ph < 0.75 {
        2.0 - 4.0 * ph
    } else {
        4.0 * ph - 4.0
    };
    s + (tri - s) * shape
}

/// The audio-thread half of the app: the shared `Audio` plumbing (notes, jacks, bus, fader) and the engine.
pub struct Processor {
    pub audio: Audio,
    pub engine: Engine,
    pub speed: std::sync::Arc<crate::util::AtomicF32>,
    rate: f32,
    l: Vec<f32>,
    r: Vec<f32>,
}

/// The largest block rendered in one go; a longer host block is done in pieces.
const CHUNK: usize = 1024;

impl Processor {
    pub fn new(audio: Audio, speed: std::sync::Arc<crate::util::AtomicF32>) -> Processor {
        Processor { audio, engine: Engine::new(48_000.0), speed, rate: 48_000.0, l: vec![0.0; CHUNK], r: vec![0.0; CHUNK] }
    }
}

impl crate::audio::AudioProcessor for Processor {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        let channels = channels.max(1);
        if sample_rate != self.rate && sample_rate > 1000.0 {
            self.engine.set_rate(sample_rate);
            self.rate = sample_rate;
        }
        // the stick pushes Dread (x) and Size (y), the five macros take their modulation inputs
        let c = self.audio.controls((DREAD, Some(1)), (SIZE, Some(0)));
        let m = [(c.joy_y + 1.0) * 0.5, (c.joy_x + 1.0) * 0.5, self.audio.effective(IMPACT, 0.0, Some(2)), self.audio.effective(RISE, 0.0, Some(3)), self.audio.effective(DROP, 0.0, Some(4))];
        let mut b = Block::read(&self.audio.params, m);
        // pad pressure grows the Size as well as opening the filter (per voice, in the engine)
        b.size = (b.size + 0.5 * b.pressure * c.pads.iter().fold(0.0f32, |a, p| a.max(*p))).min(1.0);
        let root = b.root.round().clamp(0.0, 127.0) as u8;
        let mut edges = [(0u8, 0u8); 128];
        let mut ne = 0;
        self.audio.key_edges(root, |n, v| {
            if ne < edges.len() {
                edges[ne] = (n, v);
                ne += 1;
            }
        });
        let transpose = self.audio.transpose();
        self.engine.set_speed_target(self.speed.get());
        self.engine.events(&b, &c.pads, &edges[..ne], c.l1, c.r1, transpose);
        let frames = buffer.len() / channels;
        let mut done = 0;
        while done < frames {
            let n = (frames - done).min(CHUNK);
            self.engine.render(&b, &mut self.l[..n], &mut self.r[..n]);
            for k in 0..n {
                let f = &mut buffer[(done + k) * channels..(done + k + 1) * channels];
                if channels == 1 {
                    f[0] = 0.5 * (self.l[k] + self.r[k]);
                } else {
                    f[0] = self.l[k];
                    f[1] = self.r[k];
                    for x in f.iter_mut().skip(2) {
                        *x = 0.0;
                    }
                }
            }
            done += n;
        }
        self.engine.publish(&self.audio.scope);
        crate::apps::szyk_kit::capture(&self.audio.scope[S_WAVE..S_WAVE + WAVE], buffer, channels, WAVE_STEP);
        self.audio.finish(buffer, channels, S_LEVEL);
    }
}
