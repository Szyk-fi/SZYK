//! POCKET: a tiny digital multi-engine synth in the spirit of the pocket-sized all-in-one instruments. Eight voices,
//! four engines picked by one switch, and four macro controls that mean something different in each: FM (ratio, index,
//! feedback, modulator decay), STRING (a plucked-string waveguide: position, damping, brightness, hammer), DRUM (a
//! tuned body with pitch drop, noise and click) and SAMPLE (four small sounds synthesised at start-up and played back
//! pitched, with start, loop and crush). Followed by a filter, a wavefolder and a lo-fi stage.

use super::dsp::*;
use super::model::*;
use super::params::*;
use std::sync::OnceLock;

slots! {
    ENGINE: pick("Engine", &["FM", "STRING", "DRUM", "SAMPLE"], 0).g(0),
    P1: amt("Macro 1", 0.25).g(0).alt(&["Ratio", "Pluck Pos", "Tune", "Sample"]),
    P2: amt("Macro 2", 0.4).g(0).alt(&["Index", "Damping", "Drop", "Start"]),
    P3: amt("Macro 3", 0.2).g(0).alt(&["Feedback", "Brightness", "Noise", "Loop"]),
    P4: amt("Macro 4", 0.3).g(0).alt(&["Mod Decay", "Hammer", "Click", "Crush"]),
    ATTACK: time("Attack", 0.001, 2.0, 0.002).g(2).sl(),
    DECAY: time("Decay", 0.02, 6.0, 0.6).g(2).sl(),
    SUSTAIN: amt("Sustain", 0.0).g(2).sl(),
    RELEASE: time("Release", 0.02, 4.0, 0.25).g(2).sl(),
    CUTOFF: exp("Cutoff", 100.0, 18000.0, "Hz", 9000.0).g(1),
    RESO: amt("Resonance", 0.1).g(1),
    CUT_ENV: bi("Cutoff Env", 0.0).g(1),
    VIBRATO: amt("Vibrato", 0.0).g(3),
    TUNE: lin("Transpose", -12.0, 12.0, "st", 0.0).g(0),
    FOLD: amt("Fold", 0.0).g(4),
    LOFI: amt("Lo-Fi", 0.0).g(4),
    VELSENS: amt("Velocity", 0.5).g(4),
    SPREAD: amt("Spread", 0.25).g(4),
}

const N: usize = 8;
const STR_LEN: usize = 4096;
const SAMPLE_LEN: usize = 48_000 * 2;
const ROOT_HZ: f32 = 261.625_58;
const FM_RATIOS: [f32; 8] = [0.5, 1.0, 1.5, 2.0, 3.0, 4.0, 5.0, 7.0];

