//! Catalogue blocks 13 to 17: the drum voices (KICK-T, SNARE-2T, METAL-6, HI-HAT, CLAP-4). Original designs after
//! the textbook circuits of analog drum machines: damped resonators pinged by a pulse, gated noise, a cluster of
//! square oscillators. One of each for the whole patch (they are not copied per voice), so a clock can play them
//! with no key held.
use super::blocks::*;
use super::blocks5::{flush, k_of, parts_impl, ratio, Loop2, Trig};
use super::model::noise::Hiss;
use super::model::{Grade, Part, PartKind};
use std::f32::consts::PI;

const RAIL_V: f32 = 13.5;
/// The trigger pulse every voice makes from the edge of its gate, seconds.
pub const PING_S: f32 = 0.001;
/// How loud a hit is for the volts on ACCENT: a quarter with none, full with 10 V.
#[inline]
fn accent(v: f32) -> f32 {
    0.25 + 0.075 * v.clamp(0.0, 10.0)
}
#[inline]
fn g_small(hz: f32, sr: f32) -> f32 {
    let w = PI * hz.min(0.2 * sr) / sr;
    w * (1.0 + w * w / 3.0)
}

// ---- KICK-T: a bridged-T network round an amplifier: a damped resonator. A pulse pings it, and while the pulse
// lasts the network is tuned higher, so the note starts sharp and settles ----
/// The settled pitch with TUNE in the middle and nominal parts, hertz.
pub const KICK_HZ: f32 = 55.0;
/// How much higher the resonator is tuned at the moment of the trigger, and how fast that lets go. Assumed.
pub const KICK_SWEEP: f32 = 0.8;
pub const KICK_SWEEP_S: f32 = 0.010;
#[derive(Clone)]
pub struct KickT {
    path: u32,
    p: [Part; 4],
    sv: Loop2,
    trig: Trig,
    ping: f32,
    amp: f32,
    sweep: f32,
    click: f32,
    last: f32,
    hz: f32,
    damp: f32,
    click_hz: f32,
    click_gain: f32,
}
impl KickT {
    pub fn new(serial: u32, path: u32) -> KickT {
        let c = |k: u32| pt(PartKind::CapFilm, Grade::Cheap, 15e-9, serial, path, k);
        KickT {
            path,
            p: [c(600), c(601), pt(PartKind::ResistorCarbon, Grade::Standard, 1e6, serial, path, 602), pt(PartKind::Bjt, Grade::Standard, 1.0, serial, path, 603)],
            sv: Loop2::default(),
            trig: Trig::default(),
            ping: 0.0,
            amp: 0.0,
            sweep: 0.0,
            click: 0.0,
            last: 0.0,
            hz: KICK_HZ,
            damp: 0.1,
            click_hz: 2000.0,
            click_gain: 1.0,
        }
    }
    /// The Q the DECAY knob asks for: the -60 dB time is 2.2 Q / f.
    pub fn knob_q(k: f32) -> f32 {
        exp_map(k, 2.0, 40.0)
    }
    /// (the pitch over the knob's, what the feedback resistor's error takes off the damping, the click's level).
    /// The pitch is 1 / (2 pi R sqrt(C1 C2)); the feedback resistor sets how close the loop is to singing.
    pub fn derive(&self, u: &Upd) -> (f32, f32, f32) {
        let caps = (ratio(&self.p[0], u, 0.0) * ratio(&self.p[1], u, 0.0)).sqrt();
        (1.0 / caps, 0.5 * (ratio(&self.p[2], u, 0.0) - 1.0), 1.0 - 0.5 * self.p[3].wear_eff(u.env.age))
    }
}
impl BlockImpl for KickT {
    parts_impl!(4);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        let (f, fb, click) = self.derive(u);
        let tune = (k[2] - 0.5).exp2();
        self.hz = KICK_HZ * tune * f;
        // the tuning resistor is in the network too: a higher note is a shorter one
        self.damp = (tune.sqrt() / KickT::knob_q(k[1]) - fb).max(-0.01);
        self.click_hz = exp_map(k[0], 200.0, 8000.0);
        self.click_gain = (0.2 + 0.8 * k[0]) * click;
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        let hz = self.hz * i[2][n - 1].clamp(-4.0, 4.0).exp2();
        let (kc, ks) = (k_of(1.0 / (2.0 * PI * self.click_hz), c.sr), k_of(KICK_SWEEP_S, c.sr));
        let len = PING_S * c.sr;
        for s in 0..n {
            if self.trig.rose(i[0][s]) {
                self.ping = len;
                self.amp = accent(i[1][s]);
                self.sweep = 1.0;
            }
            let pulse = if self.ping > 0.0 { 10.0 * self.amp } else { 0.0 };
            self.ping -= 1.0;
            self.sweep -= self.sweep * ks;
            let g = g_small(hz * (1.0 + KICK_SWEEP * self.sweep), c.sr);
            // a loop that has tipped over into singing is held by the amplifier's rails: over 6 V it is damped
            let (_, bp, _) = self.sv.tick(pulse * 2.0, g, self.damp + 0.05 * (self.last.abs() - 6.0).max(0.0));
            self.last = bp;
            self.click = flush(self.click + (pulse - self.click) * kc);
            o[0][s] = (bp + self.click_gain * 0.6 * self.click).clamp(-RAIL_V, RAIL_V);
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        1200.0 * self.derive(u).0.log2()
    }
    fn reset(&mut self) {
        (self.sv, self.trig, self.ping, self.sweep, self.click) = (Loop2::default(), Trig::default(), 0.0, 0.0, 0.0);
    }
}

