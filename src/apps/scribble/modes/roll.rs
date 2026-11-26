//! ROLL: note repeat by wheel.
//!
//! A pad that is held repeats its hit at the rate the platter is on. The platter has one notch a rate (1/4, 1/8,
//! 1/8T, 1/16, 1/16T, 1/32, 1/64; a twelfth of a turn apart), so turning it while a pad is held runs the roll up or
//! down through the rates. How fast the platter is moving at the moment of a hit is how loud the hit is, and the
//! left hand over its sensor raises (or lowers) its pitch.
//!
//! * Running, the hits fall on the transport's grid of that rate, exact to the sample. Stopped, the first hit comes
//!   as the pad goes down and the rest follow at the project's tempo.
//! * The hits are Scribble's own eight drums, or go to any instrument on the note bus (the `Plays` row; it is the
//!   same choice STEP has). To another instrument each pad is a note of the scale, as in STEP.
//! * HELD / LATCH: a pad rolls while it is down, or a press starts its roll and another ends it.

use super::super::engine::Io;
use super::super::shared::Shared;
use super::super::sounds;
use super::crank::ring_note;
use super::*;
use crate::note_bus::NoteOut;
use crate::platter::Haptic;
use std::f64::consts::TAU;
use std::sync::atomic::Ordering::Relaxed;

pub const RATES: [&str; 7] = ["1/4", "1/8", "1/8T", "1/16", "1/16T", "1/32", "1/64"];
/// The length of each rate in beats.
pub const RATE_BEATS: [f64; 7] = [1.0, 0.5, 1.0 / 3.0, 0.25, 1.0 / 6.0, 0.125, 0.0625];
pub const PADS: [&str; 2] = ["HELD", "LATCH"];
/// The platter angle from one rate to the next.
pub const NOTCH: f64 = TAU / 12.0;
/// The platter speed (rad/s) at which a hit is as loud as it gets: 60 rpm.
pub const FULL_SPEED: f32 = TAU as f32;
/// The notch's pull at 100 (mN m a radian), its damping, and the torque the motor may use.
const NOTCH_MNM: f32 = 10.0;
/// (enough damping that a platter let go beyond the last rate comes back to it without bouncing on into the next)
const NOTCH_DRAG: f32 = 0.4;
const TORQUE: f32 = 3.0;
const VOICES: usize = 4;

#[derive(Clone, Copy, Default)]
struct Hit {
    at: f64,
    step: f64,
    gain: f32,
    /// Falls from 1 to 0 over 3 ms once the voice is about to be used again.
    fade: f32,
    fading: bool,
    on: bool,
}

pub struct RollEng {
    v: [[Hit; VOICES]; 8],
    next: [u8; 8],
    last_g: i64,
    rate: usize,
    free: f64,
    was_any: bool,
    was_running: bool,
    live: bool,
}

impl RollEng {
    pub fn new() -> RollEng {
        RollEng { v: [[Hit::default(); VOICES]; 8], next: [0; 8], last_g: 0, rate: 3, free: 0.0, was_any: false, was_running: false, live: false }
    }
    pub fn panic(&mut self) {
        for v in self.v.iter_mut().flatten() {
            v.fading = true;
        }
    }

    fn fire(&mut self, sh: &Shared, out: &mut NoteOut, k: usize, vel: f32, gate: u32) {
        let accent = if sh.roll_full.load(Relaxed) { 0.0 } else { sh.get(RO_ACCENT).clamp(0, 100) as f32 / 100.0 };
        let gain = 1.0 - accent + accent * (vel.abs() / FULL_SPEED).min(1.0);
        let semis = sh.hands[0].get().clamp(0.0, 1.0) * sh.get(RO_BEND).clamp(0, 24) as f32 * if sh.roll_down.load(Relaxed) { -1.0 } else { 1.0 };
        if out.internal() {
            let j = self.next[k] as usize;
            self.v[k][j] = Hit { at: 0.0, step: 2f64.powf(semis as f64 / 12.0), gain: gain * 0.8, fade: 1.0, fading: false, on: true };
            self.next[k] = ((j + 1) % VOICES) as u8;
            // the voice that will be used next dies away now, so it is silent when it is taken
            self.v[k][(j + 1) % VOICES].fading = true;
        } else {
            let note = (ring_note(sh.get(P_ROOT), sh.get(P_SCALE) as usize, k) + semis.round() as i32).clamp(0, 127);
            out.trigger(note as u8, (gain * 127.0).clamp(1.0, 127.0) as u8, gate);
        }
        sh.out.roll_hits.fetch_add(1, Relaxed);
        sh.out.roll_gain.set(gain);
        sh.out.roll_semis.set(semis);
    }

