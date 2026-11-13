//! LADDER MONO: a three-oscillator monophonic bass and lead through a four-pole transistor-ladder filter. Each
//! oscillator has its own wave and level, the third sits an interval away (an octave down by default), a contour
//! envelope opens the filter and a second one shapes the amplitude. Last-note priority, legato without retrigger and
//! glide. Inspired by the sound of the big three-oscillator ladder-filter monosynths of the seventies.

use super::dsp::*;
use super::model::*;
use super::params::*;

slots! {
    RANGE: pick("Range", &["32'", "16'", "8'", "4'"], 2).g(0),
    WAVE1: pick("Osc1 Wave", WAVES, 1).g(0),
    WAVE2: pick("Osc2 Wave", WAVES, 1).g(0),
    WAVE3: pick("Osc3 Wave", WAVES, 2).g(0),
    LVL1: amt("Osc1 Level", 0.8).g(0),
    LVL2: amt("Osc2 Level", 0.7).g(0),
    LVL3: amt("Osc3 Level", 0.5).g(0),
    NOISE: amt("Noise", 0.0).g(0),
    DET2: lin("Osc2 Detune", -100.0, 100.0, "ct", 7.0).g(0),
    PITCH3: lin("Osc3 Pitch", -24.0, 24.0, "st", -12.0).g(0),
    CUTOFF: exp("Cutoff", 40.0, 18000.0, "Hz", 900.0).g(1),
    RESO: amt("Resonance", 0.35).g(1),
    ENVAMT: amt("Env Amount", 0.5).g(1),
    KEY: amt("Key Track", 0.5).g(1),
    ATTACK: time("Attack", 0.001, 2.0, 0.005).g(2).sl(),
    DECAY: time("Decay", 0.02, 4.0, 0.35).g(2).sl(),
    SUSTAIN: amt("Sustain", 0.25).g(2).sl(),
    RELEASE: time("Release", 0.02, 4.0, 0.2).g(2).sl(),
    GLIDE: time("Glide", 0.001, 1.5, 0.001).g(4),
    DRIVE: amt("Drive", 0.2).g(4),
}

const RANGE_ST: [f32; 4] = [-24.0, -12.0, 0.0, 12.0];

pub struct LadderMono {
    sr: f32,
    range: f32,
    w: [usize; 3],
    lv: [f32; 3],
    noise: f32,
    off: [f32; 3],
    cut: Smooth,
    cut_t: f32,
    res: f32,
    envamt: f32,
    key: f32,
    glide_a: f32,
    ph: [Phase; 3],
    inc: [f32; 3],
    lad: Ladder,
    fenv: Env,
    aenv: Env,
    stack: NoteStack,
    cur: f32,
    tgt: f32,
    gate: bool,
    vel: f32,
    accent: f32,
    bend: f32,
    rng: Rng,
    tel: Tel,
    n_ctl: u32,
}

impl LadderMono {
    pub fn new() -> Self {
        LadderMono {
            sr: 48_000.0,
            range: 0.0,
            w: [1; 3],
            lv: [0.0; 3],
            noise: 0.0,
            off: [0.0; 3],
            cut: Smooth::default(),
            cut_t: 900.0,
            res: 0.0,
            envamt: 0.0,
            key: 0.0,
            glide_a: 1.0,
            ph: [Phase::default(); 3],
            inc: [0.0; 3],
            lad: Ladder::default(),
            fenv: Env::default(),
            aenv: Env::default(),
            stack: NoteStack::default(),
            cur: 48.0,
            tgt: 48.0,
            gate: false,
            vel: 1.0,
            accent: 0.0,
            bend: 0.0,
            rng: Rng::new(7),
            tel: Tel::default(),
            n_ctl: 0,
        }
    }
}

