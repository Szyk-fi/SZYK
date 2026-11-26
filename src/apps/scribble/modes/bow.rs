//! BOW: the platter is a bow. Its speed is the bow's speed on a physical model, and its direction the bow's.
//!
//! * STRING: a bowed string as a digital waveguide: two delay lines (bow to nut, bow to bridge), a one-pole loss
//!   filter at the bridge, and the stick-slip friction of the bow as a table of the difference between the bow's
//!   speed and the string's (the structure of McIntyre, Schumacher and Woodhouse, as in Cook and Scavone's STK
//!   `Bowed`; written here, not copied).
//! * GLASS and BOWL: bowed banded waveguides (Essl and Cook): one delay line and one narrow band-pass filter for
//!   each mode of the body, all driven by the same friction table. GLASS has the modes of a rubbed glass (1, 2.32,
//!   4.25, 6.63, 9.38); BOWL has six modes of a singing bowl in close pairs, which is where its slow beating comes
//!   from (0.996, 1.0038, 2.979, 2.993, 5.704, 8.998).
//!
//! The pads choose the note (eight steps of the scale); with no pad held the bow is off the string and the sound
//! rings out. HOLD keeps the last note under the bow. DRONE has the motor keep the bow moving at the speed the hand
//! left it. As the note sings the motor adds drag, so the platter pushes back like a bow that has bitten.
//! The right hand over its sensor adds space (a small reverb of four combs and two all-passes).
//!
//! Not judged by ear by anyone yet: the tests check the pitch, that it starts and stops, and that it stays bounded.

use super::super::engine::{glide, glide_k, Io};
use super::super::shared::Shared;
use super::super::sounds::Rng;
use super::*;
use crate::platter::rpm_to_rads;
use std::f32::consts::TAU;
use std::sync::atomic::Ordering::Relaxed;

pub const BODIES: [&str; 3] = ["STRING", "GLASS", "BOWL"];
pub const GRIPS: [&str; 3] = ["SILK", "ROSIN", "GRIT"];
const MAXD: usize = 2048;
const MODES_N: usize = 6;
const GLASS: [f32; MODES_N] = [1.0, 2.32, 4.25, 6.63, 9.38, 0.0];
const BOWL: [f32; MODES_N] = [0.996, 1.0038, 2.979, 2.99329, 5.704, 8.9982];

struct Delay {
    buf: Box<[f32]>,
    w: usize,
    len: f32,
    last: f32,
}

impl Delay {
    fn new() -> Delay {
        Delay { buf: vec![0.0; MAXD].into_boxed_slice(), w: 0, len: 100.0, last: 0.0 }
    }
    fn clear(&mut self) {
        for v in self.buf.iter_mut() {
            *v = 0.0;
        }
        self.last = 0.0;
    }
    /// Writes `x` and gives what was written `len` samples ago.
    #[inline]
    fn tick(&mut self, x: f32) -> f32 {
        self.buf[self.w] = x;
        let len = self.len.clamp(1.0, (MAXD - 2) as f32);
        let at = self.w as f32 + MAXD as f32 - len;
        let i = at as usize;
        let f = at - i as f32;
        let (a, b) = (self.buf[i % MAXD], self.buf[(i + 1) % MAXD]);
        self.w = (self.w + 1) % MAXD;
        self.last = a + (b - a) * f;
        self.last
    }
}

/// The bow's friction: near 1 while the bow and the surface move together (stick), falling fast as they slip.
#[inline]
fn bow_table(delta: f32, slope: f32) -> f32 {
    let x = (delta * slope).abs() + 0.75;
    (1.0 / (x * x * x * x)).min(1.0)
}

struct Band {
    b0: f32,
    a1: f32,
    a2: f32,
    x1: f32,
    x2: f32,
    y1: f32,
    y2: f32,
}

