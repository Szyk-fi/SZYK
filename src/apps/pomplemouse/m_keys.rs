//! ANALOG KEYS: an eight-voice hybrid. The oscillator is digital, a morphing wavetable (sine, saw, square, thin pulse,
//! vowel-like) read with band-limited mip levels and a detuned twin spread across the stereo field; the filter is an
//! overdriven analog-style two-pole. A motion lane of eight steps, locked to the tempo, sweeps the cutoff, the wave
//! position or the level so a held chord keeps moving. Inspired by the sound of the hybrid digital/analog keyboards
//! with motion sequencing.

use super::dsp::*;
use super::model::*;
use super::params::*;
use std::f32::consts::PI;
use std::sync::OnceLock;

slots! {
    WAVEPOS: amt("Wave", 0.3).g(0),
    POS_ENV: bi("Wave Env", 0.0).g(0),
    POS_LFO: amt("Wave LFO", 0.0).g(0),
    SUB: amt("Sub", 0.2).g(0),
    DETUNE: amt("Twin Detune", 0.3).g(0),
    CRUSH: amt("Digital", 0.0).g(0),
    CUTOFF: exp("Cutoff", 60.0, 16000.0, "Hz", 4000.0).g(1),
    RESO: amt("Resonance", 0.2).g(1),
    DRIVE: amt("Drive", 0.25).g(1),
    ENVAMT: bi("Filter Env", 0.35).g(1),
    ATTACK: time("Attack", 0.001, 4.0, 0.01).g(2).sl(),
    DECAY: time("Decay", 0.02, 6.0, 0.6).g(2).sl(),
    SUSTAIN: amt("Sustain", 0.6).g(2).sl(),
    RELEASE: time("Release", 0.02, 6.0, 0.4).g(2).sl(),
    MOTION: bi("Motion", 0.0).g(3),
    MOTION_DEST: pick("Motion Dest", &["CUTOFF", "WAVE", "BOTH", "LEVEL"], 2).g(3),
    MOTION_RATE: pick("Motion Rate", &["1/4", "1/8", "1/16", "1/32"], 2).g(3),
    MOTION_SMOOTH: amt("Motion Smooth", 0.4).g(3),
    MOTION_SHAPE: pick("Motion Lane", &["RAMP UP", "RAMP DOWN", "TRIANGLE", "ZIGZAG", "BOUNCE", "RANDOM A", "RANDOM B", "GATED"], 2).g(3),
    VEL: amt("Velocity", 0.4).g(4),
}

pub const FRAMES: usize = 32;
const TL: usize = 1024;
const LEVELS: usize = 3;
const HARM: [usize; LEVELS] = [64, 24, 8];
const N: usize = 8;

pub struct Wavetable {
    t: Vec<f32>,
}

fn bump(h: f32, c: f32, w: f32) -> f32 {
    (-((h - c) / w).powi(2)).exp()
}

/// Harmonic amplitude and phase set of frame `f`.
fn frame_harmonics(f: usize, nh: usize) -> Vec<f32> {
    let t = f as f32 / (FRAMES - 1) as f32;
    let mut a = vec![0.0f32; nh + 1];
    for h in 1..=nh {
        let hf = h as f32;
        a[h] = if t < 0.25 {
            let u = t / 0.25;
            hf.powf(-(1.0 + 8.0 * (1.0 - u)))
        } else if t < 0.5 {
            let v = (t - 0.25) / 0.25;
            let odd = h % 2 == 1;
            (1.0 / hf) * if odd { 1.0 } else { 1.0 - v }
        } else if t < 0.75 {
            // square -> thin pulse, sine-series pulse of width w
            let v = (t - 0.5) / 0.25;
            let w = 0.5 - 0.38 * v;
            (2.0 / (PI * hf)) * (PI * hf * w).sin().abs() * 1.57
        } else {
            let v = (t - 0.75) / 0.25;
            let w = 0.12;
            let pulse = (2.0 / (PI * hf)) * (PI * hf * w).sin().abs() * 1.57;
            let formant = hf.powf(-0.7) * (1.0 + 6.0 * (bump(hf, 3.0, 1.4) + bump(hf, 8.0, 2.0) + bump(hf, 14.0, 3.0)));
            pulse * (1.0 - v) + formant * 0.35 * v
        };
    }
    a
}

