//! CHORUS POLY: a six-voice polysynth built around a digitally stable oscillator (saw, pulse with width and PWM, a
//! square sub and noise), a stepped high-pass, a resonant four-pole low-pass per voice, one ADSR that works both
//! filter and amplifier, a triangle LFO, and the stereo chorus that gives it its lush width. Inspired by the sound of
//! the late-seventies DCO polysynths.

use super::dsp::*;
use super::fx::*;
use super::model::*;
use super::params::*;

slots! {
    SAW: amt("Saw", 0.8).g(0),
    PULSE: amt("Pulse", 0.0).g(0),
    WIDTH: lin("Pulse Width", 5.0, 95.0, "%", 50.0).g(0),
    PWM: amt("PWM", 0.0).g(0),
    SUB: amt("Sub", 0.3).g(0),
    NOISE: amt("Noise", 0.0).g(0),
    HPF: pick("HPF", &["0", "1", "2", "3"], 0).g(1),
    CUTOFF: exp("Cutoff", 40.0, 18000.0, "Hz", 3200.0).g(1),
    RESO: amt("Resonance", 0.15).g(1),
    ENVAMT: bi("Env Amount", 0.25).g(1),
    KEY: amt("Key Follow", 0.5).g(1),
    ATTACK: time("Attack", 0.001, 4.0, 0.01).g(2).sl(),
    DECAY: time("Decay", 0.02, 6.0, 0.6).g(2).sl(),
    SUSTAIN: amt("Sustain", 0.7).g(2).sl(),
    RELEASE: time("Release", 0.02, 6.0, 0.35).g(2).sl(),
    LFO_RATE: exp("LFO Rate", 0.1, 20.0, "Hz", 3.0).g(3),
    LFO_PITCH: amt("LFO Pitch", 0.0).g(3),
    LFO_FILT: amt("LFO Filter", 0.0).g(3),
    CHORUS: pick("Chorus", &["OFF", "I", "II", "I+II"], 1).g(4),
    DETUNE: amt("Detune", 0.2).g(4),
}

const N: usize = 6;
const HPF_HZ: [f32; 4] = [0.0, 130.0, 320.0, 800.0];

#[derive(Clone, Copy)]
struct V {
    ph: Phase,
    sub: Phase,
    lad: Ladder,
    env: Env,
    vel: f32,
    drift: f32,
    cut: f32,
    inc: f32,
}

pub struct ChorusPoly {
    sr: f32,
    book: Book<N>,
    v: [V; N],
    saw: f32,
    pulse: f32,
    width: f32,
    pwm: f32,
    sub: f32,
    noise: f32,
    hpf: f32,
    cutoff: f32,
    res: f32,
    envamt: f32,
    key: f32,
    lfo_hz: f32,
    lfo_p: f32,
    lfo_f: f32,
    chorus: usize,
    detune: f32,
    bend: f32,
    lfo: Lfo,
    lfo_v: f32,
    hp: OnePole,
    fx: ModFx,
    rng: Rng,
    ctl: u32,
    tel: Tel,
}

impl ChorusPoly {
    pub fn new() -> Self {
        let v = V { ph: Phase::default(), sub: Phase::default(), lad: Ladder::default(), env: Env::default(), vel: 1.0, drift: 0.0, cut: 1000.0, inc: 0.0 };
        ChorusPoly {
            sr: 48_000.0,
            book: Book::default(),
            v: [v; N],
            saw: 0.0,
            pulse: 0.0,
            width: 0.5,
            pwm: 0.0,
            sub: 0.0,
            noise: 0.0,
            hpf: 0.0,
            cutoff: 3000.0,
            res: 0.0,
            envamt: 0.0,
            key: 0.0,
            lfo_hz: 3.0,
            lfo_p: 0.0,
            lfo_f: 0.0,
            chorus: 1,
            detune: 0.0,
            bend: 0.0,
            lfo: Lfo::new(3),
            lfo_v: 0.0,
            hp: OnePole::default(),
            fx: ModFx::new(),
            rng: Rng::new(11),
            ctl: 0,
            tel: Tel::default(),
        }
    }
}

