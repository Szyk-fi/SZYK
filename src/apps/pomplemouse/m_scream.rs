//! SCREAMER: a semi-modular monophonic synth with two oscillators (the second can ring-modulate the first), noise and
//! two separate two-pole filters in series, a high-pass and a low-pass, each with its own peak control. The peak runs
//! through a saturating integrator so it screams instead of ringing politely. Inspired by the sound of the
//! compact Japanese semi-modular monosynths of the late seventies.

use super::dsp::*;
use super::model::*;
use super::params::*;

slots! {
    V1WAVE: pick("VCO1 Wave", &["SAW", "PULSE"], 0).g(0),
    V1RANGE: pick("VCO1 Range", &["32'", "16'", "8'", "4'"], 2).g(0),
    PW: lin("Pulse Width", 5.0, 95.0, "%", 50.0).g(0),
    V2WAVE: pick("VCO2 Wave", &["SAW", "PULSE", "RING"], 0).g(0),
    V2INT: lin("VCO2 Interval", -12.0, 12.0, "st", 0.0).g(0),
    V2FINE: lin("VCO2 Fine", -50.0, 50.0, "ct", 8.0).g(0),
    VMIX: amt("VCO2 Level", 0.5).g(0),
    NOISE: amt("Noise", 0.0).g(0),
    HP_CUT: exp("HP Cutoff", 20.0, 8000.0, "Hz", 80.0).g(1),
    HP_PEAK: amt("HP Peak", 0.2).g(1),
    LP_CUT: exp("LP Cutoff", 60.0, 16000.0, "Hz", 1800.0).g(1),
    LP_PEAK: amt("LP Peak", 0.45).g(1),
    SCREAM: amt("Scream", 0.3).g(1),
    ENV_LP: bi("Env>LP", 0.4).g(1),
    ENV_HP: bi("Env>HP", 0.0).g(1),
    ATTACK: time("Attack", 0.001, 3.0, 0.004).g(2).sl(),
    DECAY: time("Decay", 0.02, 4.0, 0.3).g(2).sl(),
    SUSTAIN: amt("Sustain", 0.3).g(2).sl(),
    RELEASE: time("Release", 0.02, 4.0, 0.15).g(2).sl(),
    GLIDE: time("Glide", 0.001, 1.5, 0.001).g(4),
}

const RANGE_ST: [f32; 4] = [-24.0, -12.0, 0.0, 12.0];

pub struct Screamer {
    sr: f32,
    m: Mono,
    p1: Phase,
    p2: Phase,
    inc: [f32; 2],
    w1: usize,
    w2: usize,
    range: f32,
    pw: f32,
    int2: f32,
    mix: f32,
    noise: f32,
    hp_cut: f32,
    hp_peak: f32,
    lp_cut: f32,
    lp_peak: f32,
    env_lp: f32,
    env_hp: f32,
    hp: Scream,
    lp: Scream,
    bend: f32,
    rng: Rng,
    ctl: u32,
    tel: Tel,
}

impl Screamer {
    pub fn new() -> Self {
        Screamer {
            sr: 48_000.0,
            m: Mono::new(),
            p1: Phase::default(),
            p2: Phase::default(),
            inc: [0.0; 2],
            w1: 0,
            w2: 0,
            range: 0.0,
            pw: 0.5,
            int2: 0.0,
            mix: 0.5,
            noise: 0.0,
            hp_cut: 80.0,
            hp_peak: 0.0,
            lp_cut: 1800.0,
            lp_peak: 0.0,
            env_lp: 0.0,
            env_hp: 0.0,
            hp: Scream::default(),
            lp: Scream::default(),
            bend: 0.0,
            rng: Rng::new(21),
            ctl: 0,
            tel: Tel::default(),
        }
    }
}

impl Model for Screamer {
    fn set(&mut self, n: &[f32], c: &Ctx) {
        let r = |s: usize| rs(3, n, s);
        self.sr = c.sr;
        self.w1 = r(V1WAVE) as usize;
        self.w2 = r(V2WAVE) as usize;
        self.range = RANGE_ST[r(V1RANGE) as usize % 4];
        self.pw = r(PW) / 100.0;
        self.int2 = r(V2INT) + r(V2FINE) / 100.0;
        self.mix = r(VMIX);
        self.noise = r(NOISE);
        self.hp_cut = r(HP_CUT);
        self.hp_peak = r(HP_PEAK);
        self.lp_cut = r(LP_CUT);
        self.lp_peak = r(LP_PEAK);
        self.env_lp = r(ENV_LP);
        self.env_hp = r(ENV_HP);
        self.hp.sat = r(SCREAM);
        self.lp.sat = r(SCREAM);
        self.bend = c.bend_st;
        self.m.set_glide(r(GLIDE), c.sr);
        self.m.fenv.set(r(ATTACK), r(DECAY), r(SUSTAIN), r(RELEASE), c.sr);
        self.m.aenv.set(0.002, 0.1, 1.0, r(RELEASE).max(0.03), c.sr);
    }

    fn note_on(&mut self, note: u8, vel: f32, legato: bool, accent: bool) {
        self.m.on(note, vel, legato, accent);
    }

    fn note_off(&mut self, note: u8) {
        self.m.off(note);
    }

    fn all_off(&mut self) {
        self.m.kill();
        self.hp.clear();
        self.lp.clear();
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
                let cur = self.m.glide();
                let st = cur + self.range + self.bend;
                self.inc[0] = (midi_hz(st) / sr).min(0.4);
                self.inc[1] = (midi_hz(st + self.int2) / sr).min(0.4);
                let fe = self.m.fenv.lvl * (1.0 + 0.5 * self.m.accent);
                let lc = (self.lp_cut * (self.env_lp * 5.0 * fe).exp2()).clamp(40.0, sr * 0.16);
                let hc = (self.hp_cut * (self.env_hp * 5.0 * fe).exp2()).clamp(15.0, sr * 0.16);
                self.lp.set(lc, self.lp_peak, sr);
                self.hp.set(hc, self.hp_peak, sr);
                self.tel.cut = lc;
            }
            self.ctl = self.ctl.wrapping_add(1);
            self.p1.step(self.inc[0]);
            self.p2.step(self.inc[1]);
            let o1 = if self.w1 == 0 { saw(self.p1.p, self.inc[0]) } else { pulse(self.p1.p, self.inc[0], self.pw) };
            let o2 = match self.w2 {
                0 => saw(self.p2.p, self.inc[1]),
                1 => pulse(self.p2.p, self.inc[1], self.pw),
                _ => o1 * pulse(self.p2.p, self.inc[1], 0.5) * 1.4,
            };
            let x = o1 * (1.0 - self.mix * 0.5) + o2 * self.mix + self.noise * self.rng.next() * 0.8;
            self.m.fenv.run();
            let a = self.m.aenv.run();
            let (_, h) = self.hp.run(x * 0.35);
            let (lo, _) = self.lp.run(h);
            let o = lo * a * self.m.vel * (0.9 + 0.25 * self.m.accent);
            let o = tanh_f(o);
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
