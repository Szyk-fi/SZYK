//! Reverbs: spring tank (dispersive allpass chirp), plate / hall (8-line feedback delay network with input
//! diffusion), shimmer (pitch-shifted regeneration), a slow ambient wash with swell modes, and a delay + reverb pair.
//! Freeze holds the network at unity feedback with the input closed.

use super::defs::*;
use super::dsp::*;

const N: usize = 8;
const LENS: [f32; N] = [1013.0, 1171.0, 1307.0, 1471.0, 1613.0, 1789.0, 1951.0, 2113.0];

pub struct FdnP { pub size: f32, pub rt60: f32, pub damp: f32, pub moddepth: f32, pub predelay: f32, pub freeze: bool, pub diffusion: f32 }
pub struct Fdn { l: [Delay; N], lp: [OnePole; N], g: [f32; N], pd: Delay, ap: [Ap; 4], ph: [Phase; N], sr: f32, size: Sm, size_t: f32, moddepth: f32, predelay: f32, freeze: bool, gate: Sm, k: f32 }
impl Fdn {
    pub fn new(sr: f32) -> Fdn {
        let sc = sr / 48000.0;
        let ap = [Ap::new((142.0 * sc) as usize, 0.7), Ap::new((107.0 * sc) as usize, 0.7), Ap::new((379.0 * sc) as usize, 0.7), Ap::new((277.0 * sc) as usize, 0.7)];
        Fdn {
            l: std::array::from_fn(|i| Delay::new((LENS[i] * sc * 2.8) as usize + 64)), lp: [OnePole::lp(6000.0, sr); N], g: [0.9; N],
            pd: Delay::new((sr * 0.35) as usize), ap, ph: std::array::from_fn(|i| Phase(i as f32 / N as f32)), sr, size: Sm::new(1.0, 0.1, sr), size_t: 1.0, moddepth: 0.0, predelay: 0.0, freeze: false, gate: Sm::new(1.0, 0.03, sr), k: sc,
        }
    }
    /// Make this the right-hand tank: other delay lengths, other diffusers, other modulation phases, so the two
    /// tanks fed by the same mono input come out decorrelated.
    pub fn make_right(&mut self) {
        let sc = self.k;
        self.k = sc * 1.0734;
        self.ap = [Ap::new((163.0 * sc) as usize, 0.7), Ap::new((127.0 * sc) as usize, 0.7), Ap::new((421.0 * sc) as usize, 0.7), Ap::new((311.0 * sc) as usize, 0.7)];
        for i in 0..N { self.ph[i] = Phase((i as f32 + 0.5) / N as f32); }
    }
    pub fn set(&mut self, p: &FdnP) {
        self.size_t = p.size; self.moddepth = p.moddepth; self.predelay = p.predelay; self.freeze = p.freeze;
        for i in 0..N {
            let secs = LENS[i] * self.k * p.size / self.sr;
            self.g[i] = if p.freeze { 1.0 } else { 10f32.powf(-3.0 * secs / p.rt60.max(0.05)) };
            self.lp[i].set(if p.freeze { 14000.0 } else { p.damp }, self.sr);
        }
        for a in self.ap.iter_mut() { a.g = p.diffusion; }
    }
    #[inline]
    pub fn run(&mut self, x: f32) -> f32 {
        self.pd.push(x);
        let mut d = self.pd.lin(self.predelay * self.sr);
        for a in self.ap.iter_mut() { d = a.run(d); }
        let gate = self.gate.next(if self.freeze { 0.0 } else { 1.0 });
        let size = self.size.next(self.size_t);
        let mut o = [0.0f32; N];
        for i in 0..N {
            let dl = LENS[i] * self.k * size + self.moddepth * sine(self.ph[i].step(0.08 + 0.043 * i as f32, self.sr));
            o[i] = self.l[i].cubic(dl.max(3.0));
        }
        let mut s = [0.0f32; N];
        let mut sum = 0.0;
        for i in 0..N { s[i] = self.lp[i].lowpass(o[i]) * self.g[i]; sum += s[i]; }
        sum *= 2.0 / N as f32;
        let mut out = 0.0;
        for i in 0..N {
            let sign = if i % 2 == 0 { 1.0 } else { -1.0 };
            let inj = d * 0.32 * gate * if i % 3 == 0 { sign } else { -sign };
            self.l[i].push(flush((s[i] - sum + inj).clamp(-8.0, 8.0)));
            out += o[i] * sign;
        }
        out * 0.35
    }
}

