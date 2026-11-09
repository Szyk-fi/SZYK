//! SYLPH's voice engine: a source-filter vocal tract.
//!
//! The source is a glottal pulse (a Rosenberg shape whose derivative is what the lips radiate) with jitter, shimmer,
//! an adjustable open quotient (tension) and a spectral tilt, plus aspiration noise for breath. It runs through a
//! cascade of five formant resonators whose centre frequencies glide from phoneme to phoneme, a notch that makes
//! the nose for m and n, and a separate band of noise for s, sh, f and the bursts of p, t, k. A syllable is a list of
//! segments (onset consonants, vowel, optional second vowel, coda); each segment sets the targets the tract glides to,
//! which is what makes the vowels run into each other instead of switching. Pitch glides toward the note
//! (portamento, or a fast snap for the auto-tune sound) with vibrato on top after an onset delay.
//!
//! Nothing here allocates, locks or waits: the voices are fixed arrays, and `render` is plain arithmetic.
use super::phonemes::{Kind, Syl, NONE, PHS};
use std::f32::consts::{PI, TAU};

pub const NVOICES: usize = 4;
/// Controls (formant coefficients, pitch, segments) are updated every this many samples.
pub const CTRL: usize = 16;

#[derive(Clone, Copy)]
pub struct VoiceType {
    pub name: &'static str,
    /// Vocal-tract length factor (formant scale) before the Gender control.
    pub shift: f32,
    /// Spectral tilt: the cutoff the glottal source is low-passed with.
    pub tilt_hz: f32,
    /// Open quotient of the glottal pulse (higher is breathier and softer).
    pub oq: f32,
    pub breath: f32,
    /// Formant bandwidth scale.
    pub bw: f32,
    /// Multiplies the vibrato depth.
    pub vib: f32,
    pub jitter: f32,
    pub robot: bool,
}

pub const TYPES: [VoiceType; 6] = [
    VoiceType { name: "Bright", shift: 1.10, tilt_hz: 7500.0, oq: 0.45, breath: 0.04, bw: 0.9, vib: 1.0, jitter: 0.004, robot: false },
    VoiceType { name: "Soft", shift: 1.05, tilt_hz: 3200.0, oq: 0.66, breath: 0.20, bw: 1.2, vib: 0.8, jitter: 0.006, robot: false },
    VoiceType { name: "Deep", shift: 0.86, tilt_hz: 4200.0, oq: 0.52, breath: 0.05, bw: 1.0, vib: 0.7, jitter: 0.005, robot: false },
    VoiceType { name: "Child", shift: 1.38, tilt_hz: 8500.0, oq: 0.5, breath: 0.07, bw: 1.1, vib: 0.5, jitter: 0.007, robot: false },
    VoiceType { name: "Robot", shift: 1.0, tilt_hz: 9500.0, oq: 0.38, breath: 0.0, bw: 0.6, vib: 0.0, jitter: 0.0, robot: true },
    VoiceType { name: "Glass", shift: 1.22, tilt_hz: 9000.0, oq: 0.78, breath: 0.12, bw: 0.8, vib: 1.1, jitter: 0.003, robot: false },
];

/// The settings one block of audio is rendered with (read once per block from the shared controls).
#[derive(Clone, Copy)]
pub struct Params {
    pub vtype: usize,
    /// 0..1: how long the vocal tract is (0 big, 1 small).
    pub gender: f32,
    pub breath: f32,
    pub tension: f32,
    pub vib_depth: f32,
    pub vib_rate: f32,
    pub vib_delay: f32,
    /// Portamento time constant in seconds.
    pub glide: f32,
    pub bright: f32,
    /// Consonant length factor.
    pub consonant: f32,
    pub choir: f32,
    pub snap: f32,
    pub mono: bool,
    pub transpose: i32,
}

impl Default for Params {
    fn default() -> Self {
        Params { vtype: 0, gender: 0.5, breath: 0.2, tension: 0.5, vib_depth: 0.4, vib_rate: 5.5, vib_delay: 0.25, glide: 0.04, bright: 0.5, consonant: 1.0, choir: 0.0, snap: 0.0, mono: false, transpose: 0 }
    }
}