    pub fn run(&mut self, sh: &Shared, io: &Io, out: &mut NoteOut, l: &mut [f32], r: &mut [f32]) {
        let n = l.len();
        let rate = sh.get(RO_RATE).clamp(0, 6) as usize;
        let rb = RATE_BEATS[rate];
        let running = io.snap.running;
        let own_bps = io.snap.bpm.max(20.0) as f64 / 60.0 / io.sr as f64;
        let bps = io.snap.beats_per_sample(io.sr);
        let mask = if !sh.armed.load(Relaxed) || sh.roll_mute.load(Relaxed) {
            0
        } else if sh.get(RO_LATCH) == 1 {
            sh.roll_latch.load(Relaxed) & 0xFF
        } else {
            (0..8).fold(0u32, |m, k| m | (sh.pads[k].load(Relaxed) as u32) << k)
        };
        let any = mask != 0;
        let now = if running { io.snap.beat } else { self.free };
        if io.fresh || !self.live || rate != self.rate || (running && !self.was_running && !any) {
            // a new rate, or a new start: the next hit is on the next line of this rate, not now
            self.last_g = (now / rb).floor() as i64;
            self.rate = rate;
            self.live = true;
        }
        if running && !self.was_running && any {
            // the transport starts under a held pad: the line it starts on is played
            self.last_g = (now / rb).floor() as i64 - 1;
        }
        if !running && any && !self.was_any {
            // stopped: the first hit comes as the pad goes down
            self.free = 0.0;
            self.last_g = -1;
        }
        self.was_any = any;
        self.was_running = running;
        let gate = ((rb * 0.5 / own_bps) as u32).max(1);
        let kit = sounds::kit();
        let per = (sounds::RATE / io.sr) as f64;
        let fade_step = 1.0 / (0.003 * io.sr);
        for i in 0..n {
            let b = if running { io.snap.beat + i as f64 * bps } else { self.free };
            let g = (b / rb).floor() as i64;
            if g != self.last_g {
                self.last_g = g;
                for k in 0..8 {
                    if mask >> k & 1 != 0 {
                        self.fire(sh, out, k, io.vel[i], gate);
                    }
                }
            }
            if !running {
                self.free += own_bps;
            }
            let mut y = 0.0;
            for (k, pad) in self.v.iter_mut().enumerate() {
                let data = &kit.hits[k];
                for v in pad.iter_mut() {
                    if !v.on {
                        continue;
                    }
                    let j = v.at as usize;
                    if j + 1 >= data.len() || v.fade <= 0.0 {
                        v.on = false;
                        continue;
                    }
                    let f = (v.at - j as f64) as f32;
                    y += (data[j] + (data[j + 1] - data[j]) * f) * v.gain * v.fade;
                    v.at += v.step * per;
                    if v.fading {
                        v.fade -= fade_step;
                    }
                }
            }
            l[i] = y;
            r[i] = y;
        }
        sh.out.roll_on.store(mask, Relaxed);
        out.advance(n as u32);
    }
}

pub struct Roll {
    /// The platter angle of the first rate's notch.
    zero: Option<f64>,
    last_rate: i32,
    flash: [u32; 8],
}

