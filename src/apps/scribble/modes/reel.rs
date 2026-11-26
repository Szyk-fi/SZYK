//! REEL: another app's sound on a tape that the platter drives.
//!
//! What the app hears (one source of the audio bus: another app's output, or the device's input) is written into
//! twelve seconds of memory all the time. With the motor running, a read head plays it back at the platter's speed
//! against 33 1/3: left alone that is the sound as it arrives. Push the platter and it runs fast, drag it and it
//! runs slow and falls behind, hold it and it stops (the pitch falls over the Hold fall time), throw it backwards
//! and the sound runs backwards. Let go and CATCH decides how it gets back: GLIDE plays faster until it has caught
//! up, JUMP crossfades to the present, STAY stays behind (an echo of what was played).
//!
//! With the motor stopped the sound passes through untouched.
//!
//! What it cannot do: reach the master mix. The device's mix is summed after the apps and is not on the audio bus,
//! so REEL acts on one source. While REEL reads a source, that source is heard only through Scribble.

use super::super::engine::{glide, glide_k, Io};
use super::super::shared::Shared;
use super::*;
use crate::platter::rpm_to_rads;
use std::sync::atomic::Ordering::Relaxed;

pub const REEL_SECONDS: usize = 12;
/// The bars of the picture: twelve a beat, eight beats.
pub const BINS: usize = 96;
pub const BINS_PER_BEAT: usize = 12;
/// The read head is never closer to the write head than this (the curve through the samples needs two ahead).
const LIVE_GAP: f64 = 3.0;
/// Under this speed (1 = as it arrived) the level falls with the speed, so a stopped tape is silent.
const REST_RATE: f32 = 0.03;
pub const STUTTER_BEATS: [f64; 4] = [1.0, 0.5, 0.25, 0.125];
pub const BACK_BEATS: [f64; 4] = [0.5, 1.0, 2.0, 4.0];
pub const CATCH: [&str; 3] = ["GLIDE", "JUMP", "STAY"];
const STOP_DRAG: f32 = 0.3;
const BRAKE_DRAG: f32 = 0.01;
/// SPIN throws the platter backwards at this speed and torque for one beat.
const SPIN_RPM: f32 = -150.0;
const SPIN_TORQUE: f32 = 6.0;

pub struct ReelEng {
    buf: Box<[f32]>,
    w: u64,
    rd: f64,
    rate: f32,
    on: f32,
    lp: f32,
    /// A stutter: the start and length of the slice the read head goes round.
    lap: Option<(f64, f64, usize)>,
    xf: f32,
    xf_from: f64,
    hit_seen: [u32; 8],
    live_seen: u32,
    mute_g: f32,
    bin_peak: f32,
    bin_left: f64,
    bin_head: u32,
    rest_g: f32,
}

impl ReelEng {
    pub fn new() -> ReelEng {
        ReelEng { buf: vec![0.0; REEL_SECONDS * 48_000].into_boxed_slice(), w: 8, rd: 8.0 - LIVE_GAP, rate: 1.0, on: 0.0, lp: 0.0, lap: None, xf: 0.0, xf_from: 0.0, hit_seen: [0; 8], live_seen: 0, mute_g: 1.0, bin_peak: 0.0, bin_left: 0.0, bin_head: 0, rest_g: 1.0 }
    }
    pub fn panic(&mut self) {
        self.lap = None;
    }

    #[inline]
    fn at(&self, pos: f64) -> f32 {
        let n = self.buf.len() as i64;
        let i = pos.floor() as i64;
        let t = (pos - i as f64) as f32;
        let g = |k: i64| self.buf[(i + k).rem_euclid(n) as usize];
        let (a, b, c, e) = (g(-1), g(0), g(1), g(2));
        ((0.5 * (e - a) + 1.5 * (b - c)) * t + (a - 2.5 * b + 2.0 * c - 0.5 * e)) * t * t + 0.5 * (c - a) * t + b
    }

    fn jump(&mut self, to: f64) {
        self.xf_from = self.rd;
        self.rd = to;
        self.xf = 1.0;
    }

