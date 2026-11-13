//! PAD POLY: a five-voice polysynth of two oscillators per voice with hard sync and poly-mod. The filter envelope and
//! the second oscillator can modulate the first oscillator's pitch and width and the filter, which is where the
//! swelling, metallic and glassy pad colours come from. Inspired by the sound of the early-eighties five-voice
//! polysynths with oscillator sync and poly-mod.

use super::dsp::*;
use super::model::*;
use super::params::*;

slots! {
    AWAVE: pick("A Wave", &["SAW", "PULSE", "SAW+PULSE"], 0).g(0),
    AFREQ: lin("A Freq", -12.0, 12.0, "st", 0.0).g(0),
    APW: lin("A Width", 5.0, 95.0, "%", 50.0).g(0),
    BWAVE: pick("B Wave", &["TRI", "SAW", "SQR"], 0).g(0),
    BFREQ: lin("B Freq", -24.0, 24.0, "st", 0.0).g(0),
    BFINE: lin("B Fine", -50.0, 50.0, "ct", 6.0).g(0),
    BMIX: amt("B Level", 0.45).g(0),
    SYNC: pick("Sync", OFFON, 0).g(0),
    CUTOFF: exp("Cutoff", 40.0, 18000.0, "Hz", 2500.0).g(1),
    RESO: amt("Resonance", 0.2).g(1),
    ENVAMT: bi("Env Amount", 0.3).g(1),
    PM_ENV_FA: amt("PM Env>A Freq", 0.0).g(3),
    PM_ENV_PW: amt("PM Env>A Width", 0.0).g(3),
    PM_B_FA: amt("PM B>A Freq", 0.0).g(3),
    PM_B_FILT: amt("PM B>Filter", 0.0).g(3),
    ATTACK: time("Attack", 0.001, 6.0, 0.4).g(2).sl(),
    RELEASE: time("Release", 0.02, 8.0, 0.8).g(2).sl(),
    F_DECAY: time("Filter Decay", 0.02, 8.0, 1.2).g(2).sl(),
    LFO_RATE: exp("LFO Rate", 0.1, 12.0, "Hz", 0.5).g(3),
    LFO_PW: amt("LFO>Width", 0.3).g(3),
}

const N: usize = 5;

#[derive(Clone, Copy)]
struct V {
    pa: Phase,
    pb: Phase,
    lad: Ladder,
    aenv: Env,
    fenv: Env,
    vel: f32,
    inc_a: f32,
    inc_b: f32,
    cut: f32,
    mod_b: f32,
}

pub struct PadPoly {
    sr: f32,
    book: Book<N>,
    v: [V; N],
    aw: usize,
    a_st: f32,
    a_pw: f32,
    bw: usize,
    b_st: f32,
    bmix: f32,
    sync: bool,
    cutoff: f32,
    res: f32,
    envamt: f32,
    pm: [f32; 4],
    lfo_hz: f32,
    lfo_pw: f32,
    bend: f32,
    lfo: Lfo,
    lfo_v: f32,
    ctl: u32,
    tel: Tel,
}

impl PadPoly {
    pub fn new() -> Self {
        let v = V { pa: Phase::default(), pb: Phase::default(), lad: Ladder::default(), aenv: Env::default(), fenv: Env::default(), vel: 1.0, inc_a: 0.0, inc_b: 0.0, cut: 1000.0, mod_b: 0.0 };
        PadPoly {
            sr: 48_000.0,
            book: Book::default(),
            v: [v; N],
            aw: 0,
            a_st: 0.0,
            a_pw: 0.5,
            bw: 0,
            b_st: 0.0,
            bmix: 0.0,
            sync: false,
            cutoff: 2500.0,
            res: 0.0,
            envamt: 0.0,
            pm: [0.0; 4],
            lfo_hz: 0.5,
            lfo_pw: 0.0,
            bend: 0.0,
            lfo: Lfo::new(5),
            lfo_v: 0.0,
            ctl: 0,
            tel: Tel::default(),
        }
    }
}