impl Roll {
    pub fn new() -> Roll {
        Roll { zero: None, last_rate: -1, flash: [0; 8] }
    }
}

impl Mode for Roll {
    fn panel(&self, cx: &Cx, p: &Reading) -> Panel {
        let on = cx.sh.out.roll_on.load(Relaxed);
        let latch = cx.sh.get(RO_LATCH) == 1;
        let mut tiles: [Tile; 8] = Default::default();
        for k in 0..8 {
            tiles[k] = Tile::new(sounds::KIT_NAMES[k], self.flash[k] > 0 || on >> k & 1 != 0);
        }
        let speed = (p.velocity.abs() / FULL_SPEED).min(1.0);
        Panel {
            sub: format!("{:.0} BPM  \u{b7}  {} HITS", cx.bpm, cx.sh.out.roll_hits.load(Relaxed)),
            tiles,
            seg_cap: "PADS",
            seg: PADS.to_vec(),
            seg_on: Some(latch as usize),
            words: ["MUTE", "FULL", "DOWN", "STOP"],
            words_on: [cx.sh.roll_mute.load(Relaxed), cx.sh.roll_full.load(Relaxed), cx.sh.roll_down.load(Relaxed), false],
            foot_cap: "PLAYS",
            foot: cx.plays.to_string(),
            hint: "LEFT HAND = PITCH OF THE ROLL".into(),
            left: format!("RATE {}  \u{b7}  SPIN {:.0} %", RATES[cx.sh.get(RO_RATE).clamp(0, 6) as usize], speed * 100.0),
            right: format!("LAST HIT {:.0} %  \u{b7}  {:+.0} ST", cx.sh.out.roll_gain.get() * 100.0, cx.sh.out.roll_semis.get()),
        }
    }

    fn pad(&mut self, cx: &mut Cx, k: usize, down: bool) {
        if down {
            self.flash[k] = 4;
            if cx.sh.get(RO_LATCH) == 1 {
                cx.sh.roll_latch.fetch_xor(1 << k, Relaxed);
            }
        }
    }

    fn seg(&mut self, cx: &mut Cx, k: usize) {
        cx.sh.t.set(RO_LATCH, k.min(1) as i32);
        cx.sh.roll_latch.store(0, Relaxed);
    }

    fn word(&mut self, cx: &mut Cx, k: usize) {
        match k {
            0 => {
                cx.sh.roll_mute.fetch_xor(true, Relaxed);
            }
            1 => {
                cx.sh.roll_full.fetch_xor(true, Relaxed);
            }
            2 => {
                cx.sh.roll_down.fetch_xor(true, Relaxed);
            }
            _ => {
                cx.sh.roll_latch.store(0, Relaxed);
                cx.say("ROLLS STOPPED");
            }
        }
    }

    fn foot(&mut self, cx: &mut Cx, d: i32) {
        cx.route_step = d;
    }

    fn frame(&mut self, cx: &mut Cx, p: &Reading, _hands: [f32; 2]) -> Motor {
        for f in self.flash.iter_mut() {
            *f = f.saturating_sub(1);
        }
        let row = cx.sh.get(RO_RATE).clamp(0, 6);
        let zero = match self.zero {
            // the row was changed somewhere else: the notch the platter is in is now that rate
            Some(z) if row == self.last_rate => z,
            _ => p.angle - row as f64 * NOTCH,
        };
        self.zero = Some(zero);
        let want = ((p.angle - zero) / NOTCH).round().clamp(0.0, 6.0) as i32;
        if want != row {
            cx.sh.t.set(RO_RATE, want);
        }
        self.last_rate = want;
        // a spring toward the notch of the rate it is on: a click between rates, and a soft wall past the ends
        let pull = cx.sh.get(RO_DETENT) as f32 / 100.0 * NOTCH_MNM;
        if pull > 0.0 {
            Motor { torque: TORQUE, drag: NOTCH_DRAG, haptic: Haptic::Spring { centre: zero + want as f64 * NOTCH, strength: pull }, ..Motor::OFF }
        } else {
            Motor { torque: TORQUE, drag: 0.05, ..Motor::OFF }
        }
    }

