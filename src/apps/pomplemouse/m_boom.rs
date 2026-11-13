//! BOOM and SNAP: two analog-style drum machines on one lane layout (kick, snare, clap, closed hat, open hat, tom,
//! percussion, rim). BOOM is the long, round, boom-style kit: a sine kick with a slow sub tail, a two-tone snare,
//! a clap of staggered noise bursts, metallic hats from six square oscillators and a cowbell. SNAP is the short,
//! punchy kit: a kick with a hard click and fast pitch drop, a noisy snare, a tighter clap with a tail, brighter hats
//! with added noise and a ride. Both are synthesised, nothing is sampled. Inspired by the sound of the two classic
//! analog drum machines of the early eighties.

use super::dsp::*;
use super::model::*;
use super::params::*;

slots! {
    KICK_TUNE: exp("Kick Tune", 35.0, 90.0, "Hz", 52.0).g(0),
    KICK_DEC: time("Kick Decay", 0.1, 1.6, 0.5).g(2).sl(),
    KICK_PUNCH: amt("Kick Punch", 0.5).g(0),
    SNARE_TONE: exp("Snare Tone", 120.0, 320.0, "Hz", 190.0).g(0),
    SNARE_SNAP: amt("Snare Snap", 0.6).g(0),
    SNARE_DEC: time("Snare Decay", 0.05, 0.6, 0.2).g(2).sl(),
    CLAP_DEC: time("Clap Decay", 0.08, 0.8, 0.3).g(2).sl(),
    CLAP_SPREAD: amt("Clap Spread", 0.5).g(0),
    CHAT_DEC: time("C.Hat Decay", 0.02, 0.2, 0.05).g(2).sl(),
    OHAT_DEC: time("O.Hat Decay", 0.1, 1.2, 0.4).g(2).sl(),
    HAT_TONE: amt("Hat Tone", 0.5).g(1),
    TOM_TUNE: exp("Tom Tune", 70.0, 260.0, "Hz", 120.0).g(0),
    TOM_DEC: time("Tom Decay", 0.1, 0.9, 0.35).g(2).sl(),
    PERC_TUNE: exp("Perc Tune", 300.0, 1200.0, "Hz", 540.0).g(0),
    PERC_DEC: time("Perc Decay", 0.1, 1.5, 0.5).g(2).sl(),
    RIM_TONE: amt("Rim Tone", 0.5).g(1),
    ACCENT: amt("Accent", 0.6).g(4),
    DRIVE: amt("Drive", 0.2).g(4),
    HAT_LVL: amt("Hat Level", 0.6).g(4),
    PERC_LVL: amt("Perc Level", 0.5).g(4),
}

pub const LANES: usize = 8;
pub const LANE_NAMES: [&str; LANES] = ["KICK", "SNARE", "CLAP", "C.HAT", "O.HAT", "TOM", "PERC", "RIM"];
pub const LANE_NAMES_SNAP: [&str; LANES] = ["KICK", "SNARE", "CLAP", "C.HAT", "O.HAT", "TOM", "RIDE", "RIM"];
/// The note each lane answers to (General-MIDI-like).
pub const LANE_NOTES: [u8; LANES] = [36, 38, 39, 42, 46, 45, 56, 37];
const PAN: [f32; LANES] = [0.0, -0.08, 0.1, 0.3, 0.35, -0.3, 0.2, -0.2];

/// Which lane a MIDI note plays: the General MIDI drum notes, anything else folds onto the eight lanes.
pub fn lane_of(note: u8) -> usize {
    match note {
        35 | 36 => 0,
        37 | 31 => 7,
        38 | 40 => 1,
        39 => 2,
        42 | 44 => 3,
        46 => 4,
        41 | 43 | 45 | 47 | 48 | 50 => 5,
        49 | 51 | 53 | 56 | 59 => 6,
        n => (n as usize) % LANES,
    }
}

const METAL: [f32; 6] = [205.3, 304.4, 369.6, 522.7, 540.0, 800.0];

#[derive(Clone, Copy)]
struct Lane {
    on: bool,
    t: f32,
    vel: f32,
    note: u8,
    e1: f32,
    e2: f32,
    k1: f32,
    k2: f32,
    ph: [Phase; 6],
    f1: Svf,
    f2: Svf,
    nz: OnePole,
}

