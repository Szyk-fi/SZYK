//! The block library (milestone M2): small models of real circuits. Each block owns a short list of `Part`s (drawn from
//! the unit's SERIAL, worn by AGE, moved by TEMP) and turns them into coefficients at control rate (`update`); the
//! audio loop (`process`) only uses those numbers. Errors enter as part values and leave as their physical consequence;
//! there is no "detune" knob inside a block.
//!
//! Signals are volts: audio is +-5 V peak, pitch is 1 V per octave (0 V = C4), gates and envelopes are 0 to 10 V.
//! Nothing here allocates after construction (blocks are built, cloned per voice and boxed off the audio thread).
use super::model::expconv::{ExpConv, Rises};
use super::model::part::vt;
use super::model::{Env, Grade, Part, PartKind, Wear};

pub const CHUNK: usize = 32;
pub const MAXI: usize = 4;
pub const MAXO: usize = 3;
pub const MAXK: usize = 6;
pub type Buf = [f32; CHUNK];

/// The pair's self-heating at steady state (the oscillators are calibrated warm, see M1).
pub const RISE_CAL_K: f32 = 6.0;
const C4_HZ: f32 = 261.625_56;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Keys,
    CoreSaw,
    Sine,
    Ladder4,
    VcaOta,
    VcaLin,
    Adsr,
    MixOpamp,
    Out,
}
pub const KINDS: [Kind; 9] = [Kind::Keys, Kind::CoreSaw, Kind::Sine, Kind::Ladder4, Kind::VcaOta, Kind::VcaLin, Kind::Adsr, Kind::MixOpamp, Kind::Out];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Class {
    Audio,
    Cv,
    Gate,
}
/// What an unpatched input is connected to by default (drawn as a dotted cable): the first KEYS block.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Normal {
    None,
    Pitch,
    Gate,
}
pub struct Jack {
    pub name: &'static str,
    pub class: Class,
    /// volts when nothing is patched; NaN means "a copy of input 0" (the right channel of OUT)
    pub def: f32,
    pub normal: Normal,
}
const fn jk(name: &'static str, class: Class, def: f32, normal: Normal) -> Jack {
    Jack { name, class, def, normal }
}
pub struct Spec {
    pub kind: Kind,
    pub name: &'static str,
    pub ins: &'static [Jack],
    pub outs: &'static [Jack],
    /// knob labels and defaults (0..1)
    pub knobs: &'static [(&'static str, f32)],
    pub parts: &'static [&'static str],
    /// cost in platform units (one plain oscillator voice-sample = 1)
    pub cost: f32,
    /// one instance for the whole patch (LFO, OUT) instead of one per voice
    pub global: bool,
    /// unit of the parts-list contribution
    pub err_unit: &'static str,
}

