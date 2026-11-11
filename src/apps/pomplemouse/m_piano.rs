//! PIANO: a modelled acoustic piano. Each note is a hammer-struck string modelled as a bank of decaying partials with
//! stretched (inharmonic) tuning, a hammer spectrum that follows velocity, hardness and felt, the comb of the strike
//! position, a slightly detuned second string for the beating of a unison, a faster decay for the upper partials, a
//! hammer thump, a damper that falls on release unless the pedal holds it, and a resonant soundboard shared by all
//! notes. It is a physical-style model, not a recording: it approximates the character of a grand piano.

use super::dsp::*;
use super::model::*;
use super::params::*;
use std::f32::consts::TAU;

slots! {
    HARD: amt("Hardness", 0.5).g(0),
    TONE: amt("Tone", 0.6).g(1),
    DETUNE: amt("String Detune", 0.4).g(0),
    RING: time("Ring Time", 0.5, 14.0, 5.0).g(2).sl(),
    DAMPER: time("Damper", 0.03, 2.0, 0.25).g(2).sl(),
    PEDAL: pick("Pedal", &["UP", "DOWN"], 0).g(2),
    THUMP: amt("Hammer Noise", 0.4).g(0),
    BODY: amt("Soundboard", 0.5).g(1),
    INHARM: amt("Inharmonicity", 0.4).g(0),
    WIDTH: amt("Stereo Width", 0.5).g(4),
    TOUCH: amt("Touch", 0.5).g(4),
    FELT: amt("Felt", 0.0).g(0),
    TREMOLO: amt("Tremolo", 0.0).g(3),
    LEVEL: amt("Level", 0.8).g(4),
}

const N: usize = 8;
const PART: usize = 14;
const BEAT: usize = 6;

#[derive(Clone, Copy)]
struct V {
    // group A: all partials of the first string; group B: the first BEAT partials of the detuned second string
    ar: [f32; PART],
    ai: [f32; PART],
    aa: [f32; PART],
    ag: [f32; PART],
    cw: [f32; PART],
    sw: [f32; PART],
    br: [f32; BEAT],
    bi: [f32; BEAT],
    ba: [f32; BEAT],
    bg: [f32; BEAT],
    bcw: [f32; BEAT],
    bsw: [f32; BEAT],
    np: usize,
    lvl: f32,
    key: bool,
    vel: f32,
    pan: f32,
    thump: f32,
    thump_lp: OnePole,
    n: u32,
    age: f32,
    life: f32,
}

impl V {
    fn new() -> Self {
        V {
            ar: [0.0; PART],
            ai: [0.0; PART],
            aa: [0.0; PART],
            ag: [1.0; PART],
            cw: [1.0; PART],
            sw: [0.0; PART],
            br: [0.0; BEAT],
            bi: [0.0; BEAT],
            ba: [0.0; BEAT],
            bg: [1.0; BEAT],
            bcw: [1.0; BEAT],
            bsw: [0.0; BEAT],
            np: 0,
            lvl: 0.0,
            key: false,
            vel: 0.0,
            pan: 0.0,
            thump: 0.0,
            thump_lp: OnePole::default(),
            n: 0,
            age: 0.0,
            life: 0.0,
        }
    }
}

pub struct Piano {
    sr: f32,
    book: Book<N>,
    v: [V; N],
    hard: f32,
    tone: f32,
    detune: f32,
    ring: f32,
    damper: f32,
    pedal_param: bool,
    pedal_midi: bool,
    thump: f32,
    body: f32,
    inharm: f32,
    width: f32,
    touch: f32,
    felt: f32,
    trem: f32,
    level: f32,
    bend: f32,
    body_f: [Svf; 3],
    tone_lp: [OnePole; 2],
    lfo: Lfo,
    rng: Rng,
    tel: Tel,
}

impl Piano {
    pub fn new() -> Self {
        Piano {
            sr: 48_000.0,
            book: Book::default(),
            v: [V::new(); N],
            hard: 0.5,
            tone: 0.6,
            detune: 0.4,
            ring: 5.0,
            damper: 0.25,
            pedal_param: false,
            pedal_midi: false,
            thump: 0.4,
            body: 0.5,
            inharm: 0.4,
            width: 0.5,
            touch: 0.5,
            felt: 0.0,
            trem: 0.0,
            level: 0.8,
            bend: 0.0,
            body_f: [Svf::default(); 3],
            tone_lp: [OnePole::default(); 2],
            lfo: Lfo::new(37),
            rng: Rng::new(81),
            tel: Tel::default(),
        }
    }

