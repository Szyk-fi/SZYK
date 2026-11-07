//! Overdrive, distortion and fuzz. Each model follows the stage structure of the circuit it is inspired by
//! (gain network with its real corner frequencies, op-amp bandwidth / slew where it matters, the diode or
//! transistor nonlinearity, the tone network) and runs its nonlinear section at 4x so the harmonics a hard
//! clipper makes do not fold back into the audible band. Static diode / transistor curves are smooth
//! approximations of the real networks, not SPICE solutions.

use super::defs::*;
use super::dsp::*;
use std::f32::consts::TAU;

const HP: f32 = 1.0;
fn lvl_gain(l: f32) -> f32 { db(-24.0 + 36.0 * l) }
/// Tilt equaliser around ~1 kHz: 0 = dark, 1 = bright, 0.5 = flat.
#[inline]
fn tilt(y: f32, lo: f32, t: f32) -> f32 { lo * (1.5 - t) + (y - lo) * (0.35 + 1.3 * t) }

/// A noise gate with hysteresis, used by the fuzzes.
pub struct Gate { env: Env, g: f32, open: bool, ao: f32, ar: f32 }
impl Gate {
    pub fn new(sr: f32) -> Gate { Gate { env: Env::new(0.002, 0.05, sr), g: 1.0, open: true, ao: time_coef(0.004, sr), ar: time_coef(0.06, sr) } }
    #[inline]
    pub fn run(&mut self, x: f32, thr: f32) -> f32 {
        let e = self.env.run(x);
        if e > thr * 1.4 { self.open = true } else if e < thr { self.open = false }
        let t = if self.open { 1.0 } else { 0.0 };
        self.g += (t - self.g) * if self.open { self.ao } else { self.ar };
        x * self.g
    }
}

// ---------------------------------------------------------------- Amber Drive (tube-screamer style)
static AMBER_CTLS: [Ctl; 7] = [
    knob("DRIVE", 0.45, Unit::pct()), knob("TONE", 0.5, Unit::pct()), knob("LEVEL", 0.55, Unit::pct()),
    sw("VOICING", &["CLASSIC", "ASYM", "LED"], 0),
    hknob("MID HUMP", 0.44, Unit::log(500.0, 1000.0, " Hz")), dip("BASS CUT", false), dip("BRIGHT", false),
];
pub struct Amber { os: Os4, hp_in: OnePole, hp_mid: OnePole, lp_fb: OnePole, tone: OnePole, dc: DcBlock }
impl Amber {
    pub fn new(sr: f32) -> Self { Amber { os: Os4::new(), hp_in: OnePole::lp(20.0, sr), hp_mid: OnePole::lp(720.0, sr * 4.0), lp_fb: OnePole::lp(6000.0, sr * 4.0), tone: OnePole::lp(1000.0, sr), dc: DcBlock::default() } }
}
impl Pedal for Amber {
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        let sr4 = c.sr * 4.0;
        // 500k drive pot, audio taper, in the feedback path of the non-inverting op-amp stage; 4.7k to ground through 47 nF.
        let rd = 500e3 * v[0].powf(1.7);
        let rf = 51e3 + rd;
        let g = rf / 4.7e3;
        self.hp_mid.set(v[4], sr4);
        let fb = 1.0 / (TAU * rf * if v[6] > 0.5 { 27e-12 } else { 51e-12 });
        self.lp_fb.set(fb.min(20000.0), sr4);
        self.hp_in.set(if v[5] > 0.5 { 180.0 } else { 20.0 }, c.sr);
        let (vp, vn) = match v[3] as usize { 0 => (0.56, 0.56), 1 => (0.5, 0.95), _ => (1.3, 1.3) };
        let tfc = lerp(500.0, 2500.0, v[1]);
        self.tone.set(tfc, c.sr);
        let lg = lvl_gain(v[2]) * 0.8;
        let Amber { os, hp_in, hp_mid, lp_fb, tone, dc } = self;
        for s in io.iter_mut() {
            let x = *s - hp_in.lowpass(*s);
            // The diodes sit across the feedback network, so what they clip is the *added* signal; the dry path rides on top.
            let y = os.run(x, |u| { let h = hp_mid.highpass(u); u + knee2(lp_fb.lowpass(g * h), vp, vn) });
            let lo = tone.lowpass(y);
            *s = dc.run(tilt(y, lo, v[1])) * lg;
        }
    }
}
mk!(make_amber, Amber);