/// The four small sounds the SAMPLE engine plays, rendered once at C4.
fn bank() -> &'static [Vec<f32>; 4] {
    static B: OnceLock<[Vec<f32>; 4]> = OnceLock::new();
    B.get_or_init(|| {
        let sr = 48_000.0f32;
        let mk = |f: &mut dyn FnMut(f32) -> f32| -> Vec<f32> { (0..SAMPLE_LEN).map(|i| f(i as f32 / sr)).collect() };
        let tau = std::f32::consts::TAU;
        let mallet = mk(&mut |t| {
            let ps = [(1.0, 1.0, 1.4), (3.93, 0.45, 0.55), (9.2, 0.2, 0.2)];
            ps.iter().map(|(r, a, d)| a * (tau * ROOT_HZ * r * t).sin() * (-t / d).exp()).sum::<f32>() * 0.6
        });
        let bell = mk(&mut |t| {
            let ps = [(1.0, 1.0, 1.8), (2.76, 0.6, 1.2), (5.4, 0.4, 0.8), (8.93, 0.25, 0.5)];
            ps.iter().map(|(r, a, d)| a * (tau * ROOT_HZ * r * t).sin() * (-t / d).exp()).sum::<f32>() * 0.45
        });
        // a sung "oh": a band-limited saw through three formant resonators, with a slow swell, held for the whole length
        let mut voice = vec![0.0f32; SAMPLE_LEN];
        {
            let mut fm = [Svf::default(); 3];
            let f = [450.0, 800.0, 2830.0];
            for j in 0..3 {
                fm[j].set(f[j], 7.0, sr);
            }
            let mut ph = Phase::default();
            let dt = ROOT_HZ / sr;
            for i in 0..SAMPLE_LEN {
                let t = i as f32 / sr;
                let x = saw(ph.p, dt);
                ph.step(dt);
                let mut s = 0.0;
                for j in 0..3 {
                    s += fm[j].run(x).1 * [1.0, 0.7, 0.3][j];
                }
                let swell = (t / 0.08).min(1.0);
                voice[i] = s * 0.9 * swell * (1.0 - (t / 2.0).powi(3).min(1.0) * 0.3);
            }
            // a seamless loop point: fade the last 4000 samples into the start of the held part
            let fade = 4000;
            for i in 0..fade {
                let a = i as f32 / fade as f32;
                let src = 24_000 + i;
                voice[SAMPLE_LEN - fade + i] = voice[SAMPLE_LEN - fade + i] * (1.0 - a) + voice[src] * a;
            }
        }
        let kalimba = {
            let mut rng = Rng::new(77);
            mk(&mut |t| {
                let tone = (tau * ROOT_HZ * t).sin() * (-t / 0.9).exp() + 0.35 * (tau * ROOT_HZ * 5.4 * t).sin() * (-t / 0.07).exp();
                let click = if t < 0.004 { rng.next() * 0.5 * (1.0 - t / 0.004) } else { 0.0 };
                (tone + click) * 0.7
            })
        };
        [mallet, bell, voice, kalimba]
    })
}

#[derive(Clone, Copy)]
struct V {
    pc: Phase,
    pm: Phase,
    fb: f32,
    env: Env,
    menv: f32,
    penv: f32,
    vel: f32,
    inc: f32,
    svf: Svf,
    pos: f32,
    exc: i32,
    lp: OnePole,
    noise_lp: OnePole,
    pan: f32,
    cut: f32,
    click: f32,
}

pub struct Pocket {
    sr: f32,
    book: Book<N>,
    v: [V; N],
    strings: Vec<Delay>,
    bank: &'static [Vec<f32>; 4],
    engine: usize,
    mac: [f32; 4],
    decay: f32,
    cutoff: f32,
    res: f32,
    cut_env: f32,
    vib: f32,
    tune: f32,
    fold: f32,
    lofi: f32,
    velsens: f32,
    spread: f32,
    bend: f32,
    lfo: Lfo,
    lfo_v: f32,
    rng: Rng,
    ctl: u32,
    tel: Tel,
}

impl Pocket {
    pub fn new() -> Self {
        let v = V {
            pc: Phase::default(),
            pm: Phase::default(),
            fb: 0.0,
            env: Env::default(),
            menv: 0.0,
            penv: 0.0,
            vel: 1.0,
            inc: 0.0,
            svf: Svf::default(),
            pos: 0.0,
            exc: 0,
            lp: OnePole::default(),
            noise_lp: OnePole::default(),
            pan: 0.0,
            cut: 5000.0,
            click: 0.0,
        };
        Pocket {
            sr: 48_000.0,
            book: Book::default(),
            v: [v; N],
            strings: (0..N).map(|_| Delay::new(STR_LEN)).collect(),
            bank: bank(),
            engine: 0,
            mac: [0.0; 4],
            decay: 0.5,
            cutoff: 9000.0,
            res: 0.0,
            cut_env: 0.0,
            vib: 0.0,
            tune: 0.0,
            fold: 0.0,
            lofi: 0.0,
            velsens: 0.5,
            spread: 0.0,
            bend: 0.0,
            lfo: Lfo::new(27),
            lfo_v: 0.0,
            rng: Rng::new(61),
            ctl: 0,
            tel: Tel::default(),
        }
    }
}

