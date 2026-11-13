//! Pitch: analog-style octaver (divide-by-two flip-flops and a rectifier), expression pitch bender, interval
//! harmonizer, and a granular cloud. The shifters are two-tap crossfaded delay lines (see `dsp::Shifter`), which
//! is how the first digital pitch shifters worked: musical for intervals, with the small warble that implies.

use super::defs::*;
use super::dsp::*;

// ---------------------------------------------------------------- Sub Octaver
static OCT_CTLS: [Ctl; 7] = [
    knob("DRY", 0.6, Unit::pct()), knob("OCT -1", 0.6, Unit::pct()), knob("OCT -2", 0.0, Unit::pct()), knob("OCT +1", 0.0, Unit::pct()),
    knob("TONE", 0.5, Unit::pct()), hknob("SENS", 0.35, Unit::pct()), dip("SMOOTH SUB", true),
];
pub struct Octaver { iso: Biquad, env: Env, f1: f32, f2: f32, prev: f32, sub1: OnePole, sub2: OnePole, up_hp: OnePole, tone: OnePole, dc: DcBlock, hyst: bool }
impl Octaver {
    pub fn new(sr: f32) -> Self { Octaver { iso: Biquad::lowpass(500.0, 0.8, sr), env: Env::new(0.003, 0.12, sr), f1: 1.0, f2: 1.0, prev: 0.0, sub1: OnePole::lp(300.0, sr), sub2: OnePole::lp(300.0, sr), up_hp: OnePole::lp(120.0, sr), tone: OnePole::lp(3000.0, sr), dc: DcBlock::default(), hyst: false } }
}
impl Pedal for Octaver {
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        let thr = 0.002 + 0.03 * v[5];
        self.tone.set(expmap(v[4], 600.0, 8000.0), c.sr);
        let smooth = v[6] > 0.5;
        self.sub1.set(if smooth { 250.0 } else { 2500.0 }, c.sr);
        self.sub2.set(if smooth { 200.0 } else { 2000.0 }, c.sr);
        let Octaver { iso, env, f1, f2, prev, sub1, sub2, up_hp, tone, dc, hyst } = self;
        for s in io.iter_mut() {
            let x = *s;
            let e = env.run(x);
            // the fundamental, isolated, drives a Schmitt trigger and two flip-flops: f/2 and f/4 squares
            let y = iso.run(x);
            if !*hyst && y > thr && *prev <= thr { *hyst = true; *f1 = -*f1; if *f1 > 0.0 { *f2 = -*f2; } }
            if y < -thr { *hyst = false; }
            *prev = y;
            let gate = (e / (e + 0.01)).min(1.0);
            let s1 = sub1.lowpass(*f1) * gate * e.min(0.5).max(0.0).sqrt() * 1.4;
            let s2 = sub2.lowpass(*f2) * gate * e.min(0.5).max(0.0).sqrt() * 1.4;
            // octave up: full-wave rectification doubles the frequency, the DC it adds is blocked
            let up = dc.run(x.abs() * 2.0 - 0.0) * 0.9;
            let up = up - up_hp.lowpass(up) * 0.0;
            let wet = tone.lowpass(s1 * v[1] * 1.6 + s2 * v[2] * 1.8 + up * v[3] * 1.2);
            *s = x * v[0] * 1.3 + wet;
        }
    }
}
mk!(make_octaver, Octaver);

// ---------------------------------------------------------------- Pitch Bender (expression pitch shifter)
static BENDER_CTLS: [Ctl; 6] = [
    knob("POSITION", 0.0, Unit::pct()), knob("MIX", 0.7, Unit::pct()), knob("GLIDE", 0.2, Unit::log(0.005, 0.5, " s")),
    sw("SHIFT", &["OCT UP", "2 OCT UP", "5TH UP", "OCT DOWN", "2 OCT DOWN", "DIVE BOMB"], 0), sw("DRY", &["MUTED", "KEPT"], 1), hknob("WINDOW", 0.5, Unit::lin(20.0, 80.0, " ms", 0)),
];
pub struct Bender { sh: Shifter, pos: Sm, r: Sm }
impl Bender { pub fn new(sr: f32) -> Self { Bender { sh: Shifter::new((sr * 0.09) as usize), pos: Sm::new(0.0, 0.03, sr), r: Sm::new(1.0, 0.03, sr) } } }
impl Pedal for Bender {
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        // semitones at the toe; the heel is unison. Dive bomb goes from unison down to almost three octaves.
        let toe = [12.0f32, 24.0, 7.0, -12.0, -24.0, -34.0][(v[3] as usize).min(5)];
        self.sh.set_win(v[5] * 1e-3 * c.sr);
        let a = time_coef(v[2], c.sr);
        let Bender { sh, pos, r } = self;
        for s in io.iter_mut() {
            let p = pos.next(v[0]);
            let tgt = 2f32.powf(toe * p / 12.0);
            r.y += (tgt - r.y) * a;
            let w = sh.run(*s, r.y.clamp(0.05, 4.0));
            *s = if v[4] > 0.5 { *s * (1.0 - 0.3 * v[1]) + w * v[1] } else { w };
        }
    }
}
mk!(make_bender, Bender);