// ---------------------------------------------------------------- Spring Tank
static SPRING_CTLS: [Ctl; 7] = [
    knob("DWELL", 0.5, Unit::pct()), knob("TONE", 0.5, Unit::pct()), knob("MIX", 0.35, Unit::pct()), knob("DECAY", 0.5, Unit::pct()),
    sw("TANK", &["SHORT", "MEDIUM", "LONG"], 1), hknob("DRIP", 0.5, Unit::pct()), dip("BOING", true),
];
pub struct Spring { lk: f32, d: [Delay; 2], disp: [[Ap1; 20]; 2], lp: [OnePole; 2], fb: [f32; 2], tone: OnePole, hp: OnePole, env: Env, dc: DcBlock }
impl Spring {
    pub fn new(sr: f32) -> Self { Spring { lk: 1.0, d: [Delay::new((sr * 0.09) as usize), Delay::new((sr * 0.09) as usize)], disp: [[Ap1::default(); 20]; 2], lp: [OnePole::lp(3800.0, sr); 2], fb: [0.0; 2], tone: OnePole::lp(4000.0, sr), hp: OnePole::lp(120.0, sr), env: Env::new(0.003, 0.08, sr), dc: DcBlock::default() } }
}
impl Pedal for Spring {
    fn set_right(&mut self, _sr: f32) { self.lk = 1.19; }
    fn wide(&self) -> bool { true }
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        let len = [[0.026f32, 0.033], [0.034, 0.043], [0.044, 0.057]][(v[4] as usize).min(2)];
        let fbk = lerp(0.35, 0.9, v[3]);
        self.tone.set(lerp(1500.0, 8000.0, v[1]), c.sr);
        // dispersion: high frequencies arrive before lows; the allpass coefficient sets how steep the chirp is
        let a = lerp(0.5, 0.72, v[5]);
        let Spring { d, disp, lp, fb, tone, hp, env, dc, lk } = self;
        for s in io.iter_mut() {
            let x = *s;
            let drive = 0.6 + 3.0 * v[0];
            let e = env.run(x);
            let mut out = 0.0;
            for k in 0..2 {
                let mut y = knee(x * drive, 1.0) * 0.5 + fb[k];
                // boing: a loud hit flexes the spring, briefly detuning the dispersion
                let aa = if v[6] > 0.5 { a + 0.15 * (e * 3.0).min(1.0) } else { a };
                for st in disp[k].iter_mut() { y = st.run(y, aa); }
                d[k].push(flush(y));
                let w = d[k].cubic(len[k] * *lk * c.sr);
                fb[k] = flush(lp[k].lowpass(w) * fbk);
                out += w;
            }
            let wet = tone.lowpass(hp.highpass(dc.run(out))) * 0.7;
            *s = x * (1.0 - 0.3 * v[2]) + wet * v[2] * 1.6;
        }
    }
}
mk!(make_spring, Spring);

// ---------------------------------------------------------------- Plate Hall
static PLATE_CTLS: [Ctl; 7] = [
    knob("DECAY", 0.45, Unit::log(0.3, 14.0, " s")), knob("SIZE", 0.5, Unit::pct()), knob("DAMP", 0.5, Unit::log(1500.0, 14000.0, " Hz")), knob("PRE-DELAY", 0.1, Unit::lin(0.0, 200.0, " ms", 0)),
    knob("MIX", 0.3, Unit::pct()), sw("ROOM", &["PLATE", "ROOM", "HALL"], 0), hknob("MOD", 0.3, Unit::pct()),
];
pub struct Plate { f: Fdn, lo: OnePole }
impl Plate { pub fn new(sr: f32) -> Self { Plate { f: Fdn::new(sr), lo: OnePole::lp(80.0, sr) } } }
impl Pedal for Plate {
    fn set_right(&mut self, _sr: f32) { self.f.make_right(); }
    fn wide(&self) -> bool { true }
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        let (sc, diff, sz) = match v[5] as usize { 0 => (0.55, 0.78, 0.0), 1 => (0.8, 0.6, 0.0), _ => (1.5, 0.7, 0.0) };
        let _ = sz;
        self.f.set(&FdnP { size: sc * lerp(0.6, 1.5, v[1]), rt60: v[0], damp: v[2], moddepth: 8.0 * v[6], predelay: v[3] * 1e-3, freeze: false, diffusion: diff });
        for s in io.iter_mut() {
            let x = *s;
            let w = self.f.run(x);
            let w = w - self.lo.lowpass(w) * 0.8; // plates have little bottom end
            *s = x * (1.0 - 0.25 * v[2 * 0 + 4]) + w * v[4] * 1.8;
        }
        let _ = c;
    }
}
mk!(make_plate, Plate);