impl Band {
    fn new() -> Band {
        Band { b0: 0.0, a1: 0.0, a2: 0.0, x1: 0.0, x2: 0.0, y1: 0.0, y2: 0.0 }
    }
    /// A two-pole resonance at `hz` with zeros at 0 Hz and half the sample rate, its peak at 1.
    fn tune(&mut self, hz: f32, sr: f32) {
        let r = 1.0 - std::f32::consts::PI * 32.0 / sr;
        self.a1 = -2.0 * r * (TAU * hz / sr).cos();
        self.a2 = r * r;
        self.b0 = 0.5 - 0.5 * r * r;
    }
    #[inline]
    fn tick(&mut self, x: f32) -> f32 {
        let y = self.b0 * (x - self.x2) - self.a1 * self.y1 - self.a2 * self.y2;
        self.x2 = self.x1;
        self.x1 = x;
        self.y2 = self.y1;
        self.y1 = y;
        y
    }
    fn clear(&mut self) {
        (self.x1, self.x2, self.y1, self.y2) = (0.0, 0.0, 0.0, 0.0);
    }
}

/// The reverb the right hand opens: four combs with damping into two all-passes, a little different on each side.
pub struct Space {
    comb: [Delay; 8],
    damp: [f32; 8],
    ap: [Delay; 4],
}

impl Space {
    const COMB: [f32; 4] = [1557.0, 1617.0, 1491.0, 1422.0];
    const AP: [f32; 2] = [225.0, 556.0];
    pub fn new() -> Space {
        let mut s = Space { comb: std::array::from_fn(|_| Delay::new()), damp: [0.0; 8], ap: std::array::from_fn(|_| Delay::new()) };
        for k in 0..8 {
            s.comb[k].len = Self::COMB[k % 4] + if k >= 4 { 23.0 } else { 0.0 };
        }
        for k in 0..4 {
            s.ap[k].len = Self::AP[k % 2] + if k >= 2 { 23.0 } else { 0.0 };
        }
        s
    }
    pub fn clear(&mut self) {
        for d in self.comb.iter_mut().chain(self.ap.iter_mut()) {
            d.clear();
        }
        self.damp = [0.0; 8];
    }
    /// The wet sound of `x`, left and right.
    #[inline]
    pub fn tick(&mut self, x: f32) -> (f32, f32) {
        let mut out = [0.0f32; 2];
        for side in 0..2 {
            let mut y = 0.0;
            for k in 0..4 {
                let i = side * 4 + k;
                let d = &mut self.comb[i];
                let fb = d.last;
                self.damp[i] = fb * 0.8 + self.damp[i] * 0.2;
                y += d.tick(x * 0.25 + self.damp[i] * 0.84);
            }
            for k in 0..2 {
                let d = &mut self.ap[side * 2 + k];
                let buf = d.last;
                let v = d.tick(y + buf * 0.5);
                y = v - (y + buf * 0.5) * 0.5;
            }
            out[side] = y;
        }
        (out[0], out[1])
    }
}

pub struct BowEng {
    neck: Delay,
    bridge: Delay,
    loss: f32,
    modes: [Delay; MODES_N],
    bands: [Band; MODES_N],
    space: Space,
    hz: f32,
    on: f32,
    body: i32,
    tuned: (f32, i32),
    amp: f32,
    mute_g: f32,
    rng: Rng,
}

impl BowEng {
    pub fn new() -> BowEng {
        BowEng { neck: Delay::new(), bridge: Delay::new(), loss: 0.0, modes: std::array::from_fn(|_| Delay::new()), bands: std::array::from_fn(|_| Band::new()), space: Space::new(), hz: 110.0, on: 0.0, body: -1, tuned: (0.0, -1), amp: 0.0, mute_g: 1.0, rng: Rng(0x5EED_B0E5) }
    }
    fn clear(&mut self) {
        self.neck.clear();
        self.bridge.clear();
        self.loss = 0.0;
        for k in 0..MODES_N {
            self.modes[k].clear();
            self.bands[k].clear();
        }
        self.amp = 0.0;
    }
    pub fn panic(&mut self) {
        self.clear();
        self.space.clear();
    }

    fn tune(&mut self, sr: f32) {
        if self.tuned == (self.hz, self.body) {
            return;
        }
        self.tuned = (self.hz, self.body);
        match self.body {
            0 => {
                // the loop is the two delays, one sample for each read of them, and the loss filter's two
                let total = (sr / self.hz - 4.0).max(4.0);
                self.neck.len = total * (1.0 - 0.127);
                self.bridge.len = total * 0.127;
            }
            b => {
                let ratios = if b == 1 { &GLASS } else { &BOWL };
                for k in 0..MODES_N {
                    let f = self.hz * ratios[k];
                    if ratios[k] > 0.0 && f < sr * 0.24 {
                        // the filter's own delay at its peak is nothing; the read of the delay is one sample
                        self.modes[k].len = sr / f - 1.0;
                        self.bands[k].tune(f, sr);
                    } else {
                        self.bands[k].b0 = 0.0;
                    }
                }
            }
        }
    }