// ---------------------------------------------------------------- Harmonizer (two fixed-interval voices)
static HARM_CTLS: [Ctl; 9] = [
    knob("VOICE 1", 0.6667, Unit::lin(-12.0, 12.0, " st", 0)), knob("VOICE 2", 0.7917, Unit::lin(-12.0, 12.0, " st", 0)), knob("LEVEL 1", 0.6, Unit::pct()), knob("LEVEL 2", 0.4, Unit::pct()),
    knob("DETUNE", 0.2, Unit::lin(0.0, 50.0, " ct", 0)), knob("DRY", 0.8, Unit::pct()), sw("QUALITY", &["SMOOTH", "FAST"], 0), hknob("SPREAD", 0.0, Unit::pct()), hknob("STEREO", 1.0, Unit::pct()),
];
pub struct Harm { right: bool, a: Shifter, b: Shifter, ph: Phase }
impl Harm { pub fn new(sr: f32) -> Self { Harm { right: false, a: Shifter::new((sr * 0.06) as usize), b: Shifter::new((sr * 0.06) as usize), ph: Phase(0.0) } } }
impl Pedal for Harm {
    fn set_right(&mut self, _sr: f32) { self.right = true; }
    fn wide(&self) -> bool { true }
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        let w = if v[6] > 0.5 { 0.025 } else { 0.05 } * c.sr;
        self.a.set_win(w); self.b.set_win(w);
        let r1 = 2f32.powf(v[0].round() / 12.0);
        let r2 = 2f32.powf(v[1].round() / 12.0);
        let det = 2f32.powf(v[4] / 1200.0);
        // STEREO pans the voices apart: voice 1 stays in the left channel, voice 2 in the right (the dry stays centred)
        let st = if c.mode > 0 { v[8] } else { 0.0 };
        let (g1, g2) = if self.right { (1.0 - st, 1.0) } else { (1.0, 1.0 - st) };
        let Harm { a, b, ph, .. } = self;
        for s in io.iter_mut() {
            let x = *s;
            let m = 1.0 + 0.0008 * v[7] * sine(ph.step(0.3, c.sr));
            let y1 = if v[2] * g1 > 0.001 { a.run(x, r1 * det * m) } else { 0.0 };
            let y2 = if v[3] * g2 > 0.001 { b.run(x, r2 / det * m) } else { 0.0 };
            *s = x * v[5] + y1 * v[2] * g1 + y2 * v[3] * g2;
        }
    }
}
mk!(make_harm, Harm);