#[derive(Clone, Copy, Default)]
struct Seg {
    f: [f32; 3],
    voice: f32,
    noise: f32,
    nhz: f32,
    nbw: f32,
    asp: f32,
    nasal: f32,
    /// Length in ms; 0 = hold until the note ends.
    ms: f32,
    /// How fast the tract glides to this segment (ms time constant).
    trans: f32,
    /// The phoneme this segment shows (for the display).
    ph: u8,
}

const MAX_SEGS: usize = 12;
/// A note-off waits until the vowel has sounded at least this long.
const MIN_VOWEL_S: f32 = 0.06;

#[derive(Clone, Copy, Default)]
struct Reso {
    a: f32,
    b: f32,
    c: f32,
    y1: f32,
    y2: f32,
}

impl Reso {
    fn set(&mut self, f: f32, bw: f32, sr: f32) {
        let f = f.clamp(40.0, sr * 0.45);
        let r = (-PI * bw.max(10.0) / sr).exp();
        self.c = -r * r;
        self.b = 2.0 * r * (TAU * f / sr).cos();
        self.a = 1.0 - self.b - self.c;
    }
    #[inline]
    fn run(&mut self, x: f32) -> f32 {
        let y = self.a * x + self.b * self.y1 + self.c * self.y2;
        self.y2 = self.y1;
        self.y1 = y;
        y
    }
}

/// RBJ biquad (band-pass or notch).
#[derive(Clone, Copy, Default)]
struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    x1: f32,
    x2: f32,
    y1: f32,
    y2: f32,
}

impl Biquad {
    fn set(&mut self, notch: bool, f: f32, q: f32, sr: f32) {
        let f = f.clamp(60.0, sr * 0.45);
        let w = TAU * f / sr;
        let alpha = w.sin() / (2.0 * q.max(0.2));
        let cw = w.cos();
        let a0 = 1.0 + alpha;
        if notch {
            self.b0 = 1.0 / a0;
            self.b1 = -2.0 * cw / a0;
            self.b2 = 1.0 / a0;
        } else {
            self.b0 = alpha / a0;
            self.b1 = 0.0;
            self.b2 = -alpha / a0;
        }
        self.a1 = -2.0 * cw / a0;
        self.a2 = (1.0 - alpha) / a0;
    }
    #[inline]
    fn run(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.b1 * self.x1 + self.b2 * self.x2 - self.a1 * self.y1 - self.a2 * self.y2;
        self.x2 = self.x1;
        self.x1 = x;
        self.y2 = self.y1;
        self.y1 = y;
        y
    }
}

#[inline]
fn flush(x: f32) -> f32 {
    if x.abs() < 1e-18 { 0.0 } else { x }
}

/// A tiny deterministic noise source (xorshift), -1..1.
#[inline]
fn noise(state: &mut u32) -> f32 {
    let mut x = *state;
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    *state = x;
    (x as f32 / u32::MAX as f32) * 2.0 - 1.0
}

pub const FLAG_SCOOP: u8 = 1;
pub const FLAG_FALL: u8 = 2;

#[derive(Clone, Copy)]
struct Voice {
    active: bool,
    gate: bool,
    note: i32,
    age: u64,
    vel: f32,
    flags: u8,
    pan: f32,
    cur_note: f32,
    tgt_note: f32,
    t: u32,
    vib_ph: f32,
    ph: [f32; 3],
    rng: u32,
    jit: f32,
    shim: f32,
    segs: [Seg; MAX_SEGS],
    nseg: usize,
    seg_i: usize,
    seg_left: i64,
    coda_at: usize,
    vowel_t: u32,
    off_pending: bool,
    len_left: i64,
    cur: Seg,
    res: [Reso; 5],
    notch: Biquad,
    nbp: Biquad,
    tilt_y: f32,
    env: f32,
    releasing: bool,
}

