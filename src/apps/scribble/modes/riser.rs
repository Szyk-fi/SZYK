//! RISER: the build and the drop.
//!
//! Winding the platter forward winds up a build; how far it is wound (0 to full, `Riser turns` turns) scales every
//! ingredient: a high-pass rising on the sound Scribble hears, a sweep of noise, a snare roll that doubles at each
//! quarter of the way, and a rising tone. The motor pushes back harder the further it is wound and is a wall at
//! full. Let go (or press DROP) and on the next bar line the build is gone at once, an impact plays, and the motor
//! spins the platter back to where it started.
//!
//! The build is on **Scribble's own output**, and on the one audio-bus source Scribble hears (the HEARS chevrons, the
//! same choice REEL has). It cannot reach the master mix: that is not on the audio bus.
//!
//! The bar line is found on the audio thread, so the drop is exact to the sample.

use super::super::engine::{glide, glide_k, Io, Shot};
use super::super::shared::Shared;
use super::super::sounds::{self, Rng};
use super::*;
use crate::platter::Haptic;
use std::f64::consts::TAU;
use std::sync::atomic::Ordering::Relaxed;

pub const BARS: [&str; 5] = ["1", "2", "4", "8", "16"];
const BAR_COUNT: [f64; 5] = [1.0, 2.0, 4.0, 8.0, 16.0];
pub const LET_GO: [&str; 2] = ["DROPS", "STAYS"];
/// The snare roll's rates, in beats, for each quarter of the way.
pub const ROLL_BEATS: [f64; 4] = [1.0, 0.5, 0.25, 0.125];
pub const ROLL_NAMES: [&str; 4] = ["1/4", "1/8", "1/16", "1/32"];
/// Under this much wind nothing is added and letting go is not a drop.
const START: f32 = 0.02;
/// Under this much the platter counts as back where it started.
const REST: f32 = 0.005;
/// The motor's push back at full with `Riser pull` at 100 (mN m), the wall, and the torque it may use.
const PULL_MNM: f32 = 5.0;
const WALL_MNM: f32 = 7.0;
const TORQUE: f32 = 7.0;

fn turns(sh: &Shared) -> f64 {
    sh.get(RI_TURNS).clamp(1, 8) as f64 * TAU
}

/// A state-variable filter (the trapezoidal one): `lp`, `bp` and `hp` of the same input.
#[derive(Clone, Copy, Default)]
struct Svf {
    a: f32,
    b: f32,
}

impl Svf {
    #[inline]
    fn run(&mut self, x: f32, g: f32, k: f32) -> (f32, f32, f32) {
        let hp = (x - (g + k) * self.a - self.b) / (1.0 + g * (g + k));
        let v1 = g * hp;
        let bp = v1 + self.a;
        self.a = bp + v1;
        let v2 = g * bp;
        let lp = v2 + self.b;
        self.b = lp + v2;
        (lp, bp, hp)
    }
}

pub struct RiserEng {
    w: f32,
    dropped: bool,
    seen: [u32; 3],
    last_beat: f64,
    free: f64,
    roll_g: i64,
    hp: Svf,
    bp: Svf,
    rng: Rng,
    ph: [f32; 2],
    snare: [Shot; 2],
    next: usize,
    kick: Shot,
    /// The impact's own tail: a burst of noise and a falling sine.
    boom: f32,
    boom_ph: f32,
    boom_gain: f32,
    live: bool,
}

impl RiserEng {
    pub fn new() -> RiserEng {
        RiserEng { w: 0.0, dropped: false, seen: [0; 3], last_beat: 0.0, free: 0.0, roll_g: 0, hp: Svf::default(), bp: Svf::default(), rng: Rng(0x5EED_1234), ph: [0.0; 2], snare: [Shot::default(); 2], next: 0, kick: Shot::default(), boom: 0.0, boom_ph: 0.0, boom_gain: 0.0, live: false }
    }
    pub fn panic(&mut self) {
        self.kick.stop();
        for s in self.snare.iter_mut() {
            s.stop();
        }
        self.boom = 0.0;
    }

    fn impact(&mut self, sh: &Shared) {
        let g = sh.get(RI_IMPACT).clamp(0, 100) as f32 / 100.0;
        self.kick.fire(g, 1.0);
        self.boom = 1.0;
        self.boom_ph = 0.0;
        self.boom_gain = g;
    }