// ---------------------------------------------------------------- Gilded Boost (transparent overdrive, clean + clipped paths)
static GILDED_CTLS: [Ctl; 6] = [
    knob("GAIN", 0.4, Unit::pct()), knob("TREBLE", 0.5, Unit::pct()), knob("OUTPUT", 0.5, Unit::pct()),
    dip("18V RAIL", false), dip("SI DIODES", false), hknob("BASS", 0.5, Unit::pct()),
];
pub struct Gilded { os: Os4, dry: Delay, hp_b: OnePole, lp_b: OnePole, shelf: Biquad, bass: Biquad, dc: DcBlock }
impl Gilded {
    pub fn new(sr: f32) -> Self { Gilded { os: Os4::new(), dry: Delay::new(64), hp_b: OnePole::lp(300.0, sr * 4.0), lp_b: OnePole::lp(6000.0, sr * 4.0), shelf: Biquad::highshelf(3200.0, 0.0, sr), bass: Biquad::lowshelf(120.0, 0.0, sr), dc: DcBlock::default() } }
}
impl Pedal for Gilded {
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        let sr4 = c.sr * 4.0;
        let gn = v[0];
        let gnet = 1.0 + 160.0 * gn * gn;
        let rail = if v[3] > 0.5 { 1.8 } else { 1.0 };
        let vf = if v[4] > 0.5 { 0.6 } else { 0.28 } * rail;
        self.hp_b.set(300.0, sr4);
        self.lp_b.set(6500.0, sr4);
        self.shelf.retune(Biquad::highshelf(3200.0, (v[1] - 0.5) * 30.0, c.sr));
        self.bass.retune(Biquad::lowshelf(120.0, (v[5] - 0.5) * 12.0, c.sr));
        // The gain knob is ganged: it fades the clean path down while it raises the clipped path.
        let mc = lerp(1.0, 0.22, gn.sqrt());
        let mk = lerp(0.35, 1.0, gn.sqrt()) * (0.9 / (1.0 + 0.012 * gnet));
        let lg = lvl_gain(v[2]) * 1.4;
        let Gilded { os, dry, hp_b, lp_b, shelf, bass, dc } = self;
        for s in io.iter_mut() {
            let x = *s;
            dry.push(x);
            let clipped = os.run(x, |u| { let h = hp_b.highpass(u); knee2(lp_b.lowpass(h * gnet), vf, vf * 1.2) });
            let clean = dry.lin(LATENCY4);
            let y = clean * mc + clipped * mk * 2.0;
            *s = dc.run(bass.run(shelf.run(y))) * lg;
        }
    }
}
mk!(make_gilded, Gilded);

// ---------------------------------------------------------------- Rodent Dist (op-amp distortion with hard diode clipping)
static RODENT_CTLS: [Ctl; 7] = [
    knob("DISTORTION", 0.5, Unit::pct()), knob("FILTER", 0.35, Unit::pct()), knob("VOLUME", 0.5, Unit::pct()),
    sw("CLIPPING", &["SILICON", "LED", "NONE"], 0),
    hsw("OP-AMP", &["LM308", "OP07", "TL072"], 0), dip("BASS BOOST", false), hknob("SLEW", 1.0, Unit::pct()),
];
pub struct Rodent { os: Os4, hp1: OnePole, hp2: OnePole, lp_op: OnePole, st: f32, flt: OnePole, dc: DcBlock }
impl Rodent {
    pub fn new(sr: f32) -> Self { Rodent { os: Os4::new(), hp1: OnePole::lp(60.0, sr * 4.0), hp2: OnePole::lp(1500.0, sr * 4.0), lp_op: OnePole::lp(5000.0, sr * 4.0), st: 0.0, flt: OnePole::lp(4000.0, sr), dc: DcBlock::default() } }
}
impl Pedal for Rodent {
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        let sr4 = c.sr * 4.0;
        let rd = 100e3 * v[0].powf(1.8);
        let (r1, r2) = (560.0f32, 47.0f32);
        let gtot = 1.0 + rd * (1.0 / r1 + 1.0 / r2);
        let op = v[4] as usize;
        let gbw = [1.0e6f32, 0.6e6, 3.0e6][op.min(2)];
        let slew_v_per_s = [0.3e6f32, 0.17e6, 13.0e6][op.min(2)];
        // The LM308's gain-bandwidth product limits the closed-loop bandwidth to GBW/gain: at full distortion that is ~1 kHz,
        // which is a large part of this circuit's sound. The slew rate limit rounds off big fast edges.
        self.lp_op.set((gbw / gtot).clamp(300.0, 40000.0), sr4);
        let sl = slew_v_per_s / sr4 * lerp(0.15, 1.0, v[6]);
        self.hp1.set(if v[5] > 0.5 { 25.0 } else { 60.0 }, sr4);
        self.hp2.set(1539.0, sr4);
        let vcl = match v[3] as usize { 0 => 0.62, 1 => 1.75, _ => 100.0 };
        // Filter: 1.5k + 100k pot with 3.3 nF to ground.
        let fc = 1.0 / (TAU * (1.5e3 + 100e3 * v[1]) * 3.3e-9);
        self.flt.set(fc.min(c.sr * 0.45), c.sr);
        let lg = lvl_gain(v[2]) * 0.9;
        let Rodent { os, hp1, hp2, lp_op, st, flt, dc } = self;
        for s in io.iter_mut() {
            let y = os.run(*s, |u| {
                let a = u + rd * (hp1.highpass(u) / r1 + hp2.highpass(u) / r2);
                let b = lp_op.lowpass(a);
                let b = knee(b, 4.5);
                *st += (b - *st).clamp(-sl, sl);
                clip4(*st, vcl)
            });
            *s = dc.run(flt.lowpass(y)) * lg;
        }
    }
}
mk!(make_rodent, Rodent);

