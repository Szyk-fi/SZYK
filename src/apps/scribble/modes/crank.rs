//! CRANK: a music box. The tune is pins on a drum, and the drum is the platter: it plays only as the platter turns,
//! at the speed it turns, forwards or backwards. One turn is 32 steps (two bars of sixteenths).
//!
//! Eight rings of pins, one for each pad's note (eight steps up the scale from the key's root). A pin sounds when
//! its step arrives at the comb, the fixed mark at the bottom of the picture, from either side; how fast it arrives
//! is how hard it is plucked.
//! With PIN on, a pad sets a pin where the comb is now (or takes it out if one is there) and sounds it; with PIN off
//! the pads just play.
//!
//! MOTOR: OFF (yours to turn), HELP (the motor keeps the pace you last turned it at), AUTO (one turn every two bars
//! of the tempo, while the transport runs).
//!
//! The voice is a tine: a sine with a short, bright second partial at 6.27 times its pitch, the ratio of a bar
//! clamped at one end, which is what a music box's comb is. It is not a recording of one.

use super::super::engine::Io;
use super::super::shared::Shared;
use super::*;
use std::f64::consts::TAU;
use std::sync::atomic::Ordering::Relaxed;

pub const STEPS: usize = 32;
pub const RINGS: usize = 8;
pub const MOTORS: [&str; 3] = ["OFF", "HELP", "AUTO"];
pub const TUNE_NAMES: [&str; 5] = ["LULLABY", "CLOCKWORK", "RAIN", "LADDER", "EMPTY"];
/// The built-in tunes as (step, ring) pins. All of them were written for this app.
const TUNES: [&[(u8, u8)]; 5] = [
    &[(0, 0), (0, 3), (4, 4), (8, 5), (12, 4), (14, 3), (16, 0), (16, 2), (20, 3), (24, 1), (28, 0), (30, 1)],
    &[(0, 0), (2, 3), (4, 5), (6, 3), (8, 1), (10, 4), (12, 6), (14, 4), (16, 2), (18, 5), (20, 7), (22, 5), (24, 1), (26, 4), (28, 6), (30, 4)],
    &[(0, 7), (1, 6), (3, 5), (4, 4), (6, 3), (8, 6), (9, 5), (11, 4), (12, 3), (14, 2), (16, 5), (17, 4), (19, 3), (20, 2), (22, 1), (24, 4), (25, 3), (27, 2), (28, 1), (30, 0)],
    &[(0, 0), (2, 2), (4, 1), (6, 3), (8, 2), (10, 4), (12, 3), (14, 5), (16, 0), (16, 4), (18, 6), (20, 5), (22, 7), (24, 6), (26, 4), (28, 5), (30, 3)],
    &[],
];
/// Where the comb is on the screen: straight down.
pub const COMB: f32 = std::f32::consts::PI;
const TINES: usize = 12;
const UNDO: usize = 24;
/// How far past the half-way point between two steps the drum must turn before it is at the next one, in steps.
const SLACK: f64 = 0.08;

/// The pins of tune `t` as one word of 32 bits a ring.
pub fn tune_pins(t: usize) -> [u32; RINGS] {
    let mut p = [0u32; RINGS];
    for (step, ring) in TUNES[t % TUNES.len()] {
        p[*ring as usize % RINGS] |= 1 << (*step as usize % STEPS);
    }
    p
}

/// The MIDI note of ring `k`: eight steps of the scale up from the root at or above C3.
pub fn ring_note(root: i32, scale: usize, k: usize) -> i32 {
    48 + root.rem_euclid(12) + degree_semis(scale, k as i32)
}

#[derive(Clone, Copy, Default)]
struct Tine {
    ph: f32,
    ph2: f32,
    inc: f32,
    amp: f32,
    amp2: f32,
}

pub struct CrankEng {
    tines: [Tine; TINES],
    last: i64,
    live: bool,
    hit_seen: [u32; RINGS],
    plucks: u32,
}

impl CrankEng {
    pub fn new() -> CrankEng {
        CrankEng { tines: [Tine::default(); TINES], last: 0, live: false, hit_seen: [0; RINGS], plucks: 0 }
    }
    pub fn panic(&mut self) {
        for t in self.tines.iter_mut() {
            t.amp = 0.0;
            t.amp2 = 0.0;
        }
    }

    pub fn pluck(&mut self, note: i32, vel: f32, tone: f32, sr: f32) {
        // the quietest tine is taken, so a new note never cuts a loud one
        let k = (0..TINES).min_by(|a, b| self.tines[*a].amp.total_cmp(&self.tines[*b].amp)).unwrap_or(0);
        let hz = 440.0 * 2f32.powf((note as f32 - 69.0) / 12.0);
        let inc = std::f32::consts::TAU * hz / sr;
        let t = &mut self.tines[k];
        // it starts from where the old sound of this tine was, so there is no step
        t.inc = inc;
        t.amp = (t.amp + vel * 0.3).min(0.5);
        t.amp2 = if inc * 6.27 < 2.6 { vel * tone * 0.2 } else { 0.0 };
        t.ph2 = 0.0;
        self.plucks = self.plucks.wrapping_add(1);
    }