    fn pedal_down(&self) -> bool {
        self.pedal_param || self.pedal_midi
    }
}

impl Model for Piano {
    fn set(&mut self, n: &[f32], c: &Ctx) {
        let r = |s: usize| rs(11, n, s);
        let rate_changed = (c.sr - self.sr).abs() > 1.0;
        self.sr = c.sr;
        self.hard = r(HARD);
        self.tone = r(TONE);
        self.detune = r(DETUNE);
        self.ring = r(RING);
        self.damper = r(DAMPER);
        self.pedal_param = r(PEDAL) >= 0.5;
        self.thump = r(THUMP);
        self.body = r(BODY);
        self.inharm = r(INHARM);
        self.width = r(WIDTH);
        self.touch = r(TOUCH);
        self.felt = r(FELT);
        self.trem = r(TREMOLO);
        self.level = r(LEVEL);
        self.bend = c.bend_st;
        if rate_changed || self.body_f[0].k == 0.0 {
            self.body_f[0].set(95.0, 3.0, c.sr);
            self.body_f[1].set(240.0, 4.0, c.sr);
            self.body_f[2].set(560.0, 3.5, c.sr);
        }
    }

    fn pedal(&mut self, down: bool) {
        self.pedal_midi = down;
    }

    fn note_on(&mut self, note: u8, vel: f32, _legato: bool, _accent: bool) {
        let i = self.book.alloc(note, N);
        let sr = self.sr;
        let nf = note as f32;
        let f0 = midi_hz(nf + self.bend);
        let b = (0.0002 + 0.0016 * (nf / 127.0).powi(2)) * (0.3 + self.inharm * 1.4);
        let np = (((0.45 * sr / f0) as usize).min(PART)).max(3);
        let vel_c = vel.clamp(0.05, 1.0).powf(0.6 + (1.0 - self.touch) * 0.8);
        // hammer spectrum: the harder, the louder and the brighter the strike, the felt takes it away
        let slope = 1.1 + (1.0 - self.hard) * 1.3 + self.felt * 1.2 - vel_c * 0.7;
        let x0 = 1.0 / (7.0 + (nf - 60.0) / 24.0).max(5.0);
        let tau0 = self.ring * (0.65f32).powf((nf - 60.0) / 12.0 * 0.6) * (1.0 - 0.5 * self.felt);
        let det = self.detune * 0.0011 * (1.0 + (nf / 127.0));
        let v = &mut self.v[i];
        v.np = np;
        for n in 0..PART {
            if n >= np {
                v.aa[n] = 0.0;
                continue;
            }
            let k = (n + 1) as f32;
            let fn_ = f0 * k * (1.0 + b * k * k).sqrt();
            let w = TAU * fn_ / sr;
            v.cw[n] = w.cos();
            v.sw[n] = w.sin();
            v.ar[n] = 0.0;
            v.ai[n] = 1.0;
            let comb = (std::f32::consts::PI * k * x0).sin().abs().max(0.12);
            v.aa[n] = vel_c * comb / k.powf(slope);
            let tau = tau0 / (1.0 + 0.28 * (k - 1.0).powf(1.15));
            v.ag[n] = (-1.0 / (tau.max(0.03) * sr)).exp();
            if n < BEAT {
                let wb = TAU * fn_ * (1.0 + det) / sr;
                v.bcw[n] = wb.cos();
                v.bsw[n] = wb.sin();
                v.br[n] = 0.0;
                v.bi[n] = 1.0;
                v.ba[n] = v.aa[n] * 0.8;
                v.bg[n] = (-1.0 / (tau.max(0.03) * 1.7 * sr)).exp();
            }
        }
        v.lvl = 1.0;
        v.key = true;
        v.vel = vel_c;
        v.pan = ((nf - 60.0) / 40.0).clamp(-1.0, 1.0) * self.width;
        v.thump = self.thump * vel_c * (0.5 + 0.5 * self.hard);
        v.n = 0;
        v.age = 0.0;
        v.life = tau0 * 3.5 + 0.5;
        v.thump_lp.y = 0.0;
    }

    fn note_off(&mut self, note: u8) {
        for i in 0..N {
            if self.book.state[i] == 2 && self.book.note[i] == note {
                self.v[i].key = false;
            }
        }
    }

