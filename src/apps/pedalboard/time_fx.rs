//! More delays and reverbs: slapback, ping-pong, multitap, twin, wobbling tape, ducking, swirling, pitch-cascading,
//! pixelated and a doubler; then room, hall, cathedral, glass room, gated, reverse and bloom reverbs on the shared
//! feedback delay network. Every line is allocated in `new` (or in `set_right` on the UI thread) and never again.

use super::defs::*;
use super::delay::Side;
use super::dsp::*;

/// Free time, or a note length of the board tempo when the player has tapped one and the pedal has a sync switch.
fn sync(c: &Ctx, div: usize, free: f32) -> f32 {
    if c.tapped && div > 0 { 60.0 / c.bpm.max(20.0) * [1.0f32, 0.75, 0.5, 0.25][(div - 1).min(3)] } else { free }
}
/// Dry stays, the effect is added: `x * (1 - 0.25 mix) + wet * mix`.
#[inline]
fn blend(x: f32, wet: f32, mix: f32) -> f32 { x * (1.0 - 0.25 * mix) + wet * mix }

// ---------------------------------------------------------------- Slap Back
static SLAP_CTLS: [Ctl; 5] = [
    knob("TIME", 0.35, Unit::lin(30.0, 180.0, " ms", 0)), knob("REPEATS", 0.25, Unit::lin(0.0, 0.6, "", 100)), knob("TONE", 0.6, Unit::pct()), knob("MIX", 0.45, Unit::pct()),
    sw("CHARACTER", &["CLEAN", "WARM", "TAPE"], 1),
];
pub struct Slap { d: Delay, lp: OnePole, ds: Sm, fb: f32, dc: DcBlock, wow: Phase }
impl Slap { pub fn new(sr: f32) -> Self { Slap { d: Delay::new((sr * 0.35) as usize), lp: OnePole::lp(6000.0, sr), ds: Sm::new(0.1 * sr, 0.05, sr), fb: 0.0, dc: DcBlock::default(), wow: Phase(0.0) } } }
impl Pedal for Slap {
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        self.lp.set(expmap(v[2], 1500.0, 11000.0), c.sr);
        let ch = v[4] as usize;
        let Slap { d, lp, ds, fb, dc, wow } = self;
        for s in io.iter_mut() {
            let x = *s;
            let mut t = ds.next(v[0] * 1e-3 * c.sr);
            if ch == 2 { t *= 1.0 + 0.003 * sine(wow.step(0.9, c.sr)); }
            let w = d.cubic(t.max(2.0));
            let w = match ch { 0 => w, 1 => knee(w * 1.2, 0.9), _ => knee(w * 1.7, 0.8) };
            let wl = lp.lowpass(w);
            d.push(flush(x + *fb * v[1]));
            *fb = dc.run(wl).clamp(-4.0, 4.0);
            *s = blend(x, wl, v[3] * 1.4);
        }
    }
}
mk!(make_slap, Slap);

// ---------------------------------------------------------------- Pong Delay
static PONG_CTLS: [Ctl; 8] = [
    knob("TIME", 0.45, Unit::log(80.0, 900.0, " ms")), knob("FEEDBACK", 0.45, Unit::pct()), knob("TONE", 0.6, Unit::pct()), knob("MIX", 0.4, Unit::pct()),
    sw("SYNC", &["FREE", "1/4", "DOT 1/8", "1/8", "1/16"], 0), hknob("R TIME", 0.4, Unit::lin(0.25, 1.5, "x", 2)), dip("PING-PONG", true), hknob("DARKEN", 0.4, Unit::pct()),
];
pub struct Pong { sd: Side, d: Delay, ds: Sm, fb: f32, lp: OnePole, dc: DcBlock }
impl Pong { pub fn new(sr: f32) -> Self { Pong { sd: Side::new(), d: Delay::new(sr as usize + 64), ds: Sm::new(0.3 * sr, 0.06, sr), fb: 0.0, lp: OnePole::lp(6000.0, sr), dc: DcBlock::default() } } }
impl Pedal for Pong {
    fn set_right(&mut self, sr: f32) { self.sd.make_right(sr); }
    fn wide(&self) -> bool { true }
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        let t = (sync(c, v[4] as usize, v[0] * 1e-3) * self.sd.k(c, v[5], v[6])).clamp(0.02, 0.95);
        self.lp.set(expmap(v[2] * (1.0 - 0.5 * v[7]), 1200.0, 12000.0), c.sr);
        let Pong { sd, d, ds, fb, lp, dc } = self;
        for s in io.iter_mut() {
            let x = *s;
            let inp = sd.feed(x, t, c, v[6]);
            let w = d.cubic(ds.next(t * c.sr).max(2.0));
            d.push(flush(inp + *fb * v[1]));
            *fb = lp.lowpass(dc.run(w)).clamp(-4.0, 4.0);
            *s = blend(x, w, v[3] * 1.5);
        }
    }
}
mk!(make_pong, Pong);