    pub fn run(&mut self, sh: &Shared, io: &Io, l: &mut [f32], r: &mut [f32]) {
        let n = l.len();
        let body = sh.get(B_BODY).clamp(0, 2);
        if io.fresh || body != self.body {
            self.clear();
            self.body = body;
            self.tuned = (0.0, -1);
            if io.fresh {
                self.space.clear();
                self.on = 0.0;
            }
        }
        let note = sh.bow_note.load(Relaxed);
        let want_hz = if note >= 0 { 440.0 * 2f32.powf((note as f32 - 69.0) / 12.0) } else { self.hz };
        let pressure = [0.35f32, 0.6, 0.85][sh.get(B_GRIP).clamp(0, 2) as usize];
        let grit = sh.get(B_GRIP) == 2;
        let w33 = rpm_to_rads(RPM_33) as f32;
        let (k_on, k_hz, k_m) = (glide_k(0.02, io.sr), glide_k(0.012, io.sr), glide_k(0.005, io.sr));
        let on_to = if note >= 0 && sh.armed.load(Relaxed) { 1.0 } else { 0.0 };
        let space = (sh.get(B_SPACE) as f32 / 100.0 + sh.hands[1].get()).clamp(0.0, 1.0);
        let mute_to = if sh.bow_mute.load(Relaxed) { 0.0 } else { 1.0 };
        let pole = (0.75 - 0.2 * 22_050.0 / io.sr).clamp(0.3, 0.9);
        let slope_s = 5.0 - 4.0 * pressure;
        let slope_b = 10.0 - 9.0 * pressure;
        let mut amp = self.amp;
        for i in 0..n {
            // the pitch slides to a new note under the bow, as a finger on a string does
            if (want_hz - self.hz).abs() > 0.01 {
                glide(&mut self.hz, want_hz, k_hz);
                if i % 16 == 0 {
                    self.tune(io.sr);
                }
            } else if self.tuned.0 != self.hz || self.tuned.1 != self.body {
                self.hz = want_hz;
                self.tune(io.sr);
            }
            let mut on = glide(&mut self.on, on_to, k_on);
            if on_to == 0.0 && on < 1e-4 {
                // the bow is off the string, not nearly off
                self.on = 0.0;
                on = 0.0;
            }
            let mut speed = (io.vel[i] / w33).clamp(-1.5, 1.5);
            if grit {
                speed *= 1.0 + 0.35 * self.rng.next();
            }
            let y = if self.body == 0 {
                let bv = 0.2 * speed;
                self.loss = (1.0 - pole) * 0.95 * self.bridge.last + pole * self.loss;
                let bridge_refl = -self.loss;
                let nut_refl = -self.neck.last;
                let delta = bv - (bridge_refl + nut_refl);
                // with the bow off the string nothing couples them and the string rings out
                let pull = delta * bow_table(delta, slope_s) * on;
                self.neck.tick(bridge_refl + pull);
                self.bridge.tick(nut_refl + pull);
                self.bridge.last * 3.0
            } else {
                let bv = 0.15 * speed;
                let mut vin = 0.0;
                for k in 0..MODES_N {
                    vin += self.modes[k].last * 0.9;
                }
                let delta = bv - vin;
                let push = delta * bow_table(delta, slope_b) * on / MODES_N as f32;
                let mut sum = 0.0;
                for k in 0..MODES_N {
                    if self.bands[k].b0 == 0.0 {
                        continue;
                    }
                    // each mode goes round its own loop a little under unity. In the glass the higher modes lose more,
                    // so the first one is the note; the bowl's close pairs are kept alike, which is its beating
                    let g = if self.body == 1 { 0.9995 - 0.006 * k as f32 } else { 0.9995 - 0.0004 * k as f32 };
                    let x = self.bands[k].tick(push + g * self.modes[k].last);
                    self.modes[k].tick(x);
                    sum += x;
                }
                sum * 4.0
            };
            let y = (y * glide(&mut self.mute_g, mute_to, k_m)).clamp(-4.0, 4.0);
            let y = (y * 0.7).tanh();
            amp = amp.max(y.abs()) * 0.9997;
            let (wl, wr) = self.space.tick(y);
            // the sound and its room together stay inside full scale
            l[i] = (y + (wl - y * 0.3) * space).clamp(-1.0, 1.0);
            r[i] = (y + (wr - y * 0.3) * space).clamp(-1.0, 1.0);
        }
        self.amp = amp;
        sh.out.bow_amp.set(amp);
    }
}

