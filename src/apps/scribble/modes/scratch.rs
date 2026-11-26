//! SCRATCH: a sound on the platter.
//!
//! The sound is read at the platter's own angle: one turn is 1.8 s of it (a turn at 33 1/3), whichever way and
//! however fast the platter goes. So the motor at 33 plays it at its own pitch, at 45 a third faster and higher (a
//! 33 played at 45), and a hand on the platter is a scratch. Nothing is scheduled: there is no play head apart from
//! the platter.
//!
//! * Pads, top row: four cue points. A pad whose cue is not set sets it where the sound is; a set one jumps there
//!   (the two places are crossfaded over a few milliseconds). L1 + pad sets it anew; holding it empties it.
//! * Pads, second row: four one-shots, played straight (not through the platter).
//! * CUT silences the platter, REV runs the motor backwards, BRAKE lets it run down slowly, SLIP keeps the place
//!   the sound would have reached while a hand holds it and goes there when the hand lets go.
//! * The left hand over its sensor is the crossfader: away is open, close is shut.

use super::super::engine::{glide, glide_k, Io, Shot};
use super::super::shared::Shared;
use super::super::sounds;
use super::*;
use crate::platter::{rpm_to_rads, Haptic};
use std::f64::consts::TAU;
use std::sync::atomic::Ordering::Relaxed;

/// Sound samples to one radian of platter.
const SPR: f64 = sounds::RATE as f64 * TURN_SECONDS / TAU;
/// Where the needle is on the screen (radians, clockwise from the top).
pub const NEEDLE: f32 = 123.0 * std::f32::consts::PI / 180.0;
/// Drag of a stopped deck (it comes to rest in under half a second) and of BRAKE (about two seconds).
const STOP_DRAG: f32 = 0.3;
const BRAKE_DRAG: f32 = 0.01;
/// Under this read rate (1 = the sound's own speed) the level falls with the speed.
const REST_RATE: f32 = 0.03;
/// Frames a cue tile is held before its cue is emptied.
const CLEAR_FRAMES: u32 = 18;

pub struct ScratchEng {
    /// The platter angle at which the sound is at its start, and the one before a jump (for the crossfade).
    origin: f64,
    old_origin: f64,
    xf: f32,
    live: bool,
    /// Where the sound was last read, in samples: a mode change or a callback boundary carries on from here.
    keep: f64,
    ghost: f64,
    was_touched: bool,
    jump_seen: u32,
    cut_g: f32,
    fad_g: f32,
    shots: [Shot; 4],
    hit_seen: [u32; 4],
    rest_g: f32,
}

impl ScratchEng {
    pub fn new() -> ScratchEng {
        ScratchEng { origin: 0.0, old_origin: 0.0, xf: 0.0, live: false, keep: 0.0, ghost: 0.0, was_touched: false, jump_seen: 0, cut_g: 1.0, fad_g: 1.0, shots: [Shot::default(); 4], hit_seen: [0; 4], rest_g: 0.0 }
    }
    pub fn new_sound(&mut self) {
        self.keep = 0.0;
        self.live = false;
    }
    pub fn panic(&mut self) {
        for s in self.shots.iter_mut() {
            s.stop();
        }
    }