// ---------------------------------------------------------------- Tap Four (multitap)
static TAP4_CTLS: [Ctl; 6] = [
    knob("TIME", 0.4, Unit::log(60.0, 600.0, " ms")), knob("FEEDBACK", 0.3, Unit::pct()), knob("FADE", 0.4, Unit::pct()), knob("MIX", 0.45, Unit::pct()),
    sw("PATTERN", &["EVEN", "DOTTED", "TRIPLET", "RISING", "SWING"], 0), hknob("TONE", 0.6, Unit::pct()),
];
const TAP4: [[f32; 4]; 5] = [[1.0, 2.0, 3.0, 4.0], [0.75, 1.5, 2.25, 3.0], [0.667, 1.333, 2.0, 2.667], [1.0, 1.5, 3.0, 4.0], [0.667, 1.0, 1.667, 2.0]];
pub struct Tap4 { d: Delay, ds: Sm, fb: f32, lp: OnePole, dc: DcBlock }
impl Tap4 { pub fn new(sr: f32) -> Self { Tap4 { d: Delay::new((sr * 2.7) as usize), ds: Sm::new(0.2 * sr, 0.06, sr), fb: 0.0, lp: OnePole::lp(6000.0, sr), dc: DcBlock::default() } } }
impl Pedal for Tap4 {
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        let pat = TAP4[(v[4] as usize).min(4)];
        self.lp.set(expmap(v[5], 1500.0, 12000.0), c.sr);
        let gains = [1.0, 1.0 - 0.7 * v[2], 1.0 - 0.9 * v[2], 1.0 - 0.97 * v[2]];
        let Tap4 { d, ds, fb, lp, dc } = self;
        for s in io.iter_mut() {
            let x = *s;
            let t = ds.next(v[0] * 1e-3 * c.sr);
            let mut w = 0.0;
            let mut last = 0.0;
            for k in 0..4 { let tap = d.cubic((t * pat[k]).clamp(2.0, d.len() as f32 - 8.0)); w += tap * gains[k]; last = tap; }
            d.push(flush(x + *fb * v[1]));
            *fb = lp.lowpass(dc.run(last)).clamp(-4.0, 4.0);
            *s = blend(x, w * 0.55, v[3] * 1.5);
        }
    }
}
mk!(make_tap4, Tap4);

// ---------------------------------------------------------------- Twin Delay
static TWIN_CTLS: [Ctl; 6] = [
    knob("TIME A", 0.35, Unit::log(60.0, 900.0, " ms")), knob("TIME B", 0.55, Unit::log(60.0, 900.0, " ms")), knob("FEEDBACK", 0.4, Unit::pct()), knob("MIX", 0.4, Unit::pct()),
    sw("ROUTING", &["PARALLEL", "SERIAL"], 0), hknob("TONE", 0.6, Unit::pct()),
];
pub struct Twin { a: Delay, b: Delay, sa: Sm, sb: Sm, fa: f32, fb: f32, la: OnePole, lb: OnePole, da: DcBlock, db_: DcBlock }
impl Twin {
    pub fn new(sr: f32) -> Self {
        Twin { a: Delay::new(sr as usize + 64), b: Delay::new(sr as usize + 64), sa: Sm::new(0.2 * sr, 0.06, sr), sb: Sm::new(0.3 * sr, 0.06, sr), fa: 0.0, fb: 0.0, la: OnePole::lp(6000.0, sr), lb: OnePole::lp(6000.0, sr), da: DcBlock::default(), db_: DcBlock::default() }
    }
}
impl Pedal for Twin {
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        let tone = expmap(v[5], 1500.0, 12000.0);
        self.la.set(tone, c.sr);
        self.lb.set(tone, c.sr);
        let serial = v[4] > 0.5;
        let Twin { a, b, sa, sb, fa, fb, la, lb, da, db_ } = self;
        for s in io.iter_mut() {
            let x = *s;
            let ta = sa.next(v[0] * 1e-3 * c.sr).clamp(2.0, a.len() as f32 - 8.0);
            let tb = sb.next(v[1] * 1e-3 * c.sr).clamp(2.0, b.len() as f32 - 8.0);
            let wa = a.cubic(ta);
            let wb = b.cubic(tb);
            if serial {
                a.push(flush(x + *fb * v[2]));
                b.push(flush(wa));
                *fb = lb.lowpass(db_.run(wb)).clamp(-4.0, 4.0);
                *s = blend(x, wa * 0.5 + wb, v[3] * 1.3);
            } else {
                a.push(flush(x + *fa * v[2]));
                b.push(flush(x + *fb * v[2]));
                *fa = la.lowpass(da.run(wa)).clamp(-4.0, 4.0);
                *fb = lb.lowpass(db_.run(wb)).clamp(-4.0, 4.0);
                *s = blend(x, (wa + wb) * 0.8, v[3] * 1.3);
            }
        }
    }
}
mk!(make_twin, Twin);