impl Model for PadPoly {
    fn set(&mut self, n: &[f32], c: &Ctx) {
        let r = |s: usize| rs(2, n, s);
        self.sr = c.sr;
        self.aw = r(AWAVE) as usize;
        self.a_st = r(AFREQ);
        self.a_pw = r(APW) / 100.0;
        self.bw = r(BWAVE) as usize;
        self.b_st = r(BFREQ) + r(BFINE) / 100.0;
        self.bmix = r(BMIX);
        self.sync = r(SYNC) >= 0.5;
        self.cutoff = r(CUTOFF);
        self.res = r(RESO);
        self.envamt = r(ENVAMT);
        self.pm = [r(PM_ENV_FA), r(PM_ENV_PW), r(PM_B_FA), r(PM_B_FILT)];
        self.lfo_hz = r(LFO_RATE);
        self.lfo_pw = r(LFO_PW);
        self.bend = c.bend_st;
        for v in self.v.iter_mut() {
            v.aenv.set(r(ATTACK), 0.4, 1.0, r(RELEASE), c.sr);
            v.fenv.set(r(ATTACK) * 0.6, r(F_DECAY), 0.25, r(RELEASE), c.sr);
        }
    }

    fn note_on(&mut self, note: u8, vel: f32, _legato: bool, _accent: bool) {
        let i = self.book.alloc(note, N);
        let v = &mut self.v[i];
        v.vel = 0.5 + 0.5 * vel;
        v.aenv.on();
        v.fenv.on();
    }

    fn note_off(&mut self, note: u8) {
        for i in 0..N {
            if self.book.state[i] == 2 && self.book.note[i] == note {
                self.v[i].aenv.off();
                self.v[i].fenv.off();
            }
        }
        self.book.release(note, false);
    }

    fn all_off(&mut self) {
        for v in self.v.iter_mut() {
            v.aenv.kill();
            v.fenv.kill();
            v.lad.clear();
        }
        self.book.clear();
    }

    fn render(&mut self, l: &mut [f32], r: &mut [f32], _input: &[f32]) {
        let sr = self.sr;
        let mut top_cut = 0.0f32;
        let mut top_env = 0.0f32;
        for i in 0..l.len() {
            if self.ctl % 8 == 0 {
                self.lfo_v = self.lfo.run(self.lfo_hz * 8.0, 0, sr);
            }
            let ctl = self.ctl % 8 == 0;
            self.ctl = self.ctl.wrapping_add(1);
            let mut mix = 0.0;
            for k in 0..N {
                if self.book.state[k] == 0 {
                    continue;
                }
                let note = self.book.note[k] as f32;
                let v = &mut self.v[k];
                let fe = v.fenv.run();
                let ae = v.aenv.run();
                if v.aenv.idle() {
                    self.book.free(k);
                    v.lad.clear();
                    continue;
                }
                if ctl {
                    v.inc_b = (midi_hz(note + self.b_st + self.bend) / sr).min(0.45);
                }
                let wrapped = v.pb.step(v.inc_b);
                let bs = match self.bw {
                    0 => tri(v.pb.p),
                    1 => saw(v.pb.p, v.inc_b),
                    _ => pulse(v.pb.p, v.inc_b, 0.5),
                };
                v.mod_b = bs;
                let fa = self.pm[0] * fe * 12.0 + self.pm[2] * bs * 12.0;
                v.inc_a = (midi_hz(note + self.a_st + self.bend + fa) / sr).min(0.45);
                if wrapped && self.sync {
                    v.pa.p = 0.0;
                } else {
                    v.pa.step(v.inc_a);
                }
                let pw = (self.a_pw + self.pm[1] * fe * 0.4 + self.lfo_pw * self.lfo_v * 0.4).clamp(0.05, 0.95);
                let a_s = match self.aw {
                    0 => saw(v.pa.p, v.inc_a),
                    1 => pulse(v.pa.p, v.inc_a, pw),
                    _ => 0.5 * (saw(v.pa.p, v.inc_a) + pulse(v.pa.p, v.inc_a, pw)),
                };
                if ctl {
                    let oct = self.envamt * 5.0 * fe + self.pm[3] * v.mod_b * 3.0;
                    let cut = (self.cutoff * oct.exp2() * ((note - 60.0) / 12.0 * 0.4).exp2()).clamp(30.0, sr * 0.42);
                    v.cut = cut;
                    v.lad.set(cut, self.res, sr);
                }
                let x = a_s * (1.0 - self.bmix * 0.5) + bs * self.bmix * 0.8;
                let (y, _) = v.lad.run(x * 0.3);
                mix += y * ae * v.vel;
                if v.cut > top_cut {
                    top_cut = v.cut;
                    top_env = ae;
                }
            }
            l[i] = mix;
            r[i] = mix;
        }
        self.tel = Tel { cut: top_cut, env: top_env, aux: self.lfo_v * 0.5 + 0.5 };
    }

    fn voices(&self) -> usize {
        self.book.count()
    }

    fn tel(&self) -> Tel {
        self.tel
    }
}