static KEYS: Spec = Spec {
    kind: Kind::Keys,
    name: "KEYS",
    ins: &[],
    outs: &[jk("PITCH", Class::Cv, 0.0, Normal::None), jk("GATE", Class::Gate, 0.0, Normal::None), jk("VEL", Class::Cv, 0.0, Normal::None)],
    knobs: &[],
    parts: &[],
    cost: 0.1,
    global: false,
    err_unit: "",
};
static CORE_SAW: Spec = Spec {
    kind: Kind::CoreSaw,
    name: "CORE SAW",
    ins: &[jk("PITCH", Class::Cv, 0.0, Normal::Pitch), jk("FM", Class::Cv, 0.0, Normal::None)],
    outs: &[jk("SAW", Class::Audio, 0.0, Normal::None), jk("TRI", Class::Audio, 0.0, Normal::None)],
    knobs: &[("Coarse", 0.5), ("Fine", 0.5), ("FM", 0.0)],
    parts: &["Q1", "Q2", "TEMPCO R", "SCALE R", "TIMING C", "COMPARATOR"],
    cost: 2.5,
    global: false,
    err_unit: "CENTS",
};
static SINE: Spec = Spec {
    kind: Kind::Sine,
    name: "SINE",
    ins: &[jk("PITCH", Class::Cv, 0.0, Normal::Pitch), jk("FM", Class::Cv, 0.0, Normal::None)],
    outs: &[jk("SINE", Class::Audio, 0.0, Normal::None)],
    knobs: &[("Coarse", 0.5), ("Fine", 0.5), ("FM", 0.0)],
    parts: &["Q1", "Q2", "TEMPCO R", "SCALE R", "TIMING C", "COMPARATOR", "D1", "D2"],
    cost: 2.0,
    global: false,
    err_unit: "CENTS",
};
static LADDER4: Spec = Spec {
    kind: Kind::Ladder4,
    name: "LADDER-4",
    ins: &[jk("IN", Class::Audio, 0.0, Normal::None), jk("CUTOFF", Class::Cv, 0.0, Normal::None)],
    outs: &[jk("LP", Class::Audio, 0.0, Normal::None)],
    knobs: &[("Cutoff", 0.6), ("Res", 0.0), ("CV", 0.5)],
    parts: &["C1", "C2", "C3", "C4", "Q BIAS", "R FEEDBACK"],
    cost: 4.0,
    global: false,
    err_unit: "CENTS",
};
static VCA_OTA: Spec = Spec {
    kind: Kind::VcaOta,
    name: "VCA-OTA",
    ins: &[jk("IN", Class::Audio, 0.0, Normal::None), jk("CV", Class::Cv, 10.0, Normal::None)],
    outs: &[jk("OUT", Class::Audio, 0.0, Normal::None)],
    knobs: &[("Gain", 1.0)],
    parts: &["OTA", "R CV"],
    cost: 0.5,
    global: false,
    err_unit: "BLEED PPM",
};
static VCA_LIN: Spec = Spec {
    kind: Kind::VcaLin,
    name: "VCA-LIN",
    ins: &[jk("IN", Class::Audio, 0.0, Normal::None), jk("CV", Class::Cv, 10.0, Normal::None)],
    outs: &[jk("OUT", Class::Audio, 0.0, Normal::None)],
    knobs: &[("Gain", 1.0)],
    parts: &["OP-AMP", "R GAIN"],
    cost: 0.4,
    global: false,
    err_unit: "GAIN PCT",
};
static ADSR: Spec = Spec {
    kind: Kind::Adsr,
    name: "ADSR",
    ins: &[jk("GATE", Class::Gate, 0.0, Normal::Gate)],
    outs: &[jk("ENV", Class::Cv, 0.0, Normal::None)],
    knobs: &[("Attack", 0.1), ("Decay", 0.4), ("Sustain", 0.7), ("Release", 0.35)],
    parts: &["TIMING C", "POT A", "POT D", "POT R"],
    cost: 0.3,
    global: false,
    err_unit: "TOP SHORT PCT",
};
static MIX_OPAMP: Spec = Spec {
    kind: Kind::MixOpamp,
    name: "MIX-OPAMP",
    ins: &[jk("A", Class::Audio, 0.0, Normal::None), jk("B", Class::Audio, 0.0, Normal::None), jk("C", Class::Audio, 0.0, Normal::None), jk("D", Class::Audio, 0.0, Normal::None)],
    outs: &[jk("OUT", Class::Audio, 0.0, Normal::None)],
    knobs: &[("A", 0.75), ("B", 0.75), ("C", 0.0), ("D", 0.0)],
    parts: &["R FEEDBACK", "POT A", "POT B", "POT C", "POT D", "OP-AMP"],
    cost: 0.5,
    global: false,
    err_unit: "GAIN PCT",
};
static OUT: Spec = Spec {
    kind: Kind::Out,
    name: "OUT",
    ins: &[jk("L", Class::Audio, 0.0, Normal::None), jk("R", Class::Audio, f32::NAN, Normal::None)],
    outs: &[],
    knobs: &[],
    parts: &["OP-AMP"],
    cost: 0.2,
    global: true,
    err_unit: "",
};

pub fn spec(k: Kind) -> &'static Spec {
    match k {
        Kind::Keys => &KEYS,
        Kind::CoreSaw => &CORE_SAW,
        Kind::Sine => &SINE,
        Kind::Ladder4 => &LADDER4,
        Kind::VcaOta => &VCA_OTA,
        Kind::VcaLin => &VCA_LIN,
        Kind::Adsr => &ADSR,
        Kind::MixOpamp => &MIX_OPAMP,
        Kind::Out => &OUT,
    }
}

/// What a voice tells its KEYS block.
#[derive(Clone, Copy, Default, Debug)]
pub struct Vc {
    pub semis: f32,
    pub gate: bool,
    pub vel: f32,
}
/// The supply as the blocks see it.
#[derive(Clone, Copy, Debug)]
pub struct Rail {
    /// rail voltage over nominal (1.0 when unloaded and new); amplitudes and bias currents follow it
    pub ratio: f32,
}
impl Rail {
    pub const NOMINAL: Rail = Rail { ratio: 1.0 };
}
pub struct Upd<'a> {
    pub env: &'a Env,
    pub th: &'a Rises,
    pub rail: Rail,
    pub sr: f32,
}
pub struct Ctx {
    pub sr: f32,
    pub rail: f32,
    pub vc: Vc,
}

pub trait BlockImpl: Send {
    fn boxed(&self) -> Box<dyn BlockImpl>;
    fn part_count(&self) -> usize {
        0
    }
    fn part(&self, _i: usize) -> Part {
        unreachable!()
    }
    fn part_mut(&mut self, _i: usize) -> &mut Part {
        unreachable!()
    }
    /// Control rate: parts to coefficients. `knob` are the 0..1 positions.
    fn update(&mut self, _u: &Upd, _knob: &[f32; MAXK]) {}
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx);
    /// The block's total error in `Spec::err_unit` now, a pure function of its parts (the parts list is built from it).
    fn metric(&self, _u: &Upd, _knob: &[f32; MAXK]) -> f32 {
        0.0
    }
    fn level(&self) -> f32 {
        0.0
    }
    fn reset(&mut self) {}
    /// SERVICE: cancel the offset part of the error (not the scale, tempco or noise).
    fn trim(&mut self, _u: &Upd, _knob: &[f32; MAXK]) {}
    /// A new unit: draw every part again for this serial.
    fn reseed(&mut self, _serial: u32) {}
    /// Pitch error in cents now, for oscillators.
    fn pitch_error_cents(&self) -> Option<f32> {
        None
    }
}

