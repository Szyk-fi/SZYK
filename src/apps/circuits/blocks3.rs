//! The rest of the block library (blocks 15 to 36): more sources, filters, amplifiers, control and mixing utilities,
//! and the bucket-brigade effects. Same contract as `blocks.rs`: every block owns its parts, turns them into
//! coefficients at control rate and only uses those numbers in the audio loop. Nothing here allocates after `new`.
//!
//! Where a figure is a design assumption rather than a derivation it says so (the OTA trim share, the bucket loss per
//! stage, the bucket noise floor); the tests in `blocks3_tests.rs` measure the behaviour, not a real unit.
use super::blocks::*;
use super::model::noise::Hiss;
use super::model::part::{pot_backlash, vt, Wiper};
use super::model::{Grade, Part, PartKind};
use std::f32::consts::{FRAC_PI_2, LN_10, PI, TAU};

/// The boilerplate every block of this file shares: its parts live in `self.p`, it is rebuilt by `new`.
macro_rules! parts_impl {
    ($n:expr) => {
        fn boxed(&self) -> Box<dyn BlockImpl> {
            Box::new(self.clone())
        }
        fn part_count(&self) -> usize {
            $n
        }
        fn part(&self, i: usize) -> Part {
            self.p[i]
        }
        fn part_mut(&mut self, i: usize) -> &mut Part {
            &mut self.p[i]
        }
        fn reseed(&mut self, serial: u32) {
            *self = Self::new(serial, self.path);
        }
    };
}

/// A part's value over its nominal, at the block's temperature.
fn ratio(p: &Part, u: &Upd, rise: f32) -> f32 {
    p.state(u.env, rise, 0.0).value / p.spec.nominal
}
#[inline]
fn flush(x: f32) -> f32 {
    if x.abs() < 1e-20 {
        0.0
    } else {
        x
    }
}
/// The share of an OTA's raw gm spread (20 %) that is left after the factory trim every OTA design has. Assumed.
const OTA_TRIM_SHARE: f32 = 0.25;
fn ota_gm(p: &Part, u: &Upd) -> f32 {
    1.0 + OTA_TRIM_SHARE * (p.state(u.env, u.th.q1, 0.0).value - 1.0)
}
/// A pot's position after its taper error (the error is largest mid-travel and zero at the ends).
fn taper(p: &Part, u: &Upd, pos: f32) -> f32 {
    (pos * (1.0 + p.state(u.env, 0.0, 0.0).aux[1] * (PI * pos).sin())).clamp(0.0, 1.0)
}

// ---- TWIN CORE: two saw cores on one board, the second detuned against the first and optionally hard-synced ----
#[derive(Clone)]
pub struct TwinCore {
    path: u32,
    a: Osc,
    b: Osc,
    sync: bool,
    mix: f32,
}
const TWIN_MAP: [usize; 4] = [0, 1, 2, 4];
impl TwinCore {
    pub fn new(serial: u32, path: u32) -> TwinCore {
        TwinCore { path, a: Osc::new(Wave::Saw, serial, path ^ 0x0A00_0000), b: Osc::new(Wave::Saw, serial, path ^ 0x0B00_0000), sync: false, mix: 0.5 }
    }
    /// The knob rows the two cores see: B's fine tune is offset by DETUNE (plus or minus a semitone).
    fn knobs(k: &[f32; MAXK]) -> ([f32; MAXK], [f32; MAXK]) {
        ([k[0], k[1], k[2], 0.5, 0.0, 0.0], [k[0], k[1] + (k[3] - 0.5), k[2], 0.5, 0.0, 0.0])
    }
}
impl BlockImpl for TwinCore {
    fn boxed(&self) -> Box<dyn BlockImpl> {
        Box::new(self.clone())
    }
    fn part_count(&self) -> usize {
        8
    }
    fn part(&self, i: usize) -> Part {
        if i < 4 {
            self.a.part(TWIN_MAP[i])
        } else {
            self.b.part(TWIN_MAP[i - 4])
        }
    }
    fn part_mut(&mut self, i: usize) -> &mut Part {
        if i < 4 {
            self.a.part_mut(TWIN_MAP[i])
        } else {
            self.b.part_mut(TWIN_MAP[i - 4])
        }
    }
    fn reseed(&mut self, serial: u32) {
        *self = TwinCore::new(serial, self.path);
    }
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        let (ka, kb) = TwinCore::knobs(k);
        self.a.update(u, &ka);
        self.b.update(u, &kb);
        self.sync = k[4] > 0.5;
        self.mix = k[5];
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        let (mut oa, mut ob) = ([[0.0; CHUNK]; MAXO], [[0.0; CHUNK]; MAXO]);
        let (mut wa, mut wb) = ([-1.0; CHUNK], [-1.0; CHUNK]);
        self.a.run(i, &mut oa, n, c, &mut wa, None);
        self.b.run(i, &mut ob, n, c, &mut wb, if self.sync { Some(&wa) } else { None });
        for s in 0..n {
            o[0][s] = oa[0][s];
            o[1][s] = ob[0][s];
            o[2][s] = oa[0][s] * (1.0 - self.mix) + ob[0][s] * self.mix;
        }
    }
    fn metric(&self, u: &Upd, k: &[f32; MAXK]) -> f32 {
        // what is heard as the pair going out of tune with itself: core B against core A, less the knob's own detune
        let (ka, kb) = TwinCore::knobs(k);
        self.b.metric(u, &kb) - self.a.metric(u, &ka)
    }
    fn trim(&mut self, u: &Upd, k: &[f32; MAXK]) {
        let (ka, kb) = TwinCore::knobs(k);
        self.a.trim(u, &ka);
        self.b.trim(u, &kb);
    }
    fn reset(&mut self) {
        self.a.reset();
        self.b.reset();
    }
    fn pitch_error_cents(&self) -> Option<f32> {
        self.a.pitch_error_cents()
    }
}

// ---- SUB: a comparator and two flip-flops: one and two octaves under whatever goes in ----
#[derive(Clone)]
pub struct Sub {
    path: u32,
    p: [Part; 2],
    thr: f32,
    jitter: f32,
    level: f32,
    hi: bool,
    q: [bool; 2],
    hiss: Hiss,
}
impl Sub {
    pub fn new(serial: u32, path: u32) -> Sub {
        let g = Grade::Standard;
        Sub { path, p: [pt(PartKind::OpAmp, g, 4e6, serial, path, 100), pt(PartKind::ResistorMetal, g, 10e3, serial, path, 101)], thr: 0.0, jitter: 0.0, level: 1.0, hi: false, q: [false; 2], hiss: Hiss::new(serial ^ path ^ 0x5B5B) }
    }
    /// (threshold in volts, noise on the threshold in volts rms): the input is divided down 200:1 before the
    /// comparator, so a millivolt of offset is 0.2 V at the jack, and a worn comparator is a noisy one.
    fn derive(&self, u: &Upd) -> (f32, f32) {
        let c = self.p[0].state(u.env, u.th.q1, 0.0);
        (200.0 * c.aux[0] * ratio(&self.p[1], u, u.th.res), 0.4 * self.p[0].wear_eff(u.env.age) * u.env.chaos)
    }
}
impl BlockImpl for Sub {
    parts_impl!(2);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        (self.thr, self.jitter) = self.derive(u);
        self.level = k[0];
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        let amp = 5.0 * self.level * c.rail;
        for s in 0..n {
            let x = i[0][s] + self.jitter * self.hiss.gauss();
            if !self.hi && x > self.thr + 0.25 {
                self.hi = true;
                self.q[0] = !self.q[0];
                if self.q[0] {
                    self.q[1] = !self.q[1];
                }
            } else if self.hi && x < self.thr - 0.25 {
                self.hi = false;
            }
            o[0][s] = if self.q[0] { amp } else { -amp };
            o[1][s] = if self.q[1] { amp } else { -amp };
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        1000.0 * self.derive(u).0
    }
    fn reset(&mut self) {
        self.hi = false;
        self.q = [false; 2];
    }
}