    pub fn run(&mut self, sh: &Shared, io: &Io, l: &mut [f32], r: &mut [f32]) {
        let n = l.len();
        let cap = self.buf.len();
        if io.fresh {
            // the mode came on screen: nothing of what was heard before it is on the tape
            for v in self.buf.iter_mut() {
                *v = 0.0;
            }
            self.rd = self.w as f64 - LIVE_GAP;
            self.lap = None;
            self.xf = 0.0;
            self.on = 0.0;
            self.rate = 1.0;
            for k in 0..8 {
                self.hit_seen[k] = sh.hits[k].load(Relaxed);
            }
            self.live_seen = sh.reel_live.load(Relaxed);
        }
        let engaged = io.snap.running;
        let touched = sh.touched.load(Relaxed);
        let beat = (60.0 / io.snap.bpm.max(20.0) * io.sr) as f64;
        let far = (cap - 64) as f64;
        // the pads: a stutter while one of the first four is held, a step back for each of the other four
        for k in 0..8 {
            let h = sh.hits[k].load(Relaxed);
            if h != self.hit_seen[k] {
                self.hit_seen[k] = h;
                if !engaged {
                    continue;
                }
                if k < 4 {
                    let len = (beat * STUTTER_BEATS[k]).max(64.0);
                    self.lap = Some((self.rd - len, len, k));
                    let to = self.rd - len;
                    self.jump(to);
                } else {
                    let to = (self.rd - beat * BACK_BEATS[k - 4]).max(self.w as f64 - far);
                    self.jump(to);
                }
            }
        }
        if let Some((_, _, k)) = self.lap {
            if !sh.pads[k].load(Relaxed) || !engaged {
                self.lap = None;
            }
        }
        let lv = sh.reel_live.load(Relaxed);
        if lv != self.live_seen {
            self.live_seen = lv;
            self.lap = None;
            let to = self.w as f64 - LIVE_GAP;
            self.jump(to);
        }
        let catch = sh.get(R_CATCH);
        let extra = sh.get(R_RATE) as f32 / 100.0;
        let w33 = rpm_to_rads(RPM_33) as f32;
        let (k_fall, k_rise, k_on) = (glide_k(sh.get(R_FALL).max(1) as f32 * 0.001, io.sr), glide_k(0.01, io.sr), glide_k(0.005, io.sr));
        let mute_to = if sh.reel_mute.load(Relaxed) { 0.0 } else { 1.0 };
        let k_rest = glide_k(0.015, io.sr);
        let bin_len = (beat / BINS_PER_BEAT as f64).max(16.0);
        let mut step = self.rate;
        for i in 0..n {
            let x = io.src.get(i).copied().unwrap_or(0.0);
            self.buf[(self.w % cap as u64) as usize] = x;
            self.w += 1;
            self.bin_peak = self.bin_peak.max(x.abs());
            self.bin_left -= 1.0;
            if self.bin_left <= 0.0 {
                self.bin_left += bin_len;
                self.bin_head = self.bin_head.wrapping_add(1);
                sh.reel_bins[self.bin_head as usize % BINS].set(self.bin_peak.min(1.0));
                sh.reel_bin_head.store(self.bin_head, Relaxed);
                self.bin_peak = 0.0;
            }
            let live = self.w as f64 - LIVE_GAP;
            if !engaged {
                // through: the head stays at the present
                self.rd = live;
                self.rate = 1.0;
                step = 1.0;
            } else {
                let want = io.vel[i] / w33;
                // slowing down takes the Hold fall time; speeding up, or a change of direction, is at once
                let k = if want.abs() < self.rate.abs() && (want * self.rate >= 0.0 || want.abs() < 0.2) { k_fall } else { k_rise };
                step = glide(&mut self.rate, want, k);
                let behind = live - self.rd;
                if !touched && self.lap.is_none() && (want - 1.0).abs() < 0.1 && behind > 0.5 {
                    // faster, easing off over the last tenth of a second so it lands without a bump
                    let ease = (behind / (0.1 * io.sr as f64)) as f32;
                    match catch {
                        0 => step += extra.min(ease),
                        // JUMP: anything over 20 ms behind is crossed to the present; less is eased in
                        1 if behind > 0.02 * io.sr as f64 => {
                            if self.xf <= 0.0 {
                                self.jump(live);
                            }
                        }
                        1 => step += ease.min(0.2),
                        _ => {}
                    }
                }
                self.rd += step as f64;
                if let Some((start, len, _)) = self.lap {
                    // round the slice: the join is crossfaded like any other jump
                    if self.rd >= start + len {
                        let to = self.rd - len;
                        self.jump(to);
                    } else if self.rd < start {
                        let to = self.rd + len;
                        self.jump(to);
                    }
                }
                // the tape has two ends: the present, and twelve seconds ago
                self.rd = self.rd.min(live).max(self.w as f64 - far);
            }
            let mut y = self.at(self.rd);
            if self.xf > 0.0 {
                self.xf_from = (self.xf_from + step as f64).min(live).max(self.w as f64 - far);
                y += (self.at(self.xf_from) - y) * self.xf;
                self.xf = (self.xf - 1.0 / (0.01 * io.sr)).max(0.0);
            }
            // read faster than it was recorded, the top is taken off (one pole: it softens what would fold over)
            let kl = (1.2 / step.abs().max(1.2)).clamp(0.15, 1.0);
            self.lp += kl * (y - self.lp);
            y = self.lp;
            let slow = step.abs();
            glide(&mut self.rest_g, if slow < 1e-4 { 0.0 } else { (slow / REST_RATE).min(1.0) }, k_rest);
            if self.rest_g < 1e-5 && slow < 1e-4 {
                self.rest_g = 0.0;
            }
            y *= self.rest_g;
            let on = glide(&mut self.on, if engaged { 1.0 } else { 0.0 }, k_on);
            let out = (x + (y - x) * on) * glide(&mut self.mute_g, mute_to, k_on);
            l[i] = out;
            r[i] = out;
        }
        sh.out.reel_behind.set(((self.w as f64 - LIVE_GAP - self.rd) / beat) as f32);
        sh.out.rate.set(if engaged { step } else { 1.0 });
    }
}