// ---------------------------------------------------------------- Wobble Tape
static WOBBLE_CTLS: [Ctl; 7] = [
    knob("TIME", 0.45, Unit::log(80.0, 800.0, " ms")), knob("FEEDBACK", 0.4, Unit::pct()), knob("WOW", 0.4, Unit::pct()), knob("MIX", 0.4, Unit::pct()),
    hknob("FLUTTER", 0.3, Unit::pct()), hknob("TONE", 0.5, Unit::pct()), hknob("SATURATION", 0.4, Unit::pct()),
];
pub struct Wobble { d: Delay, ds: Sm, drift: Drift, ph: Phase, fb: f32, lp: OnePole, dc: DcBlock }
impl Wobble { pub fn new(sr: f32) -> Self { Wobble { d: Delay::new((sr * 1.2) as usize), ds: Sm::new(0.3 * sr, 0.08, sr), drift: Drift::new(31, 2.0, sr), ph: Phase(0.0), fb: 0.0, lp: OnePole::lp(5000.0, sr), dc: DcBlock::default() } } }
impl Pedal for Wobble {
    fn set_right(&mut self, sr: f32) { self.drift = Drift::new(77, 2.0, sr); self.ph.0 = 0.43; }
    fn wide(&self) -> bool { true }
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        self.lp.set(expmap(v[5], 1500.0, 9000.0), c.sr);
        let Wobble { d, ds, drift, ph, fb, lp, dc } = self;
        for s in io.iter_mut() {
            let x = *s;
            let t = ds.next(v[0] * 1e-3 * c.sr);
            let m = 1.0 + v[2] * 0.012 * drift.next() + v[4] * 0.0015 * sine(ph.step(7.3, c.sr));
            let w = d.cubic((t * m).clamp(2.0, d.len() as f32 - 8.0));
            let sat = knee(w * (1.0 + 2.5 * v[6]), 1.0);
            let wl = lp.lowpass(sat);
            d.push(flush(x + *fb * v[1]));
            *fb = dc.run(wl).clamp(-4.0, 4.0);
            *s = blend(x, wl, v[3] * 1.4);
        }
    }
}
mk!(make_wobble, Wobble);

// ---------------------------------------------------------------- Duck Delay
static DUCK_CTLS: [Ctl; 6] = [
    knob("TIME", 0.45, Unit::log(80.0, 900.0, " ms")), knob("FEEDBACK", 0.45, Unit::pct()), knob("DUCK", 0.7, Unit::pct()), knob("MIX", 0.5, Unit::pct()),
    hknob("RECOVER", 0.4, Unit::log(0.05, 1.0, " s")), hknob("TONE", 0.6, Unit::pct()),
];
pub struct Duck { d: Delay, ds: Sm, fb: f32, lp: OnePole, dc: DcBlock, env: Env, g: Sm }
impl Duck { pub fn new(sr: f32) -> Self { Duck { d: Delay::new(sr as usize + 64), ds: Sm::new(0.3 * sr, 0.06, sr), fb: 0.0, lp: OnePole::lp(6000.0, sr), dc: DcBlock::default(), env: Env::new(0.004, 0.2, sr), g: Sm::new(1.0, 0.01, sr) } } }
impl Pedal for Duck {
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        self.lp.set(expmap(v[5], 1500.0, 12000.0), c.sr);
        self.env.set(0.004, v[4], c.sr);
        let Duck { d, ds, fb, lp, dc, env, g } = self;
        for s in io.iter_mut() {
            let x = *s;
            let e = env.run(x);
            let gain = g.next(1.0 / (1.0 + v[2] * 12.0 * e));
            let w = d.cubic(ds.next(v[0] * 1e-3 * c.sr).clamp(2.0, d.len() as f32 - 8.0));
            d.push(flush(x + *fb * v[1]));
            *fb = lp.lowpass(dc.run(w)).clamp(-4.0, 4.0);
            *s = blend(x, w * gain, v[3] * 1.5);
        }
    }
}
mk!(make_duck, Duck);