// ---- RING: a diode ring. Matched diodes multiply; mismatched ones let the carrier and the signal through ----
#[derive(Clone)]
pub struct Ring {
    path: u32,
    p: [Part; 4],
    leak_c: f32,
    leak_x: f32,
    null: f32,
    level: f32,
}
impl Ring {
    pub fn new(serial: u32, path: u32) -> Ring {
        Ring { path, p: std::array::from_fn(|i| pt(PartKind::Diode, Grade::Standard, 0.6, serial, path, 110 + i as u32)), leak_c: 0.0, leak_x: 0.0, null: 0.0, level: 1.0 }
    }
    /// (carrier feedthrough, signal feedthrough) as gains: the two imbalances of the four forward voltages.
    fn derive(&self, u: &Upd) -> (f32, f32) {
        let v: [f32; 4] = std::array::from_fn(|i| self.p[i].state(u.env, u.th.res, 0.0).value);
        (0.5 * (v[0] - v[1] + v[2] - v[3]) / 0.6, 0.5 * (v[0] + v[1] - v[2] - v[3]) / 0.6)
    }
}
impl BlockImpl for Ring {
    parts_impl!(4);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        (self.leak_c, self.leak_x) = self.derive(u);
        self.leak_c -= self.null;
        self.level = k[0];
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, _c: &Ctx) {
        for s in 0..n {
            let (x, car) = (i[0][s], i[1][s]);
            // the diodes switch on the carrier: the signal is multiplied by a rounded square of it
            o[0][s] = (x * (car / 2.5).tanh() + self.leak_c * car + self.leak_x * x) * self.level;
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        1e6 * (self.derive(u).0 - self.null).abs()
    }
    /// SERVICE turns the balance trimmer until the carrier is gone; the diodes go on drifting afterwards.
    fn trim(&mut self, u: &Upd, _k: &[f32; MAXK]) {
        self.null = self.derive(u).0;
    }
}

// ---- WAVEFOLD: a sine-shaped folder; diode mismatch tilts it (even harmonics); oversampled by QUALITY ----
#[derive(Clone)]
pub struct Wavefold {
    path: u32,
    p: [Part; 4],
    bias: f32,
    gain: f32,
    drive: f32,
    sym: f32,
    cv_amt: f32,
    last: f32,
}
impl Wavefold {
    pub fn new(serial: u32, path: u32) -> Wavefold {
        let g = Grade::Standard;
        Wavefold {
            path,
            p: [pt(PartKind::Diode, g, 0.6, serial, path, 120), pt(PartKind::Diode, g, 0.6, serial, path, 121), pt(PartKind::ResistorMetal, g, 10e3, serial, path, 122), pt(PartKind::OpAmp, g, 4e6, serial, path, 123)],
            bias: 0.0,
            gain: 1.0,
            drive: 0.3,
            sym: 0.0,
            cv_amt: 0.0,
            last: 0.0,
        }
    }
    /// (the tilt of the fold in radians, the gain error of the drive stage)
    fn derive(&self, u: &Upd) -> (f32, f32) {
        let v = |i: usize| self.p[i].state(u.env, u.th.res, 0.0).value;
        (2.0 * (v(0) - v(1)) / 0.6 + 20.0 * self.p[3].state(u.env, u.th.q1, 0.0).aux[0], ratio(&self.p[2], u, u.th.res))
    }
    /// How many times a block of this quality level runs the fold per sample.
    pub fn oversampling(quality: usize) -> usize {
        [1, 2, 4][quality.min(2)]
    }
}
impl BlockImpl for Wavefold {
    parts_impl!(4);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        (self.bias, self.gain) = self.derive(u);
        self.drive = k[0];
        self.sym = (k[1] - 0.5) * 2.0;
        self.cv_amt = k[2];
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        let g = exp_map(self.drive + i[1][n - 1] * self.cv_amt * 0.1, 1.0, 8.0) * self.gain;
        let tilt = self.sym + self.bias;
        let dc = tilt.sin();
        let os = Wavefold::oversampling(c.quality);
        for s in 0..n {
            let x1 = i[0][s] / 5.0;
            let mut acc = 0.0;
            for sub in 0..os {
                let x = self.last + (x1 - self.last) * (sub + 1) as f32 / os as f32;
                acc += (FRAC_PI_2 * g * x + tilt).sin() - dc;
            }
            self.last = x1;
            o[0][s] = acc / os as f32 * 5.0 * c.rail;
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        100.0 * self.derive(u).0
    }
    fn reset(&mut self) {
        self.last = 0.0;
    }
}

/// A two-pole state variable core (zero-delay feedback), shared by the filters of this file.
#[derive(Clone, Copy, Default)]
struct Sv {
    s: [f32; 2],
}
impl Sv {
    /// One sample: returns (low-pass, band-pass, high-pass) for cutoff coefficient `g = tan(pi fc / sr)` and damping `d = 1 / Q`.
    #[inline]
    fn tick(&mut self, x: f32, g: f32, d: f32) -> (f32, f32, f32) {
        let hp = (x - (d + g) * self.s[0] - self.s[1]) / (1.0 + d * g + g * g);
        let bp = g * hp + self.s[0];
        let lp = g * bp + self.s[1];
        self.s = [flush(g * hp + bp), flush(g * bp + lp)];
        (lp, bp, hp)
    }
}
fn g_of(fc: f32, sr: f32) -> f32 {
    (PI * fc.clamp(1.0, 0.45 * sr) / sr).tan()
}

// ---- OTA-2: two OTA integrators. Soft: the input stage saturates early, and the two gm's are never quite equal ----
#[derive(Clone)]
pub struct Ota2 {
    path: u32,
    p: [Part; 4],
    sv: Sv,
    fc: f32,
    damp: f32,
    cv_amt: f32,
}
/// Where the OTA input stage of this filter saturates, volts.
const OTA2_LIN_V: f32 = 4.0;
impl Ota2 {
    pub fn new(serial: u32, path: u32) -> Ota2 {
        let g = Grade::Standard;
        Ota2 {
            path,
            p: [pt(PartKind::Ota, g, 1.0, serial, path, 130), pt(PartKind::Ota, g, 1.0, serial, path, 131), pt(PartKind::CapFilm, g, 1e-9, serial, path, 132), pt(PartKind::CapFilm, g, 1e-9, serial, path, 133)],
            sv: Sv::default(),
            fc: 1000.0,
            damp: 1.0,
            cv_amt: 1.0,
        }
    }
    /// (cutoff in Hz before the CV, the skew of Q from the two unequal integrators)
    fn derive(&self, u: &Upd, k: &[f32; MAXK]) -> (f32, f32) {
        let w = |o: usize, c: usize| ota_gm(&self.p[o], u) / ratio(&self.p[c], u, u.th.res);
        let (w1, w2) = (w(0, 2), w(1, 3));
        let t = u.env.t_amb + u.th.q1;
        // gm = Iabc / 2Vt: the cutoff follows 1/T like every transconductance filter
        (exp_map(k[0], 20.0, 18_000.0) * (w1 * w2).sqrt() * vt(25.0 + RISE_CAL_K) / vt(t), (w1 / w2).sqrt())
    }
}
impl BlockImpl for Ota2 {
    parts_impl!(4);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        let (fc, skew) = self.derive(u, k);
        self.fc = fc;
        self.damp = (2.0 * (1.0 - k[1]) + 0.05) * skew;
        self.cv_amt = k[2] * 2.0;
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        let g = g_of(self.fc * (i[1][n - 1] * self.cv_amt).exp2(), c.sr);
        for s in 0..n {
            let (lp, bp, _) = self.sv.tick(OTA2_LIN_V * (i[0][s] / OTA2_LIN_V).tanh(), g, self.damp);
            // the output buffers clip at their rails however hard the filter rings
            o[0][s] = lp.clamp(-13.5, 13.5);
            o[1][s] = bp.clamp(-13.5, 13.5);
        }
    }
    fn metric(&self, u: &Upd, k: &[f32; MAXK]) -> f32 {
        1200.0 * (self.derive(u, k).0 / exp_map(k[0], 20.0, 18_000.0)).log2()
    }
    fn reset(&mut self) {
        self.sv = Sv::default();
    }
}