    /// The next sample of every ringing tine; `d1` and `d2` are what the two partials lose each sample.
    #[inline]
    pub fn sample(&mut self, d1: f32, d2: f32) -> f32 {
        let mut y = 0.0;
        for t in self.tines.iter_mut() {
            if t.amp < 1e-5 {
                t.amp = 0.0;
                continue;
            }
            y += t.ph.sin() * t.amp + t.ph2.sin() * t.amp2;
            t.ph += t.inc;
            if t.ph > std::f32::consts::TAU {
                t.ph -= std::f32::consts::TAU;
            }
            t.ph2 += t.inc * 6.27;
            if t.ph2 > std::f32::consts::TAU {
                t.ph2 -= std::f32::consts::TAU;
            }
            t.amp *= d1;
            t.amp2 *= d2;
        }
        y
    }

    pub fn run(&mut self, sh: &Shared, io: &Io, l: &mut [f32], r: &mut [f32]) {
        let n = l.len();
        let per = STEPS as f64 / TAU;
        if io.fresh || !self.live {
            self.last = (io.ang[0] * per).round() as i64;
            self.live = true;
            for k in 0..RINGS {
                self.hit_seen[k] = sh.hits[k].load(Relaxed);
            }
        }
        let (root, scale) = (sh.get(P_ROOT), sh.get(P_SCALE) as usize);
        let tone = sh.get(C_TONE) as f32 / 100.0;
        let ring_s = (0.3 + sh.get(C_DECAY) as f32 / 100.0 * 2.5) * if sh.crank_hold.load(Relaxed) { 3.0 } else { 1.0 };
        let (d1, d2) = ((-1.0 / (ring_s * io.sr)).exp(), (-1.0 / (0.06 * io.sr)).exp());
        let armed = sh.armed.load(Relaxed);
        // the pads play their notes at once
        for k in 0..RINGS {
            let h = sh.hits[k].load(Relaxed);
            if h != self.hit_seen[k] {
                self.hit_seen[k] = h;
                if armed {
                    self.pluck(ring_note(root, scale, k), 0.8, tone, io.sr);
                }
            }
        }
        let pins: [u32; RINGS] = std::array::from_fn(|k| sh.crank_pins[k].load(Relaxed));
        for i in 0..n {
            // The drum is at step `last` until it has turned more than half a step and a little (`SLACK`) away: then
            // it is at the next step, and that step's pins are plucked. So a drum resting on a step, where a pad
            // set a pin or a hand left it, never chatters, and a pin sounds on arriving from either side.
            let sf = io.ang[i] * per;
            let mut guard = 0;
            while (sf - self.last as f64).abs() > 0.5 + SLACK && guard < 4 {
                guard += 1;
                self.last += if sf > self.last as f64 { 1 } else { -1 };
                let s = self.last.rem_euclid(STEPS as i64) as u32;
                let vel = (0.35 + io.vel[i].abs() / 6.0).clamp(0.35, 1.0);
                for k in 0..RINGS {
                    if pins[k] >> s & 1 != 0 {
                        self.pluck(ring_note(root, scale, k), vel, tone, io.sr);
                    }
                }
            }
            if guard == 4 {
                // faster than any hand or motor: nothing sensible to play
                self.last = sf.round() as i64;
            }
            let y = self.sample(d1, d2);
            l[i] = y;
            r[i] = y;
        }
        sh.out.crank_step.store(self.last.rem_euclid(STEPS as i64) as u32, Relaxed);
        sh.out.crank_plucks.store(self.plucks, Relaxed);
    }
}

pub struct Crank {
    pub pin: bool,
    undo: Vec<[u32; RINGS]>,
    tune_seen: i32,
    /// HELP: the pace the motor keeps, rpm.
    pub pace: f32,
}

impl Crank {
    pub fn new() -> Crank {
        Crank { pin: true, undo: Vec::new(), tune_seen: -1, pace: 0.0 }
    }
    fn pins(sh: &Shared) -> [u32; RINGS] {
        std::array::from_fn(|k| sh.crank_pins[k].load(Relaxed))
    }
    fn put(&mut self, sh: &Shared, p: [u32; RINGS]) {
        if self.undo.len() >= UNDO {
            self.undo.remove(0);
        }
        self.undo.push(Self::pins(sh));
        for k in 0..RINGS {
            sh.crank_pins[k].store(p[k], Relaxed);
        }
    }
    /// The step at the comb now.
    pub fn step_at(angle: f64) -> usize {
        (angle * STEPS as f64 / TAU).round().rem_euclid(STEPS as f64) as usize
    }
}