impl Default for Voice {
    fn default() -> Self {
        Voice {
            active: false, gate: false, note: 0, age: 0, vel: 0.0, flags: 0, pan: 0.0, cur_note: 60.0, tgt_note: 60.0, t: 0, vib_ph: 0.0, ph: [0.0; 3], rng: 0x1234_5678, jit: 0.0, shim: 0.0,
            segs: [Seg::default(); MAX_SEGS], nseg: 0, seg_i: 0, seg_left: 0, coda_at: MAX_SEGS, vowel_t: 0, off_pending: false, len_left: -1,
            cur: Seg::default(), res: [Reso::default(); 5], notch: Biquad::default(), nbp: Biquad::default(), tilt_y: 0.0, env: 0.0, releasing: false,
        }
    }
}

fn vowel_seg(p: u8, trans: f32, ms: f32) -> Seg {
    let ph = &PHS[p as usize];
    Seg { f: ph.f, voice: 1.0, ms, trans, ph: p, ..Seg::default() }
}

/// Appends the segments of consonant `c` going into a vowel whose formants are `next`.
fn push_consonant(segs: &mut [Seg; MAX_SEGS], n: &mut usize, c: u8, next: [f32; 3], scale: f32) {
    let ph = PHS[c as usize];
    let mut put = |s: Seg, n: &mut usize| {
        if *n < MAX_SEGS - 3 {
            segs[*n] = s;
            *n += 1;
        }
    };
    let ms = ph.ms * scale;
    match ph.kind {
        Kind::Nasal => put(Seg { f: ph.f, voice: 0.85, nasal: ph.nasal, ms, trans: 22.0, ph: c, ..Seg::default() }, n),
        Kind::Liquid => put(Seg { f: ph.f, voice: 0.95, ms, trans: if ph.ms < 40.0 { 9.0 } else { 18.0 }, ph: c, ..Seg::default() }, n),
        Kind::Glide => put(Seg { f: ph.f, voice: 1.0, ms, trans: 20.0, ph: c, ..Seg::default() }, n),
        Kind::Aspirate => put(Seg { f: next, voice: 0.0, asp: 0.9, ms, trans: 12.0, ph: c, ..Seg::default() }, n),
        Kind::Fric => put(Seg { f: ph.f, voice: if ph.voiced { 0.45 } else { 0.0 }, noise: ph.noise_amp, nhz: ph.noise_hz, nbw: ph.noise_bw, ms, trans: 10.0, ph: c, ..Seg::default() }, n),
        Kind::Stop => {
            put(Seg { f: next, voice: if ph.voiced { 0.2 } else { 0.0 }, ms: 0.55 * ms, trans: 5.0, ph: c, ..Seg::default() }, n);
            put(Seg { f: next, voice: 0.0, noise: ph.noise_amp, nhz: ph.noise_hz, nbw: ph.noise_bw, ms: 12.0, trans: 2.5, ph: c, ..Seg::default() }, n);
            if !ph.voiced {
                put(Seg { f: next, voice: 0.0, asp: 0.7, ms: 22.0 * scale, trans: 5.0, ph: c, ..Seg::default() }, n);
            }
        }
        Kind::Affr => {
            put(Seg { f: next, voice: if ph.voiced { 0.2 } else { 0.0 }, ms: 0.4 * ms, trans: 5.0, ph: c, ..Seg::default() }, n);
            put(Seg { f: ph.f, voice: if ph.voiced { 0.45 } else { 0.0 }, noise: ph.noise_amp, nhz: ph.noise_hz, nbw: ph.noise_bw, ms: 0.6 * ms, trans: 6.0, ph: c, ..Seg::default() }, n);
        }
        Kind::Vowel => {}
    }
}

#[inline]
fn pitch_hz(note: f32) -> f32 {
    440.0 * ((note - 69.0) / 12.0).exp2()
}

pub struct Engine {
    voices: [Voice; NVOICES],
    sr: f32,
    clock: u64,
    /// For the display: the formants and phoneme of the loudest voice, and its level.
    pub viz_f1: f32,
    pub viz_f2: f32,
    pub viz_env: f32,
    pub viz_ph: u8,
    pub viz_note: f32,
}

impl Engine {
    pub fn new(sr: f32) -> Self {
        let mut voices = [Voice::default(); NVOICES];
        for (i, v) in voices.iter_mut().enumerate() {
            v.rng = 0x9E37_79B9u32.wrapping_mul(i as u32 + 1) | 1;
            v.pan = [-0.25, 0.25, -0.55, 0.55][i];
        }
        Engine { voices, sr, clock: 0, viz_f1: 500.0, viz_f2: 1500.0, viz_env: 0.0, viz_ph: 0, viz_note: 60.0 }
    }

