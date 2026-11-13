//! Modulation: BBD chorus / vibrato / flanger, phaser, tremolo, univibe, rotary speaker, ring modulator.
//! The `Bbd` here is the bucket-brigade line the delay pedals also use: its bandwidth follows the clock (so long
//! delays are dark, like the real chip), it is companded (NE570-style 2:1 / 1:2) so its noise floor follows the
//! signal, and `age` models a tired chip: transfer loss, noise, less headroom.

use super::defs::*;
use super::dsp::*;
use std::f32::consts::PI;

pub struct Bbd { d: Delay, aa: [Biquad; 2], rc: [Biquad; 2], e1: Env, e2: Env, n: Noise, clk: Drift, sr: f32, fc: f32, age: f32, stages: f32 }
const EPS: f32 = 0.03;
impl Bbd {
    pub fn new(sr: f32, max_s: f32, stages: f32) -> Bbd {
        let b = Biquad::lowpass(8000.0, 0.62, sr);
        Bbd { d: Delay::new((max_s * sr) as usize + 16), aa: [b, b], rc: [b, b], e1: Env::new(0.004, 0.03, sr), e2: Env::new(0.004, 0.03, sr), n: Noise::new(12345), clk: Drift::new(99, 3.0, sr), sr, fc: 8000.0, age: 0.0, stages }
    }
    pub fn clear(&mut self) { self.d.clear(); }
    /// Call once per block with the delay in seconds the clock is currently set for.
    pub fn tune(&mut self, delay_s: f32, age: f32) {
        // Nyquist of the sampled signal is fclk / 2 = N / (4 T); the filters sit just under it.
        let fc = (0.095 * self.stages / delay_s.max(1e-4) * (1.0 - 0.55 * age)).clamp(900.0, self.sr * 0.44);
        if (fc - self.fc).abs() > 0.015 * self.fc {
            let b = Biquad::lowpass(fc, 0.62, self.sr);
            self.aa[0].retune(b); self.aa[1].retune(b); self.rc[0].retune(b); self.rc[1].retune(b);
            self.fc = fc;
        }
        self.age = age;
    }
    #[inline]
    pub fn run(&mut self, x: f32, delay_s: f32) -> f32 {
        let comp = 1.0 / (self.e1.run(x) + EPS).sqrt();
        let t = self.aa[0].run(x * comp);
        let c = self.aa[1].run(t);
        self.d.push(c);
        // clock jitter and drift show up as a tiny random delay error
        let jit = 1.0 + 0.0006 * self.clk.next() * (1.0 + 4.0 * self.age);
        let mut y = self.d.cubic(delay_s * self.sr * jit);
        y += self.n.white() * (0.0015 + 0.03 * self.age);
        if self.age > 0.0 { y = knee(y, 1.6 - 0.9 * self.age); }
        let y = self.rc[0].run(y);
        let y = self.rc[1].run(y);
        let e2 = self.e2.run(y);
        let a_est = 0.5 * (e2 * e2 + (e2 * e2 * e2 * e2 + 4.0 * EPS * e2 * e2).sqrt());
        y * (a_est + EPS).sqrt()
    }
}

/// Wave for the Warble: the first part of the cycle (rise) and the second (fall) take their own shapes, and
/// `warp` moves the turn-around point. Output -1..1.
fn warp_wave(ph: f32, warp: f32, left: usize, right: usize) -> f32 {
    let r = lerp(0.08, 0.92, warp);
    let shape = |t: f32, k: usize| match k { 0 => 0.5 - 0.5 * (PI * t).cos(), 1 => t, _ => 0.5 + 0.5 * tanh_f(14.0 * (t - 0.5)) };
    if ph < r { 2.0 * shape(ph / r, left) - 1.0 } else { 1.0 - 2.0 * shape((ph - r) / (1.0 - r), right) }
}