    pub fn run(&mut self, sh: &Shared, io: &Io, l: &mut [f32], r: &mut [f32]) {
        let n = l.len();
        if n == 0 {
            return;
        }
        let s = io.sound;
        let len = s.len() as f64;
        if io.fresh || !self.live {
            // the sound goes on from where it was, wherever the platter is now
            self.origin = io.ang[0] - self.keep / SPR;
            self.xf = 0.0;
            self.live = true;
            self.jump_seen = sh.cue_jump.load(Relaxed);
            for k in 0..4 {
                self.hit_seen[k] = sh.hits[4 + k].load(Relaxed);
            }
            self.was_touched = sh.touched.load(Relaxed);
            self.ghost = self.keep;
        }
        let j = sh.cue_jump.load(Relaxed);
        if j != self.jump_seen {
            self.jump_seen = j;
            let cue = sh.cues[(j & 3) as usize].get();
            if cue >= 0.0 {
                self.old_origin = self.origin;
                self.origin = io.ang[0] - cue as f64 * len / SPR;
                self.xf = 1.0;
                self.ghost = cue as f64 * len;
            }
        }
        let touched = sh.touched.load(Relaxed);
        if touched && !self.was_touched {
            self.ghost = (io.ang[0] - self.origin) * SPR;
        }
        if !touched && self.was_touched && sh.slip.load(Relaxed) {
            self.old_origin = self.origin;
            self.origin = io.ang[0] - self.ghost / SPR;
            self.xf = 1.0;
        }
        self.was_touched = touched;
        let armed = sh.armed.load(Relaxed);
        let shot_gain = sh.get(S_SHOTS) as f32 / 100.0;
        for k in 0..4 {
            let h = sh.hits[4 + k].load(Relaxed);
            if h != self.hit_seen[k] {
                self.hit_seen[k] = h;
                if armed {
                    self.shots[k].fire(shot_gain, 1.0);
                }
            }
        }
        let kit = sounds::kit();
        let ex = sounds::extras();
        let shot_data: [&[f32]; 4] = [&kit.hits[0], &kit.hits[1], &ex[0], &ex[1]];
        let per = (sounds::RATE / io.sr) as f64;
        let xstep = 1.0 / (sh.get(S_FADE).clamp(1, 20) as f32 * 0.001 * io.sr);
        let cut_to = if sh.cut.load(Relaxed) { 0.0 } else { 1.0 };
        let fad_to = fader(sh.get(S_CURVE), sh.hands[0].get());
        let (kc, kf) = (glide_k(0.002, io.sr), glide_k(0.004, io.sr));
        let nominal = sh.nominal.get() as f64 * per;
        let krest = glide_k(0.015, io.sr);
        let mut pos = 0.0;
        let mut rate = 0.0f32;
        for i in 0..n {
            pos = (io.ang[i] - self.origin) * SPR;
            rate = (io.vel[i] as f64 * SPR / io.sr as f64) as f32;
            let mut y = s.read(pos, rate);
            if self.xf > 0.0 {
                let old = s.read((io.ang[i] - self.old_origin) * SPR, rate);
                y += (old - y) * self.xf;
                self.xf = (self.xf - xstep).max(0.0);
            }
            if touched {
                self.ghost += nominal;
            }
            // a stylus gives no signal from a groove that is not moving: under 3 % of its own speed the level falls
            // with the speed, and a platter at rest is silent wherever it rests
            // (the level moves over 15 ms, so passing through rest in a quick change of direction is not a gap)
            let slow = rate.abs();
            glide(&mut self.rest_g, if slow < 1e-4 { 0.0 } else { (slow / REST_RATE).min(1.0) }, krest);
            if self.rest_g < 1e-5 && slow < 1e-4 {
                self.rest_g = 0.0;
            }
            y *= self.rest_g;
            y *= glide(&mut self.cut_g, cut_to, kc) * glide(&mut self.fad_g, fad_to, kf);
            for (k, sh_) in self.shots.iter_mut().enumerate() {
                y += sh_.next(shot_data[k], io.sr);
            }
            l[i] = y;
            r[i] = y;
        }
        self.keep = pos.rem_euclid(len);
        // keep the numbers small: the same place, a whole number of loops nearer
        if pos.abs() > len * 64.0 {
            let shift = (pos / len).floor() * len / SPR;
            self.origin += shift;
            self.old_origin += shift;
        }
        sh.out.pos.set((self.keep / len) as f32);
        sh.out.rate.set(rate);
        sh.out.fader.set(self.fad_g * self.cut_g);
    }
}

pub struct Scratch {
    pub rev: bool,
    pub brake: bool,
    held: [u32; 4],
    flash: [u32; 8],
}

impl Scratch {
    pub fn new() -> Scratch {
        Scratch { rev: false, brake: false, held: [0; 4], flash: [0; 8] }
    }
    /// The speed the motor holds now, rpm (0: none).
    pub fn rpm(&self, cx: &Cx) -> f32 {
        let base = [RPM_33, RPM_45, 0.0][cx.sh.get(S_SPEED).clamp(0, 2) as usize];
        if !cx.running || self.brake {
            return 0.0;
        }
        base * (1.0 + cx.sh.get(S_PITCH) as f32 / 1000.0) * if self.rev { -1.0 } else { 1.0 }
    }
}