// ---------------------------------------------------------------- Swirl Delay
static SWIRLD_CTLS: [Ctl; 6] = [
    knob("TIME", 0.45, Unit::log(80.0, 800.0, " ms")), knob("FEEDBACK", 0.45, Unit::pct()), knob("DEPTH", 0.5, Unit::pct()), knob("MIX", 0.4, Unit::pct()),
    hknob("RATE", 0.35, Unit::log(0.1, 6.0, " Hz")), hknob("TONE", 0.6, Unit::pct()),
];
pub struct SwirlD { d: Delay, ds: Sm, ph: Phase, ph2: Phase, fb: f32, lp: OnePole, dc: DcBlock }
impl SwirlD { pub fn new(sr: f32) -> Self { SwirlD { d: Delay::new(sr as usize), ds: Sm::new(0.3 * sr, 0.06, sr), ph: Phase(0.0), ph2: Phase(0.33), fb: 0.0, lp: OnePole::lp(6000.0, sr), dc: DcBlock::default() } } }
impl Pedal for SwirlD {
    fn set_right(&mut self, _sr: f32) { self.ph.0 = 0.5; self.ph2.0 = 0.83; }
    fn wide(&self) -> bool { true }
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        self.lp.set(expmap(v[5], 1500.0, 12000.0), c.sr);
        let SwirlD { d, ds, ph, ph2, fb, lp, dc } = self;
        for s in io.iter_mut() {
            let x = *s;
            let t = ds.next(v[0] * 1e-3 * c.sr);
            let dep = v[2] * 0.012 * c.sr;
            let m = dep * (0.6 * sine(ph.step(v[4], c.sr)) + 0.4 * sine(ph2.step(v[4] * 1.37, c.sr)));
            let w = d.cubic((t + m).clamp(2.0, d.len() as f32 - 8.0));
            d.push(flush(x + *fb * v[1]));
            *fb = lp.lowpass(dc.run(w)).clamp(-4.0, 4.0);
            *s = blend(x, w, v[3] * 1.5);
        }
    }
}
mk!(make_swirld, SwirlD);

// ---------------------------------------------------------------- Dot Cascade (pitch-shifted repeats that climb or fall)
static CASC_CTLS: [Ctl; 6] = [
    knob("FEEDBACK", 0.5, Unit::pct()), knob("PITCH", 0.75, Unit::lin(-12.0, 12.0, " st", 0)), knob("TONE", 0.55, Unit::pct()), knob("MIX", 0.45, Unit::pct()),
    sw("DIVISION", &["1/4", "DOT 1/8", "1/8", "TRIPLET"], 1), hknob("WINDOW", 0.5, Unit::lin(30.0, 90.0, " ms", 0)),
];
pub struct Casc { d: Delay, sh: Shifter, ds: Sm, fb: f32, lp: OnePole, dc: DcBlock }
impl Casc { pub fn new(sr: f32) -> Self { Casc { d: Delay::new(sr as usize + 64), sh: Shifter::new((sr * 0.1) as usize), ds: Sm::new(0.3 * sr, 0.08, sr), fb: 0.0, lp: OnePole::lp(6000.0, sr), dc: DcBlock::default() } } }
impl Pedal for Casc {
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        let beat = 60.0 / c.bpm.max(20.0);
        let t = (beat * [1.0f32, 0.75, 0.5, 0.3333][(v[4] as usize).min(3)]).clamp(0.05, 0.95);
        let ratio = 2f32.powf(v[1] / 12.0);
        self.lp.set(expmap(v[2], 1500.0, 12000.0), c.sr);
        self.sh.set_win(v[5] * 1e-3 * c.sr);
        let Casc { d, sh, ds, fb, lp, dc } = self;
        for s in io.iter_mut() {
            let x = *s;
            let w = d.cubic(ds.next(t * c.sr).max(2.0));
            let shifted = sh.run(w, ratio);
            d.push(flush(x + *fb * v[0] * 0.95));
            *fb = lp.lowpass(dc.run(shifted)).clamp(-4.0, 4.0);
            *s = blend(x, w + shifted * 0.0, v[3] * 1.5);
        }
    }
}
mk!(make_casc, Casc);