// ---------------------------------------------------------------- Chorale (single-knob-pair BBD chorus)
static CHORALE_CTLS: [Ctl; 7] = [
    knob("RATE", 0.4, Unit::log(0.2, 8.0, " Hz")), knob("DEPTH", 0.5, Unit::pct()), sw("OUTPUT", &["CHORUS", "VIBRATO"], 0),
    hknob("DELAY", 0.4, Unit::lin(3.0, 12.0, " ms", 1)), dip("DUAL TAP", false), hknob("AGE", 0.15, Unit::pct()), hknob("TONE", 0.5, Unit::pct()),
];
pub struct Chorale { a: Bbd, b: Bbd, ph: Phase, tone: OnePole, ds: Sm }
impl Chorale { pub fn new(sr: f32) -> Self { Chorale { a: Bbd::new(sr, 0.03, 1024.0), b: Bbd::new(sr, 0.03, 1024.0), ph: Phase(0.0), tone: OnePole::lp(9000.0, sr), ds: Sm::new(0.006, 0.05, sr) } } }
impl Pedal for Chorale {
    fn set_right(&mut self, _sr: f32) { self.ph.0 = 0.5; }
    fn wide(&self) -> bool { true }
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        let centre = v[3] * 1e-3;
        let dep = centre * 0.55 * v[1];
        self.a.tune(centre, v[5]);
        self.b.tune(centre, v[5]);
        self.tone.set(lerp(2500.0, 12000.0, v[6]), c.sr);
        let rate = v[0];
        let Chorale { a, b, ph, tone, ds } = self;
        for s in io.iter_mut() {
            let p = ph.step(rate, c.sr);
            let cen = ds.next(centre);
            let m1 = sine(p);
            let w1 = a.run(*s, cen + dep * m1);
            let w = if v[4] > 0.5 { 0.5 * (w1 + b.run(*s, cen + dep * sine(p + 0.25))) } else { w1 };
            let w = tone.lowpass(w);
            *s = if v[2] > 0.5 { w } else { 0.75 * (*s + w) };
        }
    }
}
mk!(make_chorale, Chorale);

// ---------------------------------------------------------------- Warble Vinyl (vibrato / chorus with a warped LFO and a hidden ramp layer)
static WARBLE_CTLS: [Ctl; 12] = [
    knob("VOLUME", 0.5, Unit::db(-12.0, 12.0)), knob("MIX", 1.0, Unit::pct()), knob("RPM", 0.4, Unit::log(0.1, 14.0, " Hz")),
    knob("DEPTH", 0.5, Unit::pct()), knob("WARP", 0.5, Unit::pct()),
    sw("TAP DIV", &["x1", "x2", "x4"], 0), sw("WAVE L", &["SINE", "TRI", "SQUARE"], 0), sw("WAVE R", &["SQUARE", "TRI", "SINE"], 2),
    dip("LO-FI", false), dip("DIV 3-6-8", false), hknob("CENTRE", 0.4, Unit::lin(2.0, 14.0, " ms", 1)), hknob("AGE", 0.1, Unit::pct()),
];
pub struct Warble { bbd: Bbd, ph: Phase, lp: OnePole, vol: Sm, n: Noise, ds: Sm }
impl Warble { pub fn new(sr: f32) -> Self { Warble { bbd: Bbd::new(sr, 0.04, 2048.0), ph: Phase(0.0), lp: OnePole::lp(6000.0, sr), vol: Sm::new(1.0, 0.02, sr), n: Noise::new(5), ds: Sm::new(0.006, 0.05, sr) } } }
impl Pedal for Warble {
    fn set_right(&mut self, _sr: f32) { self.ph.0 = 0.5; }
    fn wide(&self) -> bool { true }
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        let lofi = v[8] > 0.5;
        let centre = v[10] * 1e-3;
        let dep = centre * 0.9 * v[3];
        let age = if lofi { v[11].max(0.6) } else { v[11] };
        self.bbd.tune(centre, age);
        let mults: [f32; 3] = if v[9] > 0.5 { [3.0, 6.0, 8.0] } else { [1.0, 2.0, 4.0] };
        let rate = if c.tapped { c.bpm / 60.0 * mults[(v[5] as usize).min(2)] / 4.0 } else { v[2] };
        self.lp.set(if lofi { 4200.0 } else { 14000.0 }, c.sr);
        let (l, r) = (v[6] as usize, v[7] as usize);
        let gain = db(v[0]);
        let Warble { bbd, ph, lp, vol, n, ds } = self;
        for s in io.iter_mut() {
            let p = ph.step(rate, c.sr);
            let m = warp_wave(p, v[4], l, r);
            let cen = ds.next(centre);
            let w = bbd.run(*s, cen + dep * m);
            let w = if lofi { lp.lowpass(w + n.white() * 0.004) } else { w };
            *s = lerp(*s, w, v[1]) * vol.next(gain);
        }
    }
}
mk!(make_warble, Warble);