impl Lane {
    fn new() -> Self {
        Lane { on: false, t: 0.0, vel: 1.0, note: 36, e1: 0.0, e2: 0.0, k1: 0.999, k2: 0.999, ph: [Phase::default(); 6], f1: Svf::default(), f2: Svf::default(), nz: OnePole::default() }
    }
}

pub struct DrumMachine {
    snap: bool,
    sr: f32,
    n: [f32; NP],
    lanes: [Lane; LANES],
    rng: Rng,
    /// 1.0 for a block after a kick hit, for the screen
    pub kick_flash: f32,
    hit_flash: [f32; LANES],
    tel: Tel,
}

fn kdecay(tau: f32, sr: f32) -> f32 {
    (-1.0 / (tau.max(1e-4) * sr)).exp()
}

impl DrumMachine {
    pub fn new(snap: bool) -> Self {
        DrumMachine { snap, sr: 48_000.0, n: [0.0; NP], lanes: [Lane::new(); LANES], rng: Rng::new(71), kick_flash: 0.0, hit_flash: [0.0; LANES], tel: Tel::default() }
    }

    fn r(&self, s: usize) -> f32 {
        rs(if self.snap { 10 } else { 9 }, &self.n, s)
    }

    pub fn flash(&self, lane: usize) -> f32 {
        self.hit_flash[lane % LANES]
    }

    fn hit(&mut self, lane: usize, note: u8, vel: f32, accent: bool) {
        let sr = self.sr;
        let snap = self.snap;
        let acc = if accent { 1.0 + self.r(ACCENT) * 0.7 } else { 1.0 };
        let hat_tone = self.r(HAT_TONE);
        let (kd, sd, cd, chd, ohd, td, pd) = (self.r(KICK_DEC), self.r(SNARE_DEC), self.r(CLAP_DEC), self.r(CHAT_DEC), self.r(OHAT_DEC), self.r(TOM_DEC), self.r(PERC_DEC));
        let rim_tone = self.r(RIM_TONE);
        if lane == 3 {
            // a closed hat chokes the open one
            self.lanes[4].on = false;
        }
        let l = &mut self.lanes[lane];
        l.on = true;
        l.t = 0.0;
        l.vel = (0.5 + 0.5 * vel) * acc;
        l.note = note;
        l.e1 = 1.0;
        l.e2 = 1.0;
        for p in l.ph.iter_mut() {
            p.p = 0.0;
        }
        l.f1.clear();
        l.f2.clear();
        match lane {
            0 => {
                l.k1 = kdecay(if snap { kd * 0.35 } else { kd * 0.7 }, sr);
                l.k2 = kdecay(if snap { 0.012 } else { 0.03 }, sr);
            }
            1 => {
                l.k1 = kdecay(if snap { 0.07 } else { 0.09 }, sr);
                l.k2 = kdecay(if snap { sd * 1.1 } else { sd * 0.8 }, sr);
                l.f1.set(if snap { 1200.0 } else { 1800.0 }, 0.9, sr);
            }
            2 => {
                l.k1 = kdecay(cd * if snap { 0.5 } else { 0.35 }, sr);
                l.f1.set(if snap { 1350.0 } else { 1100.0 }, if snap { 2.2 } else { 1.3 }, sr);
            }
            3 | 4 => {
                let d = if lane == 3 { chd } else { ohd };
                l.k1 = kdecay(d * if snap { 0.8 } else { 1.0 }, sr);
                l.k2 = kdecay(d * 0.25, sr);
                l.f1.set((if snap { 7500.0 } else { 7000.0 }) * (0.8 + hat_tone * 0.5), 2.0, sr);
                l.f2.set(if snap { 6500.0 } else { 7500.0 }, 0.8, sr);
            }
            5 => {
                l.k1 = kdecay(td, sr);
                l.k2 = kdecay(if snap { 0.03 } else { 0.06 }, sr);
            }
            6 => {
                l.k1 = kdecay(pd * if snap { 1.4 } else { 0.6 }, sr);
                l.k2 = kdecay(if snap { 0.2 } else { 0.012 }, sr);
                l.f1.set(if snap { 5200.0 } else { 2600.0 }, if snap { 1.0 } else { 2.5 }, sr);
            }
            _ => {
                l.k1 = kdecay(if snap { 0.02 } else { 0.012 }, sr);
                l.k2 = kdecay(0.004, sr);
                l.f1.set(1500.0 + rim_tone * 2500.0, 2.0, sr);
            }
        }
        if lane < LANES {
            self.hit_flash[lane] = 1.0;
        }
        if lane == 0 {
            self.kick_flash = 1.0;
        }
    }