// ---- SNARE-2T: two bridged-T resonators for the shell's two modes, and a burst of high-passed noise for the
// wires ----
pub const SNARE_HZ: [f32; 2] = [180.0, 330.0];
/// The Q of the two modes, and the corner the noise is high-passed at, hertz.
pub const SNARE_Q: f32 = 9.0;
pub const SNARE_HP_HZ: f32 = 1800.0;
#[derive(Clone)]
pub struct Snare2T {
    path: u32,
    p: [Part; 5],
    sv: [Loop2; 2],
    trig: Trig,
    ping: f32,
    amp: f32,
    env: f32,
    hp: f32,
    hiss: Hiss,
    hz: [f32; 2],
    mix: [f32; 2],
    noise: f32,
    noise_s: f32,
    hp_hz: f32,
}
impl Snare2T {
    pub fn new(serial: u32, path: u32) -> Snare2T {
        let g = Grade::Cheap;
        Snare2T {
            path,
            p: [pt(PartKind::CapFilm, g, 10e-9, serial, path, 610), pt(PartKind::CapFilm, g, 5.6e-9, serial, path, 611), pt(PartKind::Bjt, Grade::Standard, 1.0, serial, path, 612), pt(PartKind::CapCeramic, Grade::Standard, 2.2e-9, serial, path, 613), pt(PartKind::Ota, Grade::Standard, 1.0, serial, path, 614)],
            sv: [Loop2::default(); 2],
            trig: Trig::default(),
            ping: 0.0,
            amp: 0.0,
            env: 0.0,
            hp: 0.0,
            hiss: Hiss::new(serial ^ path ^ 0x54A2),
            hz: SNARE_HZ,
            mix: [0.5; 2],
            noise: 0.3,
            noise_s: 0.1,
            hp_hz: SNARE_HP_HZ,
        }
    }
    /// (the two modes' pitch over nominal, the noise's level, the high-pass corner over nominal). Each mode has
    /// its own capacitor, so the interval between them is each unit's own; a tired noise transistor is quieter.
    pub fn derive(&self, u: &Upd) -> ([f32; 2], f32, f32) {
        let vca = 1.0 + 0.25 * (self.p[4].state(u.env, u.th.q1, 0.0).value - 1.0);
        ([1.0 / ratio(&self.p[0], u, 0.0), 1.0 / ratio(&self.p[1], u, 0.0)], vca * (1.0 - 0.6 * self.p[2].wear_eff(u.env.age)), 1.0 / ratio(&self.p[3], u, 0.0))
    }
    /// The noise's share for a SNAPPY setting: 30 dB from one end to the other.
    pub fn knob_noise(k: f32) -> f32 {
        exp_map(k, 0.03, 1.0)
    }
}
impl BlockImpl for Snare2T {
    parts_impl!(5);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        let (f, level, hp) = self.derive(u);
        let tune = (k[2] - 0.5).exp2();
        self.hz = [SNARE_HZ[0] * tune * f[0], SNARE_HZ[1] * tune * f[1]];
        self.mix = [1.0 - k[0], k[0]];
        self.noise = Snare2T::knob_noise(k[1]) * level;
        self.noise_s = exp_map(k[1], 0.04, 0.25);
        self.hp_hz = SNARE_HP_HZ * hp;
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        let g = [g_small(self.hz[0], c.sr), g_small(self.hz[1], c.sr)];
        let (ke, kh) = (k_of(self.noise_s, c.sr), k_of(1.0 / (2.0 * PI * self.hp_hz), c.sr));
        let len = PING_S * c.sr;
        for s in 0..n {
            if self.trig.rose(i[0][s]) {
                self.ping = len;
                self.amp = accent(i[1][s]);
                self.env = self.amp;
            }
            // (a raised-cosine pulse: the shell is struck, not switched)
            let pulse = if self.ping > 0.0 { 10.0 * self.amp * (1.0 - (2.0 * PI * self.ping / len).cos()) } else { 0.0 };
            self.ping -= 1.0;
            let shell = self.mix[0] * self.sv[0].tick(pulse * 1.5, g[0], 1.0 / SNARE_Q).1 + self.mix[1] * self.sv[1].tick(pulse, g[1], 1.0 / SNARE_Q).1;
            self.env = flush(self.env - self.env * ke);
            let wires = 5.0 * self.hiss.gauss() * self.env * self.noise;
            self.hp = flush(self.hp + (wires - self.hp) * kh);
            o[0][s] = (0.5 * shell + (wires - self.hp)).clamp(-RAIL_V, RAIL_V);
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        // the interval between the two modes against the design's, cents
        let f = self.derive(u).0;
        1200.0 * (f[1] / f[0]).log2()
    }
    fn reset(&mut self) {
        (self.sv, self.trig, self.ping, self.env, self.hp) = ([Loop2::default(); 2], Trig::default(), 0.0, 0.0, 0.0);
    }
}