// ---------------------------------------------------------------- Jet Flanger (BBD flanger with regeneration)
static JET_CTLS: [Ctl; 8] = [
    knob("RATE", 0.3, Unit::log(0.05, 8.0, " Hz")), knob("WIDTH", 0.6, Unit::pct()), knob("MANUAL", 0.45, Unit::pct()), knob("REGEN", 0.5, Unit::pct()),
    sw("REGEN POLARITY", &["POSITIVE", "NEGATIVE"], 0), dip("FILTER MATRIX", false), hknob("AGE", 0.1, Unit::pct()), hknob("MIX", 0.5, Unit::pct()),
];
pub struct Jet { bbd: Bbd, ph: Phase, fb: f32, dc: DcBlock, ds: Sm }
impl Jet { pub fn new(sr: f32) -> Self { Jet { bbd: Bbd::new(sr, 0.02, 1024.0), ph: Phase(0.0), fb: 0.0, dc: DcBlock::default(), ds: Sm::new(0.003, 0.03, sr) } } }
impl Pedal for Jet {
    fn set_right(&mut self, _sr: f32) { self.ph.0 = 0.25; }
    fn wide(&self) -> bool { true }
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        let base = lerp(0.0006, 0.0065, v[2]);
        self.bbd.tune(base, v[6]);
        let sign = if v[4] > 0.5 { -1.0 } else { 1.0 };
        let reg = v[3] * 0.9 * sign;
        let Jet { bbd, ph, fb, dc, ds } = self;
        for s in io.iter_mut() {
            let p = ph.step(v[0], c.sr);
            let m = if v[5] > 0.5 { 0.0 } else { tri(p) };
            let dly = (ds.next(base) * (1.0 + 0.85 * v[1] * m)).max(0.0002);
            let y = bbd.run(*s + *fb * reg, dly);
            *fb = flush(knee(dc.run(y), 1.5));
            *s = lerp(*s, y, v[7]) * if v[7] > 0.45 { 0.85 } else { 1.0 };
        }
    }
}
mk!(make_jet, Jet);

// ---------------------------------------------------------------- Phase Four
static PHASE_CTLS: [Ctl; 6] = [
    knob("SPEED", 0.4, Unit::log(0.1, 8.0, " Hz")), sw("INTENSITY", &["SCRIPT", "BLOCK"], 0),
    hknob("DEPTH", 0.8, Unit::pct()), hknob("CENTRE", 0.5, Unit::log(200.0, 2000.0, " Hz")), hsw("STAGES", &["2", "4", "6", "8"], 1), hknob("FEEDBACK", 0.0, Unit::pct()),
];
pub struct Phase4 { right: bool, ph: Phase, ap: [Ap1; 8], fb: f32, ds: Sm }
impl Phase4 { pub fn new(sr: f32) -> Self { Phase4 { right: false, ph: Phase(0.0), ap: [Ap1::default(); 8], fb: 0.0, ds: Sm::new(0.5, 0.03, sr) } } }
impl Pedal for Phase4 {
    // the right channel sweeps half a cycle later and mixes its phase-shifted signal in upside down, so a notch on one side is a peak on the other
    fn set_right(&mut self, _sr: f32) { self.ph.0 = 0.5; self.right = true; }
    fn wide(&self) -> bool { true }
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        let stages = (v[4] as usize + 1) * 2;
        let fb = (if v[1] > 0.5 { 0.45f32 } else { 0.0 }).max(v[5] * 0.85);
        let rsign = if self.right { -1.0f32 } else { 1.0 };
        let Phase4 { ph, ap, fb: z, ds, .. } = self;
        let spread = [1.0f32, 1.4, 1.95, 2.7, 3.7, 5.0, 6.8, 9.0];
        for s in io.iter_mut() {
            let p = ph.step(v[0], c.sr);
            // The Phase 90's LFO drives JFETs whose resistance is exponential in gate voltage: a swept octave range.
            let m = ds.next(tri(p));
            let f0 = v[3] * 2f32.powf(2.2 * v[2] * m);
            let mut y = *s + *z * fb;
            for k in 0..stages {
                let t = (PI * (f0 * spread[k] / 1.6).min(c.sr * 0.45) / c.sr).tan();
                y = ap[k].run(y, (1.0 - t) / (1.0 + t));
            }
            *z = flush(knee(y, 2.0));
            *s = 0.5 * (*s + rsign * y);
        }
    }
}
mk!(make_phase, Phase4);