pub struct Bow {
    /// The pads held, in the order they went down.
    held: Vec<usize>,
    /// The note under the bow (a pad, 0..8), kept by HOLD.
    pub note: Option<usize>,
    pub hold: bool,
    pub drone: bool,
    pub pace: f32,
    phase: f32,
}

impl Bow {
    pub fn new() -> Bow {
        Bow { held: Vec::with_capacity(8), note: None, hold: false, drone: false, pace: 0.0, phase: 0.0 }
    }
    /// The MIDI note of pad `k`: eight steps of the scale up from the root at or above C2, plus the octave row.
    pub fn pad_note(sh: &Shared, k: usize) -> i32 {
        36 + sh.get(P_ROOT).rem_euclid(12) + 12 * sh.get(B_OCT) + degree_semis(sh.get(P_SCALE) as usize, k as i32)
    }
}

impl Mode for Bow {
    fn panel(&self, cx: &Cx, p: &Reading) -> Panel {
        let mut tiles: [Tile; 8] = Default::default();
        for k in 0..8 {
            tiles[k] = Tile::new(note_name(Self::pad_note(cx.sh, k)), self.note == Some(k));
        }
        let amp = cx.sh.out.bow_amp.get();
        Panel {
            sub: format!("{} {}  \u{b7}  {}", crate::app::music_scales::ROOT_NAMES[cx.sh.get(P_ROOT).rem_euclid(12) as usize], SCALE_SHORT[cx.sh.get(P_SCALE).clamp(0, 15) as usize], BODIES[cx.sh.get(B_BODY).clamp(0, 2) as usize]),
            tiles,
            seg_cap: "BODY",
            seg: BODIES.to_vec(),
            seg_on: Some(cx.sh.get(B_BODY).clamp(0, 2) as usize),
            words: ["HOLD", "DRONE", "OCT", "MUTE"],
            words_on: [self.hold, self.drone, cx.sh.get(B_OCT) != 0, cx.sh.bow_mute.load(Relaxed)],
            foot_cap: "GRIP",
            foot: GRIPS[cx.sh.get(B_GRIP).clamp(0, 2) as usize].to_string(),
            hint: "RIGHT HAND = SPACE".into(),
            left: if self.note.is_none() {
                "HOLD A PAD AND TURN THE PLATTER".into()
            } else if p.velocity.abs() < 0.05 {
                "TURN THE PLATTER TO BOW IT".into()
            } else if amp > 0.2 && cx.sh.get(B_DRAG) > 0 {
                "THE PLATTER PUSHES BACK".into()
            } else {
                "BOWING".into()
            },
            right: if cx.sh.get(B_OCT) != 0 { format!("OCTAVE {:+}", cx.sh.get(B_OCT)) } else { String::new() },
        }
    }

    fn pad(&mut self, _cx: &mut Cx, k: usize, down: bool) {
        self.held.retain(|h| *h != k);
        if down {
            self.held.push(k);
            self.note = Some(k);
        } else if let Some(last) = self.held.last() {
            self.note = Some(*last);
        } else if !self.hold {
            self.note = None;
        }
    }

    fn seg(&mut self, cx: &mut Cx, k: usize) {
        cx.sh.t.set(B_BODY, k as i32);
    }

    fn word(&mut self, cx: &mut Cx, k: usize) {
        match k {
            0 => {
                self.hold = !self.hold;
                if !self.hold && self.held.is_empty() {
                    self.note = None;
                }
            }
            1 => {
                self.drone = !self.drone;
                self.pace = 0.0;
            }
            2 => {
                // up one, up two, down one, back
                let next = match cx.sh.get(B_OCT) {
                    0 => 1,
                    1 => 2,
                    2 => -1,
                    _ => 0,
                };
                cx.sh.t.set(B_OCT, next);
            }
            _ => {
                cx.sh.bow_mute.fetch_xor(true, Relaxed);
            }
        }
    }