    pub fn set_sample_rate(&mut self, sr: f32) {
        self.sr = sr;
    }

    pub fn any_active(&self) -> bool {
        self.voices.iter().any(|v| v.active)
    }

    pub fn active_count(&self) -> usize {
        self.voices.iter().filter(|v| v.active).count()
    }

    /// Starts a sung syllable on `note` (a MIDI number). `len_s` is the note length when it is known (a sequenced
    /// note); live notes pass None and last until `note_off`.
    pub fn note_on(&mut self, note: i32, vel: f32, syl: &Syl, len_s: Option<f32>, flags: u8, p: &Params) {
        self.clock += 1;
        let idx = if p.mono {
            0
        } else {
            self.voices.iter().position(|v| !v.active).unwrap_or_else(|| self.voices.iter().enumerate().min_by_key(|(_, v)| v.age).map(|(i, _)| i).unwrap_or(0))
        };
        if p.mono {
            for v in self.voices.iter_mut().skip(1) {
                v.gate = false;
            }
        }
        let sr = self.sr;
        let v = &mut self.voices[idx];
        let was_active = v.active && v.env > 0.02;
        let target = (note + p.transpose) as f32;
        v.active = true;
        v.gate = true;
        v.releasing = false;
        v.note = note;
        v.age = self.clock;
        v.vel = vel.clamp(0.05, 1.0);
        v.flags = flags;
        v.tgt_note = target;
        if !was_active {
            v.cur_note = if flags & FLAG_SCOOP != 0 { target - 1.6 } else { target };
            v.env = 0.0;
            v.tilt_y = 0.0;
        } else if flags & FLAG_SCOOP != 0 {
            v.cur_note = target - 1.6;
        }
        v.t = 0;
        v.vib_ph = 0.0;
        v.vowel_t = 0;
        v.off_pending = false;
        // Build the segment list.
        let scale = p.consonant.clamp(0.3, 2.0);
        let mut n = 0usize;
        let nuc1 = PHS[syl.nuc[0] as usize].f;
        let mut segs = [Seg::default(); MAX_SEGS];
        for &c in syl.onset.iter() {
            if c != NONE {
                push_consonant(&mut segs, &mut n, c, nuc1, scale);
            }
        }
        let onset_ms: f32 = segs[..n].iter().map(|s| s.ms).sum();
        let mut coda_ms = 0.0;
        for &c in syl.coda.iter() {
            if c != NONE {
                coda_ms += PHS[c as usize].ms * scale;
            }
        }
        let diph = syl.nuc[1] != NONE;
        let vowel1_ms = if diph {
            match len_s {
                Some(l) => (0.55 * (l * 1000.0 - onset_ms - coda_ms)).max(40.0),
                None => 170.0,
            }
        } else {
            0.0
        };
        segs[n] = vowel_seg(syl.nuc[0], 38.0, vowel1_ms);
        n += 1;
        if diph {
            segs[n] = vowel_seg(syl.nuc[1], 85.0, 0.0);
            n += 1;
        }
        let coda_at = n;
        for &c in syl.coda.iter() {
            if c != NONE {
                let mut sub = [Seg::default(); MAX_SEGS];
                let mut m = 0usize;
                push_consonant(&mut sub, &mut m, c, PHS[syl.nuc[diph as usize] as usize].f, scale);
                for s in sub.iter().take(m) {
                    if n < MAX_SEGS {
                        segs[n] = *s;
                        n += 1;
                    }
                }
            }
        }
        v.segs = segs;
        v.nseg = n;
        v.coda_at = coda_at;
        v.seg_i = 0;
        v.seg_left = ms_to_samples(segs[0].ms, sr);
        if was_active {
            // Keep the tract where it is and glide to the new syllable.
        } else {
            v.cur = Seg { f: nuc1, voice: 0.0, trans: 10.0, ..segs[0] };
            v.cur.noise = 0.0;
            v.cur.asp = 0.0;
        }
        v.len_left = match len_s {
            Some(l) => (l * sr) as i64,
            None => -1,
        };
    }