// ---------------------------------------------------------------- Orange Dist (op-amp + hard silicon clipping, tilt tone)
static ORANGE_CTLS: [Ctl; 5] = [
    knob("DIST", 0.5, Unit::pct()), knob("TONE", 0.5, Unit::pct()), knob("LEVEL", 0.5, Unit::pct()),
    hsw("CLIPPING", &["1N4148", "LED", "ASYM"], 0), dip("BOOST STAGE", true),
];
pub struct Orange { os: Os4, hp: OnePole, lp_op: OnePole, tone: OnePole, pre: OnePole, dc: DcBlock }
impl Orange {
    pub fn new(sr: f32) -> Self { Orange { os: Os4::new(), hp: OnePole::lp(72.0, sr * 4.0), lp_op: OnePole::lp(8000.0, sr * 4.0), tone: OnePole::lp(1000.0, sr), pre: OnePole::lp(500.0, sr * 4.0), dc: DcBlock::default() } }
}
impl Pedal for Orange {
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        let sr4 = c.sr * 4.0;
        let g = 1.0 + 100e3 * v[0].powf(1.6) / 1.2e3;
        self.lp_op.set((3.0e6 / g).clamp(1500.0, 30000.0), sr4);
        let boost = if v[4] > 0.5 { 2.5 } else { 1.0 };
        let (vp, vn) = match v[3] as usize { 0 => (0.65, 0.65), 1 => (1.7, 1.7), _ => (0.6, 1.1) };
        let lg = lvl_gain(v[2]) * 0.9;
        let Orange { os, hp, lp_op, tone, pre, dc } = self;
        for s in io.iter_mut() {
            let y = os.run(*s, |u| {
                // transistor boost: gentle high-pass tilt into the op-amp
                let b = u + (boost - 1.0) * pre.highpass(u);
                let a = b + g * hp.highpass(b);
                let a = lp_op.lowpass(a);
                if a >= 0.0 { clip4(a, vp) } else { clip4(a, vn) }
            });
            let lo = tone.lowpass(y);
            *s = dc.run(tilt(y, lo, v[1])) * lg;
        }
    }
}
mk!(make_orange, Orange);