// ---------------------------------------------------------------- Shimmer Cloud
static SHIMMER_CTLS: [Ctl; 8] = [
    knob("DECAY", 0.55, Unit::log(0.5, 20.0, " s")), knob("SHIMMER", 0.45, Unit::pct()), knob("TONE", 0.55, Unit::log(1500.0, 14000.0, " Hz")), knob("MIX", 0.4, Unit::pct()),
    sw("INTERVAL", &["OCTAVE", "FIFTH", "OCT DOWN", "OCT+FIFTH"], 0), knob("SIZE", 0.6, Unit::pct()), hknob("PRE-DELAY", 0.1, Unit::lin(0.0, 150.0, " ms", 0)), hknob("MOD", 0.5, Unit::pct()),
];
pub struct Shimmer { det: f32, f: Fdn, sh: Shifter, sh2: Shifter, fb: f32, dc: DcBlock, hp: OnePole }
impl Shimmer { pub fn new(sr: f32) -> Self { Shimmer { det: 1.0, f: Fdn::new(sr), sh: Shifter::new((sr * 0.05) as usize), sh2: Shifter::new((sr * 0.05) as usize), fb: 0.0, dc: DcBlock::default(), hp: OnePole::lp(200.0, sr) } } }
impl Pedal for Shimmer {
    fn set_right(&mut self, _sr: f32) { self.f.make_right(); self.det = 1.0069; }
    fn wide(&self) -> bool { true }
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        let (r1, r2) = match v[4] as usize { 0 => (2.0, 0.0), 1 => (1.4983, 0.0), 2 => (0.5, 0.0), _ => (2.0, 1.4983 * 2.0) };
        let (r1, r2) = (r1 * self.det, r2 * self.det);
        self.f.set(&FdnP { size: lerp(0.8, 2.2, v[5]), rt60: v[0], damp: v[2], moddepth: 14.0 * v[7], predelay: v[6] * 1e-3, freeze: c.aux, diffusion: 0.72 });
        let amt = v[1] * 0.75;
        for s in io.iter_mut() {
            let x = *s;
            // The reverb's own output is shifted and fed back in: each pass climbs another interval.
            let mut sh = self.sh.run(self.fb, r1);
            if r2 > 0.0 { sh = 0.6 * sh + 0.4 * self.sh2.run(self.fb, r2); }
            let w = self.f.run(x + sh * amt);
            self.fb = flush(knee(self.dc.run(w), 1.2));
            let w = w - self.hp.lowpass(w) * 0.9;
            *s = x * (1.0 - 0.3 * v[3]) + w * v[3] * 1.8;
        }
    }
}
mk!(make_shimmer, Shimmer);