// ---------------------------------------------------------------- Pulse Trem (opto, bias and harmonic tremolo)
static TREM_CTLS: [Ctl; 9] = [
    knob("RATE", 0.4, Unit::log(0.3, 16.0, " Hz")), knob("DEPTH", 0.6, Unit::pct()), knob("VOLUME", 0.5, Unit::db(-12.0, 12.0)),
    sw("TYPE", &["OPTO", "BIAS", "HARMONIC"], 0), sw("WAVE", &["SINE", "TRI", "SQUARE"], 0),
    hsw("TAP DIV", &["1/4", "1/8", "1/8T", "1/16"], 1), hknob("SYMMETRY", 0.5, Unit::pct()), hknob("LAG", 0.5, Unit::pct()), dip("AUTO-PAN", false),
];
pub struct Trem { right: bool, ph: Phase, lag: f32, lo: Svf, ldr: f32 }
impl Trem { pub fn new(sr: f32) -> Self { Trem { right: false, ph: Phase(0.0), lag: 1.0, lo: Svf::new(700.0, 0.7, sr), ldr: 1.0 } } }
impl Pedal for Trem {
    fn set_right(&mut self, _sr: f32) { self.right = true; }
    fn wide(&self) -> bool { true }
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        let mult = [1.0f32, 2.0, 3.0, 4.0][(v[5] as usize).min(3)];
        let rate = if c.tapped { c.bpm / 60.0 * mult } else { v[0] };
        let ty = v[3] as usize;
        let wave = v[4] as usize;
        let g = db(v[2]);
        let a_up = time_coef(0.004 + 0.02 * v[7], c.sr);
        let a_dn = time_coef(0.03 + 0.12 * v[7], c.sr);
        let pan = v[8] > 0.5 && c.mode > 0 && self.right;
        let Trem { ph, lag, lo, ldr, .. } = self;
        for s in io.iter_mut() {
            // symmetry moves the point where the wave turns around
            let p0 = ph.step(rate, c.sr);
            let sym = lerp(0.15, 0.85, v[6]);
            let p = if p0 < sym { 0.5 * p0 / sym } else { 0.5 + 0.5 * (p0 - sym) / (1.0 - sym) };
            let l = match wave { 0 => sine(p), 1 => tri(p + 0.25), _ => soft_square(p) };
            let u = 0.5 + 0.5 * l; // 0..1
            // auto-pan: the right instance runs the same wave upside down, so the sound swings between the speakers
            let u = if pan { 1.0 - u } else { u };
            let x = *s;
            *s = match ty {
                0 => {
                    // photocell: follows the lamp with a fast rise and slow fall
                    let tgt = 1.0 - v[1] * (1.0 - u);
                    *ldr += (tgt - *ldr) * if tgt > *ldr { a_up } else { a_dn };
                    x * *ldr
                }
                1 => {
                    // bias tremolo: gain curve is squared, and the stage distorts a little at the dips
                    let gn = 1.0 - v[1] * (1.0 - u * u);
                    knee(x * gn * (1.0 + 0.4 * (1.0 - gn)), 1.2)
                }
                _ => {
                    // harmonic: lows and highs are modulated in antiphase around 700 Hz
                    let o = lo.run(x);
                    let hi = x - o.lp;
                    o.lp * (1.0 - v[1] * (1.0 - u)) + hi * (1.0 - v[1] * u)
                }
            } * g;
            let _ = lag;
        }
    }
}
mk!(make_trem, Trem);

