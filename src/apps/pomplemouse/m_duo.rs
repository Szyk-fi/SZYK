//! DUO CAT: a duophonic synth. Two voices share one fat filter: the lowest held note goes to the first voice and the
//! highest to the second, each with two oscillators (second one detuned or an interval away, optional hard sync) and
//! a sub. The filter switches between a 12 dB and a 24 dB slope and has a drive stage that thickens everything in front
//! of it. Inspired by the sound of the small duophonic stompbox-sized synths.

use super::dsp::*;
use super::model::*;
use super::params::*;

slots! {
    WAVE1: pick("Osc1 Wave", &["SAW", "PULSE"], 0).g(0),
    WAVE2: pick("Osc2 Wave", &["SAW", "PULSE"], 0).g(0),
    INTERVAL: lin("Osc2 Interval", -12.0, 12.0, "st", 0.0).g(0),
    DETUNE: lin("Osc2 Detune", -50.0, 50.0, "ct", 9.0).g(0),
    PW: lin("Pulse Width", 5.0, 95.0, "%", 50.0).g(0),
    SYNC: pick("Sync", OFFON, 0).g(0),
    MIX: amt("Osc2 Level", 0.6).g(0),
    SUB: amt("Sub", 0.3).g(0),
    NOISE: amt("Noise", 0.0).g(0),
    CUTOFF: exp("Cutoff", 40.0, 16000.0, "Hz", 1400.0).g(1),
    RESO: amt("Resonance", 0.3).g(1),
    SLOPE: pick("Slope", &["12 dB", "24 dB"], 1).g(1),
    DRIVE: amt("Fat", 0.35).g(1),
    ENVAMT: amt("Env Amount", 0.4).g(1),
    ATTACK: time("Attack", 0.001, 4.0, 0.005).g(2).sl(),
    DECAY: time("Decay", 0.02, 4.0, 0.4).g(2).sl(),
    SUSTAIN: amt("Sustain", 0.5).g(2).sl(),
    RELEASE: time("Release", 0.02, 6.0, 0.25).g(2).sl(),
    LFO_RATE: exp("LFO Rate", 0.1, 20.0, "Hz", 4.0).g(3),
    LFO_AMT: amt("LFO>Filter", 0.0).g(3),
}

#[derive(Clone, Copy)]
struct V {
    p1: Phase,
    p2: Phase,
    sub: Phase,
    env: Env,
    note: f32,
    inc: [f32; 3],
}

pub struct DuoCat {
    sr: f32,
    stack: NoteStack,
    v: [V; 2],
    fenv: Env,
    w: [usize; 2],
    int2: f32,
    pw: f32,
    sync: bool,
    mix: f32,
    sub: f32,
    noise: f32,
    cutoff: f32,
    res: f32,
    slope24: bool,
    envamt: f32,
    lfo_hz: f32,
    lfo_a: f32,
    bend: f32,
    lfo: Lfo,
    lfo_v: f32,
    lad: Ladder,
    rng: Rng,
    ctl: u32,
    tel: Tel,
}

impl DuoCat {
    pub fn new() -> Self {
        let v = V { p1: Phase::default(), p2: Phase::default(), sub: Phase::default(), env: Env::default(), note: 48.0, inc: [0.0; 3] };
        DuoCat {
            sr: 48_000.0,
            stack: NoteStack::default(),
            v: [v; 2],
            fenv: Env::default(),
            w: [0; 2],
            int2: 0.0,
            pw: 0.5,
            sync: false,
            mix: 0.5,
            sub: 0.0,
            noise: 0.0,
            cutoff: 1400.0,
            res: 0.0,
            slope24: true,
            envamt: 0.0,
            lfo_hz: 4.0,
            lfo_a: 0.0,
            bend: 0.0,
            lfo: Lfo::new(13),
            lfo_v: 0.0,
            lad: Ladder::default(),
            rng: Rng::new(41),
            ctl: 0,
            tel: Tel::default(),
        }
    }

    fn assign(&mut self, new_note: Option<u8>) {
        if let Some((lo, hi)) = self.stack.extremes() {
            let single = self.stack.len() == 1;
            let targets = [lo, hi];
            for (k, t) in targets.iter().enumerate() {
                let fresh = new_note.map(|n| n == *t).unwrap_or(false);
                let v = &mut self.v[k];
                v.note = *t as f32;
                if fresh || (single && new_note.is_some()) {
                    v.env.on();
                } else if v.env.idle() {
                    v.env.on();
                }
            }
        }
    }
}