impl Wavetable {
    fn build() -> Wavetable {
        let mut t = vec![0.0f32; LEVELS * FRAMES * TL];
        for lv in 0..LEVELS {
            for f in 0..FRAMES {
                let amps = frame_harmonics(f, HARM[lv]);
                let base = (lv * FRAMES + f) * TL;
                let mut peak = 1e-6f32;
                for i in 0..TL {
                    let x = i as f32 / TL as f32;
                    let mut s = 0.0;
                    for h in 1..amps.len() {
                        // sine phase for the saw-like frames, the signs of a pulse come from the amplitudes' structure
                        s += amps[h] * (2.0 * PI * h as f32 * x).sin();
                    }
                    t[base + i] = s;
                    peak = peak.max(s.abs());
                }
                // normalise on the fullest level so every mip level of a frame shares one gain
                let norm = 1.0 / peak;
                for i in 0..TL {
                    t[base + i] *= norm;
                }
            }
        }
        // the lower levels were normalised separately; bring them to the same RMS as level 0 per frame
        for f in 0..FRAMES {
            let rms = |t: &[f32], lv: usize| {
                let b = (lv * FRAMES + f) * TL;
                (t[b..b + TL].iter().map(|v| v * v).sum::<f32>() / TL as f32).sqrt().max(1e-6)
            };
            let r0 = rms(&t, 0);
            for lv in 1..LEVELS {
                let k = (r0 / rms(&t, lv)).min(2.0);
                let b = (lv * FRAMES + f) * TL;
                for i in 0..TL {
                    t[b + i] *= k;
                }
            }
        }
        Wavetable { t }
    }

    pub fn get() -> &'static Wavetable {
        static W: OnceLock<Wavetable> = OnceLock::new();
        W.get_or_init(Wavetable::build)
    }

    /// One sample at phase `p` (turns), morph position `pos` 0..1, band-limit level `lv`.
    #[inline]
    pub fn read(&self, lv: usize, pos: f32, p: f32) -> f32 {
        let fp = pos.clamp(0.0, 1.0) * (FRAMES - 1) as f32;
        let f0 = (fp as usize).min(FRAMES - 2);
        let ff = fp - f0 as f32;
        let x = p * TL as f32;
        let i0 = (x as usize) % TL;
        let i1 = (i0 + 1) % TL;
        let fx = x - x.floor();
        let b0 = (lv * FRAMES + f0) * TL;
        let b1 = b0 + TL;
        let a = self.t[b0 + i0] + (self.t[b0 + i1] - self.t[b0 + i0]) * fx;
        let b = self.t[b1 + i0] + (self.t[b1 + i1] - self.t[b1 + i0]) * fx;
        a + (b - a) * ff
    }
}

/// The eight steps of a motion lane, -1..1.
pub fn lane(shape: usize, i: usize) -> f32 {
    let i = i % 8;
    let u = i as f32 / 7.0;
    match shape {
        0 => u * 2.0 - 1.0,
        1 => 1.0 - u * 2.0,
        2 => 1.0 - (u * 2.0 - 1.0).abs() * 2.0,
        3 => [-1.0, 1.0, -0.5, 0.5, 0.0, 1.0, -1.0, 0.5][i],
        4 => (u * PI).sin() * 2.0 - 1.0,
        5 => [0.6, -0.8, 0.2, 0.9, -0.4, 0.1, -1.0, 0.5][i],
        6 => [-0.3, 0.7, -0.9, 0.4, 1.0, -0.6, 0.0, -0.2][i],
        _ => if i % 2 == 0 { 1.0 } else { -1.0 },
    }
}

#[derive(Clone, Copy)]
struct V {
    p1: Phase,
    p2: Phase,
    sub: Phase,
    svf: Svf,
    env: Env,
    vel: f32,
    inc: f32,
    cut: f32,
    hold: f32,
    hold_n: u32,
}