    fn art(&self, c: &mut Canvas, cx: &Cx, p: &Reading) {
        let rate = cx.sh.get(RO_RATE).clamp(0, 6) as usize;
        let rolling = cx.sh.out.roll_on.load(Relaxed) != 0;
        kit::halo(c, CX, CY, &[(176.0, 0.03), (160.0, 0.035)], 150.0, accent());
        // one bar of this rate round the outside: a tick a hit, the one the transport is on lit
        let ticks = (4.0 / RATE_BEATS[rate]).round() as usize;
        let now = if cx.running { Some(((cx.beat.rem_euclid(4.0)) / RATE_BEATS[rate]) as usize % ticks) } else { None };
        for i in 0..ticks {
            let a = i as f32 / ticks as f32 * std::f32::consts::TAU;
            let beat = (i as f64 * RATE_BEATS[rate]).fract() < 1e-6;
            let (x0, y0) = polar(if beat { 146.0 } else { 152.0 }, a);
            let (x1, y1) = polar(168.0, a);
            let rgb = if now == Some(i) { if rolling { accent() } else { kit::INK } } else if beat { kit::DIM } else { kit::OFF };
            c.line(x0, y0, x1, y1, if now == Some(i) { 3.0 } else { 2.0 }, rgb);
        }
        // the seven rates where their notches are: the platter's dot points at the one it is on
        let zero = self.zero.unwrap_or(p.angle - rate as f64 * NOTCH);
        for (i, name) in RATES.iter().enumerate() {
            let a = (zero + i as f64 * NOTCH).rem_euclid(TAU) as f32;
            let (x, y) = polar(112.0, a);
            kit::text(c, name, x as i32, y as i32 + 5, Face::S14, if i == rate { accent() } else { kit::DIM }, 0, 0.0);
            let (x0, y0) = polar(84.0, a);
            let (x1, y1) = polar(92.0, a);
            c.line(x0, y0, x1, y1, 2.0, if i == rate { accent() } else { kit::LINE2 });
        }
        c.ring(CX, CY, 80.0, 1.0, kit::LINE2);
    }

    fn disc(&self, cx: &Cx, _p: &Reading) -> (String, bool, String, u32) {
        let rate = cx.sh.get(RO_RATE).clamp(0, 6) as usize;
        let small = if cx.sh.roll_mute.load(Relaxed) {
            ("MUTE".to_string(), kit::DIM)
        } else if cx.sh.out.roll_on.load(Relaxed) != 0 {
            ("ROLLING".to_string(), accent())
        } else {
            ("HOLD A PAD".to_string(), kit::DIM)
        };
        (RATES[rate].to_string(), false, small.0, small.1)
    }

    fn enter(&mut self, cx: &mut Cx) {
        self.zero = None;
        cx.sh.roll_latch.store(0, Relaxed);
    }

    fn leave(&mut self, cx: &mut Cx) {
        cx.sh.roll_latch.store(0, Relaxed);
    }

    fn extras(&self, sh: &Shared) -> Vec<Param> {
        vec![Param { label: "Roll words".into(), value: format!("{} {} {}", sh.roll_mute.load(Relaxed) as u8, sh.roll_full.load(Relaxed) as u8, sh.roll_down.load(Relaxed) as u8), norm: None }]
    }

    fn restore(&mut self, sh: &Shared, saved: &[Param]) {
        if let Some(t) = saved.iter().find(|s| s.norm.is_none() && s.label == "Roll words") {
            let b: Vec<bool> = t.value.split_whitespace().map(|v| v == "1").collect();
            if b.len() == 3 {
                sh.roll_mute.store(b[0], Relaxed);
                sh.roll_full.store(b[1], Relaxed);
                sh.roll_down.store(b[2], Relaxed);
            }
        }
        sh.roll_latch.store(0, Relaxed);
        self.zero = None;
    }
}