impl Model for DuoCat {
    fn set(&mut self, n: &[f32], c: &Ctx) {
        let r = |s: usize| rs(5, n, s);
        self.sr = c.sr;
        self.w = [r(WAVE1) as usize, r(WAVE2) as usize];
        self.int2 = r(INTERVAL) + r(DETUNE) / 100.0;
        self.pw = r(PW) / 100.0;
        self.sync = r(SYNC) >= 0.5;
        self.mix = r(MIX);
        self.sub = r(SUB);
        self.noise = r(NOISE);
        self.cutoff = r(CUTOFF);
        self.res = r(RESO);
        self.slope24 = r(SLOPE) >= 0.5;
        self.lad.drive = r(DRIVE);
        self.envamt = r(ENVAMT);
        self.lfo_hz = r(LFO_RATE);
        self.lfo_a = r(LFO_AMT);
        self.bend = c.bend_st;
        for v in self.v.iter_mut() {
            v.env.set(r(ATTACK), r(DECAY), r(SUSTAIN), r(RELEASE), c.sr);
        }
        self.fenv.set(r(ATTACK), r(DECAY), r(SUSTAIN) * 0.5, r(RELEASE), c.sr);
    }

    fn note_on(&mut self, note: u8, _vel: f32, _legato: bool, _accent: bool) {
        self.stack.push(note);
        self.fenv.on();
        self.assign(Some(note));
    }

    fn note_off(&mut self, note: u8) {
        self.stack.remove(note);
        if self.stack.len() == 0 {
            for v in self.v.iter_mut() {
                v.env.off();
            }
            self.fenv.off();
        } else {
            self.assign(None);
        }
    }

    fn all_off(&mut self) {
        self.stack.clear();
        for v in self.v.iter_mut() {
            v.env.kill();
        }
        self.fenv.kill();
        self.lad.clear();
    }

    fn render(&mut self, l: &mut [f32], r: &mut [f32], _input: &[f32]) {
        let sr = self.sr;
        if self.v.iter().all(|v| v.env.idle()) {
            l.fill(0.0);
            r.fill(0.0);
            return;
        }
        for i in 0..l.len() {
            if self.ctl % 8 == 0 {
                self.lfo_v = self.lfo.run(self.lfo_hz * 8.0, 0, sr);
                for k in 0..2 {
                    // with a single note the second voice sits a hair off so the two fatten each other
                    let spread = if k == 1 && self.stack.len() == 1 { 0.07 } else { 0.0 };
                    let st = self.v[k].note + self.bend + spread;
                    let f = midi_hz(st) / sr;
                    self.v[k].inc = [f.min(0.45), (midi_hz(st + self.int2) / sr).min(0.45), (f * 0.5).min(0.45)];
                }
                let oct = self.envamt * 5.0 * self.fenv.lvl + self.lfo_v * self.lfo_a * 2.0;
                let cut = (self.cutoff * oct.exp2()).clamp(30.0, sr * 0.42);
                self.lad.set(cut, self.res, sr);
                self.tel.cut = cut;
            }
            self.ctl = self.ctl.wrapping_add(1);
            self.fenv.run();
            let mut mix = 0.0;
            let mut top = 0.0f32;
            for k in 0..2 {
                let v = &mut self.v[k];
                let e = v.env.run();
                if v.env.idle() {
                    continue;
                }
                let wrapped = v.p1.step(v.inc[0]);
                if wrapped && self.sync {
                    v.p2.p = 0.0;
                } else {
                    v.p2.step(v.inc[1]);
                }
                v.sub.step(v.inc[2]);
                let o1 = if self.w[0] == 0 { saw(v.p1.p, v.inc[0]) } else { pulse(v.p1.p, v.inc[0], self.pw) };
                let o2 = if self.w[1] == 0 { saw(v.p2.p, v.inc[1]) } else { pulse(v.p2.p, v.inc[1], self.pw) };
                let s = o1 * (1.0 - self.mix * 0.4) + o2 * self.mix + self.sub * pulse(v.sub.p, v.inc[2], 0.5) * 0.7;
                mix += s * e;
                top = top.max(e);
            }
            mix += self.noise * self.rng.next() * 0.5 * top;
            let (y4, y2) = self.lad.run(mix * 0.22);
            let o = if self.slope24 { y4 } else { y2 * 1.2 };
            l[i] = o;
            r[i] = o;
            self.tel.env = top;
        }
    }

    fn voices(&self) -> usize {
        self.v.iter().filter(|v| !v.env.idle()).count()
    }

    fn tel(&self) -> Tel {
        self.tel
    }
}