/// Which part made the error: for each part, the amount of `metric` that goes away if only that part is new and perfect.
pub fn contributions(b: &dyn BlockImpl, u: &Upd, knob: &[f32; MAXK]) -> Vec<f32> {
    let total = b.metric(u, knob);
    (0..b.part_count())
        .map(|i| {
            let mut c = b.boxed();
            let ideal = c.part(i).ideal();
            *c.part_mut(i) = ideal;
            total - c.metric(u, knob)
        })
        .collect()
}

/// Builds block `kind` for unit `serial`; `path` makes the draws of voice k's copy differ from voice j's.
pub fn make(kind: Kind, serial: u32, path: u32) -> Box<dyn BlockImpl> {
    match kind {
        Kind::Keys => Box::new(Keys),
        Kind::CoreSaw => Box::new(Osc::new(false, serial, path)),
        Kind::Sine => Box::new(Osc::new(true, serial, path)),
        Kind::Ladder4 => Box::new(Ladder::new(serial, path)),
        Kind::VcaOta => Box::new(VcaOta::new(serial, path)),
        Kind::VcaLin => Box::new(VcaLin::new(serial, path)),
        Kind::Adsr => Box::new(Adsr::new(serial, path)),
        Kind::MixOpamp => Box::new(MixOpamp::new(serial, path)),
        Kind::Out => Box::new(OutStage::new(serial, path)),
    }
}

fn pt(kind: PartKind, g: Grade, nominal: f32, serial: u32, path: u32, k: u32) -> Part {
    Part::new(kind, g, nominal, serial, path ^ (0x9E37_0000u32.wrapping_add(k.wrapping_mul(0x101))))
}
fn exp_map(n: f32, lo: f32, hi: f32) -> f32 {
    lo * (hi / lo).powf(n.clamp(0.0, 1.0))
}

// ---- KEYS ----
#[derive(Clone)]
pub struct Keys;
impl BlockImpl for Keys {
    fn boxed(&self) -> Box<dyn BlockImpl> {
        Box::new(self.clone())
    }
    fn process(&mut self, _i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        o[0][..n].fill((c.vc.semis - 60.0) / 12.0);
        o[1][..n].fill(if c.vc.gate { 10.0 } else { 0.0 });
        o[2][..n].fill(c.vc.vel * 10.0);
    }
}