pub struct AnalogKeys {
    sr: f32,
    book: Book<N>,
    v: [V; N],
    wt: &'static Wavetable,
    pos: f32,
    pos_env: f32,
    pos_lfo: f32,
    sub: f32,
    detune: f32,
    crush: f32,
    cutoff: f32,
    res: f32,
    drive: f32,
    envamt: f32,
    motion: f32,
    dest: usize,
    rate: f32,
    smooth: f32,
    shape: usize,
    vel_amt: f32,
    bend: f32,
    lfo: Lfo,
    lfo_v: f32,
    mbeat: f64,
    bpm: f32,
    mval: f32,
    ctl: u32,
    tel: Tel,
}

impl AnalogKeys {
    pub fn new() -> Self {
        let v = V { p1: Phase::default(), p2: Phase::default(), sub: Phase::default(), svf: Svf::default(), env: Env::default(), vel: 1.0, inc: 0.0, cut: 1000.0, hold: 0.0, hold_n: 0 };
        AnalogKeys {
            sr: 48_000.0,
            book: Book::default(),
            v: [v; N],
            wt: Wavetable::get(),
            pos: 0.3,
            pos_env: 0.0,
            pos_lfo: 0.0,
            sub: 0.0,
            detune: 0.0,
            crush: 0.0,
            cutoff: 4000.0,
            res: 0.0,
            drive: 0.0,
            envamt: 0.0,
            motion: 0.0,
            dest: 2,
            rate: 2.0,
            smooth: 0.4,
            shape: 2,
            vel_amt: 0.4,
            bend: 0.0,
            lfo: Lfo::new(17),
            lfo_v: 0.0,
            mbeat: 0.0,
            bpm: 120.0,
            mval: 0.0,
            ctl: 0,
            tel: Tel::default(),
        }
    }
}

impl Model for AnalogKeys {
    fn set(&mut self, n: &[f32], c: &Ctx) {
        let r = |s: usize| rs(6, n, s);
        self.sr = c.sr;
        self.pos = r(WAVEPOS);
        self.pos_env = r(POS_ENV);
        self.pos_lfo = r(POS_LFO);
        self.sub = r(SUB);
        self.detune = r(DETUNE);
        self.crush = r(CRUSH);
        self.cutoff = r(CUTOFF);
        self.res = r(RESO);
        self.drive = r(DRIVE);
        self.envamt = r(ENVAMT);
        self.motion = r(MOTION);
        self.dest = r(MOTION_DEST) as usize;
        self.rate = [1.0, 2.0, 4.0, 8.0][r(MOTION_RATE) as usize % 4];
        self.smooth = r(MOTION_SMOOTH);
        self.shape = r(MOTION_SHAPE) as usize;
        self.vel_amt = r(VEL);
        self.bend = c.bend_st;
        self.bpm = c.bpm;
        if c.running {
            self.mbeat = c.beat;
        }
        for v in self.v.iter_mut() {
            v.env.set(r(ATTACK), r(DECAY), r(SUSTAIN), r(RELEASE), c.sr);
        }
    }

    fn note_on(&mut self, note: u8, vel: f32, _legato: bool, _accent: bool) {
        let i = self.book.alloc(note, N);
        let v = &mut self.v[i];
        v.vel = 0.45 + 0.55 * vel;
        v.env.on();
    }

    fn note_off(&mut self, note: u8) {
        for i in 0..N {
            if self.book.state[i] == 2 && self.book.note[i] == note {
                self.v[i].env.off();
            }
        }
        self.book.release(note, false);
    }

    fn all_off(&mut self) {
        for v in self.v.iter_mut() {
            v.env.kill();
            v.svf.clear();
        }
        self.book.clear();
    }