    pub fn note_off(&mut self, note: i32) {
        for v in self.voices.iter_mut() {
            if v.active && v.gate && v.note == note && v.len_left < 0 {
                v.gate = false;
            }
        }
    }

    pub fn all_off(&mut self) {
        for v in self.voices.iter_mut() {
            v.gate = false;
            v.len_left = -1;
        }
    }

    /// Renders `frames` stereo frames into `out_l` / `out_r` (added to what is there).
    pub fn render(&mut self, out_l: &mut [f32], out_r: &mut [f32], p: &Params) {
        let sr = self.sr;
        let vt = TYPES[p.vtype.min(TYPES.len() - 1)];
        let frames = out_l.len();
        let shift = vt.shift * (0.80 + 0.5 * p.gender);
        let choir = p.choir.clamp(0.0, 1.0);
        let n_osc = if choir > 0.02 { 3 } else { 1 };
        let mut loud = -1.0f32;
        let mut done = 0;
        while done < frames {
            let n = CTRL.min(frames - done);
            for v in self.voices.iter_mut() {
                if !v.active {
                    continue;
                }
                // ---- control tick
                // Segment scheduling.
                if v.len_left >= 0 {
                    v.len_left -= n as i64;
                    if v.len_left < 0 {
                        v.gate = false;
                    }
                }
                let vowel_idx = v.coda_at.saturating_sub(1);
                let in_vowel = v.seg_i >= vowel_idx && v.seg_i < v.coda_at;
                if in_vowel {
                    v.vowel_t += n as u32;
                }
                if !v.gate && v.seg_i < v.coda_at {
                    // Note off: finish the vowel's minimum, then jump to the coda (or release).
                    if (v.vowel_t as f32) >= MIN_VOWEL_S * sr || v.seg_i < vowel_idx && v.t as f32 > MIN_VOWEL_S * sr * 2.0 {
                        v.seg_i = v.coda_at;
                        v.seg_left = if v.coda_at < v.nseg { ms_to_samples(v.segs[v.coda_at].ms, sr) } else { 0 };
                        v.releasing = v.coda_at >= v.nseg;
                    }
                } else if v.seg_left != i64::MAX {
                    v.seg_left -= n as i64;
                    if v.seg_left <= 0 {
                        v.seg_i += 1;
                        if v.seg_i < v.nseg {
                            v.seg_left = ms_to_samples(v.segs[v.seg_i].ms, sr);
                        } else {
                            v.releasing = true;
                        }
                    }
                }
                if v.seg_i >= v.nseg {
                    v.releasing = true;
                }
                let tgt = if v.seg_i < v.nseg { v.segs[v.seg_i] } else { Seg { f: v.cur.f, ..Seg::default() } };
                if v.seg_i < v.nseg && v.segs[v.seg_i].ms == 0.0 && v.seg_i < v.coda_at {
                    v.seg_left = i64::MAX;
                }
                // Glide the tract toward the target.
                let a = 1.0 - (-(n as f32) / (sr * 0.001 * tgt.trans.max(1.0))).exp();
                for k in 0..3 {
                    v.cur.f[k] += (tgt.f[k] - v.cur.f[k]) * a;
                }
                v.cur.voice += (tgt.voice - v.cur.voice) * a;
                v.cur.noise += (tgt.noise - v.cur.noise) * a.max(0.5);
                v.cur.asp += (tgt.asp - v.cur.asp) * a;
                v.cur.nasal += (tgt.nasal - v.cur.nasal) * a;
                if tgt.noise > 0.0 {
                    v.cur.nhz = tgt.nhz;
                    v.cur.nbw = tgt.nbw;
                }
                v.cur.ph = tgt.ph;
                // Pitch: portamento (or snap), vibrato after its onset delay, scoops and falls.
                let tau = if vt.robot { 0.002 } else { (p.glide * (1.0 - p.snap) + 0.004 * p.snap).max(0.002) };
                let ga = 1.0 - (-(n as f32) / (sr * tau)).exp();
                let mut goal = v.tgt_note;
                if v.flags & FLAG_FALL != 0 && !v.gate {
                    goal -= 3.0;
                }
                v.cur_note += (goal - v.cur_note) * ga;
                let mut semis = v.cur_note;
                let snap = if vt.robot { 1.0 } else { p.snap };
                if snap > 0.0 {
                    semis += (semis.round() - semis) * snap;
                }
                let t_s = v.t as f32 / sr;
                v.vib_ph = (v.vib_ph + p.vib_rate * (1.0 + 0.04 * (t_s * 2.3).sin()) * n as f32 / sr).fract();
                let vib_amt = ((t_s - p.vib_delay) / 0.3).clamp(0.0, 1.0) * p.vib_depth * vt.vib * 0.7;
                semis += vib_amt * (v.vib_ph * TAU).sin();
                v.jit += (noise(&mut v.rng) - v.jit) * 0.1;
                let f0 = pitch_hz(semis) * (1.0 + vt.jitter * v.jit * 4.0);
                // Envelope.
                let attack = 1.0 - (-(n as f32) / (sr * 0.012)).exp();
                let rel = 1.0 - (-(n as f32) / (sr * if v.releasing { 0.06 } else { 0.02 })).exp();
                let env_goal = if v.releasing || (!v.gate && v.seg_i >= v.coda_at && v.coda_at >= v.nseg) { 0.0 } else { 1.0 };
                v.env += (env_goal - v.env) * if env_goal > v.env { attack } else { rel };
                if v.releasing && v.env < 0.002 {
                    v.active = false;
                    v.env = 0.0;
                    continue;
                }
                // Formants and bandwidths.
                let br = (p.breath * 0.7 + vt.breath).clamp(0.0, 1.0);
                let bwm = vt.bw * (1.2 - 0.35 * p.tension) * (1.0 + 0.6 * br);
                let f = [v.cur.f[0] * shift, v.cur.f[1] * shift, v.cur.f[2] * shift, 3400.0 * shift.powf(0.6), 3900.0 * shift.powf(0.6)];
                let bw = [70.0 * bwm, 100.0 * bwm, 140.0 * bwm, 250.0, 330.0];
                for k in 0..5 {
                    v.res[k].set(f[k], bw[k], sr);
                }
                if v.cur.nasal > 0.01 {
                    v.notch.set(true, 900.0 + 0.3 * v.cur.f[1], 3.0, sr);
                }
                if v.cur.noise > 0.003 || tgt.noise > 0.0 {
                    v.nbp.set(false, v.cur.nhz.max(500.0), (v.cur.nhz / v.cur.nbw.max(300.0)).clamp(0.4, 6.0), sr);
                }
                let tilt = (vt.tilt_hz * (0.55 + 0.9 * p.bright) * (0.55 + 0.6 * v.vel)).clamp(800.0, sr * 0.45);
                let tilt_a = 1.0 - (-TAU * tilt / sr).exp();
                // A darker source is quieter; bring it back up so voices sit at one loudness, and stacked voices down.
                let comp = (4000.0 / tilt).sqrt().clamp(0.75, 2.2) * (oq_gain(vt.oq, p.tension)) * (500.0 / v.cur.f[0].max(150.0)).powf(0.8).clamp(0.6, 2.0) / (1.0 + 1.4 * choir).sqrt();
                let oq = (vt.oq * (1.18 - 0.5 * p.tension)).clamp(0.25, 0.9);
                let tp = 0.6 * oq;
                let tn = 0.4 * oq;
                let detune = [1.0f32, 1.0 + 0.006 + 0.004 * choir, 1.0 - 0.007 - 0.004 * choir];
                let wgt = [1.0f32, 0.7 * choir, 0.7 * choir];
                let amp = v.env * (0.45 + 0.55 * v.vel) * v.cur.voice.clamp(0.0, 1.0);
                let asp_level = (br * 0.45 + v.cur.asp * 0.9) * v.env.max(0.0);
                let noise_level = v.cur.noise * v.env;
                let nasal = v.cur.nasal;
                let fall_gain = if v.flags & FLAG_FALL != 0 && !v.gate { 0.7 } else { 1.0 };
                // ---- sample loop
                for i in 0..n {
                    let mut src = 0.0f32;
                    for k in 0..n_osc {
                        let hz = f0 * detune[k];
                        v.ph[k] += hz / sr;
                        if v.ph[k] >= 1.0 {
                            v.ph[k] -= 1.0;
                            if k == 0 {
                                v.shim += (noise(&mut v.rng) * 0.5 - v.shim) * 0.5;
                            }
                        }
                        let ph = v.ph[k];
                        let d = if ph < tp {
                            0.5 * PI / tp * (PI * ph / tp).sin()
                        } else if ph < tp + tn {
                            -PI * 0.5 / tn * (PI * 0.5 * (ph - tp) / tn).sin()
                        } else {
                            0.0
                        };
                        src += d * wgt[k];
                    }
                    let shimmer = 1.0 + (if vt.robot { 0.0 } else { 0.04 }) * v.shim;
                    v.tilt_y += tilt_a * (src * 0.12 * comp * shimmer - v.tilt_y);
                    let white = noise(&mut v.rng);
                    let mut x = v.tilt_y * amp + white * asp_level * 0.14;
                    for k in 0..5 {
                        x = v.res[k].run(x);
                    }
                    if nasal > 0.01 {
                        let nx = v.notch.run(x);
                        x += (nx - x) * nasal;
                    }
                    let mut y = x * OUT_GAIN;
                    if noise_level > 0.0005 {
                        y += v.nbp.run(white) * noise_level * NOISE_GAIN;
                    }
                    y *= fall_gain * (0.5 + 0.5 * v.vel);
                    let (gl, gr) = (1.0 - v.pan.max(0.0), 1.0 + v.pan.min(0.0));
                    out_l[done + i] += y * gl;
                    out_r[done + i] += y * gr;
                }
                for k in 0..5 {
                    v.res[k].y1 = flush(v.res[k].y1);
                    v.res[k].y2 = flush(v.res[k].y2);
                }
                v.notch.y1 = flush(v.notch.y1);
                v.notch.y2 = flush(v.notch.y2);
                v.nbp.y1 = flush(v.nbp.y1);
                v.nbp.y2 = flush(v.nbp.y2);
                v.tilt_y = flush(v.tilt_y);
                v.t = v.t.saturating_add(n as u32);
                if v.env > loud {
                    loud = v.env;
                    self.viz_f1 = f[0];
                    self.viz_f2 = f[1];
                    self.viz_env = v.env;
                    self.viz_ph = v.cur.ph;
                    self.viz_note = semis;
                }
            }
            done += n;
        }
        if loud < 0.0 {
            self.viz_env *= 0.9;
        }
    }
}