// ---- oscillators: an integrator core whose pitch comes from a real exponential converter ----
#[derive(Clone)]
pub struct Osc {
    sine: bool,
    path: u32,
    conv: ExpConv,
    cap: Part,
    cmp: Part,
    d: [Part; 2],
    phase: f32,
    inc: f32,
    // control-rate results
    scale: f32,
    off: f32,
    cap_oct: f32,
    tpd: f32,
    asym: f32,
    err: f32,
    knob_fm: f32,
    knob_tune: f32,
}
struct OscCo {
    scale: f32,
    off: f32,
    cap_oct: f32,
    tpd: f32,
    asym: f32,
}
impl Osc {
    pub fn new(sine: bool, serial: u32, path: u32) -> Osc {
        let g = Grade::Premium;
        Osc {
            sine,
            path,
            conv: ExpConv::new_at(serial, path, g, true, 25.0 + RISE_CAL_K),
            cap: pt(PartKind::CapFilm, g, 10e-9, serial, path, 5),
            cmp: pt(PartKind::OpAmp, g, 4e6, serial, path, 6),
            d: [pt(PartKind::Diode, g, 0.6, serial, path, 7), pt(PartKind::Diode, g, 0.6, serial, path, 8)],
            phase: 0.0,
            inc: 0.0,
            scale: 1.0,
            off: 0.0,
            cap_oct: 0.0,
            tpd: 0.0,
            asym: 0.0,
            err: 0.0,
            knob_fm: 0.0,
            knob_tune: 0.0,
        }
    }
    fn derive(&self, u: &Upd) -> OscCo {
        let a0 = self.conv.octaves(0.0, u.env, u.th);
        let scale = self.conv.octaves(1.0, u.env, u.th) - a0;
        // the timing capacitor is calibrated warm at build; only its drift and wear move the pitch (f ~ 1/C)
        let mut r = self.cap;
        r.wear = Wear::Local(0.0);
        let cref = r.state(&Env { t_amb: 25.0, age: 0.0, ..*u.env }, RISE_CAL_K, 0.0).value;
        let cap_oct = -(self.cap.state(u.env, u.th.res, 0.0).value / cref).log2();
        let tpd = 0.1 / self.cmp.state(u.env, 0.0, 0.0).value.max(1.0);
        let asym = (self.d[0].state(u.env, 0.0, 0.0).value - self.d[1].state(u.env, 0.0, 0.0).value) / 0.6;
        OscCo { scale, off: a0, cap_oct, tpd, asym }
    }
    fn tune(knob: &[f32; MAXK]) -> f32 {
        ((knob[0] - 0.5) * 48.0 + (knob[1] - 0.5) * 2.0) / 12.0
    }
    /// Octaves and the Hz after comparator delay for a total control voltage.
    fn hz(co: &OscCo, cv: f32) -> (f32, f32) {
        let oct = co.off + co.scale * cv + co.cap_oct;
        let hz = C4_HZ * oct.exp2();
        (oct, hz / (1.0 + hz * co.tpd))
    }
}
#[inline]
fn blep(t: f32, dt: f32) -> f32 {
    if t < dt {
        let x = t / dt;
        x + x - x * x - 1.0
    } else if t > 1.0 - dt {
        let x = (t - 1.0) / dt;
        x * x + x + x + 1.0
    } else {
        0.0
    }
}
impl BlockImpl for Osc {
    fn boxed(&self) -> Box<dyn BlockImpl> {
        Box::new(self.clone())
    }
    fn part_count(&self) -> usize {
        if self.sine {
            8
        } else {
            6
        }
    }
    fn part(&self, i: usize) -> Part {
        match i {
            0 | 1 => self.conv.q[i],
            2 => self.conv.rtc,
            3 => self.conv.rs,
            4 => self.cap,
            5 => self.cmp,
            _ => self.d[i - 6],
        }
    }
    fn part_mut(&mut self, i: usize) -> &mut Part {
        match i {
            0 | 1 => &mut self.conv.q[i],
            2 => &mut self.conv.rtc,
            3 => &mut self.conv.rs,
            4 => &mut self.cap,
            5 => &mut self.cmp,
            _ => &mut self.d[i - 6],
        }
    }
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        self.knob_fm = k[2] * 2.0;
        self.knob_tune = Osc::tune(k);
        let co = self.derive(u);
        self.scale = co.scale;
        self.off = co.off;
        self.cap_oct = co.cap_oct;
        self.tpd = co.tpd;
        self.asym = co.asym;
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        let co = OscCo { scale: self.scale, off: self.off, cap_oct: self.cap_oct, tpd: self.tpd, asym: self.asym };
        // the control voltage is read at the end of the chunk and the pitch glides to it across the chunk
        let cv = i[0][n - 1] + i[1][n - 1] * self.fm_amt() + self.tune_now();
        let (oct, hz) = Osc::hz(&co, cv);
        self.err = 1200.0 * (oct - cv) - 1200.0 * (1.0 + hz * co.tpd).log2();
        let target = (hz / c.sr).clamp(0.0, 0.45);
        let start = if self.inc == 0.0 { target } else { self.inc };
        let amp = 5.0 * c.rail;
        for k in 0..n {
            let inc = start + (target - start) * (k + 1) as f32 / n as f32;
            self.phase += inc;
            if self.phase >= 1.0 {
                self.phase -= 1.0;
            }
            let p = self.phase;
            if self.sine {
                let s = (std::f32::consts::TAU * p).sin();
                o[0][k] = (s + 0.5 * self.asym * (s * s - 0.5)) * amp;
            } else {
                o[0][k] = (2.0 * p - 1.0 - blep(p, inc)) * amp;
                o[1][k] = (4.0 * (p - 0.5).abs() - 1.0) * amp;
            }
        }
        self.inc = target;
    }
    fn metric(&self, u: &Upd, knob: &[f32; MAXK]) -> f32 {
        let co = self.derive(u);
        let cv = 2.0 + Osc::tune(knob);
        let (oct, hz) = Osc::hz(&co, cv);
        1200.0 * (oct - cv) - 1200.0 * (1.0 + hz * co.tpd).log2()
    }
    fn trim(&mut self, u: &Upd, _k: &[f32; MAXK]) {
        self.conv.trim(u.env, u.th);
    }
    fn reseed(&mut self, serial: u32) {
        *self = Osc::new(self.sine, serial, self.path);
    }
    fn reset(&mut self) {
        self.phase = 0.0;
        self.inc = 0.0;
    }
    fn pitch_error_cents(&self) -> Option<f32> {
        Some(self.err)
    }
}
impl Osc {
    // the knobs are read in `update_knobs`; kept in the struct so `process` needs only the buffers
    fn fm_amt(&self) -> f32 {
        self.knob_fm
    }
    fn tune_now(&self) -> f32 {
        self.knob_tune
    }
}