impl Mode for Crank {
    fn panel(&self, cx: &Cx, p: &Reading) -> Panel {
        let (root, scale) = (cx.sh.get(P_ROOT), cx.sh.get(P_SCALE) as usize);
        let mut tiles: [Tile; 8] = Default::default();
        for k in 0..8 {
            tiles[k] = Tile::new(note_name(ring_note(root, scale, k)), cx.sh.pads[k].load(Relaxed));
        }
        let motor = cx.sh.get(C_MOTOR).clamp(0, 2) as usize;
        let count: u32 = Self::pins(cx.sh).iter().map(|r| r.count_ones()).sum();
        Panel {
            sub: format!("{} {}  \u{b7}  2 BARS  \u{b7}  {count} PINS", crate::app::music_scales::ROOT_NAMES[root.rem_euclid(12) as usize], SCALE_SHORT[scale % 16]),
            tiles,
            seg_cap: "MOTOR",
            seg: MOTORS.to_vec(),
            seg_on: Some(motor),
            words: ["PIN", "CLEAR", "UNDO", "HOLD"],
            words_on: [self.pin, false, false, cx.sh.crank_hold.load(Relaxed)],
            foot_cap: "TUNE",
            foot: TUNE_NAMES[cx.sh.get(C_TUNE).clamp(0, 4) as usize].to_string(),
            hint: if self.pin { "PAD = SET A PIN HERE".into() } else { "PAD = PLAY A NOTE".into() },
            left: match motor {
                0 => "TURN IT AND IT PLAYS".into(),
                1 if self.pace.abs() < 1.0 => "TURN IT: THE MOTOR KEEPS YOUR PACE".into(),
                1 => format!("THE MOTOR KEEPS {:.0} BPM", self.pace.abs() * 8.0),
                _ if cx.running => format!("ONE TURN EVERY TWO BARS AT {:.0}", cx.bpm),
                _ => "AUTO: START THE TRANSPORT".into(),
            },
            right: format!("STEP {}", Self::step_at(p.angle) + 1),
        }
    }

    fn pad(&mut self, cx: &mut Cx, k: usize, down: bool) {
        if !down || !self.pin {
            return;
        }
        let s = Self::step_at(cx.angle);
        let mut p = Self::pins(cx.sh);
        p[k] ^= 1 << s;
        self.put(cx.sh, p);
    }

    fn seg(&mut self, cx: &mut Cx, k: usize) {
        cx.sh.t.set(C_MOTOR, k as i32);
    }

    fn word(&mut self, cx: &mut Cx, k: usize) {
        match k {
            0 => self.pin = !self.pin,
            1 => {
                if Self::pins(cx.sh).iter().all(|r| *r == 0) {
                    cx.say("NO PINS TO CLEAR");
                } else {
                    self.put(cx.sh, [0; RINGS]);
                    cx.say("ALL PINS OUT: UNDO PUTS THEM BACK");
                }
            }
            2 => match self.undo.pop() {
                Some(p) => {
                    for k in 0..RINGS {
                        cx.sh.crank_pins[k].store(p[k], Relaxed);
                    }
                    cx.say("UNDONE");
                }
                None => cx.say("NOTHING TO UNDO"),
            },
            _ => {
                cx.sh.crank_hold.fetch_xor(true, Relaxed);
            }
        }
    }

    fn foot(&mut self, cx: &mut Cx, d: i32) {
        cx.sh.t.nudge(C_TUNE, d);
    }

    fn frame(&mut self, cx: &mut Cx, p: &Reading, _hands: [f32; 2]) -> Motor {
        let tune = cx.sh.get(C_TUNE).clamp(0, 4);
        if tune != self.tune_seen {
            if self.tune_seen >= 0 {
                self.put(cx.sh, tune_pins(tune as usize));
            } else if Self::pins(cx.sh).iter().all(|r| *r == 0) && tune != 4 {
                // the first time the mode is seen: the tune the row names
                for (k, r) in tune_pins(tune as usize).iter().enumerate() {
                    cx.sh.crank_pins[k].store(*r, Relaxed);
                }
            }
            self.tune_seen = tune;
        }
        let torque = torque_of(cx.sh.get(P_TORQUE));
        match cx.sh.get(C_MOTOR) {
            1 => {
                if cx.sh.touched.load(Relaxed) {
                    self.pace += 0.25 * (p.rpm() - self.pace);
                }
                if self.pace.abs() >= 1.0 {
                    Motor::spin(self.pace, torque)
                } else {
                    Motor { torque, drag: 0.01, ..Motor::OFF }
                }
            }
            2 if cx.running => Motor::spin(cx.bpm / 8.0, torque),
            2 => Motor { torque, drag: 0.1, ..Motor::OFF },
            _ => {
                self.pace = 0.0;
                Motor { torque, drag: 0.01, ..Motor::OFF }
            }
        }
    }