// ---------------------------------------------------------------- Swirl Vibe (four photocell phase stages)
static SWIRL_CTLS: [Ctl; 6] = [
    knob("SPEED", 0.4, Unit::log(0.4, 9.0, " Hz")), knob("INTENSITY", 0.6, Unit::pct()), sw("MODE", &["CHORUS", "VIBRATO"], 0),
    knob("VOLUME", 0.5, Unit::db(-12.0, 12.0)), hknob("BULB LAG", 0.5, Unit::pct()), hknob("DRIVE", 0.0, Unit::pct()),
];
pub struct Swirl { right: bool, ph: Phase, bulb: f32, ap: [Ap1; 4], os: Os2x }
impl Swirl { pub fn new(_sr: f32) -> Self { Swirl { right: false, ph: Phase(0.0), bulb: 0.0, ap: [Ap1::default(); 4], os: Os2x::new() } } }
impl Pedal for Swirl {
    // right: the lamp is half a cycle behind and, in chorus, the phase-shifted signal is mixed in upside down
    fn set_right(&mut self, _sr: f32) { self.ph.0 = 0.5; self.right = true; }
    fn wide(&self) -> bool { true }
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        let lagc = time_coef(lerp(0.004, 0.06, v[4]), c.sr);
        let base = [180.0f32, 420.0, 900.0, 1900.0];
        let g = db(v[3]);
        let rsign = if self.right { -1.0f32 } else { 1.0 };
        let Swirl { ph, bulb, ap, os, .. } = self;
        for s in io.iter_mut() {
            let p = ph.step(v[0], c.sr);
            *bulb += (sine(p) - *bulb) * lagc; // the lamp's thermal lag rounds and delays the sweep
            let m = 0.5 + 0.5 * *bulb;
            let x = if v[5] > 0.0 { os.run(*s * (1.0 + 6.0 * v[5]), |u| knee(u, 0.9)) / (1.0 + 2.0 * v[5]) } else { *s };
            let mut y = x;
            for k in 0..4 {
                // photocell resistance falls roughly exponentially with lamp brightness
                let f = base[k] * 2f32.powf(3.2 * v[1] * m);
                let t = (PI * f.min(c.sr * 0.45) / c.sr).tan();
                y = ap[k].run(y, (1.0 - t) / (1.0 + t));
            }
            *s = (if v[2] > 0.5 { y } else { 0.5 * (x + rsign * y) * 1.2 }) * g;
        }
    }
}
mk!(make_swirl, Swirl);