    fn all_off(&mut self) {
        for v in self.v.iter_mut() {
            v.lvl = 0.0;
            v.key = false;
        }
        self.book.clear();
        self.pedal_midi = false;
        for f in self.body_f.iter_mut() {
            f.clear();
        }
    }

    fn render(&mut self, l: &mut [f32], r: &mut [f32], _input: &[f32]) {
        let sr = self.sr;
        let pedal = self.pedal_down();
        let rel_g = (-1.0 / (self.damper.max(0.02) * sr)).exp();
        let tone_a = pole_a(900.0 * (self.tone * 4.4).exp2(), sr);
        let thump_a = pole_a(160.0 + self.tone * 500.0, sr);
        let mut any = false;
        for k in 0..N {
            if self.book.state[k] != 0 && self.v[k].lvl > 0.0 {
                any = true;
            }
        }
        if !any {
            l.fill(0.0);
            r.fill(0.0);
            return;
        }
        let mut top = 0.0f32;
        for i in 0..l.len() {
            let trem = if self.trem > 0.0 { 1.0 - self.trem * 0.4 * (0.5 + 0.5 * self.lfo.run(5.2, 0, sr)) } else { 1.0 };
            let (mut ol, mut orr) = (0.0, 0.0);
            for k in 0..N {
                if self.book.state[k] == 0 {
                    continue;
                }
                let v = &mut self.v[k];
                let mut s = 0.0;
                for n in 0..v.np {
                    let (re, im) = (v.ar[n], v.ai[n]);
                    v.ar[n] = re * v.cw[n] - im * v.sw[n];
                    v.ai[n] = re * v.sw[n] + im * v.cw[n];
                    s += v.ai[n] * v.aa[n];
                    v.aa[n] *= v.ag[n];
                }
                for n in 0..BEAT.min(v.np) {
                    let (re, im) = (v.br[n], v.bi[n]);
                    v.br[n] = re * v.bcw[n] - im * v.bsw[n];
                    v.bi[n] = re * v.bsw[n] + im * v.bcw[n];
                    s += v.bi[n] * v.ba[n];
                    v.ba[n] *= v.bg[n];
                }
                v.n = v.n.wrapping_add(1);
                if v.n % 256 == 0 {
                    for n in 0..v.np {
                        let m = (v.ar[n] * v.ar[n] + v.ai[n] * v.ai[n]).sqrt().max(1e-9);
                        v.ar[n] /= m;
                        v.ai[n] /= m;
                    }
                    for n in 0..BEAT.min(v.np) {
                        let m = (v.br[n] * v.br[n] + v.bi[n] * v.bi[n]).sqrt().max(1e-9);
                        v.br[n] /= m;
                        v.bi[n] /= m;
                    }
                }
                // the hammer thump
                if v.thump > 1e-4 {
                    let nz = self.rng.next();
                    let th = v.thump_lp.lp(nz, thump_a) * v.thump * 3.0;
                    s += th;
                    v.thump *= 0.9985;
                }
                // the damper
                if !v.key && !pedal {
                    v.lvl *= rel_g;
                } else {
                    v.lvl *= 0.99999;
                }
                v.age += 1.0 / sr;
                if v.lvl < 1e-4 || v.age > v.life + 6.0 * self.damper {
                    v.lvl = 0.0;
                    self.book.free(k);
                    continue;
                }
                let o = s * v.lvl * 0.16;
                let pn = (v.pan + 1.0) * 0.5;
                ol += o * (1.0 - pn) * 1.4;
                orr += o * pn * 1.4;
                top = top.max(v.lvl);
            }
            // soundboard: a few resonances excited by the strings, mixed back in
            let m = (ol + orr) * 0.5;
            let mut bd = 0.0;
            for j in 0..3 {
                bd += self.body_f[j].run(m).1 * [0.9, 0.7, 0.5][j];
            }
            ol += bd * self.body * 0.9;
            orr += bd * self.body * 0.9;
            ol = self.tone_lp[0].lp(ol, tone_a) * trem * self.level * 1.6;
            orr = self.tone_lp[1].lp(orr, tone_a) * trem * self.level * 1.6;
            l[i] = ol;
            r[i] = orr;
        }
        self.tel = Tel { cut: 0.0, env: top, aux: 0.0 };
    }

    fn voices(&self) -> usize {
        self.book.count()
    }

    fn tel(&self) -> Tel {
        self.tel
    }
}