    fn art(&self, c: &mut Canvas, cx: &Cx, p: &Reading) {
        let ang = p.angle.rem_euclid(TAU) as f32;
        let step = std::f32::consts::TAU / STEPS as f32;
        let radius = |k: usize| 92.0 + k as f32 * 9.0;
        for k in 0..RINGS {
            c.ring(CX, CY, radius(k), 1.0, kit::LINE);
        }
        let pins = Self::pins(cx.sh);
        let at = Self::step_at(p.angle);
        for k in 0..RINGS {
            for s in 0..STEPS {
                if pins[k] >> s & 1 == 0 {
                    continue;
                }
                // a pin is fixed to the drum: it comes to the comb when the platter has turned to its step
                let a = COMB + ang - s as f32 * step;
                let (x, y) = polar(radius(k), a);
                // the half turn that has just passed the comb is dimmer
                let passed = (at + STEPS - s) % STEPS;
                if s == at && cx.sh.touched.load(Relaxed) || s == at && p.velocity.abs() > 0.05 {
                    c.circle(x, y, 6.0, kit::INK);
                } else {
                    c.circle_a(x, y, 4.0, ACCENT, if passed > 0 && passed < STEPS / 4 { 0.45 } else { 1.0 });
                }
            }
        }
        // the comb: a fixed line with a tooth for each ring
        let (x0, y0) = polar(84.0, COMB);
        let (x1, y1) = polar(163.0, COMB);
        c.line(x0, y0, x1, y1, 2.5, kit::INK);
        for k in 0..RINGS {
            let (x, y) = polar(radius(k), COMB);
            c.line(x - 5.0, y, x + 5.0, y, 2.0, kit::INK);
        }
        // which way it is turning
        let rpm = p.rpm();
        if rpm.abs() > 1.0 {
            let (a0, a1) = (0.52, 1.22);
            kit::arc(c, CX, CY, 172.0, 3.0, a0, a1, ACCENT, 1.0);
            let tip = if rpm > 0.0 { a1 } else { a0 };
            let back = if rpm > 0.0 { a1 - 0.07 } else { a0 + 0.07 };
            let (tx, ty) = polar(172.0, tip);
            let (bx, by) = polar(180.0, back);
            let (cx2, cy2) = polar(164.0, back);
            c.line(tx, ty, bx, by, 3.0, ACCENT);
            c.line(tx, ty, cx2, cy2, 3.0, ACCENT);
        }
    }

    fn disc(&self, cx: &Cx, p: &Reading) -> (String, bool, String, u32) {
        let rpm = p.rpm().abs();
        if rpm < 0.5 {
            return ("TURN".into(), false, "IT PLAYS AS IT TURNS".into(), kit::DIM);
        }
        let small = match cx.sh.get(C_MOTOR) {
            2 if cx.running && !cx.sh.touched.load(Relaxed) => "BPM AUTO",
            1 if !cx.sh.touched.load(Relaxed) => "BPM KEPT",
            _ => "BPM BY HAND",
        };
        (format!("{:.0}", rpm * 8.0), true, small.into(), kit::DIM)
    }

    fn extras(&self, sh: &Shared) -> Vec<Param> {
        let pins: Vec<String> = Self::pins(sh).iter().map(|r| format!("{r:08x}")).collect();
        vec![Param { label: "Crank pins".into(), value: pins.join(" "), norm: None }, Param { label: "Crank words".into(), value: format!("{} {}", self.pin as u8, sh.crank_hold.load(Relaxed) as u8), norm: None }]
    }

    fn restore(&mut self, sh: &Shared, saved: &[Param]) {
        let find = |what: &str| saved.iter().find(|s| s.norm.is_none() && s.label == what).map(|s| s.value.clone());
        self.undo.clear();
        self.pace = 0.0;
        match find("Crank pins") {
            Some(t) => {
                for (k, v) in t.split_whitespace().take(RINGS).enumerate() {
                    sh.crank_pins[k].store(u32::from_str_radix(v, 16).unwrap_or(0), Relaxed);
                }
            }
            // a factory preset names a tune instead
            None => {
                for (k, r) in tune_pins(sh.get(C_TUNE).clamp(0, 4) as usize).iter().enumerate() {
                    sh.crank_pins[k].store(*r, Relaxed);
                }
            }
        }
        self.tune_seen = sh.get(C_TUNE).clamp(0, 4);
        if let Some(t) = find("Crank words") {
            let b: Vec<bool> = t.split_whitespace().map(|v| v == "1").collect();
            if b.len() == 2 {
                self.pin = b[0];
                sh.crank_hold.store(b[1], Relaxed);
            }
        }
    }
}
