//! CUBE MONO: a compact monophonic bass synth: one oscillator with saw, pulse and PWM, a square sub-oscillator one or
//! two octaves down, noise, a resonant four-pole low-pass with a fast decaying contour, a triangle / square /
//! sample-and-hold LFO and an accent that opens the filter. It is meant to be driven by the step sequencer.
//! Inspired by the sound of the compact sub-oscillator monosynths.

use super::dsp::*;
use super::model::*;
use super::params::*;

slots! {
    SAW: amt("Saw", 0.7).g(0),
    PULSE: amt("Pulse", 0.0).g(0),
    PW: lin("Pulse Width", 5.0, 95.0, "%", 50.0).g(0),
    PWM: amt("PWM", 0.0).g(0),
    SUB: amt("Sub", 0.6).g(0),
    SUBMODE: pick("Sub Mode", &["-1 OCT", "-2 OCT", "-2 PULSE"], 0).g(0),
    NOISE: amt("Noise", 0.0).g(0),
    CUTOFF: exp("Cutoff", 50.0, 14000.0, "Hz", 700.0).g(1),
    RESO: amt("Resonance", 0.4).g(1),
    ENVAMT: amt("Env Amount", 0.55).g(1),
    ATTACK: time("Attack", 0.001, 1.0, 0.002).g(2).sl(),
    DECAY: time("Decay", 0.02, 3.0, 0.25).g(2).sl(),
    RELEASE: time("Release", 0.02, 3.0, 0.12).g(2).sl(),
    VCA: pick("VCA", &["GATE", "ENV"], 1).g(2),
    LFO_RATE: exp("LFO Rate", 0.05, 30.0, "Hz", 5.0).g(3),
    LFO_SHAPE: pick("LFO Shape", &["TRI", "SQR", "S&H"], 0).g(3),
    LFO_PITCH: amt("LFO>Pitch", 0.0).g(3),
    LFO_FILT: amt("LFO>Filter", 0.0).g(3),
    GLIDE: time("Glide", 0.001, 1.5, 0.001).g(4),
    ACCENT: amt("Accent", 0.6).g(4),
}

pub struct CubeMono {
    sr: f32,
    m: Mono,
    ph: Phase,
    sub: Phase,
    inc: f32,
    saw: f32,
    pulse: f32,
    pw: f32,
    pwm: f32,
    subl: f32,
    submode: usize,
    noise: f32,
    cutoff: f32,
    res: f32,
    envamt: f32,
    vca_env: bool,
    lfo_hz: f32,
    lfo_shape: usize,
    lfo_p: f32,
    lfo_f: f32,
    accent: f32,
    bend: f32,
    lfo: Lfo,
    lfo_v: f32,
    lad: Ladder,
    rng: Rng,
    ctl: u32,
    tel: Tel,
}

impl CubeMono {
    pub fn new() -> Self {
        CubeMono {
            sr: 48_000.0,
            m: Mono::new(),
            ph: Phase::default(),
            sub: Phase::default(),
            inc: 0.0,
            saw: 0.0,
            pulse: 0.0,
            pw: 0.5,
            pwm: 0.0,
            subl: 0.0,
            submode: 0,
            noise: 0.0,
            cutoff: 700.0,
            res: 0.0,
            envamt: 0.0,
            vca_env: true,
            lfo_hz: 5.0,
            lfo_shape: 0,
            lfo_p: 0.0,
            lfo_f: 0.0,
            accent: 0.0,
            bend: 0.0,
            lfo: Lfo::new(9),
            lfo_v: 0.0,
            lad: Ladder::default(),
            rng: Rng::new(31),
            ctl: 0,
            tel: Tel::default(),
        }
    }
}