// ---- METAL-6: six square oscillators (a logic inverter, a resistor and a capacitor each) at ratios that share no
// small whole numbers, added up and passed through two band-pass filters ----
/// The six pitches with nominal parts, hertz: chosen so that no two are within 2.5 % of a ratio of whole numbers
/// up to 6.
pub const METAL_HZ: [f32; 6] = [333.1, 526.4, 598.0, 683.8, 958.0, 1106.7];
/// The centres of the two band-pass filters, hertz.
pub const METAL_BAND_HZ: [f32; 2] = [3500.0, 7000.0];
#[derive(Clone)]
pub struct Metal6 {
    path: u32,
    p: [Part; 8],
    phase: [f32; 6],
    bp: [Loop2; 2],
    hz: [f32; 6],
    band: [f32; 2],
    tune: f32,
    spread: f32,
    damp: f32,
}
impl Metal6 {
    pub fn new(serial: u32, path: u32) -> Metal6 {
        let r = |k: u32| pt(PartKind::ResistorCarbon, Grade::Cheap, 100e3, serial, path, k);
        let c = |nominal: f32, k: u32| pt(PartKind::CapCeramic, Grade::Standard, nominal, serial, path, k);
        Metal6 { path, p: [r(620), r(621), r(622), r(623), r(624), r(625), c(1e-9, 626), c(470e-12, 627)], phase: [0.0, 0.3, 0.6, 0.1, 0.8, 0.45], bp: [Loop2::default(); 2], hz: METAL_HZ, band: METAL_BAND_HZ, tune: 1.0, spread: 1.0, damp: 0.3 }
    }
    /// The six pitches a SPREAD setting gives, hertz, before the parts move them: the set pulled toward its
    /// lowest note or pushed away from it.
    pub fn pitches(spread: f32) -> [f32; 6] {
        std::array::from_fn(|j| METAL_HZ[0] * (METAL_HZ[j] / METAL_HZ[0]).powf(0.5 + spread.clamp(0.0, 1.0)))
    }
    /// (each oscillator's pitch over nominal, the two filters' centres over nominal)
    pub fn derive(&self, u: &Upd) -> ([f32; 6], [f32; 2]) {
        (std::array::from_fn(|j| 1.0 / ratio(&self.p[j], u, 0.0)), [1.0 / ratio(&self.p[6], u, 0.0), 1.0 / ratio(&self.p[7], u, 0.0)])
    }
}
impl BlockImpl for Metal6 {
    parts_impl!(8);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        let (f, band) = self.derive(u);
        let set = Metal6::pitches(k[0]);
        self.tune = (2.0 * (k[1] - 0.5)).exp2();
        self.hz = std::array::from_fn(|j| set[j] * f[j]);
        self.band = [METAL_BAND_HZ[0] * band[0], METAL_BAND_HZ[1] * band[1]];
        self.damp = 1.0 / exp_map(k[2], 1.0, 8.0);
        self.spread = k[0];
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        // the SPREAD input moves the six apart or together, a tenth of the knob's travel per volt
        let cv = i[0][n - 1];
        let hz: [f32; 6] = if cv == 0.0 {
            self.hz
        } else {
            let (now, was) = (Metal6::pitches(self.spread + 0.1 * cv), Metal6::pitches(self.spread));
            std::array::from_fn(|j| self.hz[j] * now[j] / was[j])
        };
        let inc: [f32; 6] = std::array::from_fn(|j| (hz[j] * self.tune / c.sr).min(0.25));
        let g = [g_small(self.band[0], c.sr), g_small(self.band[1], c.sr)];
        for s in 0..n {
            let mut raw = 0.0;
            for j in 0..6 {
                let mut ph = self.phase[j] + inc[j];
                if ph >= 1.0 {
                    ph -= 1.0;
                }
                self.phase[j] = ph;
                // a square, with its two edges rounded over one sample so they do not fold back
                let mut v = if ph < 0.5 { 1.0 } else { -1.0 };
                let d = inc[j];
                if ph < d {
                    let t = ph / d;
                    v += 2.0 * t - t * t - 1.0;
                } else if ph > 1.0 - d {
                    let t = (ph - 1.0) / d;
                    v += t * t + 2.0 * t + 1.0;
                }
                let h = if ph >= 0.5 { ph - 0.5 } else { ph + 0.5 };
                if h < d {
                    let t = h / d;
                    v -= 2.0 * t - t * t - 1.0;
                } else if h > 1.0 - d {
                    let t = (h - 1.0) / d;
                    v -= t * t + 2.0 * t + 1.0;
                }
                raw += v;
            }
            let raw = raw * (5.0 / 6.0) * c.rail;
            o[0][s] = (3.0 * self.damp.sqrt() * self.bp[0].tick(raw, g[0], self.damp).1).clamp(-RAIL_V, RAIL_V);
            o[1][s] = (4.0 * self.damp.sqrt() * self.bp[1].tick(raw, g[1], self.damp).1).clamp(-RAIL_V, RAIL_V);
            o[2][s] = raw;
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        // how far the worst of the six is off its design pitch, percent
        self.derive(u).0.iter().map(|f| 100.0 * (f - 1.0)).fold(0.0f32, |m, e| if e.abs() > m.abs() { e } else { m })
    }
    fn reset(&mut self) {
        self.bp = [Loop2::default(); 2];
    }
}