// ---- DIODE-4: a diode ladder. Its four stages load each other, so its poles are spread, not stacked ----
/// The pole frequencies of four equal coupled RC sections, over the second one (a diode ladder's stages are not
/// buffered from each other; this is the textbook result for the unloaded-source case).
pub const DIODE_SPREAD: [f32; 4] = [0.1206, 1.0, 2.347, 3.532];
/// The loop gain at the end of the RES knob, over the gain at which the filter starts to sing.
pub const DIODE_RES_END: f32 = 1.3;
#[derive(Clone)]
pub struct Diode4 {
    path: u32,
    lad: Ladder,
    d: [Part; 2],
    /// (the loop gain at the edge of oscillation, the frequency it sings at over the second pole)
    edge: (f32, f32),
}
/// The loop gain at which four real poles at `p` (times the cutoff) start to oscillate, and the frequency (times the
/// cutoff) at which they do: where the phases add up to half a turn.
pub fn four_pole_edge(p: [f32; 4]) -> (f32, f32) {
    let phase = |w: f32| p.iter().map(|q| (w / q).atan()).sum::<f32>();
    let (mut lo, mut hi) = (0.01f32, 100.0f32);
    for _ in 0..60 {
        let mid = (lo * hi).sqrt();
        if phase(mid) < PI {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    (p.iter().map(|q| (1.0 + (lo / q) * (lo / q)).sqrt()).product(), lo)
}
impl Diode4 {
    pub fn new(serial: u32, path: u32) -> Diode4 {
        Diode4 { path, lad: Ladder::new(serial, path ^ 0x0D00_0000), d: std::array::from_fn(|i| pt(PartKind::Diode, Grade::Standard, 0.6, serial, path, 140 + i as u32)), edge: four_pole_edge(DIODE_SPREAD) }
    }
    /// How far each pair of stages is moved by its diodes' forward voltage (a fraction).
    fn mismatch(&self, u: &Upd) -> [f32; 2] {
        std::array::from_fn(|i| 2.0 * (self.d[i].state(u.env, u.th.res, 0.0).value / 0.6 - 1.0))
    }
}
impl BlockImpl for Diode4 {
    fn boxed(&self) -> Box<dyn BlockImpl> {
        Box::new(self.clone())
    }
    fn part_count(&self) -> usize {
        8
    }
    fn part(&self, i: usize) -> Part {
        match i {
            0..=3 => self.lad.part(i),
            4 | 5 => self.d[i - 4],
            _ => self.lad.part(i - 2),
        }
    }
    fn part_mut(&mut self, i: usize) -> &mut Part {
        match i {
            0..=3 => self.lad.part_mut(i),
            4 | 5 => &mut self.d[i - 4],
            _ => self.lad.part_mut(i - 2),
        }
    }
    fn reseed(&mut self, serial: u32) {
        *self = Diode4::new(serial, self.path);
    }
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        self.lad.update(u, k);
        let m = self.mismatch(u);
        // the CUTOFF knob reads the frequency the filter sings at (as on the transistor ladder), so the poles sit
        // around it: the lowest far below, which is why this filter's knee is so long
        for st in 0..4 {
            self.lad.ratio[st] *= DIODE_SPREAD[st] / self.edge.1 * (1.0 + m[st / 2]);
        }
        // the resonance knob ends well past the edge of oscillation: with so little gain to spare at the edge the
        // stages barely saturate, and the filter would only whisper
        self.lad.kmax *= DIODE_RES_END * self.edge.0 / K_MAX;
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        self.lad.process(i, o, n, c);
    }
    fn metric(&self, u: &Upd, k: &[f32; MAXK]) -> f32 {
        let m = self.mismatch(u);
        self.lad.metric(u, k) + 600.0 * ((1.0 + m[0]).log2() + (1.0 + m[1]).log2())
    }
    fn reset(&mut self) {
        self.lad.reset();
    }
}

// ---- SALLEN: a unity-gain Sallen-Key low-pass. Its Q is a ratio of two capacitors, so it is fixed, and never exact ----
#[derive(Clone)]
pub struct Sallen {
    path: u32,
    p: [Part; 5],
    sv: Sv,
    fc: f32,
    damp: f32,
    cv_amt: f32,
}
impl Sallen {
    pub fn new(serial: u32, path: u32) -> Sallen {
        let g = Grade::Standard;
        Sallen {
            path,
            p: [
                pt(PartKind::ResistorMetal, g, 10e3, serial, path, 150),
                pt(PartKind::ResistorMetal, g, 10e3, serial, path, 151),
                pt(PartKind::CapFilm, g, 2e-9, serial, path, 152),
                pt(PartKind::CapFilm, g, 1e-9, serial, path, 153),
                pt(PartKind::OpAmp, g, 4e6, serial, path, 154),
            ],
            sv: Sv::default(),
            fc: 1000.0,
            damp: std::f32::consts::SQRT_2,
            cv_amt: 1.0,
        }
    }
    /// (cutoff over the knob's, Q): fc = 1 / (2 pi sqrt(R1 R2 C1 C2)), Q = sqrt(R1 R2 C1 C2) / (C2 (R1 + R2)).
    pub fn derive(&self, u: &Upd) -> (f32, f32) {
        let r = |i: usize| ratio(&self.p[i], u, u.th.res);
        let (r1, r2, c1, c2) = (r(0), r(1), 2.0 * r(2), r(3));
        let root = (r1 * r2 * c1 * c2).sqrt();
        (std::f32::consts::SQRT_2 / root, root / (c2 * (r1 + r2)))
    }
}
impl BlockImpl for Sallen {
    parts_impl!(5);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        let (f, q) = self.derive(u);
        self.fc = exp_map(k[0], 20.0, 18_000.0) * f;
        self.damp = 1.0 / q;
        self.cv_amt = k[1] * 2.0;
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        let g = g_of(self.fc * (i[1][n - 1] * self.cv_amt).exp2(), c.sr);
        for s in 0..n {
            o[0][s] = self.sv.tick(i[0][s], g, self.damp).0;
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        1200.0 * self.derive(u).0.log2()
    }
    fn reset(&mut self) {
        self.sv = Sv::default();
    }
}

// ---- PHASER-6: six all-pass stages. The notches sit where the stages' phases add up to half a turn ----
#[derive(Clone)]
pub struct Phaser6 {
    path: u32,
    p: [Part; 7],
    x1: [f32; 6],
    y1: [f32; 6],
    wet: f32,
    ratio: [f32; 6],
    scale: f32,
    centre: f32,
    cv_amt: f32,
    fb: f32,
    mix: f32,
}
impl Phaser6 {
    pub fn new(serial: u32, path: u32) -> Phaser6 {
        let g = Grade::Standard;
        Phaser6 {
            path,
            p: std::array::from_fn(|i| if i < 6 { pt(PartKind::CapFilm, g, 10e-9, serial, path, 160 + i as u32) } else { pt(PartKind::Ota, g, 1.0, serial, path, 166) }),
            x1: [0.0; 6],
            y1: [0.0; 6],
            wet: 0.0,
            ratio: [1.0; 6],
            scale: 1.0,
            centre: 0.5,
            cv_amt: 0.5,
            fb: 0.0,
            mix: 0.5,
        }
    }
    /// (each stage's corner over the knob's, the common scale from the OTA and the temperature)
    fn derive(&self, u: &Upd) -> ([f32; 6], f32) {
        (std::array::from_fn(|i| 1.0 / ratio(&self.p[i], u, u.th.res)), ota_gm(&self.p[6], u) * vt(25.0 + RISE_CAL_K) / vt(u.env.t_amb + u.th.q1))
    }
}
impl BlockImpl for Phaser6 {
    parts_impl!(7);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        (self.ratio, self.scale) = self.derive(u);
        self.centre = k[0];
        self.cv_amt = k[1];
        self.fb = k[2] * 0.9;
        self.mix = k[3];
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        let fc = exp_map(self.centre, 80.0, 8000.0) * self.scale * (i[1][n - 1] * self.cv_amt).exp2();
        let a: [f32; 6] = std::array::from_fn(|st| {
            let t = g_of(fc * self.ratio[st], c.sr);
            (t - 1.0) / (t + 1.0)
        });
        for s in 0..n {
            let dry = i[0][s];
            // the feedback sums at an op-amp, which has rails
            let mut x = 12.0 * ((dry + self.fb * self.wet) / 12.0).tanh();
            for st in 0..6 {
                let y = a[st] * x + self.x1[st] - a[st] * self.y1[st];
                self.x1[st] = x;
                self.y1[st] = flush(y);
                x = y;
            }
            self.wet = x;
            o[0][s] = dry * (1.0 - self.mix) + x * self.mix;
            o[1][s] = x;
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        let (r, s) = self.derive(u);
        1200.0 * (s.log2() + r.iter().map(|x| x.log2()).sum::<f32>() / 6.0)
    }
    fn reset(&mut self) {
        self.x1 = [0.0; 6];
        self.y1 = [0.0; 6];
        self.wet = 0.0;
    }
}

// ---- VCA-EXP: gain in decibels per volt, from a transistor pair. Its scale follows 1/T, its offset the pair's match ----
/// Decibels per volt of control at the calibration temperature; 10 V is unity, 0 V is 100 dB down.
pub const VCA_EXP_DB_PER_V: f32 = 10.0;
#[derive(Clone)]
pub struct VcaExp {
    path: u32,
    p: [Part; 3],
    kv: f32,
    og: f32,
    null: f32,
    vlin: f32,
    gain: f32,
}
impl VcaExp {
    pub fn new(serial: u32, path: u32) -> VcaExp {
        let g = Grade::Standard;
        VcaExp { path, p: [pt(PartKind::Bjt, g, 1e-14, serial, path, 170), pt(PartKind::ResistorMetal, g, 10e3, serial, path, 171), pt(PartKind::Ota, g, 1.0, serial, path, 172)], kv: LN_10 / 2.0, og: 1.0, null: 1.0, vlin: 20.0, gain: 1.0 }
    }
    /// (nepers of gain per volt of control, the gain factor of the pair's offset, the linear range)
    fn derive(&self, u: &Upd) -> (f32, f32, f32) {
        let t = u.env.t_amb + u.th.q1;
        let q = self.p[0].state(u.env, u.th.q1, 0.0);
        (VCA_EXP_DB_PER_V * LN_10 / 20.0 * vt(25.0 + RISE_CAL_K) / vt(t) / ratio(&self.p[1], u, u.th.res), (q.aux[0] / vt(t)).exp(), 20.0 * self.p[2].state(u.env, u.th.q1, 0.0).value)
    }
    /// The gain in decibels at `cv` volts of control.
    pub fn gain_db(&self, u: &Upd, cv: f32) -> f32 {
        let (kv, og, _) = self.derive(u);
        20.0 * (((cv - 10.0) * kv).exp() * og * self.null).log10()
    }
}
impl BlockImpl for VcaExp {
    parts_impl!(3);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        (self.kv, self.og, self.vlin) = self.derive(u);
        self.gain = k[0];
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        for s in 0..n {
            let g = ((i[1][s].min(12.0) - 10.0) * self.kv).exp() * self.og * self.null * self.gain * c.rail;
            o[0][s] = g * self.vlin * (i[0][s] / self.vlin).tanh();
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        // the error half-way down the control range, where both the offset and the scale show
        self.gain_db(u, 5.0) + 5.0 * VCA_EXP_DB_PER_V
    }
    /// SERVICE sets unity gain at 10 V again: the offset goes, the decibels-per-volt scale stays wrong.
    fn trim(&mut self, u: &Upd, _k: &[f32; MAXK]) {
        self.null = 1.0 / self.derive(u).1;
    }
}

// ---- BALANCED: a four-quadrant multiplier. An offset on one input lets the other input straight through ----
#[derive(Clone)]
pub struct Balanced {
    path: u32,
    p: [Part; 3],
    off: [f32; 2],
    null: [f32; 2],
    gain: f32,
    level: f32,
}
impl Balanced {
    pub fn new(serial: u32, path: u32) -> Balanced {
        let g = Grade::Standard;
        Balanced { path, p: [pt(PartKind::Bjt, g, 1e-14, serial, path, 180), pt(PartKind::Bjt, g, 1e-14, serial, path, 181), pt(PartKind::ResistorMetal, g, 10e3, serial, path, 182)], off: [0.0; 2], null: [0.0; 2], gain: 1.0, level: 1.0 }
    }
    /// (the two input offsets in volts at the jacks, the gain): the inputs are divided 100:1 onto the pairs, so a
    /// millivolt between the transistors is a tenth of a volt at the jack.
    fn derive(&self, u: &Upd) -> ([f32; 2], f32) {
        (std::array::from_fn(|i| 100.0 * self.p[i].state(u.env, u.th.q1, 0.0).aux[0]), 1.0 / ratio(&self.p[2], u, u.th.res))
    }
}
impl BlockImpl for Balanced {
    parts_impl!(3);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        let (off, gain) = self.derive(u);
        self.off = [off[0] - self.null[0], off[1] - self.null[1]];
        self.gain = gain;
        self.level = k[0];
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, _c: &Ctx) {
        for s in 0..n {
            let p = (i[0][s] + self.off[0]) * (i[1][s] + self.off[1]) / 5.0 * self.gain;
            o[0][s] = 10.0 * (p / 10.0).tanh() * self.level;
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        let (off, _) = self.derive(u);
        1e6 * (off[0] - self.null[0]).abs().max((off[1] - self.null[1]).abs()) / 5.0
    }
    fn trim(&mut self, u: &Upd, _k: &[f32; MAXK]) {
        self.null = self.derive(u).0;
    }
}

// ---- DRIVE: a gain stage that clips softly, three ways: a diode pair, a triode-like curve, a transistor ----
#[derive(Clone)]
pub struct Drive {
    path: u32,
    p: [Part; 4],
    knee: [f32; 2],
    gain: f32,
    off: f32,
    drive: f32,
    kind: usize,
    level: f32,
    last: f32,
}
pub const DRIVE_TYPES: [&str; 3] = ["DIODE", "TRIODE", "TRANSISTOR"];
impl Drive {
    pub fn new(serial: u32, path: u32) -> Drive {
        let g = Grade::Standard;
        Drive {
            path,
            p: [pt(PartKind::Diode, g, 0.6, serial, path, 190), pt(PartKind::Diode, g, 0.6, serial, path, 191), pt(PartKind::ResistorMetal, g, 10e3, serial, path, 192), pt(PartKind::OpAmp, g, 4e6, serial, path, 193)],
            knee: [1.0; 2],
            gain: 1.0,
            off: 0.0,
            drive: 0.3,
            kind: 0,
            level: 0.7,
            last: 0.0,
        }
    }
    /// (the two clipping levels over nominal, the gain error, the offset as a fraction of full scale)
    fn derive(&self, u: &Upd) -> ([f32; 2], f32, f32) {
        (std::array::from_fn(|i| self.p[i].state(u.env, u.th.res, 0.0).value / 0.6), ratio(&self.p[2], u, u.th.res), 20.0 * self.p[3].state(u.env, u.th.q1, 0.0).aux[0])
    }
    #[inline]
    fn shape(&self, v: f32) -> f32 {
        match self.kind {
            0 => {
                let k = if v >= 0.0 { self.knee[0] } else { self.knee[1] };
                k * (v / k).tanh()
            }
            // a grid-biased curve: the bias makes it lopsided, which is where the second harmonic comes from
            1 => 0.8 * ((v + 0.35).tanh() - 0.35f32.tanh()),
            _ => v / (1.0 + v * v * v * v).sqrt().sqrt(),
        }
    }
}
impl BlockImpl for Drive {
    parts_impl!(4);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        (self.knee, self.gain, self.off) = self.derive(u);
        self.drive = k[0];
        self.kind = ((k[1] * 3.0) as usize).min(2);
        self.level = k[2];
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        let g = exp_map(self.drive, 1.0, 60.0) * self.gain;
        let os = if c.quality >= 1 { 2 } else { 1 };
        for s in 0..n {
            let x1 = i[0][s] / 5.0;
            let mut acc = 0.0;
            for sub in 0..os {
                let x = self.last + (x1 - self.last) * (sub + 1) as f32 / os as f32;
                acc += self.shape(g * x + self.off);
            }
            self.last = x1;
            o[0][s] = acc / os as f32 * 5.0 * self.level * c.rail;
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        let (k, _, _) = self.derive(u);
        200.0 * (k[0] - k[1]) / (k[0] + k[1])
    }
    fn reset(&mut self) {
        self.last = 0.0;
    }
}

// ---- SLEW: a capacitor charged through one pot and discharged through another (a lag, a glide, a slow envelope) ----
#[derive(Clone)]
pub struct Slew {
    path: u32,
    p: [Part; 3],
    wiper: [Wiper; 2],
    y: f32,
    tau: [f32; 2],
}
impl Slew {
    pub fn new(serial: u32, path: u32) -> Slew {
        let g = Grade::Standard;
        Slew { path, p: [pt(PartKind::CapElectro, g, 1e-6, serial, path, 200), pt(PartKind::Pot, g, 1e6, serial, path, 201), pt(PartKind::Pot, g, 1e6, serial, path, 202)], wiper: [Wiper::new(); 2], y: 0.0, tau: [0.01; 2] }
    }
    /// The two time constants over what the knobs ask for: C times each pot.
    fn derive(&self, u: &Upd) -> [f32; 2] {
        let c = ratio(&self.p[0], u, u.th.res);
        std::array::from_fn(|i| c * ratio(&self.p[1 + i], u, u.th.res))
    }
}
impl BlockImpl for Slew {
    parts_impl!(3);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        let s = self.derive(u);
        for i in 0..2 {
            let pos = self.wiper[i].follow(k[i], pot_backlash(self.p[1 + i].wear_eff(u.env.age)));
            self.tau[i] = exp_map(pos, 0.001, 10.0) * s[i];
        }
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        let k: [f32; 2] = std::array::from_fn(|j| 1.0 - (-1.0 / (self.tau[j].max(1e-5) * c.sr)).exp());
        for s in 0..n {
            let x = i[0][s];
            self.y = flush(self.y + (x - self.y) * if x > self.y { k[0] } else { k[1] });
            o[0][s] = self.y;
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        100.0 * (self.derive(u)[0] - 1.0)
    }
    fn reset(&mut self) {
        self.y = 0.0;
    }
}

// ---- LFO-SQ: the same integrator core as LFO-TRI, taken at the comparator (square) and at the ramp (saw) ----
#[derive(Clone)]
pub struct LfoSq {
    path: u32,
    p: [Part; 3],
    phase: f32,
    scale: f32,
    rate: f32,
    depth: f32,
    width: f32,
}
impl LfoSq {
    pub fn new(serial: u32, path: u32) -> LfoSq {
        let g = Grade::Standard;
        LfoSq { path, p: [pt(PartKind::CapFilm, g, 1e-6, serial, path, 210), pt(PartKind::ResistorMetal, g, 100e3, serial, path, 211), pt(PartKind::OpAmp, g, 4e6, serial, path, 212)], phase: 0.0, scale: 1.0, rate: 0.4, depth: 0.5, width: 0.5 }
    }
    /// (rate over nominal, the shift of the square's width from the comparator's offset)
    fn derive(&self, u: &Upd) -> (f32, f32) {
        (u.rail.ratio.sqrt() / (ratio(&self.p[0], u, u.th.res) * ratio(&self.p[1], u, u.th.res)), 20.0 * self.p[2].state(u.env, u.th.q1, 0.0).aux[0])
    }
}
impl BlockImpl for LfoSq {
    parts_impl!(3);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        let (s, w) = self.derive(u);
        self.scale = s;
        self.rate = k[0];
        self.depth = k[1];
        self.width = (k[2] + w).clamp(0.02, 0.98);
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        let inc = (exp_map(self.rate, 0.05, 30.0) * self.scale * i[0][n - 1].clamp(-6.0, 6.0).exp2() / c.sr).min(0.25);
        for s in 0..n {
            self.phase += inc;
            if self.phase >= 1.0 {
                self.phase -= 1.0;
            }
            o[0][s] = if self.phase < self.width { 5.0 } else { -5.0 } * self.depth;
            o[1][s] = (2.0 * self.phase - 1.0) * 5.0 * self.depth;
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        100.0 * (self.derive(u).0 - 1.0)
    }
    fn reset(&mut self) {
        self.phase = 0.0;
    }
}

// ---- S&H: a switch, a hold capacitor and a buffer. The held voltage droops, and the capacitor remembers the last one ----
/// The share of an op-amp's or an OTA's bias current that a FET-input stage of the same age leaks. Assumed.
const SH_FET_SHARE: f32 = 0.01;
/// How fast the dielectric gives its soaked charge back, seconds.
const SH_SOAK_TAU: f32 = 0.1;
#[derive(Clone)]
pub struct Sh {
    path: u32,
    p: [Part; 3],
    hold: f32,
    soak: f32,
    trig: bool,
    droop: f32,
    da: f32,
}
impl Sh {
    pub fn new(serial: u32, path: u32) -> Sh {
        let g = Grade::Standard;
        Sh { path, p: [pt(PartKind::CapCeramic, g, 10e-9, serial, path, 220), pt(PartKind::Ota, g, 1.0, serial, path, 221), pt(PartKind::OpAmp, g, 4e6, serial, path, 222)], hold: 0.0, soak: 0.0, trig: false, droop: 0.0, da: 0.02 }
    }
    /// (droop in volts per second, signed; the dielectric absorption as a fraction of a step)
    pub fn derive(&self, u: &Upd) -> (f32, f32) {
        let c = self.p[0].state(u.env, u.th.res, 0.0);
        let leak = SH_FET_SHARE * (self.p[1].state(u.env, u.th.q1, 0.0).aux[1] + self.p[2].state(u.env, u.th.q1, 0.0).aux[1]);
        (leak / c.value * if self.p[2].draw2 >= 0.0 { 1.0 } else { -1.0 }, c.aux[2])
    }
}
impl BlockImpl for Sh {
    parts_impl!(3);
    fn update(&mut self, u: &Upd, _k: &[f32; MAXK]) {
        (self.droop, self.da) = self.derive(u);
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        let (dt, k) = (1.0 / c.sr, 1.0 - (-1.0 / (SH_SOAK_TAU * c.sr)).exp());
        for s in 0..n {
            let t = i[1][s] > 2.5;
            if t && !self.trig {
                // the dielectric still holds a little of the old voltage and will hand it back
                self.soak = (self.hold - i[0][s]) * self.da;
                self.hold = i[0][s];
            }
            self.trig = t;
            let d = self.soak * k;
            self.soak = flush(self.soak - d);
            self.hold = (self.hold + d - self.droop * dt).clamp(-12.0, 12.0);
            o[0][s] = self.hold;
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        1000.0 * self.derive(u).0
    }
    fn reset(&mut self) {
        self.trig = false;
    }
}

// ---- CV-MIX: an op-amp summer for control voltages. Each input's scale is a ratio of two resistors ----
#[derive(Clone)]
pub struct CvMix {
    path: u32,
    p: [Part; 5],
    gain: [f32; 3],
    off: f32,
}
impl CvMix {
    pub fn new(serial: u32, path: u32) -> CvMix {
        let g = Grade::Standard;
        CvMix { path, p: std::array::from_fn(|i| if i < 4 { pt(PartKind::ResistorMetal, g, 100e3, serial, path, 230 + i as u32) } else { pt(PartKind::OpAmp, g, 4e6, serial, path, 234) }), gain: [1.0; 3], off: 0.0 }
    }
    /// (the scale of each input: feedback resistor over input resistor; the output offset)
    pub fn derive(&self, u: &Upd) -> ([f32; 3], f32) {
        let rf = ratio(&self.p[3], u, u.th.res);
        (std::array::from_fn(|i| rf / ratio(&self.p[i], u, u.th.res)), self.p[4].state(u.env, u.th.q1, 0.0).aux[0])
    }
}
impl BlockImpl for CvMix {
    parts_impl!(5);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        let (g, off) = self.derive(u);
        self.gain = std::array::from_fn(|i| g[i] * k[i]);
        self.off = off + (k[3] - 0.5) * 10.0;
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, _c: &Ctx) {
        for s in 0..n {
            o[0][s] = (i[0][s] * self.gain[0] + i[1][s] * self.gain[1] + i[2][s] * self.gain[2] + self.off).clamp(-13.5, 13.5);
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        // cents per octave of the worst input: 0.1 % of scale is 1.2 cents in every octave
        1200.0 * self.derive(u).0.iter().fold(0.0f32, |m, g| m.max((g - 1.0).abs()))
    }
}

// ---- ATTENUVERT: one pot from inverted through nothing to straight. A worn pot's centre is not nothing ----
#[derive(Clone)]
pub struct Attenuvert {
    path: u32,
    p: [Part; 3],
    wiper: Wiper,
    gain: f32,
    off: f32,
}
impl Attenuvert {
    pub fn new(serial: u32, path: u32) -> Attenuvert {
        let g = Grade::Standard;
        Attenuvert { path, p: [pt(PartKind::Pot, g, 100e3, serial, path, 240), pt(PartKind::ResistorMetal, g, 100e3, serial, path, 241), pt(PartKind::OpAmp, g, 4e6, serial, path, 242)], wiper: Wiper::new(), gain: 0.0, off: 0.0 }
    }
    /// The gain at wiper position `pos` (-1 at one end, +1 at the other).
    pub fn gain_at(&self, u: &Upd, pos: f32) -> f32 {
        (2.0 * taper(&self.p[0], u, pos) - 1.0) / ratio(&self.p[1], u, u.th.res)
    }
}
impl BlockImpl for Attenuvert {
    parts_impl!(3);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        let pos = self.wiper.follow(k[0], pot_backlash(self.p[0].wear_eff(u.env.age)));
        self.gain = self.gain_at(u, pos);
        self.off = self.p[2].state(u.env, u.th.q1, 0.0).aux[0] + (k[1] - 0.5) * 10.0;
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, _c: &Ctx) {
        for s in 0..n {
            o[0][s] = (i[0][s] * self.gain + self.off).clamp(-13.5, 13.5);
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        100.0 * self.gain_at(u, 0.5)
    }
}

// ---- QUANTISE: a comparator and a resistor ladder snap a pitch voltage to semitones of a scale ----
pub const QUANT_SCALES: [(&str, &[i32]); 4] = [("CHROMATIC", &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]), ("MAJOR", &[0, 2, 4, 5, 7, 9, 11]), ("MINOR PENT", &[0, 3, 5, 7, 10]), ("FIFTHS", &[0, 7])];
#[derive(Clone)]
pub struct Quantise {
    path: u32,
    p: [Part; 2],
    scale: f32,
    off: f32,
    which: usize,
    note: i32,
    out: f32,
    pulse: u32,
}
impl Quantise {
    pub fn new(serial: u32, path: u32) -> Quantise {
        let g = Grade::Standard;
        Quantise { path, p: [pt(PartKind::ResistorMetal, g, 10e3, serial, path, 250), pt(PartKind::OpAmp, g, 4e6, serial, path, 251)], scale: 1.0, off: 0.0, which: 0, note: 0, out: 0.0, pulse: 0 }
    }
    /// (the size of an octave of the ladder over a true octave, the comparator's threshold shift in volts)
    fn derive(&self, u: &Upd) -> (f32, f32) {
        (ratio(&self.p[0], u, u.th.res), 10.0 * self.p[1].state(u.env, u.th.q1, 0.0).aux[0])
    }
    /// The highest note of the scale at or under semitone `n`.
    pub fn snap(which: usize, n: i32) -> i32 {
        let (oct, st) = (n.div_euclid(12), n.rem_euclid(12));
        oct * 12 + QUANT_SCALES[which.min(3)].1.iter().copied().filter(|s| *s <= st).max().unwrap_or(0)
    }
}
impl BlockImpl for Quantise {
    parts_impl!(2);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        let (s, off) = self.derive(u);
        self.scale = s;
        self.off = off + (k[1] - 0.5) * 2.0;
        self.which = ((k[0] * 4.0) as usize).min(3);
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        for s in 0..n {
            let v = (i[0][s] + self.off) * 12.0;
            // a tenth of a semitone of hysteresis, so a voltage on a boundary does not chatter
            if (v - self.note as f32).abs() > 0.6 {
                self.note = v.round() as i32;
                let out = Quantise::snap(self.which, self.note) as f32 / 12.0 * self.scale;
                if out != self.out {
                    self.out = out;
                    self.pulse = (0.002 * c.sr) as u32;
                }
            }
            o[0][s] = self.out;
            o[1][s] = if self.pulse > 0 { 10.0 } else { 0.0 };
            self.pulse = self.pulse.saturating_sub(1);
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        1200.0 * (self.derive(u).0 - 1.0)
    }
}

// ---- CROSSFADE: two OTA gain cells driven in opposite directions ----
#[derive(Clone)]
pub struct Crossfade {
    path: u32,
    p: [Part; 3],
    gain: [f32; 2],
    bleed: [f32; 2],
    trimmed: bool,
    mix: f32,
    cv_amt: f32,
}
impl Crossfade {
    pub fn new(serial: u32, path: u32) -> Crossfade {
        let g = Grade::Standard;
        Crossfade { path, p: [pt(PartKind::Ota, g, 1.0, serial, path, 260), pt(PartKind::Ota, g, 1.0, serial, path, 261), pt(PartKind::ResistorMetal, g, 10e3, serial, path, 262)], gain: [1.0; 2], bleed: [1e-4; 2], trimmed: false, mix: 0.5, cv_amt: 0.0 }
    }
    /// (the gain of each cell, what each cell leaks when it is shut)
    fn derive(&self, u: &Upd) -> ([f32; 2], [f32; 2]) {
        let r = ratio(&self.p[2], u, u.th.res);
        (std::array::from_fn(|i| ota_gm(&self.p[i], u) / r), std::array::from_fn(|i| 1e-4 + if self.trimmed { 0.0 } else { 0.6 * self.p[i].state(u.env, u.th.q1, 0.0).aux[0].abs() }))
    }
}
impl BlockImpl for Crossfade {
    parts_impl!(3);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        (self.gain, self.bleed) = self.derive(u);
        self.mix = k[0];
        self.cv_amt = k[1];
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, _c: &Ctx) {
        for s in 0..n {
            let m = (self.mix + i[2][s] * self.cv_amt * 0.1).clamp(0.0, 1.0);
            o[0][s] = i[0][s] * ((1.0 - m) * self.gain[0] + self.bleed[0]) + i[1][s] * (m * self.gain[1] + self.bleed[1]);
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        let (_, b) = self.derive(u);
        1e6 * b[0].max(b[1])
    }
    fn trim(&mut self, _u: &Upd, _k: &[f32; MAXK]) {
        self.trimmed = true;
    }
}

// ---- PAN: one pot between two outputs, equal power. Two resistors that are not equal move the centre ----
#[derive(Clone)]
pub struct Pan {
    path: u32,
    p: [Part; 3],
    wiper: Wiper,
    pos: f32,
    gain: [f32; 2],
}
impl Pan {
    pub fn new(serial: u32, path: u32) -> Pan {
        let g = Grade::Standard;
        Pan { path, p: [pt(PartKind::Pot, g, 10e3, serial, path, 270), pt(PartKind::ResistorMetal, g, 10e3, serial, path, 271), pt(PartKind::ResistorMetal, g, 10e3, serial, path, 272)], wiper: Wiper::new(), pos: 0.5, gain: [1.0; 2] }
    }
    fn derive(&self, u: &Upd) -> [f32; 2] {
        std::array::from_fn(|i| 1.0 / ratio(&self.p[1 + i], u, u.th.res))
    }
}
impl BlockImpl for Pan {
    parts_impl!(3);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        self.gain = self.derive(u);
        self.pos = taper(&self.p[0], u, self.wiper.follow(k[0], pot_backlash(self.p[0].wear_eff(u.env.age))));
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, _c: &Ctx) {
        for s in 0..n {
            let a = (self.pos + i[1][s] * 0.1).clamp(0.0, 1.0) * FRAC_PI_2;
            o[0][s] = i[0][s] * a.cos() * self.gain[0];
            o[1][s] = i[0][s] * a.sin() * self.gain[1];
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        let g = self.derive(u);
        let a = taper(&self.p[0], u, 0.5) * FRAC_PI_2;
        20.0 * (a.sin() * g[1] / (a.cos() * g[0])).log10()
    }
}

// ---- the bucket-brigade line, shared by DELAY-BBD, CHORUS-BBD and FLANGE ----
/// Charge lost per bucket transfer in a new chip (a fraction), and how many times worse a worn-out one is. Assumed:
/// typical of the published figures for such chips, not measured on one.
pub const BBD_LOSS_PER_STAGE: f32 = 1e-4;
pub const BBD_LOSS_WEAR: f32 = 20.0;
/// The line's own noise and clock ripple under a 5 V signal when new, in decibels, and how much a worn-out chip adds. Assumed.
pub const BBD_NOISE_DB: f32 = -70.0;
pub const BBD_NOISE_WEAR_DB: f32 = 12.0;
pub const BBD_BLEED_DB: f32 = -70.0;
pub const BBD_BLEED_WEAR_DB: f32 = 30.0;
/// Bucket transfers per audio sample at most (bounds the inner loop; it sets the shortest delay a line can make).
pub const BBD_MAX_TICKS: f32 = 8.0;

/// What a line needs to run, worked out from its parts at control rate.
#[derive(Clone, Copy, Debug)]
pub struct BbdCo {
    /// bucket transfers per second: the delay is `stages / f_tick`
    pub f_tick: f32,
    /// one-pole coefficient of the two filters before and the two after the line
    pub k_filt: f32,
    /// how much of a bucket's charge stays behind over the whole line, 0..0.9
    pub loss: f32,
    pub noise_v: f32,
    pub bleed_v: f32,
    /// the compander's attack and release coefficients; zero attack means the line has no compander
    pub k_att: f32,
    pub k_rel: f32,
}
impl BbdCo {
    /// `chip` is the bucket chip (its wear sets loss, noise and clock bleed), `delay_s` the delay asked for,
    /// `clock` the clock's timing error (capacitor over nominal: a bigger one is a slower clock and a longer delay),
    /// `corner_hz` the corner of the filters around the line, `compander_tau` the compander's time scale over nominal (0: none).
    pub fn new(chip: &Part, u: &Upd, stages: usize, delay_s: f32, clock: f32, corner_hz: f32, compander_tau: f32) -> BbdCo {
        let w = chip.wear_eff(u.env.age);
        let db = |d: f32| 5.0 * 10f32.powf(d / 20.0);
        let coef = |tau: f32| 1.0 - (-1.0 / (tau.max(1e-5) * u.sr)).exp();
        BbdCo {
            f_tick: (stages as f32 / (delay_s * clock).max(1e-5)).min(BBD_MAX_TICKS * u.sr),
            k_filt: 1.0 - (-TAU * corner_hz.min(0.45 * u.sr) / u.sr).exp(),
            loss: (stages as f32 * BBD_LOSS_PER_STAGE * (1.0 + BBD_LOSS_WEAR * w)).min(0.9),
            noise_v: db(BBD_NOISE_DB + BBD_NOISE_WEAR_DB * w) * u.env.chaos,
            bleed_v: db(BBD_BLEED_DB + BBD_BLEED_WEAR_DB * w),
            k_att: if compander_tau > 0.0 { coef(0.002 * compander_tau) } else { 0.0 },
            k_rel: coef(0.020 * compander_tau.max(1e-3)),
        }
    }
    /// The delay this line makes, seconds.
    pub fn delay_s(&self, stages: usize) -> f32 {
        stages as f32 / self.f_tick
    }
}

/// A line of buckets clocked at `f_tick`: every clock tick the charge moves one bucket on. The signal is sampled at
/// the clock rate, so a slow clock (a long delay) has a narrow band and images, exactly as the chip does.
#[derive(Clone)]
pub struct Bbd {
    buf: Vec<f32>,
    w: usize,
    phase: f32,
    prev_in: f32,
    out: [f32; 2],
    lag: f32,
    fin: [f32; 2],
    fout: [f32; 2],
    env: [f32; 2],
    hiss: Hiss,
}
impl Bbd {
    pub fn new(stages: usize, seed: u32) -> Bbd {
        Bbd { buf: vec![0.0; stages], w: 0, phase: 0.0, prev_in: 0.0, out: [0.0; 2], lag: 0.0, fin: [0.0; 2], fout: [0.0; 2], env: [0.0; 2], hiss: Hiss::new(seed) }
    }
    pub fn stages(&self) -> usize {
        self.buf.len()
    }
    pub fn clear(&mut self) {
        self.buf.fill(0.0);
        (self.out, self.fin, self.fout, self.env, self.lag, self.prev_in) = ([0.0; 2], [0.0; 2], [0.0; 2], [0.0; 2], 0.0, 0.0);
    }
    /// One audio sample through the line. Allocates nothing; the inner loop runs at most `BBD_MAX_TICKS` times.
    #[inline]
    pub fn step(&mut self, x: f32, co: &BbdCo, sr: f32) -> f32 {
        // the filter that keeps what the clock cannot carry out of the line
        self.fin[0] = flush(self.fin[0] + (x - self.fin[0]) * co.k_filt);
        self.fin[1] = flush(self.fin[1] + (self.fin[0] - self.fin[1]) * co.k_filt);
        let mut v = self.fin[1];
        let compand = co.k_att > 0.0;
        if compand {
            // 2:1 compressor: the gain is one over the root of the level
            let a = v.abs() / 5.0;
            self.env[0] = flush(self.env[0] + (a - self.env[0]) * if a > self.env[0] { co.k_att } else { co.k_rel });
            v /= self.env[0].max(0.003).sqrt();
        }
        // the buckets saturate softly
        let v = 7.0 * (v / 7.0).tanh();
        let inc = co.f_tick / sr;
        let n = self.buf.len();
        let mut at = (1.0 - self.phase) / inc;
        while at < 1.0 {
            // what the input was at the moment of this tick, a little of the last bucket's charge left behind
            let now = self.prev_in + (v - self.prev_in) * at;
            self.lag = flush(self.lag + (now - self.lag) * (1.0 - co.loss));
            self.buf[self.w] = self.lag + co.noise_v * self.hiss.gauss();
            self.w = (self.w + 1) % n;
            self.out = [self.out[1], self.buf[self.w]];
            at += 1.0 / inc;
        }
        self.phase = (self.phase + inc).fract();
        self.prev_in = v;
        // a fast clock is smoothed by the output filter anyway; a slow one holds each bucket, steps and all
        let y = if inc >= 1.0 { self.out[0] + (self.out[1] - self.out[0]) * self.phase } else { self.out[1] };
        self.fout[0] = flush(self.fout[0] + (y - self.fout[0]) * co.k_filt);
        self.fout[1] = flush(self.fout[1] + (self.fout[0] - self.fout[1]) * co.k_filt);
        let mut y = self.fout[1];
        if compand {
            // the expander undoes the compressor, and turns the line's noise down with the signal
            let a = y.abs() / 5.0;
            self.env[1] = flush(self.env[1] + (a - self.env[1]) * if a > self.env[1] { co.k_att } else { co.k_rel });
            y *= self.env[1];
        }
        // the clock gets into the output through the board, whatever the filters do
        if inc < 0.45 {
            y += co.bleed_v * (TAU * self.phase).sin();
        }
        y
    }
}

// ---- DELAY-BBD: 1024 buckets, a compander around them, feedback ----
pub const DELAY_STAGES: usize = 1024;
/// The corner of the delay's filters with nominal parts, Hz.
pub const DELAY_CORNER_HZ: f32 = 5000.0;
#[derive(Clone)]
pub struct DelayBbd {
    path: u32,
    p: [Part; 5],
    line: Bbd,
    co: BbdCo,
    fb: f32,
    mix: f32,
    wet: f32,
}
impl DelayBbd {
    pub fn new(serial: u32, path: u32) -> DelayBbd {
        let g = Grade::Standard;
        let p = [
            pt(PartKind::Ota, g, 1.0, serial, path, 280),
            pt(PartKind::CapFilm, g, 100e-12, serial, path, 281),
            pt(PartKind::CapElectro, g, 1e-6, serial, path, 282),
            pt(PartKind::ResistorMetal, g, 10e3, serial, path, 283),
            pt(PartKind::CapFilm, g, 3.3e-9, serial, path, 284),
        ];
        let line = Bbd::new(DELAY_STAGES, serial ^ path ^ 0xBBD0);
        DelayBbd { path, p, line, co: BbdCo { f_tick: 10_000.0, k_filt: 0.5, loss: 0.1, noise_v: 0.0, bleed_v: 0.0, k_att: 0.1, k_rel: 0.01 }, fb: 0.0, mix: 0.5, wet: 0.0 }
    }
    /// The delay the TIME knob asks for, seconds.
    pub fn knob_delay(k: f32) -> f32 {
        exp_map(k, 0.005, 0.34)
    }
    pub fn derive(&self, u: &Upd, k: &[f32; MAXK]) -> BbdCo {
        let r = |i: usize| ratio(&self.p[i], u, u.th.res);
        BbdCo::new(&self.p[0], u, DELAY_STAGES, DelayBbd::knob_delay(k[0]), r(1), DELAY_CORNER_HZ / (r(3) * r(4)), r(2))
    }
}
impl BlockImpl for DelayBbd {
    parts_impl!(5);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        self.co = self.derive(u, k);
        self.fb = k[1] * 0.95;
        self.mix = k[2];
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        let mut co = self.co;
        // the TIME input speeds the clock up or slows it down, an octave per 5 V
        co.f_tick = (co.f_tick * (-i[1][n - 1] * 0.2).exp2()).min(BBD_MAX_TICKS * c.sr);
        for s in 0..n {
            let x = i[0][s];
            self.wet = self.line.step(x + self.fb * self.wet, &co, c.sr);
            o[0][s] = x * (1.0 - self.mix) + self.wet * self.mix;
            o[1][s] = self.wet;
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        100.0 * (ratio(&self.p[1], u, u.th.res) - 1.0)
    }
    fn reset(&mut self) {
        self.line.clear();
        self.wet = 0.0;
    }
}

// ---- CHORUS-BBD: two short lines swept in opposite directions by one slow triangle, one to each side ----
pub const CHORUS_STAGES: usize = 512;
pub const CHORUS_CENTRE_S: f32 = 0.006;
#[derive(Clone)]
pub struct ChorusBbd {
    path: u32,
    p: [Part; 5],
    line: [Bbd; 2],
    co: [BbdCo; 2],
    lfo: f32,
    lfo_scale: f32,
    clock: f32,
    rate: f32,
    depth: f32,
    mix: f32,
}
impl ChorusBbd {
    pub fn new(serial: u32, path: u32) -> ChorusBbd {
        let g = Grade::Standard;
        let p = [
            pt(PartKind::Ota, g, 1.0, serial, path, 290),
            pt(PartKind::Ota, g, 1.0, serial, path, 291),
            pt(PartKind::CapFilm, g, 100e-12, serial, path, 292),
            pt(PartKind::CapFilm, g, 1e-6, serial, path, 293),
            pt(PartKind::ResistorMetal, g, 10e3, serial, path, 294),
        ];
        let co = BbdCo { f_tick: 85_000.0, k_filt: 0.8, loss: 0.05, noise_v: 0.0, bleed_v: 0.0, k_att: 0.0, k_rel: 0.0 };
        ChorusBbd { path, p, line: [Bbd::new(CHORUS_STAGES, serial ^ path ^ 0xC401), Bbd::new(CHORUS_STAGES, serial ^ path ^ 0xC402)], co: [co; 2], lfo: 0.0, lfo_scale: 1.0, clock: 1.0, rate: 0.3, depth: 0.5, mix: 0.5 }
    }
}
impl BlockImpl for ChorusBbd {
    parts_impl!(5);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        let r = |i: usize| ratio(&self.p[i], u, u.th.res);
        self.clock = r(2);
        self.lfo_scale = 1.0 / r(3);
        for l in 0..2 {
            self.co[l] = BbdCo::new(&self.p[l], u, CHORUS_STAGES, CHORUS_CENTRE_S, self.clock, 12_000.0 / r(4), 0.0);
        }
        self.rate = k[0];
        self.depth = k[1];
        self.mix = k[2];
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        self.lfo = (self.lfo + n as f32 * exp_map(self.rate, 0.1, 8.0) * self.lfo_scale / c.sr).fract();
        let tri = 4.0 * (self.lfo - 0.5).abs() - 1.0;
        let mut co = self.co;
        for (l, sign) in [(0, 1.0), (1, -1.0)] {
            // the triangle moves each line's delay half its centre value either way at full depth
            co[l].f_tick = (co[l].f_tick / (1.0 + 0.5 * self.depth * tri * sign)).min(BBD_MAX_TICKS * c.sr);
        }
        for s in 0..n {
            let x = i[0][s];
            o[0][s] = x * (1.0 - self.mix) + self.line[0].step(x, &co[0], c.sr) * self.mix;
            o[1][s] = x * (1.0 - self.mix) + self.line[1].step(x, &co[1], c.sr) * self.mix;
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        100.0 * (ratio(&self.p[2], u, u.th.res) - 1.0)
    }
    fn reset(&mut self) {
        self.line[0].clear();
        self.line[1].clear();
    }
}

// ---- FLANGE: one very short line against the dry signal, with feedback: a comb that can be swept ----
pub const FLANGE_STAGES: usize = 256;
#[derive(Clone)]
pub struct Flange {
    path: u32,
    p: [Part; 3],
    line: Bbd,
    co: BbdCo,
    cv_amt: f32,
    fb: f32,
    mix: f32,
    wet: f32,
}
impl Flange {
    pub fn new(serial: u32, path: u32) -> Flange {
        let g = Grade::Standard;
        let p = [pt(PartKind::Ota, g, 1.0, serial, path, 300), pt(PartKind::CapFilm, g, 47e-12, serial, path, 301), pt(PartKind::ResistorMetal, g, 10e3, serial, path, 302)];
        Flange { path, p, line: Bbd::new(FLANGE_STAGES, serial ^ path ^ 0xF1A6), co: BbdCo { f_tick: 100_000.0, k_filt: 0.8, loss: 0.02, noise_v: 0.0, bleed_v: 0.0, k_att: 0.0, k_rel: 0.0 }, cv_amt: 0.0, fb: 0.0, mix: 0.5, wet: 0.0 }
    }
    /// The delay the MANUAL knob asks for, seconds.
    pub fn knob_delay(k: f32) -> f32 {
        exp_map(k, 0.0007, 0.010)
    }
}
impl BlockImpl for Flange {
    parts_impl!(3);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        self.co = BbdCo::new(&self.p[0], u, FLANGE_STAGES, Flange::knob_delay(k[0]), ratio(&self.p[1], u, u.th.res), 14_000.0, 0.0);
        self.cv_amt = k[1];
        self.fb = k[2] * 0.9 / ratio(&self.p[2], u, u.th.res);
        self.mix = k[3];
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        let mut co = self.co;
        co.f_tick = (co.f_tick * (i[1][n - 1] * self.cv_amt * 0.4).exp2()).min(BBD_MAX_TICKS * c.sr);
        for s in 0..n {
            let x = i[0][s];
            self.wet = self.line.step(x + self.fb * self.wet, &co, c.sr);
            o[0][s] = x * (1.0 - self.mix) + self.wet * self.mix;
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        100.0 * (ratio(&self.p[1], u, u.th.res) - 1.0)
    }
    fn reset(&mut self) {
        self.line.clear();
        self.wet = 0.0;
    }
}