    #[inline]
    fn lane_sample(&mut self, k: usize, p: &[f32; 20]) -> f32 {
        let sr = self.sr;
        let snap = self.snap;
        let dt = 1.0 / sr;
        let noise = self.rng.next();
        let l = &mut self.lanes[k];
        l.t += dt;
        let t = l.t;
        l.e1 *= l.k1;
        l.e2 *= l.k2;
        let out = match k {
            0 => {
                let punch = p[KICK_PUNCH];
                let f0 = p[KICK_TUNE];
                let drop = if snap { 1.0 + (2.0 + 5.0 * punch) * l.e2 } else { 1.0 + (1.2 + 2.2 * punch) * l.e2 };
                l.ph[0].step((f0 * drop * dt).min(0.45));
                let body = sin_t(l.ph[0].p) * l.e1;
                let click = if snap { noise * (-t * 900.0).exp() * punch * 0.9 } else { noise * (-t * 1500.0).exp() * punch * 0.25 };
                let x = body * 1.1 + click;
                if snap { tanh_f(x * 2.2) * 0.85 } else { tanh_f(x * 1.3) * 0.95 }
            }
            1 => {
                let f = p[SNARE_TONE] * if snap { 1.0 + 0.25 * l.e2 } else { 1.0 };
                l.ph[0].step((f * dt).min(0.45));
                l.ph[1].step((f * 1.8 * dt).min(0.45));
                let tone = (sin_t(l.ph[0].p) * 0.7 + sin_t(l.ph[1].p) * 0.35) * l.e1;
                let (_, _, hp) = l.f1.run(noise);
                let nz = hp * l.e2 * p[SNARE_SNAP] * if snap { 1.4 } else { 1.0 };
                (tone * (if snap { 0.9 } else { 0.8 }) + nz * 0.7) * 0.9
            }
            2 => {
                // staggered noise bursts, then the tail
                let sp = 0.6 + p[CLAP_SPREAD] * 0.9;
                let gap = if snap { 0.0085 } else { 0.0115 } * sp;
                let nb = if snap { 4 } else { 3 };
                let mut burst = 0.0;
                for b in 0..nb {
                    let tb = t - b as f32 * gap;
                    if tb >= 0.0 {
                        burst += (-tb * 520.0).exp() * if b + 1 == nb { 0.6 } else { 1.0 };
                    }
                }
                let tail = l.e1 * if snap { 0.5 } else { 0.4 };
                let (_, bp, _) = l.f1.run(noise);
                bp * (burst * 0.55 + tail) * 1.6
            }
            3 | 4 => {
                let tone = p[HAT_TONE];
                let mut s = 0.0;
                for i in 0..6 {
                    let f = METAL[i] * (0.85 + tone * 0.35) * if snap { 1.0 } else { 1.0 };
                    l.ph[i].step((f * dt).min(0.45));
                    s += if l.ph[i].p < 0.5 { 1.0 } else { -1.0 };
                }
                let mix = if snap { s * 0.12 + noise * 0.55 } else { s * 0.18 + noise * 0.1 };
                let (_, bp, _) = l.f1.run(mix);
                let (_, _, hp) = l.f2.run(bp * if snap { 1.0 } else { 1.6 });
                let env = if snap { l.e1 * (0.6 + 0.4 * l.e2) } else { l.e1 * (0.5 + 0.5 * l.e2) };
                hp * env * p[HAT_LVL] * 1.6
            }
            5 => {
                let f = p[TOM_TUNE] * ((l.note as f32 - 45.0) / 12.0).exp2() * (1.0 + (if snap { 0.9 } else { 0.4 }) * l.e2);
                l.ph[0].step((f * dt).min(0.45));
                let click = if snap { noise * (-t * 700.0).exp() * 0.25 } else { 0.0 };
                (sin_t(l.ph[0].p) * l.e1 + click) * 0.9
            }
            6 => {
                if snap {
                    // ride: metallic squares and noise through a high band, long tail
                    let mut s = 0.0;
                    for i in 0..6 {
                        l.ph[i].step((METAL[i] * 1.7 * (p[PERC_TUNE] / 540.0) * dt).min(0.45));
                        s += if l.ph[i].p < 0.5 { 1.0 } else { -1.0 };
                    }
                    let (_, bp, _) = l.f1.run(s * 0.1 + noise * 0.25);
                    bp * (l.e1 * 0.8 + l.e2 * 0.5) * p[PERC_LVL] * 1.6
                } else {
                    // cowbell: two detuned squares through a narrow band, a hard knock then a short ring
                    let f = p[PERC_TUNE];
                    l.ph[0].step((f * dt).min(0.45));
                    l.ph[1].step((f * 1.481 * dt).min(0.45));
                    let s = (if l.ph[0].p < 0.5 { 1.0 } else { -1.0 }) + (if l.ph[1].p < 0.5 { 1.0 } else { -1.0 });
                    let (_, bp, _) = l.f1.run(s * 0.5);
                    bp * (l.e2 * 0.7 + l.e1 * 0.3) * p[PERC_LVL] * 2.2
                }
            }
            _ => {
                let rt = 1700.0 + p[RIM_TONE] * 1500.0;
                l.ph[0].step((rt * dt).min(0.45));
                l.ph[1].step((rt * 0.28 * dt).min(0.45));
                let (_, bp, _) = l.f1.run(noise);
                (sin_t(l.ph[0].p) * 0.5 * l.e1 + sin_t(l.ph[1].p) * 0.5 * l.e1 + bp * l.e2 * 1.4) * 0.8
            }
        };
        if l.e1 < 1e-4 && l.e2 < 1e-4 && t > 0.01 {
            l.on = false;
        }
        out * l.vel
    }
}