// ---------------------------------------------------------------- Pixel Delay
static PIXEL_CTLS: [Ctl; 5] = [
    knob("TIME", 0.45, Unit::log(60.0, 800.0, " ms")), knob("FEEDBACK", 0.5, Unit::pct()), knob("CRUSH", 0.5, Unit::pct()), knob("MIX", 0.4, Unit::pct()),
    hknob("TONE", 0.6, Unit::pct()),
];
pub struct Pixel { d: Delay, ds: Sm, fb: f32, held: f32, cnt: u32, lp: OnePole, dc: DcBlock }
impl Pixel { pub fn new(sr: f32) -> Self { Pixel { d: Delay::new(sr as usize), ds: Sm::new(0.2 * sr, 0.06, sr), fb: 0.0, held: 0.0, cnt: 0, lp: OnePole::lp(6000.0, sr), dc: DcBlock::default() } } }
impl Pedal for Pixel {
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        self.lp.set(expmap(v[4], 1500.0, 12000.0), c.sr);
        let hold = 1 + (v[2] * 9.0) as u32;
        let levels = 2f32.powf(12.0 - 9.0 * v[2]);
        let Pixel { d, ds, fb, held, cnt, lp, dc } = self;
        for s in io.iter_mut() {
            let x = *s;
            let w = d.cubic(ds.next(v[0] * 1e-3 * c.sr).clamp(2.0, d.len() as f32 - 8.0));
            if *cnt % hold == 0 { *held = (w * levels).round() / levels; }
            *cnt = cnt.wrapping_add(1);
            d.push(flush(x + *fb * v[1]));
            *fb = lp.lowpass(dc.run(*held)).clamp(-4.0, 4.0);
            *s = blend(x, *held, v[3] * 1.5);
        }
    }
}
mk!(make_pixel, Pixel);

// ---------------------------------------------------------------- Voice Double (automatic double tracking)
static DOUBLE_CTLS: [Ctl; 5] = [
    knob("SPREAD", 0.5, Unit::lin(15.0, 60.0, " ms", 0)), knob("DRIFT", 0.5, Unit::pct()), knob("MIX", 0.5, Unit::pct()), knob("TONE", 0.6, Unit::pct()),
    hknob("RATE", 0.4, Unit::log(0.2, 3.0, " Hz")),
];
pub struct Doubler { d: Delay, p1: Phase, p2: Phase, n1: Drift, n2: Drift, lp: OnePole, right: bool }
impl Doubler { pub fn new(sr: f32) -> Self { Doubler { d: Delay::new((sr * 0.15) as usize), p1: Phase(0.0), p2: Phase(0.4), n1: Drift::new(5, 1.5, sr), n2: Drift::new(6, 1.5, sr), lp: OnePole::lp(8000.0, sr), right: false } } }
impl Pedal for Doubler {
    fn set_right(&mut self, sr: f32) { self.right = true; self.p1.0 = 0.7; self.p2.0 = 0.15; self.n1 = Drift::new(15, 1.5, sr); self.n2 = Drift::new(16, 1.5, sr); }
    fn wide(&self) -> bool { true }
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        self.lp.set(expmap(v[3], 2000.0, 14000.0), c.sr);
        let Doubler { d, p1, p2, n1, n2, lp, right } = self;
        let (base1, base2) = if *right { (v[0] * 0.8, v[0] * 1.25) } else { (v[0], v[0] * 0.65) };
        for s in io.iter_mut() {
            let x = *s;
            d.push(x);
            let m1 = 0.0008 * c.sr * v[1] * (0.6 * sine(p1.step(v[4], c.sr)) + 0.4 * n1.next());
            let m2 = 0.0008 * c.sr * v[1] * (0.6 * sine(p2.step(v[4] * 1.3, c.sr)) + 0.4 * n2.next());
            let a = d.cubic((base1 * 1e-3 * c.sr + m1).max(2.0));
            let b = d.cubic((base2 * 1e-3 * c.sr + m2).max(2.0));
            *s = x * (1.0 - 0.2 * v[2]) + lp.lowpass(0.6 * (a + b)) * v[2];
        }
    }
}
mk!(make_double, Doubler);