impl Mode for Scratch {
    fn panel(&self, cx: &Cx, p: &Reading) -> Panel {
        let s = cx.sound;
        let pos = cx.sh.out.pos.get();
        let sub = if s.bpm > 0.0 { format!("{:.0} BPM  \u{b7}  {:.0} BARS", s.bpm, s.beats / 4.0) } else { format!("{:.1} S", s.seconds()) };
        let mut tiles: [Tile; 8] = Default::default();
        for k in 0..4 {
            let set = cx.sh.cues[k].get() >= 0.0;
            tiles[k] = Tile { text: format!("CUE {}", k + 1), on: self.flash[k] > 0, dot: set.then_some(CUE_RGB[k]) };
        }
        for (k, name) in ["KICK", "SNARE", "STAB", "AH"].iter().enumerate() {
            tiles[4 + k] = Tile::new(*name, self.flash[4 + k] > 0);
        }
        let rpm = p.rpm();
        let pitch = if rpm.abs() > 0.5 { (rpm.abs() / RPM_33 - 1.0) * 100.0 } else { 0.0 };
        let left = if rpm.abs() < 0.05 { "0 RPM".to_string() } else { format!("{:.1} RPM  \u{b7}  PITCH {:+.1} %", rpm, pitch) };
        let right = if s.bpm > 0.0 {
            let bars = (s.beats / 4.0).max(1.0);
            format!("BAR {} OF {:.0}", ((pos * bars) as i32 + 1).min(bars as i32), bars)
        } else {
            format!("{:.1} OF {:.1} S", pos * s.seconds(), s.seconds())
        };
        Panel {
            sub,
            tiles,
            seg_cap: "PLATTER",
            seg: SPEEDS.to_vec(),
            seg_on: Some(cx.sh.get(S_SPEED).clamp(0, 2) as usize),
            words: ["CUT", "REV", "BRAKE", "SLIP"],
            words_on: [cx.sh.cut.load(Relaxed), self.rev, self.brake, cx.sh.slip.load(Relaxed)],
            foot_cap: "SOUND",
            foot: s.name.clone(),
            hint: "LEFT HAND = CROSSFADER".into(),
            left,
            right,
        }
    }

    fn pad(&mut self, cx: &mut Cx, k: usize, down: bool) {
        if !down {
            if k < 4 {
                self.held[k] = 0;
            }
            return;
        }
        self.flash[k] = 6;
        if k >= 4 {
            return;
        }
        self.held[k] = 1;
        let set = cx.sh.cues[k].get() >= 0.0;
        if cx.shift || !set {
            cx.sh.cues[k].set(cx.sh.out.pos.get().clamp(0.0, 1.0));
            cx.say(format!("CUE {} SET", k + 1));
        } else {
            cx.sh.jump_to_cue(k);
        }
    }

    fn seg(&mut self, cx: &mut Cx, k: usize) {
        cx.sh.t.set(S_SPEED, k as i32);
    }

    fn word(&mut self, cx: &mut Cx, k: usize) {
        match k {
            0 => {
                cx.sh.cut.fetch_xor(true, Relaxed);
            }
            1 => self.rev = !self.rev,
            2 => self.brake = !self.brake,
            _ => {
                cx.sh.slip.fetch_xor(true, Relaxed);
            }
        }
    }

    fn foot(&mut self, cx: &mut Cx, d: i32) {
        cx.sound_step = d;
    }

    fn frame(&mut self, cx: &mut Cx, _p: &Reading, _hands: [f32; 2]) -> Motor {
        for f in self.flash.iter_mut() {
            *f = f.saturating_sub(1);
        }
        for k in 0..4 {
            if self.held[k] > 0 {
                self.held[k] += 1;
                if self.held[k] == CLEAR_FRAMES && k > 0 {
                    cx.sh.cues[k].set(-1.0);
                    cx.say(format!("CUE {} EMPTY", k + 1));
                }
            }
        }
        let rpm = self.rpm(cx);
        cx.sh.nominal.set(rpm / RPM_33);
        let torque = torque_of(cx.sh.get(P_TORQUE));
        if rpm != 0.0 {
            Motor::spin(rpm, torque)
        } else if cx.sh.get(S_SPEED) == 2 {
            // FREE: the motor is off; the platter is the hand's
            Motor { torque, ..Motor::OFF }
        } else {
            Motor { torque, drag: if self.brake && cx.running { BRAKE_DRAG } else { STOP_DRAG }, haptic: Haptic::Free, ..Motor::OFF }
        }
    }