// ---------------------------------------------------------------- Mud Fuzz and Wall Fuzz (four-stage sustainer with LP/HP tone blend)
struct Muff { os: Os4, hp_in: OnePole, bst: OnePole, a_lp: OnePole, b_lp: OnePole, lo: OnePole, hi: OnePole, dc: DcBlock, gate: Gate, mids: Biquad }
struct MuffSet { sus: f32, tone: f32, vol: f32, lp: f32, hp: f32, ga: f32, gb: f32, vf: f32, gate: f32, mids_db: f32, sr: f32 }
impl Muff {
    fn new(sr: f32) -> Muff {
        Muff { os: Os4::new(), hp_in: OnePole::lp(60.0, sr), bst: OnePole::lp(100.0, sr * 4.0), a_lp: OnePole::lp(7000.0, sr * 4.0), b_lp: OnePole::lp(5000.0, sr * 4.0),
            lo: OnePole::lp(410.0, sr), hi: OnePole::lp(1850.0, sr), dc: DcBlock::default(), gate: Gate::new(sr), mids: Biquad::peak(700.0, 0.8, 0.0, sr) }
    }
    fn block(&mut self, io: &mut [f32], p: &MuffSet) {
        let sr4 = p.sr * 4.0;
        self.lo.set(p.lp, p.sr);
        self.hi.set(p.hp, p.sr);
        self.a_lp.set(7000.0, sr4);
        self.b_lp.set(5500.0, sr4);
        self.mids.retune(Biquad::peak(700.0, 0.8, p.mids_db, p.sr));
        let vf = p.vf;
        let Muff { os, hp_in, bst, a_lp, b_lp, lo, hi, dc, gate, mids } = self;
        for s in io.iter_mut() {
            let x = *s - hp_in.lowpass(*s);
            let x = if p.gate > 0.0 { gate.run(x, p.gate) } else { x };
            let y = os.run(x, |u| {
                let u = u + 3.0 * bst.highpass(u); // input boost stage, ~ +12 dB above 100 Hz
                let a = knee(a_lp.lowpass(u * p.ga), vf); // first clipping stage (diode pair in feedback)
                knee(b_lp.lowpass(a * p.gb), vf) // second clipping stage
            });
            let y = dc.run(y);
            // Tone: low-pass and high-pass legs summed through the pot; the middle of the pot scoops the mids.
            let l = lo.lowpass(y);
            let h = y - hi.lowpass(y);
            let t = mids.run(l * (1.0 - p.tone) * 2.0 + h * p.tone * 1.7);
            *s = knee(t * 1.6, 1.4) * lvl_gain(p.vol) * 0.9;
        }
    }
}
static MUD_CTLS: [Ctl; 6] = [
    knob("SUSTAIN", 0.6, Unit::pct()), knob("TONE", 0.5, Unit::pct()), knob("VOLUME", 0.5, Unit::pct()),
    sw("VOICING", &["VINTAGE", "RAMS", "MODERN"], 0), hknob("SCOOP", 0.5, Unit::pct()), dip("GATE", false),
];
pub struct Mud { m: Muff }
impl Mud { pub fn new(sr: f32) -> Self { Mud { m: Muff::new(sr) } } }
impl Pedal for Mud {
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        let (lp, hp) = match v[3] as usize { 0 => (410.0, 1850.0), 1 => (520.0, 1500.0), _ => (700.0, 2400.0) };
        let s = v[0];
        let p = MuffSet { sus: s, tone: v[1], vol: v[2], lp, hp, ga: 3.0 + 90.0 * s.powf(1.5), gb: 14.0, vf: 0.6, gate: if v[5] > 0.5 { 0.004 } else { 0.0 }, mids_db: (v[4] - 0.5) * 12.0 - 0.0, sr: c.sr };
        self.m.block(io, &p);
    }
}
mk!(make_mud, Mud);

static WALL_CTLS: [Ctl; 6] = [
    knob("SUSTAIN", 0.7, Unit::pct()), knob("TONE", 0.4, Unit::pct()), knob("VOLUME", 0.5, Unit::pct()),
    hknob("MIDS", 0.5, Unit::pct()), hknob("GATE", 0.0, Unit::db(-72.0, -36.0)), dip("GATE ON", false),
];
pub struct Wall { m: Muff }
impl Wall { pub fn new(sr: f32) -> Self { Wall { m: Muff::new(sr) } } }
impl Pedal for Wall {
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        let s = v[0];
        // Tone is reversed on this one: clockwise boosts bass, anticlockwise treble.
        let p = MuffSet { sus: s, tone: 1.0 - v[1], vol: v[2], lp: 330.0, hp: 2800.0, ga: 6.0 + 200.0 * s.powf(1.4), gb: 30.0, vf: 0.55,
            gate: if v[5] > 0.5 { db(v[4]) } else { 0.0 }, mids_db: (v[3] - 0.5) * 18.0, sr: c.sr };
        self.m.block(io, &p);
    }
}
mk!(make_wall, Wall);