pub static DELAY_DEFS: [PedalDef; 10] = [
    PedalDef { id: "slap_back", name: "Slap Back", cat: Cat::Delay, ctls: &SLAP_CTLS, trails: true, aux: None, ramp_face: false,
        look: look(0xB5651D, 0x2B1604, 0x2B1604, 0xFFE9CC, 0x0A0A0A, 0xFF8A3D, Case::Compact), make: make_slap,
        blurb: "A single short echo with three flavours, from clean to worn tape." },
    PedalDef { id: "pong_delay", name: "Pong Delay", cat: Cat::Delay, ctls: &PONG_CTLS, trails: true, aux: None, ramp_face: false,
        look: look(0x1B6B5A, 0xA8F5E2, 0x082A23, 0xE0FFF6, 0xE8FFF9, 0x40F2C0, Case::Wide), make: make_pong,
        blurb: "Echoes bounce from side to side across the stereo field." },
    PedalDef { id: "tap_four", name: "Tap Four", cat: Cat::Delay, ctls: &TAP4_CTLS, trails: true, aux: None, ramp_face: false,
        look: look(0x7A3E9D, 0xF0D4FF, 0x2A1238, 0xF8EAFF, 0xFBF3FF, 0xE05CFF, Case::Rack), make: make_tap4,
        blurb: "Four evenly or unevenly spaced taps that fade as they go." },
    PedalDef { id: "twin_delay", name: "Twin Delay", cat: Cat::Delay, ctls: &TWIN_CTLS, trails: true, aux: None, ramp_face: false,
        look: look(0x34495E, 0xFFC857, 0x131D27, 0xFFF1CC, 0xFFF6DD, 0xFFC857, Case::Slab), make: make_twin,
        blurb: "Two independent delay lines, side by side or one feeding the other." },
    PedalDef { id: "wobble_tape", name: "Wobble Tape", cat: Cat::Delay, ctls: &WOBBLE_CTLS, trails: true, aux: None, ramp_face: false,
        look: look(0x8C5A2B, 0xFFD9A8, 0x2E1A08, 0xFFEBD0, 0xFFF3E2, 0xFF9A3D, Case::Tall), make: make_wobble,
        blurb: "A worn tape echo whose speed drifts, warbles and saturates." },
    PedalDef { id: "duck_delay", name: "Duck Delay", cat: Cat::Delay, ctls: &DUCK_CTLS, trails: true, aux: None, ramp_face: false,
        look: look(0x2A5D8C, 0xC4E2FF, 0x0C2236, 0xE6F3FF, 0xEEF7FF, 0x5CB8FF, Case::Boutique), make: make_duck,
        blurb: "Echoes fade out of the way while you play and swell back in the gaps." },
    PedalDef { id: "swirl_delay", name: "Swirl Delay", cat: Cat::Delay, ctls: &SWIRLD_CTLS, trails: true, aux: None, ramp_face: false,
        look: look(0x5C2E91, 0xDDC8FF, 0x1E0E36, 0xF1E8FF, 0xF6F0FF, 0xA77CFF, Case::Round), make: make_swirld,
        blurb: "Echoes whose time rolls gently, so each repeat shimmers." },
    PedalDef { id: "dot_cascade", name: "Dot Cascade", cat: Cat::Delay, ctls: &CASC_CTLS, trails: true, aux: None, ramp_face: false,
        look: look(0xA33B3B, 0xFFD0D0, 0x3A0F0F, 0xFFE8E8, 0xFFF0F0, 0xFF6B6B, Case::Wide), make: make_casc,
        blurb: "Tempo-locked echoes that climb or fall in pitch with every repeat." },
    PedalDef { id: "pixel_delay", name: "Pixel Delay", cat: Cat::Delay, ctls: &PIXEL_CTLS, trails: true, aux: None, ramp_face: false,
        look: look(0x2B2B2B, 0x7CFF6B, 0x0B0B0B, 0xE0FFD9, 0xE8FFE2, 0x7CFF6B, Case::Compact), make: make_pixel,
        blurb: "Blocky, low-resolution echoes that get grittier as they repeat." },
    PedalDef { id: "voice_double", name: "Voice Double", cat: Cat::Modulation, ctls: &DOUBLE_CTLS, trails: false, aux: None, ramp_face: false,
        look: look(0xC9A227, 0x2E2506, 0x2E2506, 0xFFF3C2, 0x211A03, 0x2EE0A0, Case::Slab), make: make_double,
        blurb: "Automatic double-tracking: two loosely drifting copies thicken a single line." },
];