impl Model for Pocket {
    fn set(&mut self, n: &[f32], c: &Ctx) {
        let r = |s: usize| rs(8, n, s);
        self.sr = c.sr;
        let eng = r(ENGINE) as usize;
        if eng != self.engine {
            self.all_off();
            self.engine = eng;
        }
        self.mac = [n[P1], n[P2], n[P3], n[P4]];
        self.decay = r(DECAY);
        self.cutoff = r(CUTOFF);
        self.res = r(RESO);
        self.cut_env = r(CUT_ENV);
        self.vib = r(VIBRATO);
        self.tune = r(TUNE);
        self.fold = r(FOLD);
        self.lofi = r(LOFI);
        self.velsens = r(VELSENS);
        self.spread = r(SPREAD);
        self.bend = c.bend_st;
        // the string engine rings by itself: its envelope only gates and releases
        let sus = if self.engine == 1 { 1.0 } else { r(SUSTAIN) };
        let dec = if self.engine == 1 { 8.0 } else { r(DECAY) };
        for v in self.v.iter_mut() {
            v.env.set(r(ATTACK), dec, sus, r(RELEASE), c.sr);
        }
    }

    fn note_on(&mut self, note: u8, vel: f32, _legato: bool, _accent: bool) {
        let i = self.book.alloc(note, N);
        let sr = self.sr;
        let v = &mut self.v[i];
        v.vel = 1.0 - self.velsens * 0.6 + self.velsens * 0.6 * vel;
        v.env.on();
        v.menv = 1.0;
        v.penv = 1.0;
        v.pos = self.mac[1] * 0.5 * SAMPLE_LEN as f32;
        v.pan = ((note as f32 - 60.0) / 36.0).clamp(-1.0, 1.0) * self.spread;
        v.click = 1.0;
        v.fb = 0.0;
        v.svf.clear();
        if self.engine == 1 {
            let f = midi_hz(note as f32 + self.tune);
            let period = sr / f;
            v.exc = (period * (0.4 + self.mac[3] * 1.6)) as i32;
            self.strings[i].clear();
            v.lp.y = 0.0;
        }
        let _ = sr;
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
        for s in self.strings.iter_mut() {
            s.clear();
        }
        self.book.clear();
    }