impl Model for ChorusPoly {
    fn set(&mut self, n: &[f32], c: &Ctx) {
        let r = |s: usize| rs(1, n, s);
        self.sr = c.sr;
        self.saw = r(SAW);
        self.pulse = r(PULSE);
        self.width = r(WIDTH) / 100.0;
        self.pwm = r(PWM);
        self.sub = r(SUB);
        self.noise = r(NOISE);
        self.hpf = HPF_HZ[r(HPF) as usize % 4];
        self.cutoff = r(CUTOFF);
        self.res = r(RESO);
        self.envamt = r(ENVAMT);
        self.key = r(KEY);
        self.lfo_hz = r(LFO_RATE);
        self.lfo_p = r(LFO_PITCH);
        self.lfo_f = r(LFO_FILT);
        self.chorus = r(CHORUS) as usize % 4;
        self.detune = r(DETUNE);
        self.bend = c.bend_st;
        for v in self.v.iter_mut() {
            v.env.set(r(ATTACK), r(DECAY), r(SUSTAIN), r(RELEASE), c.sr);
        }
    }

    fn note_on(&mut self, note: u8, vel: f32, _legato: bool, _accent: bool) {
        let i = self.book.alloc(note, N);
        let v = &mut self.v[i];
        v.drift = self.rng.next() * 0.2 * self.detune;
        v.vel = 0.5 + 0.5 * vel;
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
            v.lad.clear();
        }
        self.book.clear();
        self.fx.clear();
    }

    fn render(&mut self, l: &mut [f32], r: &mut [f32], _input: &[f32]) {
        let sr = self.sr;
        let hp_a = if self.hpf > 0.0 { pole_a(self.hpf, sr) } else { 0.0 };
        let (rate, depth) = match self.chorus {
            1 => (0.5, 0.55),
            2 => (0.83, 0.8),
            3 => (7.0, 0.12),
            _ => (0.5, 0.0),
        };
        let mp = ModP { kind: usize::from(self.chorus != 0), rate, depth, fb: 0.0, mix: 0.5, sr };
        let mut top_cut = 0.0f32;
        let mut top_env = 0.0f32;
        for i in 0..l.len() {
            if self.ctl % 8 == 0 {
                self.lfo_v = self.lfo.run(self.lfo_hz * 8.0, 1, sr);
                for k in 0..N {
                    if self.book.state[k] == 0 {
                        continue;
                    }
                    let st = self.book.note[k] as f32 + self.bend + self.v[k].drift + self.lfo_v * self.lfo_p * 0.6;
                    self.v[k].inc = (midi_hz(st) / sr).min(0.45);
                    let oct = self.envamt * 5.0 * self.v[k].env.lvl + self.key * (self.book.note[k] as f32 - 60.0) / 12.0 + self.lfo_v * self.lfo_f * 2.0;
                    let cut = (self.cutoff * oct.exp2()).clamp(30.0, sr * 0.42);
                    self.v[k].cut = cut;
                    self.v[k].lad.set(cut, self.res, sr);
                }
            }
            self.ctl = self.ctl.wrapping_add(1);
            let pw = (self.width + self.pwm * 0.4 * self.lfo_v).clamp(0.05, 0.95);
            let mut mix = 0.0;
            for k in 0..N {
                if self.book.state[k] == 0 {
                    continue;
                }
                let v = &mut self.v[k];
                let e = v.env.run();
                if v.env.idle() {
                    self.book.free(k);
                    v.lad.clear();
                    continue;
                }
                v.ph.step(v.inc);
                v.sub.step(v.inc * 0.5);
                let mut s = self.saw * saw(v.ph.p, v.inc) + self.pulse * pulse(v.ph.p, v.inc, pw) + self.sub * pulse(v.sub.p, v.inc * 0.5, 0.5) * 0.8;
                s += self.noise * self.rng.next();
                let (y, _) = v.lad.run(s * 0.28);
                mix += y * e * v.vel;
                if v.cut > top_cut {
                    top_cut = v.cut;
                    top_env = e;
                }
            }
            if hp_a > 0.0 {
                mix = self.hp.hp(mix, hp_a);
            }
            let (a, b) = self.fx.process(&mp, mix, mix);
            l[i] = a;
            r[i] = b;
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