/// Output scale of the formant cascade (set so a sung vowel peaks near -8 dBFS).
pub const OUT_GAIN: f32 = 0.11;
pub const NOISE_GAIN: f32 = 0.08;

/// A more open glottis gives a weaker pulse, so open quotient is paid back in gain.
fn oq_gain(base: f32, tension: f32) -> f32 {
    ((base * (1.18 - 0.5 * tension)).clamp(0.25, 0.9) / 0.5).clamp(0.7, 1.8)
}

fn ms_to_samples(ms: f32, sr: f32) -> i64 {
    if ms <= 0.0 { i64::MAX } else { (ms * 0.001 * sr).max(1.0) as i64 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::apps::sylph::phonemes::{parse, Lang};

    pub const SR: f32 = 48_000.0;

    pub fn sing(syl: &str, note: i32, secs: f32, p: &Params) -> Vec<f32> {
        let mut e = Engine::new(SR);
        let s = parse(syl, Lang::English);
        e.note_on(note, 0.8, &s, None, 0, p);
        let n = (secs * SR) as usize;
        let (mut l, mut r) = (vec![0.0; n], vec![0.0; n]);
        e.render(&mut l, &mut r, p);
        l
    }

    #[test]
    fn a_sung_vowel_makes_finite_sound_in_a_sane_range() {
        let out = sing("a", 60, 0.6, &Params::default());
        assert!(out.iter().all(|x| x.is_finite()));
        let peak = out.iter().fold(0.0f32, |m, x| m.max(x.abs()));
        eprintln!("peak {peak}");
        assert!(peak > 0.02 && peak < 0.9, "peak {peak}");
    }
}