    fn art(&self, c: &mut Canvas, cx: &Cx, _p: &Reading) {
        let s = cx.sound;
        let pos = cx.sh.out.pos.get();
        kit::halo(c, CX, CY, &[(176.0, 0.03), (160.0, 0.035)], 150.0, accent());
        let n = sounds::PEAKS;
        let fad = cx.sh.out.fader.get();
        for i in 0..n {
            // the ring turns with the sound, so the place being read is always under the needle
            let a = NEEDLE + (i as f32 / n as f32 - pos) * std::f32::consts::TAU;
            let len = 6.0 + s.peaks[i].max(0.12) * 40.0;
            let (x0, y0) = polar(100.0, a);
            let (x1, y1) = polar(100.0 + len.min(48.0), a);
            let played = (i as f32 + 0.5) / n as f32 <= pos;
            c.line(x0, y0, x1, y1, 2.0, if played { if fad > 0.5 { accent() } else { 0x8A3A22 } } else { kit::OFF });
        }
        c.ring(CX, CY, 92.0, 1.0, kit::LINE2);
        for k in 0..4 {
            let cue = cx.sh.cues[k].get();
            if cue < 0.0 {
                continue;
            }
            let (x, y) = polar(160.0, NEEDLE + (cue - pos) * std::f32::consts::TAU);
            c.circle(x, y, 9.0, CUE_RGB[k]);
            kit::text(c, &format!("{}", k + 1), x as i32, y as i32 + 5, Face::S14, 0x000000, 0, 0.0);
        }
        let (x0, y0) = polar(88.0, NEEDLE);
        let (x1, y1) = polar(156.0, NEEDLE);
        c.line(x0, y0, x1, y1, 2.5, kit::INK);
    }

    fn disc(&self, cx: &Cx, p: &Reading) -> (String, bool, String, u32) {
        let small = if cx.sh.touched.load(Relaxed) {
            ("HAND ON".to_string(), accent())
        } else if self.rpm(cx) != 0.0 {
            (format!("MOTOR {}", SPEEDS[cx.sh.get(S_SPEED).clamp(0, 1) as usize]), kit::DIM)
        } else if p.velocity.abs() > rpm_to_rads(0.5) as f32 {
            ("COASTING".to_string(), kit::DIM)
        } else if cx.sh.get(S_SPEED) == 2 {
            ("FREE".to_string(), kit::DIM)
        } else {
            ("STOPPED".to_string(), kit::DIM)
        };
        (cx.sound.name.clone(), false, small.0, small.1)
    }

    fn enter(&mut self, _cx: &mut Cx) {
        self.held = [0; 4];
    }

    fn extras(&self, sh: &Shared) -> Vec<Param> {
        let cues: Vec<String> = (0..4).map(|k| format!("{:.5}", sh.cues[k].get())).collect();
        vec![
            Param { label: "Scratch cues".into(), value: cues.join(" "), norm: None },
            Param { label: "Scratch words".into(), value: format!("{} {} {}", sh.cut.load(Relaxed) as u8, self.rev as u8, sh.slip.load(Relaxed) as u8), norm: None },
        ]
    }

    fn restore(&mut self, sh: &Shared, saved: &[Param]) {
        let find = |what: &str| saved.iter().find(|s| s.norm.is_none() && s.label == what).map(|s| s.value.clone());
        if let Some(t) = find("Scratch cues") {
            for (k, v) in t.split_whitespace().take(4).enumerate() {
                if let Ok(f) = v.parse::<f32>() {
                    sh.cues[k].set(if f.is_finite() && f >= 0.0 { f.min(1.0) } else { -1.0 });
                }
            }
        }
        if let Some(t) = find("Scratch words") {
            let b: Vec<bool> = t.split_whitespace().map(|v| v == "1").collect();
            if b.len() == 3 {
                sh.cut.store(b[0], Relaxed);
                self.rev = b[1];
                sh.slip.store(b[2], Relaxed);
            }
        }
        self.brake = false;
    }
}