// ---------------------------------------------------------------- Slow Wash (ambient reverb with dream / rise / swell)
static WASH_CTLS: [Ctl; 8] = [
    knob("DECAY", 0.6, Unit::log(1.0, 30.0, " s")), knob("MIX", 0.45, Unit::pct()), knob("TONE", 0.5, Unit::pct()), knob("SIZE", 0.6, Unit::pct()),
    sw("MODE", &["DREAM", "RISE", "SWELL"], 0), knob("BLOOM", 0.5, Unit::lin(0.2, 4.0, " s", 1)), hknob("SMEAR", 0.6, Unit::pct()), dip("DUCK", false),
];
pub struct Wash { f: Fdn, env: Env, swell: f32, quiet: f32, tone: Biquad, hs: Biquad, duck: Env, dc: DcBlock }
impl Wash { pub fn new(sr: f32) -> Self { Wash { f: Fdn::new(sr), env: Env::new(0.004, 0.25, sr), swell: 1.0, quiet: 1.0, tone: Biquad::lowpass(6000.0, 0.7, sr), hs: Biquad::highshelf(4000.0, 0.0, sr), duck: Env::new(0.01, 0.4, sr), dc: DcBlock::default() } } }
impl Pedal for Wash {
    fn set_right(&mut self, _sr: f32) { self.f.make_right(); }
    fn wide(&self) -> bool { true }
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        let mode = v[4] as usize;
        self.f.set(&FdnP { size: lerp(0.9, 2.3, v[3]), rt60: v[0], damp: lerp(2500.0, 12000.0, v[2]), moddepth: 6.0 + 30.0 * v[6] * if mode == 0 { 1.0 } else { 0.5 }, predelay: 0.01, freeze: c.aux, diffusion: 0.5 + 0.28 * v[6] });
        self.hs.retune(Biquad::highshelf(4000.0, (v[2] - 0.5) * -10.0, c.sr));
        let rise = 1.0 / (v[5].max(0.1) * c.sr);
        let Wash { f, env, swell, quiet, tone, hs, duck, dc } = self;
        let _ = tone;
        for s in io.iter_mut() {
            let x = *s;
            let e = env.run(x);
            // Rise and Swell: each new note restarts a ramp that opens the reverb input slowly (Rise also lets the tail grow).
            if e > 0.02 && *quiet > 0.5 { *swell = 0.0; *quiet = 0.0; }
            if e < 0.004 { *quiet = 1.0; }
            *swell = (*swell + rise * if mode == 1 { 1.6 } else { 1.0 }).min(1.0);
            let gin = match mode { 0 => 1.0, 1 => *swell * *swell, _ => *swell };
            let w = f.run(x * gin);
            let w = dc.run(hs.run(w));
            let d = duck.run(x);
            let wet = if v[7] > 0.5 { w * (1.0 - (d * 6.0).min(0.85)) } else { w };
            *s = x * (1.0 - 0.2 * v[1]) + wet * v[1] * 2.0;
        }
    }
}
mk!(make_wash, Wash);

// ---------------------------------------------------------------- Dual Space (delay and reverb in series, parallel or reversed)
static DUAL_CTLS: [Ctl; 10] = [
    knob("MIX", 0.4, Unit::pct()), knob("TIME", 0.35, Unit::lin(20.0, 1500.0, " ms", 0)), knob("REVERB", 0.4, Unit::pct()), knob("REPEATS", 0.4, Unit::pct()),
    sw("ORDER", &["DLY>REV", "REV>DLY", "PARALLEL"], 0), hknob("DAMP", 0.5, Unit::log(1500.0, 12000.0, " Hz")), dip("REVERB ONLY", false), hsw("SYNC", &["FREE", "1/4", "DOT 1/8", "1/8"], 0), hknob("R TIME", 0.4, Unit::lin(0.25, 1.5, "x", 2)), dip("PING-PONG", false),
];
pub struct Dual { sd: super::delay::Side, f: Fdn, d: Delay, ds: Sm, lp: OnePole, fb: f32, dc: DcBlock }
impl Dual { pub fn new(sr: f32) -> Self { Dual { sd: super::delay::Side::new(), f: Fdn::new(sr), d: Delay::new((sr * 1.6) as usize), ds: Sm::new(0.3, 0.08, sr), lp: OnePole::lp(5000.0, sr), fb: 0.0, dc: DcBlock::default() } } }
impl Pedal for Dual {
    fn set_right(&mut self, sr: f32) { self.f.make_right(); self.sd.make_right(sr); }
    fn wide(&self) -> bool { true }
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        let t = if c.tapped && v[7] > 0.0 { 60.0 / c.bpm.max(20.0) * [1.0f32, 0.75, 0.5][(v[7] as usize - 1).min(2)] } else { v[1] * 1e-3 };
        let t = t * self.sd.k(c, v[8], v[9]);
        let tc = t.clamp(0.02, 1.5);
        let rev_only = v[6] > 0.5;
        let rt = if rev_only { lerp(0.5, 12.0, v[3]) } else { lerp(0.8, 5.0, v[2]) };
        self.f.set(&FdnP { size: 1.2, rt60: rt, damp: v[5], moddepth: 5.0, predelay: 0.008, freeze: false, diffusion: 0.7 });
        self.lp.set(v[5], c.sr);
        // Repeats at maximum hold the echo indefinitely; the darkening filter and soft clip keep it from running away.
        let fbk = if v[3] > 0.97 { 1.0 } else { v[3] * 0.95 };
        let order = v[4] as usize;
        let rv = lerp(0.0, 1.0, v[2]);
        let Dual { f, d, ds, lp, fb, dc, sd } = self;
        for s in io.iter_mut() {
            let x = *s;
            let dt = ds.next(t.clamp(0.02, 1.5)) * c.sr;
            let (dly_in, _) = (sd.feed(x, tc, c, v[9]), 0.0);
            let echo = |d: &mut Delay, fb: &mut f32, lp: &mut OnePole, dc: &mut DcBlock, inp: f32| -> f32 {
                let w = d.cubic(dt);
                d.push(flush(inp + *fb));
                *fb = flush(knee(lp.lowpass(dc.run(w)) * fbk, 1.1));
                w
            };
            let out = if rev_only { f.run(x) * rv * 2.2 } else { match order {
                0 => { let e = echo(d, fb, lp, dc, dly_in); let r = f.run(x + e * 0.9); (e + r * rv * 2.0) * 1.0 }
                1 => { let r = f.run(x) * rv * 2.0; let e = echo(d, fb, lp, dc, x + r); e + r }
                _ => { let e = echo(d, fb, lp, dc, dly_in); let r = f.run(x); e + r * rv * 2.0 }
            } };
            *s = x * (1.0 - 0.3 * v[0]) + out * v[0] * 1.2;
        }
    }
}
mk!(make_dual, Dual);