// ---------------------------------------------------------------- Whirl Rotary (horn and drum with Doppler and amplitude modulation)
static WHIRL_CTLS: [Ctl; 8] = [
    sw("SPEED", &["STOP", "SLOW", "FAST"], 1), knob("ACCEL", 0.5, Unit::lin(0.3, 6.0, " s", 1)), knob("DRIVE", 0.25, Unit::pct()),
    knob("BALANCE", 0.5, Unit::pct()), knob("DISTANCE", 0.5, Unit::pct()), knob("MIX", 1.0, Unit::pct()),
    hknob("CROSSOVER", 0.5, Unit::log(400.0, 1600.0, " Hz")), hknob("HORN RADIUS", 0.5, Unit::pct()),
];
pub struct Whirl { os: Os2x, split: Svf, dh: Delay, dd: Delay, ph: [f32; 2], sp: [f32; 2], room: OnePole, dc: DcBlock }
impl Whirl { pub fn new(sr: f32) -> Self { Whirl { os: Os2x::new(), split: Svf::new(800.0, 0.7, sr), dh: Delay::new(512), dd: Delay::new(512), ph: [0.0, 0.3], sp: [0.0, 0.0], room: OnePole::lp(6000.0, sr), dc: DcBlock::default() } } }
impl Pedal for Whirl {
    fn set_right(&mut self, _sr: f32) { self.ph = [0.25, 0.55]; }
    fn wide(&self) -> bool { true }
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        let (th, td) = match v[0] as usize { 0 => (0.0, 0.0), 1 => (0.8, 0.6), _ => (6.7, 5.8) };
        // the heavy drum accelerates about four times slower than the horn
        let blk = io.len() as f32 / c.sr;
        let ah = 1.0 - (-blk / v[1].max(0.05)).exp();
        let ad = 1.0 - (-blk / (v[1].max(0.05) * 4.0)).exp();
        self.split.set(v[6], 0.7, c.sr);
        self.room.set(lerp(9000.0, 3500.0, v[4]), c.sr);
        let rad = lerp(0.00025, 0.0007, v[7]);
        let Whirl { os, split, dh, dd, ph, sp, room, dc } = self;
        sp[0] += (th - sp[0]) * ah;
        sp[1] += (td - sp[1]) * ad;
        for s in io.iter_mut() {
            for k in 0..2 { ph[k] += sp[k] / c.sr; if ph[k] >= 1.0 { ph[k] -= 1.0; } }
            let drive = 1.0 + 7.0 * v[2];
            let x = os.run(*s, |u| knee(u * drive, 0.8)) / (1.0 + 2.5 * v[2]);
            let o = split.run(x);
            dh.push(o.hp); dd.push(o.lp);
            let (sh, ch) = (sine(ph[0]), sine(ph[0] + 0.25));
            let (sd, cd) = (sine(ph[1]), sine(ph[1] + 0.25));
            // Doppler: the delay to the microphone swings with the rotor; the lamp-bright side is louder.
            let horn = dh.cubic(rad * c.sr * (1.5 + sh) + 2.0) * (1.0 + 0.45 * ch * (0.5 + 0.5 * v[4]));
            let drum = dd.cubic(rad * 1.6 * c.sr * (1.5 + sd) + 2.0) * (1.0 + 0.25 * cd * (0.5 + 0.5 * v[4]));
            let w = room.lowpass(horn * lerp(0.4, 1.4, v[3]) + drum * lerp(1.4, 0.4, v[3]));
            *s = lerp(*s, dc.run(w), v[5]) * 1.1;
        }
    }
}
mk!(make_whirl, Whirl);

// ---------------------------------------------------------------- Ring Core (diode-ring style ring modulator)
static RING_CTLS: [Ctl; 9] = [
    knob("FREQ", 0.5, Unit::log(20.0, 4000.0, " Hz")), knob("MIX", 0.5, Unit::pct()), knob("DRIVE", 0.2, Unit::pct()),
    knob("LFO RATE", 0.3, Unit::log(0.1, 20.0, " Hz")), knob("LFO AMT", 0.0, Unit::pct()),
    sw("WAVE", &["SINE", "TRI", "SQUARE"], 0), sw("RANGE", &["LOW", "MID", "HIGH"], 1), hknob("ENV TO FREQ", 0.0, Unit::pct()), dip("FOLLOW MIX", false),
];
pub struct Ring { ph: Phase, lfo: Phase, env: Env, os: Os2x }
impl Ring { pub fn new(sr: f32) -> Self { Ring { ph: Phase(0.0), lfo: Phase(0.0), env: Env::new(0.005, 0.1, sr), os: Os2x::new() } } }
impl Pedal for Ring {
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        let range = [0.05f32, 1.0, 3.0][(v[6] as usize).min(2)];
        let Ring { ph, lfo, env, os } = self;
        for s in io.iter_mut() {
            let e = env.run(*s);
            let l = sine(lfo.step(v[3], c.sr));
            let f = v[0] * range * 2f32.powf(2.0 * v[4] * l + 3.0 * v[7] * e.min(1.0));
            let p = ph.step(f.clamp(0.5, c.sr * 0.3), c.sr);
            let car = match v[5] as usize { 0 => sine(p), 1 => tri(p), _ => soft_square(p) };
            let x = *s * (1.0 + 4.0 * v[2]);
            // A diode ring multiplies, and its cubic terms leak a little of each input into the output.
            let y = os.run(x, |u| { let m = u * car; m + 0.12 * m * m * m - 0.05 * u - 0.05 * car * u.abs() });
            let mix = if v[8] > 0.5 { v[1] * (0.3 + 0.7 * e.min(1.0)) } else { v[1] };
            *s = lerp(*s, knee(y, 1.2), mix);
        }
    }
}
mk!(make_ring, Ring);