// ---- HI-HAT: two capacitors that set how long a transistor lets the metal through, a high-pass after it. The
// closed trigger empties the open capacitor ----
/// The -40 dB times of the closed and the open hat with DECAY in the middle and nominal parts, seconds.
pub const HAT_CLOSED_S: f32 = 0.080;
pub const HAT_OPEN_S: f32 = 0.700;
/// How fast a full CHOKE empties the open capacitor (time constant, seconds), and the level of the metal that
/// gets through a shut transistor, new and worn out, decibels. Assumed.
pub const HAT_CHOKE_S: f32 = 0.002;
pub const HAT_BLEED_DB: f32 = -66.0;
pub const HAT_BLEED_WEAR_DB: f32 = 20.0;
#[derive(Clone)]
pub struct HiHat {
    path: u32,
    p: [Part; 3],
    trig: [Trig; 2],
    open: f32,
    closed: f32,
    choking: bool,
    hp: [f32; 2],
    open_s: f32,
    closed_s: f32,
    choke: f32,
    bleed: f32,
    hp_hz: f32,
}
impl HiHat {
    pub fn new(serial: u32, path: u32) -> HiHat {
        let g = Grade::Standard;
        HiHat {
            path,
            p: [pt(PartKind::CapElectro, g, 1e-6, serial, path, 630), pt(PartKind::Bjt, g, 1.0, serial, path, 631), pt(PartKind::CapCeramic, g, 2.2e-9, serial, path, 632)],
            trig: [Trig::default(); 2],
            open: 0.0,
            closed: 0.0,
            choking: false,
            hp: [0.0; 2],
            open_s: HAT_OPEN_S,
            closed_s: HAT_CLOSED_S,
            choke: 1.0,
            bleed: 0.0005,
            hp_hz: 6000.0,
        }
    }
    /// (the envelope capacitor over nominal, the bleed as a ratio, the high-pass corner over nominal). A dried-out
    /// electrolytic is a smaller one: the open hat gets shorter.
    pub fn derive(&self, u: &Upd) -> (f32, f32, f32) {
        (ratio(&self.p[0], u, 0.0), 10f32.powf((HAT_BLEED_DB + HAT_BLEED_WEAR_DB * self.p[1].wear_eff(u.env.age)) / 20.0), 1.0 / ratio(&self.p[2], u, 0.0))
    }
    /// The open envelope now, 0..1 (what the closed trigger empties).
    pub fn open_env(&self) -> f32 {
        self.open
    }
}
impl BlockImpl for HiHat {
    parts_impl!(3);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        let (cap, bleed, hp) = self.derive(u);
        let decay = (2.0 * (k[0] - 0.5)).exp2() * cap;
        // (-40 dB is 4.6 time constants)
        self.open_s = HAT_OPEN_S * decay / 4.605;
        self.closed_s = HAT_CLOSED_S * decay.sqrt() / 4.605;
        self.hp_hz = exp_map(k[1], 2000.0, 12_000.0) * hp;
        self.choke = k[2];
        self.bleed = bleed;
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        let (ko, kc, kh) = (k_of(self.open_s, c.sr), k_of(self.closed_s, c.sr), k_of(1.0 / (2.0 * PI * self.hp_hz), c.sr));
        // a full CHOKE empties the capacitor in milliseconds; none leaves the open hat ringing under the closed one
        let kx = k_of(HAT_CHOKE_S / self.choke.max(1e-3), c.sr);
        for s in 0..n {
            let amp = accent(i[3][s]);
            if self.trig[0].rose(i[1][s]) {
                self.closed = amp;
                self.choking = true;
            }
            if self.trig[1].rose(i[2][s]) {
                self.open = amp;
                self.choking = false;
            }
            self.open = flush(self.open - self.open * if self.choking { kx.max(ko) } else { ko });
            self.closed = flush(self.closed - self.closed * kc);
            let x = i[0][s] * (self.open + self.closed + self.bleed);
            // two poles of high-pass
            self.hp[0] = flush(self.hp[0] + (x - self.hp[0]) * kh);
            let y = x - self.hp[0];
            self.hp[1] = flush(self.hp[1] + (y - self.hp[1]) * kh);
            o[0][s] = (1.5 * (y - self.hp[1])).clamp(-RAIL_V, RAIL_V);
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        1000.0 * HAT_OPEN_S * (self.derive(u).0 - 1.0)
    }
    fn reset(&mut self) {
        (self.trig, self.open, self.closed, self.choking, self.hp) = ([Trig::default(); 2], 0.0, 0.0, false, [0.0; 2]);
    }
}