    pub fn run(&mut self, sh: &Shared, io: &Io, l: &mut [f32], r: &mut [f32]) {
        let n = l.len();
        let now = [sh.riser_rewind.load(Relaxed), sh.riser_cancel.load(Relaxed), sh.riser_hit.load(Relaxed)];
        if io.fresh || !self.live {
            self.live = true;
            self.seen = now;
            self.dropped = false;
            self.w = 0.0;
            self.last_beat = io.snap.beat;
            self.hp = Svf::default();
            self.bp = Svf::default();
        }
        if now[0] != self.seen[0] {
            // the platter is back where it started: the next wind is a new build
            self.seen[0] = now[0];
            self.dropped = false;
        }
        if now[1] != self.seen[1] {
            self.seen[1] = now[1];
            self.dropped = true;
        }
        if now[2] != self.seen[2] {
            self.seen[2] = now[2];
            if sh.armed.load(Relaxed) {
                self.impact(sh);
            }
        }
        let running = io.snap.running;
        let bps = io.snap.beats_per_sample(io.sr);
        let own_bps = io.snap.bpm.max(20.0) as f64 / 60.0 / io.sr as f64;
        let zero = f64::from_bits(sh.riser_zero.load(Relaxed));
        let span = turns(sh);
        let amt = |i: usize, on: &std::sync::atomic::AtomicBool| if on.load(Relaxed) { sh.get(i).clamp(0, 100) as f32 / 100.0 } else { 0.0 };
        let (a_filter, a_noise, a_roll, a_pitch) = (amt(RI_FILTER, &sh.riser_on[0]), amt(RI_NOISE, &sh.riser_on[1]), amt(RI_ROLL, &sh.riser_on[2]), amt(RI_PITCH, &sh.riser_on[3]));
        let kw = glide_k(0.005, io.sr);
        let kit = sounds::kit();
        let root = 110.0 * 2f32.powf((sh.get(P_ROOT).rem_euclid(12) - 9) as f32 / 12.0);
        let boom_k = (-1.0 / (0.25 * io.sr)).exp();
        let pi_sr = std::f32::consts::PI / io.sr;
        let mut rate_ix = 0;
        for i in 0..n {
            let b = if running { io.snap.beat + i as f64 * bps } else { self.free };
            if !running {
                self.free += own_bps;
            }
            // the drop: on the bar line with the transport running, at once without it
            if sh.riser_arm.load(Relaxed) && !self.dropped {
                let due = !running || (b / 4.0).floor() != (self.last_beat / 4.0).floor();
                if due {
                    self.dropped = true;
                    sh.riser_arm.store(false, Relaxed);
                    sh.out.riser_drops.fetch_add(1, Relaxed);
                    if sh.armed.load(Relaxed) {
                        self.impact(sh);
                    }
                }
            }
            self.last_beat = b;
            let mut to = if self.dropped || !zero.is_finite() { 0.0 } else { ((io.ang[i] - zero) / span).clamp(0.0, 1.0) as f32 };
            if to < REST {
                // a platter resting a hair off where it started is not wound
                to = 0.0;
            }
            let mut w = glide(&mut self.w, to, kw);
            if to == 0.0 && w < 1e-5 {
                self.w = 0.0;
                w = 0.0;
            }
            let x = io.src.get(i).copied().unwrap_or(0.0);
            let mut y = x;
            if w > 1e-4 {
                // what Scribble hears loses its low end as the build winds: 20 Hz at the start, 4 kHz at full
                let fc = 20.0 * 200f32.powf(w * a_filter);
                let (_, _, hp) = self.hp.run(x, (pi_sr * fc).tan(), 1.4);
                y = x + (hp - x) * (w * 20.0).min(1.0);
                if w > START {
                    // a band of noise that climbs from 300 Hz to 10 kHz and gets louder
                    let fc = 300.0 * 33f32.powf(w);
                    let (_, bp, _) = self.bp.run(self.rng.next(), (pi_sr * fc).tan(), 0.5);
                    y += bp * a_noise * w * w * 0.35;
                    // a tone that rises two octaves from the Root row's note, with its octave
                    let f = root * 4f32.powf(w);
                    self.ph[0] = (self.ph[0] + f / io.sr).fract();
                    self.ph[1] = (self.ph[1] + 2.004 * f / io.sr).fract();
                    y += ((self.ph[0] * std::f32::consts::TAU).sin() + 0.5 * (self.ph[1] * std::f32::consts::TAU).sin()) * a_pitch * w * 0.2;
                    // the snare roll: quarters, then eighths, sixteenths and thirty-seconds
                    rate_ix = ((w * 4.0) as usize).min(3);
                    let g = (b / ROLL_BEATS[rate_ix]).floor() as i64;
                    if g != self.roll_g {
                        self.roll_g = g;
                        if a_roll > 0.0 && sh.armed.load(Relaxed) {
                            self.next ^= 1;
                            self.snare[self.next].fire(a_roll * (0.35 + 0.5 * w), 1.0 + 0.25 * w as f64);
                        }
                    }
                }
            } else {
                self.hp = Svf::default();
            }
            for s in self.snare.iter_mut() {
                y += s.next(&kit.hits[1], io.sr);
            }
            y += self.kick.next(&kit.hits[0], io.sr);
            if self.boom > 1e-4 {
                self.boom *= boom_k;
                self.boom_ph = (self.boom_ph + (38.0 + 60.0 * self.boom) / io.sr).fract();
                y += ((self.boom_ph * std::f32::consts::TAU).sin() * 0.6 + (self.rng.next()) * 0.25 * self.boom) * self.boom * self.boom_gain;
            }
            l[i] = y;
            r[i] = y;
        }
        sh.out.riser_wind.set(self.w);
        sh.out.riser_rate.store(rate_ix as u32, Relaxed);
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum State {
    /// Free to be wound (by hand, or by the motor in an automatic build).
    Open,
    /// The drop is waiting for its bar line; the motor holds the platter where it was let go.
    Armed(f64),
    /// The motor is taking the platter back to where it started.
    Back,
}

pub struct Riser {
    zero: f64,
    state: State,
    drops_seen: u32,
    /// The beat an automatic build starts on.
    auto: Option<f64>,
    was_touched: bool,
    /// Where the platter was the last time a hand was on it.
    hand_at: f64,
    /// Let go with STAYS: the motor keeps the platter here.
    park: Option<f64>,
    flash: [u32; 8],
    entered: bool,
}

impl Riser {
    pub fn new() -> Riser {
        Riser { zero: 0.0, state: State::Open, drops_seen: 0, auto: None, was_touched: false, hand_at: 0.0, park: None, flash: [0; 8], entered: false }
    }
    fn wound(&self, sh: &Shared, angle: f64) -> f32 {
        ((angle - self.zero) / turns(sh)).clamp(0.0, 1.0) as f32
    }
    fn arm(&mut self, sh: &Shared, angle: f64) {
        self.state = State::Armed(angle);
        self.auto = None;
        self.park = None;
        sh.riser_arm.store(true, Relaxed);
    }
}

impl Mode for Riser {
    fn panel(&self, cx: &Cx, p: &Reading) -> Panel {
        let bars = cx.sh.get(RI_BARS).clamp(0, 4) as usize;
        let mut tiles: [Tile; 8] = Default::default();
        tiles[0] = Tile::new("BUILD", self.auto.is_some() || self.flash[0] > 0);
        tiles[1] = Tile::new("DROP", matches!(self.state, State::Armed(_)) || self.flash[1] > 0);
        tiles[2] = Tile::new("CANCEL", self.flash[2] > 0);
        tiles[3] = Tile::new("IMPACT", self.flash[3] > 0);
        for (k, b) in [0usize, 1, 2, 3].iter().enumerate() {
            tiles[4 + k] = Tile::new(format!("{} BAR{}", BARS[*b], if *b == 0 { "" } else { "S" }), bars == *b);
        }
        let w = self.wound(cx.sh, p.angle);
        Panel {
            sub: if cx.source.is_empty() { "ON SCRIBBLE'S OWN SOUND".into() } else { format!("ON {}", cx.source.to_uppercase()) },
            tiles,
            seg_cap: "LET GO",
            seg: LET_GO.to_vec(),
            seg_on: Some(cx.sh.get(RI_LETGO).clamp(0, 1) as usize),
            words: ["FILTER", "NOISE", "ROLL", "PITCH"],
            words_on: std::array::from_fn(|k| cx.sh.riser_on[k].load(Relaxed)),
            foot_cap: "HEARS",
            foot: if cx.source.is_empty() { "NOTHING".into() } else { cx.source.to_string() },
            hint: "WIND FORWARD, LET GO TO DROP".into(),
            left: format!("WOUND {:.0} %  \u{b7}  ROLL {}", w * 100.0, ROLL_NAMES[((w * 4.0) as usize).min(3)]),
            right: match self.state {
                State::Armed(_) => "DROP ON THE BAR LINE".into(),
                State::Back => "SPINNING BACK".into(),
                State::Open if self.auto.is_some() => format!("BUILDING OVER {} BAR{}", BARS[bars], if bars == 0 { "" } else { "S" }),
                State::Open => format!("{} DROPS", cx.sh.out.riser_drops.load(Relaxed)),
            },
        }
    }

    fn pad(&mut self, cx: &mut Cx, k: usize, down: bool) {
        if !down {
            return;
        }
        self.flash[k] = 6;
        match k {
            0 => {
                if !cx.running {
                    cx.say("BUILD RUNS WITH THE TRANSPORT: PRESS PLAY");
                } else if self.state == State::Open {
                    // from the next bar line, so that it ends on one
                    self.auto = Some((cx.beat / 4.0).ceil() * 4.0);
                    self.park = None;
                }
            }
            1 => {
                if self.state == State::Open && self.wound(cx.sh, cx.angle) > START {
                    self.arm(cx.sh, cx.angle);
                }
            }
            2 => {
                cx.sh.riser_arm.store(false, Relaxed);
                cx.sh.riser_cancel.fetch_add(1, Relaxed);
                self.auto = None;
                self.park = None;
                self.state = State::Back;
            }
            3 => {
                cx.sh.riser_hit.fetch_add(1, Relaxed);
            }
            _ => cx.sh.t.set(RI_BARS, k as i32 - 4),
        }
    }

    fn seg(&mut self, cx: &mut Cx, k: usize) {
        cx.sh.t.set(RI_LETGO, k.min(1) as i32);
    }

    fn word(&mut self, cx: &mut Cx, k: usize) {
        cx.sh.riser_on[k & 3].fetch_xor(true, Relaxed);
    }

    fn foot(&mut self, cx: &mut Cx, d: i32) {
        cx.source_step = d;
    }

    fn frame(&mut self, cx: &mut Cx, p: &Reading, _hands: [f32; 2]) -> Motor {
        for f in self.flash.iter_mut() {
            *f = f.saturating_sub(1);
        }
        let sh = cx.sh;
        if !self.entered {
            // where the platter is as the mode comes on screen is "not wound"
            self.entered = true;
            self.zero = p.angle;
            self.state = State::Open;
            self.drops_seen = sh.out.riser_drops.load(Relaxed);
            self.was_touched = false;
            sh.riser_zero.store(self.zero.to_bits(), Relaxed);
            sh.riser_rewind.fetch_add(1, Relaxed);
        }
        let drops = sh.out.riser_drops.load(Relaxed);
        if drops != self.drops_seen {
            self.drops_seen = drops;
            self.state = State::Back;
            self.auto = None;
            self.park = None;
        }
        let span = turns(sh);
        let w = self.wound(sh, p.angle);
        let touched = p.touched || sh.touched.load(Relaxed);
        let motor = match self.state {
            State::Back => {
                if (p.angle - self.zero).abs() < 0.05 && p.velocity.abs() < 0.3 {
                    self.state = State::Open;
                    self.was_touched = false;
                    sh.riser_rewind.fetch_add(1, Relaxed);
                }
                Motor { torque: TORQUE, hold: Some(self.zero), ..Motor::OFF }
            }
            State::Armed(at) => Motor { torque: TORQUE, hold: Some(at), ..Motor::OFF },
            State::Open => {
                if touched {
                    self.auto = None;
                    self.park = None;
                    self.was_touched = true;
                    self.hand_at = p.angle;
                    if p.angle > self.zero + span {
                        Motor::feel(Haptic::Stops { lo: self.zero - 1000.0, hi: self.zero + span, strength: WALL_MNM }, TORQUE)
                    } else {
                        // the further it is wound the harder it pushes back
                        let pull = sh.get(RI_PULL) as f32 / 100.0 * PULL_MNM / span as f32;
                        Motor { torque: TORQUE, drag: 0.05, haptic: Haptic::Spring { centre: self.zero, strength: pull }, ..Motor::OFF }
                    }
                } else if let Some(start) = self.auto {
                    let bars = BAR_COUNT[sh.get(RI_BARS).clamp(0, 4) as usize];
                    let t = ((cx.beat - start) / (bars * 4.0)).clamp(0.0, 1.0);
                    if !cx.running {
                        self.auto = None;
                    } else if cx.beat >= start + bars * 4.0 - 4.0 && t < 1.0 && !sh.riser_arm.load(Relaxed) {
                        // the last bar of the build: the drop is the bar line that ends it
                        sh.riser_arm.store(true, Relaxed);
                    }
                    Motor { torque: TORQUE, hold: Some(self.zero + t * span), ..Motor::OFF }
                } else if self.was_touched && w > START {
                    self.was_touched = false;
                    // the motor keeps it where the hand left it (the push back has already moved it a little)
                    let at = self.hand_at.min(self.zero + span);
                    if sh.get(RI_LETGO) == 0 {
                        self.arm(sh, at);
                    } else {
                        self.park = Some(at);
                    }
                    Motor { torque: TORQUE, hold: Some(at), ..Motor::OFF }
                } else if let Some(at) = self.park {
                    Motor { torque: TORQUE, hold: Some(at), ..Motor::OFF }
                } else {
                    self.was_touched = false;
                    Motor { torque: TORQUE, hold: Some(self.zero), ..Motor::OFF }
                }
            }
        };
        motor
    }

    fn art(&self, c: &mut Canvas, cx: &Cx, p: &Reading) {
        let w = cx.sh.out.riser_wind.get();
        let hand = self.wound(cx.sh, p.angle);
        kit::halo(c, CX, CY, &[(176.0, 0.03), (160.0, 0.035)], 150.0, ACCENT);
        // the gauge: 300 degrees from lower left round to lower right, in 60 bars
        const SWEEP: f32 = 300.0 * std::f32::consts::PI / 180.0;
        let a_of = |t: f32| -SWEEP / 2.0 + t * SWEEP;
        for i in 0..60 {
            let t = (i as f32 + 0.5) / 60.0;
            let a = a_of(t);
            // the bars grow toward full, as the build does
            let (x0, y0) = polar(132.0, a);
            let (x1, y1) = polar(140.0 + 30.0 * t, a);
            let rgb = if t <= w { ACCENT } else if t <= hand { 0x8A3A22 } else { kit::OFF };
            c.line(x0, y0, x1, y1, 3.0, rgb);
        }
        // where the snare roll doubles
        for (q, name) in ROLL_NAMES.iter().enumerate() {
            let a = a_of(q as f32 / 4.0 + 0.125);
            let (x, y) = polar(114.0, a);
            let on = w > START && ((w * 4.0) as usize).min(3) == q && cx.sh.riser_on[2].load(Relaxed);
            kit::text(c, name, x as i32, y as i32 + 5, Face::S14, if on { ACCENT } else { kit::DIM }, 0, 0.0);
        }
        for q in 1..4 {
            let a = a_of(q as f32 / 4.0);
            let (x0, y0) = polar(122.0, a);
            let (x1, y1) = polar(130.0, a);
            c.line(x0, y0, x1, y1, 2.0, kit::LINE2);
        }
        c.ring(CX, CY, 90.0, 1.0, kit::LINE2);
    }

    fn disc(&self, cx: &Cx, p: &Reading) -> (String, bool, String, u32) {
        let w = self.wound(cx.sh, p.angle);
        let small = match self.state {
            State::Armed(_) => ("DROP ARMED".to_string(), ACCENT),
            State::Back => ("BACK".to_string(), kit::DIM),
            State::Open if self.auto.is_some() => ("BUILDING".to_string(), ACCENT),
            State::Open if cx.sh.touched.load(Relaxed) || p.touched => ("WINDING".to_string(), ACCENT),
            State::Open if self.park.is_some() => ("HELD".to_string(), kit::DIM),
            State::Open => ("WIND ME".to_string(), kit::DIM),
        };
        (format!("{:.0}", w * 100.0), true, small.0, small.1)
    }

    fn enter(&mut self, cx: &mut Cx) {
        // where the platter is as the mode comes on screen is "not wound" (told to the audio thread before it starts)
        self.zero = cx.angle;
        cx.sh.riser_zero.store(self.zero.to_bits(), Relaxed);
        self.entered = false;
        self.auto = None;
        self.park = None;
    }

    fn leave(&mut self, cx: &mut Cx) {
        cx.sh.riser_arm.store(false, Relaxed);
        self.auto = None;
        self.park = None;
        self.state = State::Open;
    }

    fn extras(&self, sh: &Shared) -> Vec<Param> {
        let on: Vec<String> = sh.riser_on.iter().map(|b| format!("{}", b.load(Relaxed) as u8)).collect();
        vec![Param { label: "Riser parts".into(), value: on.join(" "), norm: None }]
    }

    fn restore(&mut self, sh: &Shared, saved: &[Param]) {
        if let Some(t) = saved.iter().find(|s| s.norm.is_none() && s.label == "Riser parts") {
            let b: Vec<bool> = t.value.split_whitespace().map(|v| v == "1").collect();
            if b.len() == 4 {
                for k in 0..4 {
                    sh.riser_on[k].store(b[k], Relaxed);
                }
            }
        }
        self.entered = false;
    }
}