    fn render(&mut self, l: &mut [f32], r: &mut [f32], _input: &[f32]) {
        let sr = self.sr;
        let wt = self.wt;
        let beat_inc = (self.bpm / 60.0 / sr) as f64;
        let crush_hold = 1 + (self.crush * 14.0) as u32;
        let bits = 16.0 - self.crush * 10.0;
        let q_levels = (2.0f32).powf(bits - 1.0);
        let mut top_cut = 0.0f32;
        let mut top_env = 0.0f32;
        for i in 0..l.len() {
            if self.ctl % 8 == 0 {
                self.lfo_v = self.lfo.run(2.0 * 8.0, 0, sr);
                let step = (self.mbeat * self.rate as f64).floor() as i64;
                let target = lane(self.shape, step.rem_euclid(8) as usize);
                let step_s = 60.0 / (self.bpm.max(30.0) * self.rate);
                let a = 1.0 - (-8.0 / sr / (step_s * (0.02 + self.smooth * 0.9))).exp();
                self.mval += (target - self.mval) * a;
                for k in 0..N {
                    if self.book.state[k] == 0 {
                        continue;
                    }
                    let note = self.book.note[k] as f32;
                    self.v[k].inc = (midi_hz(note + self.bend) / sr).min(0.45);
                    let m_cut = if self.dest == 0 || self.dest == 2 { self.mval * self.motion * 3.0 } else { 0.0 };
                    let oct = self.envamt * 5.0 * self.v[k].env.lvl + m_cut + (note - 60.0) / 12.0 * 0.3;
                    let cut = (self.cutoff * oct.exp2()).clamp(40.0, sr * 0.42);
                    self.v[k].cut = cut;
                    self.v[k].svf.set(cut, 0.7 + self.res * 11.0, sr);
                }
            }
            self.mbeat += beat_inc;
            self.ctl = self.ctl.wrapping_add(1);
            let m_pos = if self.dest == 1 || self.dest == 2 { self.mval * self.motion * 0.5 } else { 0.0 };
            let m_lev = if self.dest == 3 { 1.0 + self.mval * self.motion * 0.8 } else { 1.0 };
            let (mut ol, mut orr) = (0.0, 0.0);
            for k in 0..N {
                if self.book.state[k] == 0 {
                    continue;
                }
                let v = &mut self.v[k];
                let e = v.env.run();
                if v.env.idle() {
                    self.book.free(k);
                    v.svf.clear();
                    continue;
                }
                let dtune = (self.detune * 0.012 * v.inc).min(0.01);
                v.p1.step(v.inc);
                v.p2.step(v.inc + dtune);
                v.sub.step(v.inc * 0.5);
                let pos = (self.pos + self.pos_env * e * 0.6 + self.pos_lfo * self.lfo_v * 0.25 + m_pos + (v.vel - 0.7) * self.vel_amt * 0.6).clamp(0.0, 1.0);
                let f = v.inc * sr;
                let lv = if f < 330.0 { 0 } else if f < 900.0 { 1 } else { 2 };
                let a = wt.read(lv, pos, v.p1.p);
                let b = wt.read(lv, pos, v.p2.p);
                let s = (a + b) * 0.5 + self.sub * sin_t(v.sub.p) * 0.8;
                let x = tanh_f(s * (0.6 + self.drive * 2.5)) / (0.6 + self.drive * 1.2);
                let (lp, _, _) = v.svf.run(x);
                let o = lp * e * v.vel * m_lev;
                ol += o + (a - b) * 0.05 * e;
                orr += o - (a - b) * 0.05 * e;
                if v.cut > top_cut {
                    top_cut = v.cut;
                    top_env = e;
                }
            }
            if self.crush > 0.001 {
                // sample-rate and bit-depth reduction on the whole sum
                let n = self.ctl % crush_hold;
                if n == 0 {
                    self.v[0].hold = ol;
                    self.v[1].hold = orr;
                }
                ol = (self.v[0].hold * q_levels).round() / q_levels;
                orr = (self.v[1].hold * q_levels).round() / q_levels;
                self.v[0].hold_n = 0;
            }
            l[i] = ol * 0.35;
            r[i] = orr * 0.35;
        }
        self.tel = Tel { cut: top_cut, env: top_env, aux: self.mval * 0.5 + 0.5 };
    }

    fn voices(&self) -> usize {
        self.book.count()
    }

    fn tel(&self) -> Tel {
        self.tel
    }
}