    fn foot(&mut self, cx: &mut Cx, d: i32) {
        cx.sh.t.nudge(B_GRIP, d);
    }

    fn frame(&mut self, cx: &mut Cx, p: &Reading, _hands: [f32; 2]) -> Motor {
        cx.sh.bow_note.store(self.note.map_or(-1, |k| Self::pad_note(cx.sh, k)), Relaxed);
        self.phase += p.velocity / 30.0;
        // the bite: drag that grows with the sound, up to the Drag row's amount
        let amp = cx.sh.out.bow_amp.get().min(1.0);
        let drag = 0.004 + cx.sh.get(B_DRAG) as f32 / 100.0 * 0.12 * amp;
        let torque = torque_of(cx.sh.get(P_TORQUE)).max(1.0);
        if self.drone {
            if cx.sh.touched.load(Relaxed) {
                self.pace += 0.25 * (p.rpm() - self.pace);
            }
            if self.pace.abs() >= 1.0 {
                return Motor { rpm: self.pace, torque, drag, ..Motor::OFF };
            }
        }
        Motor { torque, drag, ..Motor::OFF }
    }

    fn art(&self, c: &mut Canvas, cx: &Cx, p: &Reading) {
        let amp = cx.sh.out.bow_amp.get().min(1.0);
        kit::halo(c, CX, CY, &[(170.0, 0.03), (150.0, 0.04), (128.0, 0.05)], 104.0, accent());
        // four rings that take the shape of the vibration: still circles at rest
        for k in 0..4 {
            let lobes = 6.0 + k as f32 * 2.0;
            let depth = amp * if k == 1 { 7.0 } else { 2.5 };
            let mut pts = [(0.0f32, 0.0f32); 181];
            for (i, pt) in pts.iter_mut().enumerate() {
                let a = i as f32 * TAU / 180.0;
                *pt = polar(112.0 + k as f32 * 14.0 + depth * (a * lobes + self.phase * (1.0 + k as f32 * 0.3)).sin(), a);
            }
            kit::trace(c, &pts, if k == 1 { 2.0 } else { 1.0 }, if k == 1 { accent() } else { kit::TICK });
        }
        // the bow's speed: an arc from lower left over the top to lower right, full at 66 rpm
        let (a0, a1) = (-2.356, 2.356);
        kit::arc(c, CX, CY, 176.0, 3.0, a0, a1, 0x2C2C2C, 1.0);
        let f = (p.rpm().abs() / 66.0).clamp(0.0, 1.0);
        let end = a0 + (a1 - a0) * f;
        if f > 0.005 {
            kit::arc(c, CX, CY, 176.0, 3.0, a0, end, accent(), 1.0);
        }
        let (x, y) = polar(176.0, end);
        c.circle(x, y, 6.0, kit::INK);
    }

    fn disc(&self, cx: &Cx, p: &Reading) -> (String, bool, String, u32) {
        match self.note {
            Some(k) => (note_name(Self::pad_note(cx.sh, k)), true, format!("{:.0} RPM", p.rpm().abs()), kit::DIM),
            None => ("BOW".into(), false, "HOLD A PAD".into(), kit::DIM),
        }
    }

    fn leave(&mut self, cx: &mut Cx) {
        self.held.clear();
        self.note = None;
        self.pace = 0.0;
        cx.sh.bow_note.store(-1, Relaxed);
    }

    fn extras(&self, _sh: &Shared) -> Vec<Param> {
        vec![Param { label: "Bow words".into(), value: format!("{} {}", self.hold as u8, self.drone as u8), norm: None }]
    }

    fn restore(&mut self, _sh: &Shared, saved: &[Param]) {
        if let Some(t) = saved.iter().find(|s| s.norm.is_none() && s.label == "Bow words") {
            let b: Vec<bool> = t.value.split_whitespace().map(|v| v == "1").collect();
            if b.len() == 2 {
                (self.hold, self.drone) = (b[0], b[1]);
            }
        }
        self.note = None;
        self.held.clear();
        self.pace = 0.0;
    }
}