// ---------------------------------------------------------------- Round Fuzz (two-transistor fuzz, germanium or silicon)
static ROUND_CTLS: [Ctl; 6] = [
    knob("FUZZ", 0.7, Unit::pct()), knob("LEVEL", 0.5, Unit::pct()), sw("TRANSISTORS", &["GERMANIUM", "SILICON"], 0),
    hknob("BIAS", 0.5, Unit::pct()), hknob("GUITAR VOL", 1.0, Unit::pct()), hknob("TEMP", 0.35, Unit::pct()),
];
pub struct Round { os: Os4, lp: OnePole, dc: DcBlock, hp: OnePole }
impl Round { pub fn new(sr: f32) -> Self { Round { os: Os4::new(), lp: OnePole::lp(6000.0, sr * 4.0), dc: DcBlock::default(), hp: OnePole::lp(60.0, sr) } } }
#[inline]
fn tran(u: f32, ge: bool) -> f32 {
    // Collector swing: germanium compresses the negative half (cut-off), silicon is harder and gated.
    if ge { if u >= 0.0 { tanh_f(u) } else { 0.55 * tanh_f(u / 0.55) } } else if u >= 0.0 { tanh_f(1.8 * u) } else { 0.9 * tanh_f(1.8 * u / 0.9) }
}
impl Pedal for Round {
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        let ge = v[2] < 0.5;
        // The Fuzz Face loads the pickup with a low input impedance, so turning the guitar's volume down both
        // lowers the level and removes the clipping: `gv` squared approximates that interaction.
        let gv = v[4] * v[4];
        let g1 = 2.0 + 30.0 * v[0];
        let off1 = (v[3] - 0.5) * 0.7 + if ge { (v[5] - 0.35) * 0.4 } else { 0.0 };
        self.lp.set(if ge { 6500.0 } else { 10000.0 }, c.sr * 4.0);
        let lg = lvl_gain(v[1]) * if ge { 1.3 } else { 1.0 };
        let Round { os, lp, dc, hp } = self;
        for s in io.iter_mut() {
            let x = (*s - hp.lowpass(*s)) * gv;
            let y = os.run(x, |u| {
                let a = tran(g1 * u + off1, ge);
                let b = tran(3.5 * a - 0.8 * off1, ge);
                lp.lowpass(b)
            });
            *s = dc.run(y) * lg;
        }
    }
}
mk!(make_round, Round);

// ---------------------------------------------------------------- Void Fuzz (gated fuzz with an octave-up character)
static VOID_CTLS: [Ctl; 7] = [
    knob("VOLUME", 0.5, Unit::pct()), knob("FUZZ", 0.6, Unit::pct()), knob("TONE", 0.5, Unit::pct()),
    sw("CHARACTER", &["FUZZ", "OCTAVE", "GATED"], 0), hknob("GATE", 0.35, Unit::db(-66.0, -30.0)), dip("STARVE", false), hknob("SPUTTER", 0.5, Unit::pct()),
];
pub struct VoidF { os: Os4, gate: Gate, tone: OnePole, dc: DcBlock, hp: OnePole, env: Env, n: Noise, sag: f32 }
impl VoidF { pub fn new(sr: f32) -> Self { VoidF { os: Os4::new(), gate: Gate::new(sr), tone: OnePole::lp(3000.0, sr), dc: DcBlock::default(), hp: OnePole::lp(80.0, sr), env: Env::new(0.01, 0.2, sr), n: Noise::new(7), sag: 0.0 } } }
impl Pedal for VoidF {
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        let mode = v[3] as usize;
        let g = 8.0 + 500.0 * v[1] * v[1];
        self.tone.set(expmap(v[2], 500.0, 9000.0), c.sr);
        let thr = db(v[4]);
        let starve = v[5] > 0.5;
        let lg = lvl_gain(v[0]);
        let VoidF { os, gate, tone, dc, hp, env, n, sag } = self;
        for s in io.iter_mut() {
            let x = *s - hp.lowpass(*s);
            let e = env.run(x);
            // A starved supply sags with the playing level and the gate's threshold wanders with it: the sputter.
            *sag += ((if starve { e * 6.0 } else { 0.0 }) - *sag) * 0.001;
            let t = thr * (1.0 + *sag * (0.5 + 3.0 * v[6]) * (1.0 + 0.3 * n.white()));
            let gated = if mode == 2 || starve { gate.run(x, t) } else { gate.run(x, thr * 0.5) };
            let y = os.run(gated, |u| {
                let u = if mode == 1 { u.abs() * 1.4 + u * 0.4 } else { u };
                let a = clip4(g * u, 0.45);
                knee(a * 2.0, 0.8)
            });
            *s = tone.lowpass(dc.run(y)) * lg * 0.8;
        }
    }
}
mk!(make_void, VoidF);