    fn render(&mut self, l: &mut [f32], r: &mut [f32], _input: &[f32]) {
        let sr = self.sr;
        if self.book.count() == 0 {
            l.fill(0.0);
            r.fill(0.0);
            return;
        }
        let ratio = FM_RATIOS[((self.mac[0] * 7.0).round() as usize).min(7)];
        let index = self.mac[1] * 7.0;
        let fb_amt = self.mac[2] * 0.7;
        let mdec = coef_t(0.03 + self.mac[3] * 1.4, sr);
        let lofi_levels = (2.0f32).powf(12.0 - self.lofi * 9.0);
        let mut top_cut = 0.0f32;
        let mut top_env = 0.0f32;
        for i in 0..l.len() {
            if self.ctl % 8 == 0 {
                self.lfo_v = self.lfo.run(5.5 * 8.0, 0, sr);
                for k in 0..N {
                    if self.book.state[k] == 0 {
                        continue;
                    }
                    let st = self.book.note[k] as f32 + self.tune + self.bend + self.lfo_v * self.vib * 0.5;
                    self.v[k].inc = (midi_hz(st) / sr).min(0.45);
                    let oct = self.cut_env * 5.0 * self.v[k].env.lvl;
                    let cut = (self.cutoff * oct.exp2()).clamp(40.0, sr * 0.42);
                    self.v[k].cut = cut;
                    self.v[k].svf.set(cut, 0.7 + self.res * 9.0, sr);
                }
            }
            self.ctl = self.ctl.wrapping_add(1);
            let (mut ol, mut orr) = (0.0, 0.0);
            for k in 0..N {
                if self.book.state[k] == 0 {
                    continue;
                }
                let v = &mut self.v[k];
                let e = v.env.run();
                if v.env.idle() {
                    self.book.free(k);
                    continue;
                }
                let raw = match self.engine {
                    0 => {
                        v.menv += (0.0 - v.menv) * mdec;
                        v.pm.step(v.inc * ratio);
                        let m = sin_t(v.pm.p + v.fb * fb_amt);
                        v.fb = m;
                        v.pc.step(v.inc);
                        sin_t(v.pc.p + m * index * (0.15 + 0.85 * v.menv)) * 0.8
                    }
                    1 => {
                        let f = v.inc * sr;
                        let period = (sr / f.max(20.0) - 0.6).clamp(2.0, (STR_LEN - 4) as f32);
                        let x = self.strings[k].read(period);
                        let bright = 0.15 + self.mac[2] * 0.8;
                        let a = (bright * (0.4 + 0.6 * (f / 1000.0).min(1.0))).clamp(0.05, 1.0);
                        let filt = v.lp.lp(x, a);
                        let damp = 0.9985 - self.mac[1] * 0.02 - (f / 8000.0).min(0.5) * 0.004;
                        let mut ex = 0.0;
                        if v.exc > 0 {
                            v.exc -= 1;
                            let n = self.rng.next();
                            // the pluck position: a low-passed burst for a plucked-near-the-bridge-to-the-hole range
                            let pa = 0.15 + (1.0 - self.mac[0]) * 0.8;
                            ex = v.noise_lp.lp(n, pa) * 0.9;
                        }
                        self.strings[k].push(flush(filt * damp + ex));
                        x * 1.3
                    }
                    2 => {
                        v.penv += (0.0 - v.penv) * coef_t(0.03 + self.mac[1] * 0.04, sr).min(1.0) * 0.0 ;
                        v.penv *= 1.0 - (1.0 / (0.02 * sr * (1.0 + self.mac[1])));
                        let drop = 1.0 + self.mac[1] * 4.0 * v.penv;
                        let tune_st = (self.mac[0] - 0.5) * 24.0;
                        let f = v.inc * drop * (tune_st / 12.0).exp2();
                        v.pc.step(f.min(0.45));
                        let body = sin_t(v.pc.p);
                        let nz = self.rng.next() * self.mac[2] * 0.7;
                        v.click *= 0.992;
                        let clk = v.click * self.mac[3] * self.rng.next() * 0.9;
                        (body + nz * e + clk) * 0.85
                    }
                    _ => {
                        let s = &self.bank[(self.mac[0] * 3.0).round() as usize % 4];
                        let rate = v.inc * sr / ROOT_HZ * (48_000.0 / sr);
                        let looped = self.mac[2] > 0.5;
                        v.pos += rate;
                        let end = SAMPLE_LEN as f32 - 2.0;
                        let loop_start = 24_000.0f32.max(self.mac[1] * 0.5 * SAMPLE_LEN as f32);
                        if v.pos >= end {
                            if looped {
                                v.pos = loop_start + (v.pos - end);
                            } else {
                                v.pos = end;
                                v.env.off();
                            }
                        }
                        let ip = v.pos as usize;
                        let fr = v.pos - ip as f32;
                        let a = s[ip.min(SAMPLE_LEN - 2)];
                        let b = s[(ip + 1).min(SAMPLE_LEN - 1)];
                        let mut o = a + (b - a) * fr;
                        if self.mac[3] > 0.02 {
                            let lv = (2.0f32).powf(10.0 - self.mac[3] * 8.0);
                            o = (o * lv).round() / lv;
                        }
                        o
                    }
                };
                let (lp, _, _) = v.svf.run(raw);
                let mut o = lp;
                if self.fold > 0.01 {
                    o = sin_t(o * (1.0 + self.fold * 4.0) * 0.25);
                }
                if self.lofi > 0.01 {
                    o = (o * lofi_levels).round() / lofi_levels;
                }
                o *= e * v.vel * 0.7;
                let pn = (v.pan + 1.0) * 0.5;
                ol += o * (1.0 - pn) * 1.4;
                orr += o * pn * 1.4;
                if v.cut > top_cut {
                    top_cut = v.cut;
                    top_env = e;
                }
            }
            l[i] = ol;
            r[i] = orr;
        }
        self.tel = Tel { cut: top_cut, env: top_env, aux: self.engine as f32 / 3.0 };
    }

    fn voices(&self) -> usize {
        self.book.count()
    }

    fn tel(&self) -> Tel {
        self.tel
    }
}