impl Model for LadderMono {
    fn set(&mut self, n: &[f32], c: &Ctx) {
        let r = |s: usize| rs(0, n, s);
        self.sr = c.sr;
        self.range = RANGE_ST[r(RANGE) as usize % 4];
        self.w = [r(WAVE1) as usize, r(WAVE2) as usize, r(WAVE3) as usize];
        self.lv = [r(LVL1), r(LVL2), r(LVL3)];
        self.noise = r(NOISE);
        self.off = [0.0, r(DET2) / 100.0, r(PITCH3)];
        self.cut_t = r(CUTOFF);
        self.res = r(RESO);
        self.envamt = r(ENVAMT);
        self.key = r(KEY);
        let g = r(GLIDE);
        self.glide_a = if g <= 0.0015 { 1.0 } else { coef_t(g, c.sr / 8.0) };
        self.bend = c.bend_st;
        self.lad.drive = r(DRIVE);
        self.fenv.set(r(ATTACK), r(DECAY), r(SUSTAIN), r(RELEASE), c.sr);
        self.aenv.set(0.0015, 0.1, 1.0, r(RELEASE).max(0.03), c.sr);
    }

    fn note_on(&mut self, note: u8, vel: f32, legato: bool, accent: bool) {
        let overlap = self.gate && self.stack.len() > 0;
        self.stack.push(note);
        self.tgt = note as f32;
        if self.aenv.idle() {
            self.cur = self.tgt;
        }
        if !(overlap || (legato && self.gate)) {
            self.fenv.on();
            self.aenv.on();
        }
        self.gate = true;
        self.vel = 0.55 + 0.45 * vel;
        self.accent = if accent { 1.0 } else { 0.0 };
    }

    fn note_off(&mut self, note: u8) {
        match self.stack.remove(note) {
            Some(top) => self.tgt = top as f32,
            None => {
                self.gate = false;
                self.fenv.off();
                self.aenv.off();
            }
        }
    }

    fn all_off(&mut self) {
        self.stack.clear();
        self.gate = false;
        self.fenv.kill();
        self.aenv.kill();
        self.lad.clear();
    }

    fn render(&mut self, l: &mut [f32], r: &mut [f32], _input: &[f32]) {
        let sr = self.sr;
        if self.aenv.idle() {
            l.fill(0.0);
            r.fill(0.0);
            return;
        }
        let mut hz = 100.0;
        let mut cutoff = 1000.0;
        for i in 0..l.len() {
            if self.n_ctl % 8 == 0 {
                self.cur += (self.tgt - self.cur) * self.glide_a;
                let st = self.cur + self.range + self.bend;
                hz = midi_hz(st);
                for k in 0..3 {
                    self.inc[k] = (hz * (self.off[k] / 12.0).exp2() / sr).min(0.45);
                }
                let base = self.cut.to(self.cut_t, 0.3);
                let boost = 1.0 + 0.6 * self.accent;
                let oct = self.envamt * 6.0 * self.fenv.lvl * boost + self.key * (self.cur - 48.0) / 12.0;
                cutoff = (base * oct.exp2()).clamp(20.0, sr * 0.42);
                self.lad.set(cutoff, self.res, sr);
                self.tel.cut = cutoff;
            }
            self.n_ctl = self.n_ctl.wrapping_add(1);
            let mut s = 0.0;
            for k in 0..3 {
                self.ph[k].step(self.inc[k]);
                s += self.lv[k] * wave4(self.w[k], self.ph[k].p, self.inc[k], 0.3);
            }
            s += self.noise * self.rng.next();
            self.fenv.run();
            let a = self.aenv.run();
            let (y, _) = self.lad.run(s * 0.32);
            let o = y * a * self.vel * (0.9 + 0.2 * self.accent);
            l[i] = o;
            r[i] = o;
        }
        let _ = (hz, cutoff);
        self.tel.env = self.aenv.lvl;
    }

    fn voices(&self) -> usize {
        usize::from(!self.aenv.idle())
    }

    fn tel(&self) -> Tel {
        self.tel
    }
}