pub static DEFS: [PedalDef; 8] = [
    PedalDef { id: "chorale", name: "Chorale", cat: Cat::Modulation, ctls: &CHORALE_CTLS, trails: false, aux: None, ramp_face: false,
        look: look(0x3AA6C8, 0x0A3340, 0x0A2530, 0xE4F7FF, 0x04202A, 0xFFFFFF, Case::Compact), make: make_chorale,
        blurb: "Two-knob BBD chorus: rate and depth, a vibrato output, an optional second tap and chip age." },
    PedalDef { id: "warble_vinyl", name: "Warble Vinyl", cat: Cat::Modulation, ctls: &WARBLE_CTLS, trails: false, aux: Some("TAP"), ramp_face: true,
        look: look(0xE8D5E2, 0x5B2A57, 0x3D1B3A, 0xFBEFF8, 0x2A0E27, 0xE0364F, Case::Boutique), make: make_warble,
        blurb: "Vibrato and chorus with a skewed LFO: separate rise and fall shapes, tap tempo, a lo-fi dip and the ramp layer." },
    PedalDef { id: "jet_flanger", name: "Jet Flanger", cat: Cat::Modulation, ctls: &JET_CTLS, trails: false, aux: None, ramp_face: false,
        look: look(0x6B7280, 0xE8EDF5, 0x16181C, 0xF4F7FB, 0xFFFFFF, 0xFF6A3D, Case::Wide), make: make_jet,
        blurb: "BBD flanger with manual, width, regeneration of either polarity, and a frozen filter-matrix position." },
    PedalDef { id: "phase_four", name: "Phase Four", cat: Cat::Modulation, ctls: &PHASE_CTLS, trails: false, aux: None, ramp_face: false,
        look: look(0xF28A1E, 0x1B1005, 0x151008, 0xFFF3DF, 0x1B1005, 0xFFFFFF, Case::Compact), make: make_phase,
        blurb: "Four-stage phase shifter with a single speed knob; block mode adds the resonant feedback." },
    PedalDef { id: "pulse_trem", name: "Pulse Trem", cat: Cat::Modulation, ctls: &TREM_CTLS, trails: false, aux: Some("TAP"), ramp_face: false,
        look: look(0x1F6F5C, 0xE6D9B2, 0x0E2D26, 0xF4EAC8, 0xF8F1D8, 0xFFB347, Case::Wide), make: make_trem,
        blurb: "Opto, bias and harmonic tremolo with sine, triangle and square waves, symmetry and tap tempo." },
    PedalDef { id: "swirl_vibe", name: "Swirl Vibe", cat: Cat::Modulation, ctls: &SWIRL_CTLS, trails: false, aux: None, ramp_face: false,
        look: look(0x5B3A86, 0xF0E6FF, 0x1D1030, 0xF4ECFF, 0xFAF5FF, 0xFFC93C, Case::Tall), make: make_swirl,
        blurb: "Four photocell phase stages swept by a lagging lamp: the throbbing chorus and the vibrato." },
    PedalDef { id: "whirl_rotary", name: "Whirl Rotary", cat: Cat::Modulation, ctls: &WHIRL_CTLS, trails: false, aux: Some("BRAKE"), ramp_face: false,
        look: look(0x7A4A24, 0xE9C98F, 0x24150A, 0xFBEBD0, 0xFFF1D6, 0x7CFFB0, Case::Rack), make: make_whirl,
        blurb: "Rotary speaker: split horn and drum, Doppler and amplitude swing, slow / fast with real acceleration." },
    PedalDef { id: "ring_core", name: "Ring Core", cat: Cat::Modulation, ctls: &RING_CTLS, trails: false, aux: None, ramp_face: false,
        look: look(0x2A2A32, 0x9AF0D2, 0x0C0C10, 0x9AF0D2, 0xA8F5DA, 0x9AF0D2, Case::Slab), make: make_ring,
        blurb: "Ring modulator: carrier on a sine, triangle or square, an LFO and an envelope follower on the frequency." },
];