pub static DEFS: [PedalDef; 8] = [
    PedalDef { id: "amber_drive", name: "Amber Drive", cat: Cat::Drive, ctls: &AMBER_CTLS, trails: false, aux: None, ramp_face: false,
        look: look(0xE2A33A, 0x2A1A00, 0x2B1B08, 0xFFE9B8, 0x1E1200, 0xFF4A1C, Case::Compact), make: make_amber,
        blurb: "Mid-focused op-amp overdrive: the diodes clip the feedback, so the dry note rides on top." },
    PedalDef { id: "gilded_boost", name: "Gilded Boost", cat: Cat::Drive, ctls: &GILDED_CTLS, trails: false, aux: None, ramp_face: false,
        look: look(0xC8A24E, 0x3A2A0C, 0x1A1408, 0xFFF1C8, 0x17110A, 0xFFD25A, Case::Boutique), make: make_gilded,
        blurb: "Transparent overdrive: a ganged clean path and a germanium-clipped path, with a treble shelf." },
    PedalDef { id: "rodent_dist", name: "Rodent Dist", cat: Cat::Drive, ctls: &RODENT_CTLS, trails: false, aux: None, ramp_face: false,
        look: look(0x1A1A1C, 0xD8D8DC, 0x0C0C0E, 0xF4F4F4, 0xF2F2F2, 0xFF3030, Case::Slab), make: make_rodent,
        blurb: "Op-amp distortion whose bandwidth and slew rate shape the sound, then hard diode clipping and a sweepable low-pass." },
    PedalDef { id: "orange_dist", name: "Orange Dist", cat: Cat::Drive, ctls: &ORANGE_CTLS, trails: false, aux: None, ramp_face: false,
        look: look(0xEE6A1C, 0x1A0A00, 0x222222, 0xFFFFFF, 0x1A0A00, 0xFFFFFF, Case::Wide), make: make_orange,
        blurb: "Boost stage, op-amp gain and silicon clipping into a bright tilt tone control." },
    PedalDef { id: "mud_fuzz", name: "Mud Fuzz", cat: Cat::Drive, ctls: &MUD_CTLS, trails: false, aux: None, ramp_face: false,
        look: look(0x4A3F6B, 0xD9D2F2, 0x14101F, 0xF1ECFF, 0xF6F3FF, 0xFF5A5A, Case::Wide), make: make_mud,
        blurb: "Four-stage sustaining fuzz: two diode-clipped gain stages and a low-pass / high-pass tone blend." },
    PedalDef { id: "wall_fuzz", name: "Wall Fuzz", cat: Cat::Drive, ctls: &WALL_CTLS, trails: false, aux: None, ramp_face: false,
        look: look(0x7A1220, 0xE8D8B8, 0x1A0508, 0xF6E9CF, 0xFBF1DC, 0xFF8A3A, Case::Slab), make: make_wall,
        blurb: "A bigger, bass-heavy sustainer fuzz with a reversed tone control, a mid control and a gate." },
    PedalDef { id: "round_fuzz", name: "Round Fuzz", cat: Cat::Drive, ctls: &ROUND_CTLS, trails: false, aux: None, ramp_face: false,
        look: look(0x2B6CB0, 0xC9DDF2, 0x0E1E33, 0xE6F1FF, 0xFFFFFF, 0xFF4A4A, Case::Round), make: make_round,
        blurb: "Two-transistor fuzz that cleans up when you turn the guitar down; germanium or silicon, with bias and temperature." },
    PedalDef { id: "void_fuzz", name: "Void Fuzz", cat: Cat::Drive, ctls: &VOID_CTLS, trails: false, aux: None, ramp_face: false,
        look: look(0xF0E23A, 0x111111, 0x111111, 0xF0E23A, 0x0C0C0C, 0xFF2A2A, Case::Slab), make: make_void,
        blurb: "Violent gated fuzz with an octave-up mode and a starved supply that sputters with your playing." },
];

#[allow(dead_code)]
const _UNUSED: f32 = HP;