pub struct Reel {
    pub brake: bool,
    spin: u32,
    flash: [u32; 8],
}

impl Reel {
    pub fn new() -> Reel {
        Reel { brake: false, spin: 0, flash: [0; 8] }
    }
}

impl Mode for Reel {
    fn panel(&self, cx: &Cx, _p: &Reading) -> Panel {
        let behind = cx.sh.out.reel_behind.get();
        let mut tiles: [Tile; 8] = Default::default();
        for (k, name) in ["1/4", "1/8", "1/16", "1/32", "-1/2", "-1", "-2", "-4"].iter().enumerate() {
            tiles[k] = Tile::new(*name, if k < 4 { cx.sh.pads[k].load(Relaxed) && cx.running } else { self.flash[k] > 0 });
        }
        Panel {
            sub: if cx.source.is_empty() { "NO SOURCE: CHOOSE ONE BELOW".into() } else { format!("HEARS {}", cx.source.to_uppercase()) },
            tiles,
            seg_cap: "CATCH UP",
            seg: CATCH.to_vec(),
            seg_on: Some(cx.sh.get(R_CATCH).clamp(0, 2) as usize),
            words: ["LIVE", "BRAKE", "SPIN", "MUTE"],
            words_on: [cx.running && behind < 0.02, self.brake, self.spin > 0, cx.sh.reel_mute.load(Relaxed)],
            foot_cap: "SOURCE",
            foot: if cx.source.is_empty() { "NONE".into() } else { cx.source.to_string() },
            hint: "PUSH, DRAG, HOLD OR THROW IT".into(),
            left: if !cx.running { "MOTOR OFF: THE SOUND PASSES THROUGH".into() } else if behind < 0.02 { "AT THE PRESENT".into() } else { format!("{behind:.2} BEATS BEHIND") },
            right: if cx.running { format!("{:.0} % SPEED", (cx.sh.out.rate.get() * 100.0).round() + 0.0) } else { String::new() },
        }
    }