impl Model for DrumMachine {
    fn set(&mut self, n: &[f32], c: &Ctx) {
        self.n = panel_of(n);
        self.sr = c.sr;
    }

    fn note_on(&mut self, note: u8, vel: f32, _legato: bool, accent: bool) {
        let lane = lane_of(note);
        self.hit(lane, note, vel, accent);
    }

    fn note_off(&mut self, _note: u8) {}

    fn all_off(&mut self) {
        for l in self.lanes.iter_mut() {
            l.on = false;
        }
    }

    fn render(&mut self, l: &mut [f32], r: &mut [f32], _input: &[f32]) {
        let mid = if self.snap { 10 } else { 9 };
        let mut p = [0.0f32; 20];
        for (s, v) in p.iter_mut().enumerate() {
            *v = rs(mid, &self.n, s);
        }
        let drive = p[DRIVE];
        self.kick_flash *= 0.9;
        for f in self.hit_flash.iter_mut() {
            *f *= 0.92;
        }
        for i in 0..l.len() {
            let (mut ol, mut orr) = (0.0, 0.0);
            for k in 0..LANES {
                if !self.lanes[k].on {
                    continue;
                }
                let s = self.lane_sample(k, &p);
                let pn = (PAN[k] + 1.0) * 0.5;
                ol += s * (1.0 - pn) * 1.4;
                orr += s * pn * 1.4;
            }
            let g = 1.0 + drive * 2.5;
            l[i] = tanh_f(ol * g) / (1.0 + drive * 0.8);
            r[i] = tanh_f(orr * g) / (1.0 + drive * 0.8);
        }
        self.tel = Tel { cut: 0.0, env: self.lanes.iter().map(|l| if l.on { l.e1 } else { 0.0 }).fold(0.0, f32::max), aux: self.kick_flash };
    }

    fn voices(&self) -> usize {
        self.lanes.iter().filter(|l| l.on).count()
    }

    fn tel(&self) -> Tel {
        self.tel
    }
}