pub static DEFS: [PedalDef; 5] = [
    PedalDef { id: "spring_tank", name: "Spring Tank", cat: Cat::Reverb, ctls: &SPRING_CTLS, trails: true, aux: None, ramp_face: false,
        look: look(0x1E1E20, 0xC9B27A, 0x0C0C0D, 0xE9D9A8, 0xE9DCB4, 0xFF7A1A, Case::Rack), make: make_spring,
        blurb: "Two springs modelled as dispersive delay loops: the chirp and the drip, with a boing on hard hits." },
    PedalDef { id: "plate_hall", name: "Plate Hall", cat: Cat::Reverb, ctls: &PLATE_CTLS, trails: true, aux: None, ramp_face: false,
        look: look(0xB9C4CC, 0x20292F, 0x1B2227, 0xF3F7FA, 0x151B1F, 0x2C7BE5, Case::Tall), make: make_plate,
        blurb: "Eight-line feedback network with input diffusion: plate, room and hall sizes, damping, pre-delay and modulation." },
    PedalDef { id: "shimmer_cloud", name: "Shimmer Cloud", cat: Cat::Reverb, ctls: &SHIMMER_CTLS, trails: true, aux: Some("FREEZE"), ramp_face: false,
        look: look(0x6A4FB0, 0xF1E9FF, 0x1C1238, 0xF7F2FF, 0xFAF6FF, 0xB8F2FF, Case::Boutique), make: make_shimmer,
        blurb: "Reverb that regenerates through a pitch shifter: octave, fifth, octave down or octave plus fifth, with freeze." },
    PedalDef { id: "slow_wash", name: "Slow Wash", cat: Cat::Reverb, ctls: &WASH_CTLS, trails: true, aux: Some("INFINITE"), ramp_face: false,
        look: look(0x264A5E, 0xCFE3EE, 0x0B1A23, 0xE6F3FA, 0xEAF6FC, 0xFFB46A, Case::Wide), make: make_wash,
        blurb: "Long ambient reverb: dream, rise and swell modes that bloom after every note, with infinite hold and ducking." },
    PedalDef { id: "dual_space", name: "Dual Space", cat: Cat::Reverb, ctls: &DUAL_CTLS, trails: true, aux: None, ramp_face: false,
        look: look(0xD9684E, 0x2A0F08, 0x20100B, 0xFFE6D8, 0x1F0C06, 0xFFFFFF, Case::Compact), make: make_dual,
        blurb: "Delay and reverb in one box: either order or side by side, repeats that can hold forever without running away." },
];