// ---- LADDER-4: four transistor stages, a tanh each, resonance by feedback ----
const VS: f32 = 2.5;
/// Resonance gain at the end of the knob. The loop self-oscillates at 4 (four equal stages), so the last tenth of the
/// knob is past the edge, as on the real filter.
const K_MAX: f32 = 4.2;
#[derive(Clone)]
pub struct Ladder {
    c: [Part; 4],
    q: Part,
    rfb: Part,
    s: [f32; 4],
    fc_base: f32,
    ratio: [f32; 4],
    kmax: f32,
    res: f32,
    cv_amt: f32,
}
impl Ladder {
    pub fn new(serial: u32, path: u32) -> Ladder {
        let g = Grade::Standard;
        Ladder {
            c: std::array::from_fn(|i| pt(PartKind::CapFilm, g, 1e-9, serial, path, 10 + i as u32)),
            q: pt(PartKind::Bjt, g, 1e-14, serial, path, 14),
            rfb: pt(PartKind::ResistorMetal, g, 10e3, serial, path, 15),
            s: [0.0; 4],
            fc_base: 1000.0,
            ratio: [1.0; 4],
            kmax: K_MAX,
            res: 0.0,
            cv_amt: 1.0,
        }
    }
    /// (cutoff in Hz before the cutoff CV, per-stage frequency ratios, resonance gain at full knob)
    fn derive(&self, u: &Upd, knob: &[f32; MAXK]) -> (f32, [f32; 4], f32) {
        let ratio: [f32; 4] = std::array::from_fn(|i| 1e-9 / self.c[i].state(u.env, u.th.res, 0.0).value);
        let t = u.env.t_amb + u.th.q1;
        // the stage current is set against Vt, so the cutoff follows 1/T; a Vbe offset in the bias source is an offset in octaves
        let bias_oct = self.q.state(u.env, u.th.q1, 0.0).aux[0] / (vt(t) * std::f32::consts::LN_2);
        let fc = exp_map(knob[0], 20.0, 18_000.0) * (vt(25.0 + RISE_CAL_K) / vt(t)) * bias_oct.exp2();
        (fc, ratio, K_MAX * self.rfb.state(u.env, u.th.res, 0.0).value / 10e3)
    }
}
impl BlockImpl for Ladder {
    fn boxed(&self) -> Box<dyn BlockImpl> {
        Box::new(self.clone())
    }
    fn part_count(&self) -> usize {
        6
    }
    fn part(&self, i: usize) -> Part {
        match i {
            0..=3 => self.c[i],
            4 => self.q,
            _ => self.rfb,
        }
    }
    fn part_mut(&mut self, i: usize) -> &mut Part {
        match i {
            0..=3 => &mut self.c[i],
            4 => &mut self.q,
            _ => &mut self.rfb,
        }
    }
    fn update(&mut self, u: &Upd, knob: &[f32; MAXK]) {
        (self.fc_base, self.ratio, self.kmax) = self.derive(u, knob);
        self.res = knob[1];
        self.cv_amt = knob[2] * 2.0;
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        let fc = self.fc_base * (i[1][n - 1] * self.cv_amt).exp2();
        let gg: [f32; 4] = std::array::from_fn(|st| {
            let g = (std::f32::consts::PI * (fc * self.ratio[st]).min(0.45 * c.sr) / c.sr).tan();
            g / (1.0 + g)
        });
        let k = self.res * self.kmax;
        for s in 0..n {
            let x = i[0][s] / VS;
            // zero-delay feedback: solve the four linear stages for the stage-1 input, then apply the tanh stage by stage
            let (mut a, mut b) = (1.0f32, 0.0f32);
            for st in 0..4 {
                a *= gg[st];
                b = gg[st] * b + (1.0 - gg[st]) * self.s[st];
            }
            let mut xi = (x - k * b) / (1.0 + k * a);
            for st in 0..4 {
                let v = gg[st] * (xi.tanh() - self.s[st]);
                let y = v + self.s[st];
                self.s[st] = y + v;
                if self.s[st].abs() < 1e-20 {
                    self.s[st] = 0.0;
                }
                xi = y;
            }
            o[0][s] = xi * VS;
        }
    }
    fn metric(&self, u: &Upd, knob: &[f32; MAXK]) -> f32 {
        let (fc, ratio, _) = self.derive(u, knob);
        let ideal = exp_map(knob[0], 20.0, 18_000.0);
        1200.0 * (fc / ideal).log2() + 1200.0 * ratio.iter().map(|r| r.log2()).sum::<f32>() / 4.0
    }
    fn reset(&mut self) {
        self.s = [0.0; 4];
    }
}