// ---------------------------------------------------------------- Grain Cloud
const GRAINS: usize = 24;
#[derive(Clone, Copy, Default)]
struct Grain { on: bool, d0: f32, age: f32, len: f32, ratio: f32, amp: f32, frozen: bool }
static GRAIN_CTLS: [Ctl; 8] = [
    knob("SIZE", 0.4, Unit::log(15.0, 500.0, " ms")), knob("DENSITY", 0.5, Unit::log(1.0, 80.0, " /s")), knob("PITCH", 0.5, Unit::lin(-12.0, 12.0, " st", 0)), knob("SPRAY", 0.4, Unit::pct()),
    knob("MIX", 0.5, Unit::pct()), sw("SHAPE", &["HANN", "TRI", "RAMP"], 0), hknob("FEEDBACK", 0.2, Unit::pct()), hknob("PITCH SCATTER", 0.15, Unit::pct()),
];
pub struct Cloud { mem: Delay, g: [Grain; GRAINS], timer: f32, n: Noise, fb: f32, dc: DcBlock, sr: f32 }
impl Cloud { pub fn new(sr: f32) -> Self { Cloud { mem: Delay::new((sr * 2.5) as usize), g: [Grain::default(); GRAINS], timer: 0.0, n: Noise::new(404), fb: 0.0, dc: DcBlock::default(), sr } } }
impl Pedal for Cloud {
    fn set_right(&mut self, _sr: f32) { self.n = Noise::new(909); }
    fn wide(&self) -> bool { true }
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        let len = v[0] * 1e-3 * c.sr;
        let interval = c.sr / v[1];
        let frozen = c.aux;
        let _ = self.sr;
        let Cloud { mem, g, timer, n, fb, dc, .. } = self;
        for s in io.iter_mut() {
            let x = *s;
            if !frozen { mem.push(flush(x + *fb * v[6])); }
            *timer += 1.0;
            if *timer >= interval {
                *timer -= interval * (0.7 + 0.6 * n.uni()); // slightly irregular onsets
                if *timer < 0.0 { *timer = 0.0; }
                if let Some(slot) = g.iter_mut().find(|q| !q.on) {
                    let semi = v[2] + v[7] * 12.0 * n.white();
                    let ratio = 2f32.powf(semi / 12.0);
                    let spray = v[3] * 1.5 * c.sr * n.uni();
                    let min_d = if frozen { ratio * len + 4.0 } else { ((ratio - 1.0).max(0.0) * len + 4.0).max(len * 0.1) };
                    let d0 = (min_d + spray).min(2.3 * c.sr);
                    *slot = Grain { on: true, d0, age: 0.0, len, ratio, amp: 0.6 + 0.4 * n.uni(), frozen };
                }
            }
            let mut out = 0.0;
            for q in g.iter_mut().filter(|q| q.on) {
                let t = q.age / q.len;
                if t >= 1.0 { q.on = false; continue; }
                let d = if q.frozen { q.d0 - q.ratio * q.age } else { q.d0 + (1.0 - q.ratio) * q.age };
                let w = match v[5] as usize { 0 => 0.5 - 0.5 * (std::f32::consts::TAU * t).cos(), 1 => 1.0 - (2.0 * t - 1.0).abs(), _ => (1.0 - t) * (t * 12.0).min(1.0) };
                out += mem.cubic(d.clamp(1.0, 2.4 * c.sr)) * w * q.amp;
                q.age += 1.0;
            }
            let wet = dc.run(out) * (4.0 / (v[1].sqrt() + 1.0)) * 0.55;
            *fb = flush(knee(wet, 1.2));
            *s = x * (1.0 - 0.5 * v[4]) + wet * v[4] * 1.4;
        }
    }
}
mk!(make_cloud, Cloud);

pub static DEFS: [PedalDef; 4] = [
    PedalDef { id: "sub_octaver", name: "Sub Octaver", cat: Cat::Pitch, ctls: &OCT_CTLS, trails: false, aux: None, ramp_face: false,
        look: look(0x1F3C88, 0xE7ECFF, 0x0A1433, 0xEEF2FF, 0xF2F5FF, 0xFFD23F, Case::Compact), make: make_octaver,
        blurb: "Analog-style octaver: flip-flop dividers for one and two octaves down, a rectifier for the octave up." },
    PedalDef { id: "pitch_bender", name: "Pitch Bender", cat: Cat::Pitch, ctls: &BENDER_CTLS, trails: false, aux: None, ramp_face: false,
        look: look(0xC62828, 0xFFE9E9, 0x2A0A0A, 0xFFEFEF, 0xFFF4F4, 0xFFFFFF, Case::Tall), make: make_bender,
        blurb: "Expression pitch shifter: heel to toe sweeps unison to an octave, two octaves, a fifth or a dive; map POSITION to an expression source." },
    PedalDef { id: "interval_harmony", name: "Interval Harmony", cat: Cat::Pitch, ctls: &HARM_CTLS, trails: false, aux: None, ramp_face: false,
        look: look(0x2E7D5B, 0xE4F6EE, 0x0A2A1D, 0xEFFBF5, 0xF4FFF9, 0xFFEE58, Case::Wide), make: make_harm,
        blurb: "Two pitch-shifted voices at fixed intervals with detune; it does not track the key." },
    PedalDef { id: "grain_cloud", name: "Grain Cloud", cat: Cat::Pitch, ctls: &GRAIN_CTLS, trails: true, aux: Some("FREEZE"), ramp_face: false,
        look: look(0x5A3E2B, 0xF4D9B0, 0x1F130B, 0xF8E6C8, 0xFBEBD0, 0x7CF2C8, Case::Boutique), make: make_cloud,
        blurb: "Granular cloud over a rolling two-second memory: size, density, pitch, spray and a freeze." },
];