    fn pad(&mut self, cx: &mut Cx, k: usize, down: bool) {
        if down {
            self.flash[k] = 6;
            if !cx.running {
                cx.say("START THE MOTOR FIRST: STOPPED, THE SOUND PASSES THROUGH");
            }
        }
    }

    fn seg(&mut self, cx: &mut Cx, k: usize) {
        cx.sh.t.set(R_CATCH, k as i32);
    }

    fn word(&mut self, cx: &mut Cx, k: usize) {
        match k {
            0 => {
                cx.sh.reel_live.fetch_add(1, Relaxed);
            }
            1 => self.brake = !self.brake,
            // one beat backwards, then the motor takes it up again
            2 => self.spin = ((60.0 / cx.bpm.max(20.0)) * 30.0).round().max(1.0) as u32,
            _ => {
                cx.sh.reel_mute.fetch_xor(true, Relaxed);
            }
        }
    }

    fn foot(&mut self, cx: &mut Cx, d: i32) {
        cx.source_step = d;
    }

    fn frame(&mut self, cx: &mut Cx, _p: &Reading, _hands: [f32; 2]) -> Motor {
        for f in self.flash.iter_mut() {
            *f = f.saturating_sub(1);
        }
        let torque = torque_of(cx.sh.get(P_TORQUE));
        if !cx.running {
            self.spin = 0;
            return Motor { torque, drag: STOP_DRAG, ..Motor::OFF };
        }
        if self.spin > 0 {
            self.spin -= 1;
            return Motor::spin(SPIN_RPM, SPIN_TORQUE);
        }
        if self.brake {
            return Motor { torque, drag: BRAKE_DRAG, ..Motor::OFF };
        }
        Motor::spin(RPM_33, torque)
    }

    fn art(&self, c: &mut Canvas, cx: &Cx, _p: &Reading) {
        let behind = cx.sh.out.reel_behind.get().max(0.0);
        let head = cx.sh.reel_bin_head.load(Relaxed) as usize;
        let per = std::f32::consts::TAU / BINS as f32;
        // the last eight beats, the newest at the top and older ones anticlockwise from it
        let at_bin = behind * BINS_PER_BEAT as f32;
        for j in 0..BINS {
            let v = cx.sh.reel_bins[(head + BINS - j) % BINS].get();
            let a = -(j as f32 + 0.5) * per;
            let (x0, y0) = polar(100.0, a);
            let (x1, y1) = polar(106.0 + v.sqrt() * 42.0, a);
            // what lies between the read head and the present has not been played back yet
            let ahead = cx.running && (j as f32) < at_bin;
            c.line(x0, y0, x1, y1, 2.0, if ahead { accent() } else { kit::OFF });
        }
        c.ring(CX, CY, 92.0, 1.0, kit::LINE2);
        // the present: a fixed mark at the top; the read head: a dot that falls back from it
        let (x0, y0) = polar(88.0, 0.0);
        let (x1, y1) = polar(160.0, 0.0);
        c.line(x0, y0, x1, y1, 2.5, kit::INK);
        if cx.running {
            let a = -(at_bin.min(BINS as f32 - 1.0)) * per;
            if at_bin > 0.3 {
                kit::arc(c, CX, CY, 168.0, 3.0, a, 0.0, accent(), 1.0);
            }
            let (x, y) = polar(168.0, a);
            c.circle(x, y, 6.0, kit::INK);
        }
    }

    fn disc(&self, cx: &Cx, _p: &Reading) -> (String, bool, String, u32) {
        let behind = cx.sh.out.reel_behind.get();
        if !cx.running {
            ("THROUGH".into(), false, "MOTOR OFF".into(), kit::DIM)
        } else if cx.sh.touched.load(Relaxed) {
            (format!("{behind:.1}"), true, "HAND ON".into(), accent())
        } else if behind < 0.02 {
            ("LIVE".into(), false, "33 RPM".into(), kit::DIM)
        } else {
            (format!("{behind:.1}"), true, "BEATS BEHIND".into(), kit::DIM)
        }
    }

    fn leave(&mut self, cx: &mut Cx) {
        self.brake = false;
        self.spin = 0;
        cx.sh.reel_mute.store(false, Relaxed);
    }
}