// ---- VCA-OTA: gm * tanh(v / 2Vt) with a wide linearised input, a bleed from the balance error, a CV feedthrough ----
const OTA_LIN_V: f32 = 20.0;
#[derive(Clone)]
pub struct VcaOta {
    ota: Part,
    rcv: Part,
    vlin: f32,
    gain_err: f32,
    bleed: f32,
    feed: f32,
    gain: f32,
    trimmed: bool,
    cv_prev: f32,
}
impl VcaOta {
    pub fn new(serial: u32, path: u32) -> VcaOta {
        let g = Grade::Standard;
        VcaOta {
            ota: pt(PartKind::Ota, Grade::Premium, 1.0, serial, path, 20),
            rcv: pt(PartKind::ResistorMetal, g, 100e3, serial, path, 21),
            vlin: OTA_LIN_V,
            gain_err: 1.0,
            bleed: 1e-4,
            feed: 1e-3,
            gain: 1.0,
            trimmed: false,
            cv_prev: 0.0,
        }
    }
    /// (linear range V, gain error, audio bleed at zero CV, CV feedthrough)
    fn derive(&self, u: &Upd) -> (f32, f32, f32, f32) {
        let o = self.ota.state(u.env, u.th.q1, 0.0);
        let r = self.rcv.state(u.env, u.th.res, 0.0);
        // 100 dB of balance when new; the offset (voltage across the unbalanced pair) leaks the input through
        let off = if self.trimmed { 0.0 } else { o.aux[0].abs() };
        (OTA_LIN_V * o.value, 100e3 / r.value, 1e-4 + 0.6 * off, 1e-3 * (1.0 + 400.0 * o.aux[1]))
    }
}
impl BlockImpl for VcaOta {
    fn boxed(&self) -> Box<dyn BlockImpl> {
        Box::new(self.clone())
    }
    fn part_count(&self) -> usize {
        2
    }
    fn part(&self, i: usize) -> Part {
        [self.ota, self.rcv][i]
    }
    fn part_mut(&mut self, i: usize) -> &mut Part {
        if i == 0 {
            &mut self.ota
        } else {
            &mut self.rcv
        }
    }
    fn update(&mut self, u: &Upd, knob: &[f32; MAXK]) {
        (self.vlin, self.gain_err, self.bleed, self.feed) = self.derive(u);
        self.gain = knob[0];
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        for s in 0..n {
            let cv = i[1][s];
            let g = (cv / 10.0).clamp(0.0, 1.2) * self.gain * self.gain_err * c.rail * c.rail;
            let x = i[0][s];
            o[0][s] = g * self.vlin * (x / self.vlin).tanh() + self.bleed * x + self.feed * (cv - self.cv_prev);
            self.cv_prev = cv;
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        let (_, ge, bleed, _) = self.derive(u);
        1e6 * bleed + 1e4 * (ge - 1.0).abs()
    }
    fn trim(&mut self, _u: &Upd, _k: &[f32; MAXK]) {
        self.trimmed = true;
    }
}

// ---- VCA-LIN: a linear multiplier; its errors are gain (resistor ratio) and DC offset ----
#[derive(Clone)]
pub struct VcaLin {
    op: Part,
    rg: Part,
    gain_err: f32,
    off: f32,
    gain: f32,
}
impl VcaLin {
    pub fn new(serial: u32, path: u32) -> VcaLin {
        let g = Grade::Standard;
        VcaLin { op: pt(PartKind::OpAmp, g, 4e6, serial, path, 30), rg: pt(PartKind::ResistorMetal, g, 10e3, serial, path, 31), gain_err: 1.0, off: 0.0, gain: 1.0 }
    }
    fn derive(&self, u: &Upd) -> (f32, f32) {
        (10e3 / self.rg.state(u.env, u.th.res, 0.0).value, self.op.state(u.env, u.th.q1, 0.0).aux[0])
    }
}
impl BlockImpl for VcaLin {
    fn boxed(&self) -> Box<dyn BlockImpl> {
        Box::new(self.clone())
    }
    fn part_count(&self) -> usize {
        2
    }
    fn part(&self, i: usize) -> Part {
        [self.op, self.rg][i]
    }
    fn part_mut(&mut self, i: usize) -> &mut Part {
        if i == 0 {
            &mut self.op
        } else {
            &mut self.rg
        }
    }
    fn update(&mut self, u: &Upd, knob: &[f32; MAXK]) {
        (self.gain_err, self.off) = self.derive(u);
        self.gain = knob[0];
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        for s in 0..n {
            o[0][s] = i[0][s] * (i[1][s] / 10.0).clamp(0.0, 1.2) * self.gain * self.gain_err * c.rail + self.off;
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        let (ge, off) = self.derive(u);
        100.0 * (ge - 1.0).abs() + 1000.0 * off.abs()
    }
}

// ---- ADSR: a real RC charge toward a rail above the gate, with a leaky timing capacitor ----
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Stage {
    Idle,
    Attack,
    Decay,
    Release,
}
const ENV_TOP_V: f32 = 10.0;
const ENV_RAIL_V: f32 = 12.0;
#[derive(Clone)]
pub struct Adsr {
    cap: Part,
    pot: [Part; 3],
    stage: Stage,
    lvl: f32,
    gate_prev: bool,
    // coefficients
    t_scale: [f32; 3],
    leak_s: f32,
    rail: f32,
    time_knob: [f32; 3],
    sustain: f32,
}
const T_MIN: f32 = 0.001;
const T_MAX: f32 = 10.0;
impl Adsr {
    pub fn new(serial: u32, path: u32) -> Adsr {
        let g = Grade::Standard;
        Adsr {
            cap: pt(PartKind::CapElectro, g, 10e-6, serial, path, 40),
            pot: std::array::from_fn(|i| pt(PartKind::Pot, g, 1e6, serial, path, 41 + i as u32)),
            stage: Stage::Idle,
            lvl: 0.0,
            gate_prev: false,
            t_scale: [1.0; 3],
            leak_s: 0.0,
            rail: 1.0,
            time_knob: [0.1, 0.4, 0.35],
            sustain: 0.7,
        }
    }
    /// (time scale of each stage from C and its pot, leakage conductance of the timing capacitor)
    fn derive(&self, u: &Upd) -> ([f32; 3], f32) {
        let c = self.cap.state(u.env, u.th.res, ENV_TOP_V);
        let ts = std::array::from_fn(|i| (c.value / 10e-6) * (self.pot[i].state(u.env, u.th.res, 0.0).value / 1e6));
        (ts, c.aux[1] / ENV_TOP_V)
    }
    fn attack_asymptote(&self, tau_a: f32, rail: f32) -> f32 {
        // the charge resistor against the capacitor's leakage forms a divider on the rail
        let r_c = tau_a / 10e-6;
        ENV_RAIL_V * rail / (1.0 + r_c * self.leak_s)
    }
    /// The level the attack stops at: the comparator threshold, or a little under what the leaky capacitor can reach.
    pub fn top_level(&self, rail: f32) -> f32 {
        let tau_a = exp_map(self.time_knob[0], T_MIN, T_MAX) * self.t_scale[0] / 1.79;
        ENV_TOP_V.min(0.98 * self.attack_asymptote(tau_a, rail))
    }
}
impl BlockImpl for Adsr {
    fn boxed(&self) -> Box<dyn BlockImpl> {
        Box::new(self.clone())
    }
    fn part_count(&self) -> usize {
        4
    }
    fn part(&self, i: usize) -> Part {
        if i == 0 {
            self.cap
        } else {
            self.pot[i - 1]
        }
    }
    fn part_mut(&mut self, i: usize) -> &mut Part {
        if i == 0 {
            &mut self.cap
        } else {
            &mut self.pot[i - 1]
        }
    }
    fn update(&mut self, u: &Upd, knob: &[f32; MAXK]) {
        (self.t_scale, self.leak_s) = self.derive(u);
        self.rail = u.rail.ratio;
        self.time_knob = [knob[0], knob[1], knob[3]];
        self.sustain = knob[2];
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        let t = |k: usize| exp_map(self.time_knob[k], T_MIN, T_MAX) * self.t_scale[k];
        let (tau_a, tau_d, tau_r) = (t(0) / 1.79, t(1) / 3.0, t(2) / 3.0);
        let coef = |tau: f32| 1.0 - (-1.0 / (tau.max(1e-5) * c.sr)).exp();
        let (ka, kd, kr) = (coef(tau_a), coef(tau_d), coef(tau_r));
        let target = ENV_RAIL_V * self.rail;
        let r_c = tau_a / 10e-6;
        let inf = target / (1.0 + r_c * self.leak_s);
        let top = ENV_TOP_V.min(0.98 * inf);
        // with the gate low the release stage settles on the leakage divider rather than on zero
        let floor = target * (0.05 * self.leak_s * (tau_r / 10e-6)).min(0.2);
        for s in 0..n {
            let gate = i[0][s] > 2.5;
            if gate && !self.gate_prev {
                self.stage = Stage::Attack;
            } else if !gate && self.gate_prev {
                self.stage = Stage::Release;
            }
            self.gate_prev = gate;
            match self.stage {
                Stage::Idle => {}
                Stage::Attack => {
                    self.lvl += (inf - self.lvl) * ka;
                    if self.lvl >= top {
                        self.lvl = top;
                        self.stage = Stage::Decay;
                    }
                }
                Stage::Decay => self.lvl += (self.sustain * top - self.lvl) * kd,
                Stage::Release => self.lvl += (floor - self.lvl) * kr,
            }
            o[0][s] = self.lvl;
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        let (ts, leak) = self.derive(u);
        let mut probe = self.clone();
        probe.t_scale = ts;
        probe.leak_s = leak;
        // the shortfall of the top level at the slowest attack, where the leakage matters most
        probe.time_knob[0] = 1.0;
        100.0 * (1.0 - probe.top_level(u.rail.ratio) / ENV_TOP_V)
    }
    fn level(&self) -> f32 {
        self.lvl
    }
    fn reset(&mut self) {
        self.stage = Stage::Idle;
        self.lvl = 0.0;
        self.gate_prev = false;
    }
}

// ---- MIX-OPAMP: an inverting summer; pots with wiper crackle that grows with wear ----
#[derive(Clone)]
pub struct MixOpamp {
    rf: Part,
    pot: [Part; 4],
    op: Part,
    serial: u32,
    id: u32,
    gain: [f32; 4],
    off: f32,
    clip_v: f32,
    last_knob: [f32; 4],
    counter: u32,
    pub crackles: u32,
    burst: u32,
    rng: u32,
    noise_v: f32,
}
impl MixOpamp {
    pub fn new(serial: u32, path: u32) -> MixOpamp {
        let g = Grade::Standard;
        MixOpamp {
            rf: pt(PartKind::ResistorMetal, g, 10e3, serial, path, 50),
            pot: std::array::from_fn(|i| pt(PartKind::Pot, g, 10e3, serial, path, 51 + i as u32)),
            op: pt(PartKind::OpAmp, g, 4e6, serial, path, 56),
            serial,
            id: path,
            gain: [0.75; 4],
            off: 0.0,
            clip_v: 13.5,
            last_knob: [f32::NAN; 4],
            counter: 0,
            crackles: 0,
            burst: 0,
            rng: 0x1234_5678 ^ path,
            noise_v: 0.0,
        }
    }
    fn derive(&self, u: &Upd, knob: &[f32; MAXK]) -> ([f32; 4], f32) {
        let rf = self.rf.state(u.env, u.th.res, 0.0).value / 10e3;
        let g = std::array::from_fn(|i| {
            let p = self.pot[i].state(u.env, u.th.res, 0.0);
            // a worn pot's taper departs from the ideal law (aux[1] is the taper error)
            knob[i] * (p.value / 10e3) * rf * (1.0 + p.aux[1] * (std::f32::consts::PI * knob[i]).sin())
        });
        (g, self.op.state(u.env, u.th.q1, 0.0).aux[0])
    }
}
impl BlockImpl for MixOpamp {
    fn boxed(&self) -> Box<dyn BlockImpl> {
        Box::new(self.clone())
    }
    fn part_count(&self) -> usize {
        6
    }
    fn part(&self, i: usize) -> Part {
        match i {
            0 => self.rf,
            1..=4 => self.pot[i - 1],
            _ => self.op,
        }
    }
    fn part_mut(&mut self, i: usize) -> &mut Part {
        match i {
            0 => &mut self.rf,
            1..=4 => &mut self.pot[i - 1],
            _ => &mut self.op,
        }
    }
    fn update(&mut self, u: &Upd, knob: &[f32; MAXK]) {
        (self.gain, self.off) = self.derive(u, knob);
        self.clip_v = 15.0 * u.rail.ratio - 1.5;
        // moving a worn pot makes its wiper crackle: the chance per move follows the wear (events per second in aux[0])
        for k in 0..4 {
            if !self.last_knob[k].is_nan() && (self.last_knob[k] - knob[k]).abs() > 1e-4 {
                let p = (0.1 * self.pot[k].state(u.env, 0.0, 0.0).aux[0]).min(1.0);
                self.counter = self.counter.wrapping_add(1);
                let roll = super::model::rng::unit01(super::model::rng::hash(self.serial, self.id ^ k as u32, self.counter));
                if roll < p {
                    self.crackles += 1;
                    self.burst = (0.015 * u.sr) as u32;
                    self.noise_v = 0.05 + 0.5 * self.pot[k].wear_eff(u.env.age);
                }
            }
            self.last_knob[k] = knob[k];
        }
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, _c: &Ctx) {
        for s in 0..n {
            let sum = i[0][s] * self.gain[0] + i[1][s] * self.gain[1] + i[2][s] * self.gain[2] + i[3][s] * self.gain[3] + self.off;
            let mut y = self.clip_v * (sum / self.clip_v).tanh();
            if self.burst > 0 {
                self.burst -= 1;
                self.rng ^= self.rng << 13;
                self.rng ^= self.rng >> 17;
                self.rng ^= self.rng << 5;
                y += ((self.rng >> 8) as f32 / 8_388_608.0 - 1.0) * self.noise_v;
            }
            o[0][s] = y;
        }
    }
    fn metric(&self, u: &Upd, knob: &[f32; MAXK]) -> f32 {
        let (g, _) = self.derive(u, knob);
        100.0 * (0..4).map(|k| if knob[k] > 0.0 { (g[k] / knob[k] - 1.0).abs() } else { 0.0 }).fold(0.0, f32::max)
    }
}

// ---- OUT: the final summing stage; sums the voices, rail-limited ----
#[derive(Clone)]
pub struct OutStage {
    op: Part,
    off: f32,
}
impl OutStage {
    pub fn new(serial: u32, path: u32) -> OutStage {
        OutStage { op: pt(PartKind::OpAmp, Grade::Standard, 4e6, serial, path, 60), off: 0.0 }
    }
}
impl BlockImpl for OutStage {
    fn boxed(&self) -> Box<dyn BlockImpl> {
        Box::new(self.clone())
    }
    fn part_count(&self) -> usize {
        1
    }
    fn part(&self, _i: usize) -> Part {
        self.op
    }
    fn part_mut(&mut self, _i: usize) -> &mut Part {
        &mut self.op
    }
    fn update(&mut self, u: &Upd, _k: &[f32; MAXK]) {
        self.off = self.op.state(u.env, u.th.q1, 0.0).aux[0];
    }
    /// Volts out in o[0] (left) and o[1] (right); the graph scales them to the digital range.
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        let clip = 15.0 * c.rail - 1.5;
        for s in 0..n {
            o[0][s] = clip * ((i[0][s] + self.off) / clip).tanh();
            o[1][s] = clip * ((i[1][s] + self.off) / clip).tanh();
        }
    }
}