impl Model for CubeMono {
    fn set(&mut self, n: &[f32], c: &Ctx) {
        let r = |s: usize| rs(4, n, s);
        self.sr = c.sr;
        self.saw = r(SAW);
        self.pulse = r(PULSE);
        self.pw = r(PW) / 100.0;
        self.pwm = r(PWM);
        self.subl = r(SUB);
        self.submode = r(SUBMODE) as usize;
        self.noise = r(NOISE);
        self.cutoff = r(CUTOFF);
        self.res = r(RESO);
        self.envamt = r(ENVAMT);
        self.vca_env = r(VCA) >= 0.5;
        self.lfo_hz = r(LFO_RATE);
        self.lfo_shape = [1, 3, 4][r(LFO_SHAPE) as usize % 3];
        self.lfo_p = r(LFO_PITCH);
        self.lfo_f = r(LFO_FILT);
        self.accent = r(ACCENT);
        self.bend = c.bend_st;
        self.lad.drive = 0.12;
        self.m.set_glide(r(GLIDE), c.sr);
        self.m.fenv.set(r(ATTACK), r(DECAY), 0.0, r(RELEASE), c.sr);
        self.m.aenv.set(0.001, r(DECAY).max(0.08) * 3.0, if self.vca_env { 0.0 } else { 1.0 }, r(RELEASE).max(0.02), c.sr);
        if self.vca_env {
            // the amplifier follows the same contour: it decays and holds a floor so the note does not vanish
            self.m.aenv.set(r(ATTACK).max(0.001), r(DECAY) * 2.5 + 0.1, 0.55, r(RELEASE).max(0.02), c.sr);
        }
    }

    fn note_on(&mut self, note: u8, vel: f32, legato: bool, accent: bool) {
        self.m.on(note, vel, legato, accent);
    }

    fn note_off(&mut self, note: u8) {
        self.m.off(note);
    }

    fn all_off(&mut self) {
        self.m.kill();
        self.lad.clear();
    }

    fn render(&mut self, l: &mut [f32], r: &mut [f32], _input: &[f32]) {
        let sr = self.sr;
        if self.m.aenv.idle() {
            l.fill(0.0);
            r.fill(0.0);
            return;
        }
        for i in 0..l.len() {
            if self.ctl % 8 == 0 {
                self.lfo_v = self.lfo.run(self.lfo_hz * 8.0, self.lfo_shape, sr);
                let cur = self.m.glide();
                let st = cur + self.bend + self.lfo_v * self.lfo_p * 0.8;
                self.inc = (midi_hz(st) / sr).min(0.45);
                let boost = 1.0 + self.m.accent * self.accent * 0.9;
                let oct = self.envamt * 6.0 * self.m.fenv.lvl * boost + self.lfo_v * self.lfo_f * 2.5 + (cur - 36.0) * 0.02;
                let cut = (self.cutoff * oct.exp2()).clamp(30.0, sr * 0.42);
                self.lad.set(cut, self.res, sr);
                self.tel.cut = cut;
            }
            self.ctl = self.ctl.wrapping_add(1);
            self.ph.step(self.inc);
            let (sdiv, spw) = match self.submode {
                0 => (0.5, 0.5),
                1 => (0.25, 0.5),
                _ => (0.25, 0.25),
            };
            self.sub.step(self.inc * sdiv);
            let pw = (self.pw + self.pwm * 0.4 * self.lfo_v).clamp(0.05, 0.95);
            let s = self.saw * saw(self.ph.p, self.inc) + self.pulse * pulse(self.ph.p, self.inc, pw) + self.subl * pulse(self.sub.p, self.inc * sdiv, spw) + self.noise * self.rng.next();
            self.m.fenv.run();
            let e = self.m.aenv.run();
            let a = if self.vca_env { e } else { 1.0 };
            let (y, _) = self.lad.run(s * 0.34);
            // gate mode: the amplifier simply opens and closes with a short release
            let gate_a = if self.vca_env { 1.0 } else { e };
            let o = y * a * gate_a * self.m.vel * (0.85 + 0.3 * self.m.accent * self.accent);
            l[i] = o;
            r[i] = o;
        }
        self.tel.env = self.m.aenv.lvl;
    }

    fn voices(&self) -> usize {
        usize::from(!self.m.aenv.idle())
    }

    fn tel(&self) -> Tel {
        self.tel
    }
}