// ---- CLAP-4: a trigger sets off four bursts of noise close together, the last with a longer tail, through a
// band-pass near 1 kHz ----
/// What the NOISE jack reads when nothing is patched into it: the voice's own noise source is normalled to it.
pub const CLAP_NORMAL_V: f32 = -100.0;
/// The Q of the band-pass.
pub const CLAP_Q: f32 = 2.5;
#[derive(Clone)]
pub struct Clap4 {
    path: u32,
    p: [Part; 5],
    trig: Trig,
    /// samples since the trigger; negative when at rest
    t: f32,
    burst: u32,
    env: f32,
    amp: f32,
    bp: Loop2,
    hiss: Hiss,
    gap_s: f32,
    tail_s: f32,
    hz: f32,
    level: f32,
}
impl Clap4 {
    pub fn new(serial: u32, path: u32) -> Clap4 {
        let g = Grade::Standard;
        Clap4 {
            path,
            p: [pt(PartKind::CapFilm, Grade::Cheap, 100e-9, serial, path, 640), pt(PartKind::ResistorCarbon, g, 100e3, serial, path, 641), pt(PartKind::CapFilm, g, 10e-9, serial, path, 642), pt(PartKind::CapFilm, g, 10e-9, serial, path, 643), pt(PartKind::Bjt, g, 1.0, serial, path, 644)],
            trig: Trig::default(),
            t: -1.0,
            burst: 4,
            env: 0.0,
            amp: 0.0,
            bp: Loop2::default(),
            hiss: Hiss::new(serial ^ path ^ 0xC1A9),
            gap_s: 0.011,
            tail_s: 0.15,
            hz: 1000.0,
            level: 1.0,
        }
    }
    /// The gap between bursts a SPREAD setting asks for, seconds.
    pub fn knob_gap_s(k: f32) -> f32 {
        exp_map(k, 0.005, 0.024)
    }
    /// The band-pass centre a TONE setting asks for, hertz.
    pub fn knob_hz(k: f32) -> f32 {
        exp_map(k, 600.0, 1600.0)
    }
    /// (the burst timing over nominal, the band-pass centre over nominal, the noise source's level)
    pub fn derive(&self, u: &Upd) -> (f32, f32, f32) {
        (ratio(&self.p[0], u, 0.0) * ratio(&self.p[1], u, 0.0), 1.0 / (ratio(&self.p[2], u, 0.0) * ratio(&self.p[3], u, 0.0)).sqrt(), 1.0 - 0.6 * self.p[4].wear_eff(u.env.age))
    }
}
impl BlockImpl for Clap4 {
    parts_impl!(5);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        let (timing, band, level) = self.derive(u);
        self.gap_s = Clap4::knob_gap_s(k[0]) * timing;
        self.tail_s = exp_map(k[1], 0.03, 0.4) * timing;
        self.hz = Clap4::knob_hz(k[2]) * band;
        self.level = level;
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        let gap = self.gap_s * c.sr;
        // a burst falls to a tenth before the next one; the fourth is let ring
        let (kb, kt) = (k_of(self.gap_s / 2.3, c.sr), k_of(self.tail_s, c.sr));
        let g = g_small(self.hz, c.sr);
        for s in 0..n {
            if self.trig.rose(i[0][s]) {
                (self.t, self.burst, self.amp) = (0.0, 0, accent(i[1][s]));
            }
            if self.burst < 4 && self.t >= self.burst as f32 * gap {
                self.env = self.amp;
                self.burst += 1;
            }
            self.t += 1.0;
            self.env = flush(self.env - self.env * if self.burst < 4 { kb } else { kt });
            let src = if i[2][s] == CLAP_NORMAL_V { 5.0 * self.level * self.hiss.gauss() } else { i[2][s] };
            o[0][s] = (3.0 * self.bp.tick(src * self.env, g, 1.0 / CLAP_Q).1 / CLAP_Q).clamp(-RAIL_V, RAIL_V);
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        1000.0 * Clap4::knob_gap_s(0.5) * (self.derive(u).0 - 1.0)
    }
    fn reset(&mut self) {
        (self.trig, self.t, self.burst, self.env, self.bp) = (Trig::default(), -1.0, 4, 0.0, Loop2::default());
    }
}
