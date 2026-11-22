//! Etch's sound, on the audio thread. Nothing here waits, allocates or frees: the buffers are made in `new`, the
//! settings, the fader table and the platter's readings come in as atomics, and the sound arrives through a slot that
//! is only tried.
//!
//! The sound is read at the platter's own angle (as Scribble's SCRATCH does): position 0 is the angle in
//! `Shared::zero`, one turn is `TURN_SECONDS` of the sound, and the place it starts from is the CUE. So what is heard
//! is where the platter really is, whether the motor put it there or a hand did.
//!
//! The fader has three sources. Stopped it is live (L1 or the hand sensor, so the platter can be tried out). Playing
//! it is the pattern's fader lane, from the table the screen thread wrote, read at the beat of the transport (the
//! same clock the screen's playhead and the motor's target use). Recording it is live again, and the platter's angle
//! and the fader are written into the pass's banks 96 times a beat.

use super::model::*;
use super::shared::Shared;
use crate::apps::scribble::model::fader;
use crate::apps::scribble::sounds::{self, Sound};
use crate::clock::Snap;
use crate::platter::{Follower, Reading};
use std::f64::consts::TAU;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::Arc;

/// Frames rendered per call (a longer callback is rendered in parts).
pub const CHUNK: usize = 1024;
/// Sound samples to one radian of platter.
const SPR: f64 = sounds::RATE as f64 * TURN_SECONDS / TAU;
/// Under this read rate (1 = the sound's own speed) the level falls with the speed.
const REST_RATE: f32 = 0.03;
const CLICK_FRAMES: u32 = 720;

#[inline]
fn glide(g: &mut f32, to: f32, k: f32) -> f32 {
    *g += k * (to - *g);
    *g
}
fn glide_k(seconds: f32, sr: f32) -> f32 {
    1.0 - (-1.0 / (seconds.max(1e-4) * sr)).exp()
}

pub struct Engine {
    pub sr: f32,
    follower: Follower,
    ang: Box<[f64]>,
    vel: Box<[f32]>,
    sound: Arc<Sound>,
    panic_seen: u32,
    peak: f32,
    level: f32,
    rest_g: f32,
    fad_g: f32,
    click_left: u32,
    click_hz: f32,
    last_beat_i: i64,
    /// The cell written last and the pass it was in (to clear a cell's flag when a new pass reaches it).
    rec_cell: i64,
    rec_pass: i64,
    was_rec: bool,
}

impl Engine {
    pub fn new(sr: f32) -> Box<Engine> {
        Box::new(Engine {
            sr,
            follower: Follower::new(),
            ang: vec![0.0; CHUNK].into_boxed_slice(),
            vel: vec![0.0; CHUNK].into_boxed_slice(),
            sound: Arc::clone(&sounds::builtins()[0]),
            panic_seen: 0,
            peak: 0.0,
            level: 0.0,
            rest_g: 0.0,
            fad_g: 1.0,
            click_left: 0,
            click_hz: 1000.0,
            last_beat_i: i64::MIN,
            rec_cell: -1,
            rec_pass: -1,
            was_rec: false,
        })
    }

    pub fn set_rate(&mut self, sr: f32) {
        self.sr = sr;
    }

    /// Call once a callback, before `run`: the platter's newest reading, and a new sound if one is waiting.
    pub fn begin(&mut self, sh: &Shared, reading: Reading) {
        self.follower.block(reading);
        let g = sh.sound_gen.load(Relaxed);
        if g != sh.sound_ack.load(Relaxed) {
            if let Ok(mut slot) = sh.sound.try_lock() {
                if let Some(s) = slot.take() {
                    // the screen thread still holds the old one, so letting go of it here frees nothing
                    self.sound = s;
                }
                sh.sound_ack.store(g, Relaxed);
            }
        }
    }

    /// Renders `l.len()` frames (at most `CHUNK`) into `l` and `r`. `snap` is the transport at the first of them.
    pub fn run(&mut self, sh: &Shared, snap: &Snap, l: &mut [f32], r: &mut [f32]) {
        let n = l.len().min(r.len()).min(CHUNK);
        if n == 0 {
            return;
        }
        let dt = 1.0 / self.sr as f64;
        for i in 0..n {
            let (a, v) = self.follower.next(dt);
            self.ang[i] = a;
            self.vel[i] = v as f32;
        }
        let p = sh.panic.load(Relaxed);
        if p != self.panic_seen {
            self.panic_seen = p;
            self.click_left = 0;
        }
        let s = &self.sound;
        let len = s.len() as f64;
        let zero = sh.zero();
        let cue = sh.get(P_CUE) as f64 / 100.0 * len;
        let armed = sh.armed.load(Relaxed);
        let rec = sh.rec.load(Relaxed) && snap.running;
        let hold = armed && sh.hold.load(Relaxed);
        let hand = if armed { sh.hands[0].get() } else { 0.0 };
        let touched = sh.touched.load(Relaxed);
        let cut_mode = sh.get(P_FHOLD) == 0;
        let curve = sh.get(P_CURVE);
        let click_on = sh.get(P_CLICK) != 0;
        let click_amp = sh.get(P_CLICKLVL).clamp(0, 100) as f32 / 100.0;
        let cin = sh.count_in();
        // the pitch: the sound is read this much faster (or slower) than its own speed for the same platter angle
        let ratio = 2f64.powf(sh.get(P_PITCH) as f64 / 12.0);
        let seq_len = sh.seq_len.get().max(1.0) as f64;
        let cells = sh.seq_cells.load(Relaxed) as usize;
        let live_fader = {
            let digital = if hold == cut_mode { 0.0 } else { 1.0 };
            digital * fader(curve, hand)
        };
        let fader_active = hold || hand > 0.05;
        let kf = glide_k(0.002, self.sr);
        let krest = glide_k(0.015, self.sr);
        let gain = {
            let lv = sh.get(P_LEVEL) as f32 / 100.0;
            lv * lv / 0.64
        };
        if rec && !self.was_rec {
            self.rec_cell = -1;
            self.rec_pass = -1;
        }
        self.was_rec = rec;
        let mut pos = 0.0;
        let mut rate = 0.0f32;
        let mut fad_now = 0.0f32;
        let mut peak = self.peak * 0.97;
        for i in 0..n {
            let beat = snap.beat_at(i, self.sr);
            // clicks: every beat while recording (the count-in always)
            if snap.running {
                let bi = beat.floor() as i64;
                if bi != self.last_beat_i {
                    self.last_beat_i = bi;
                    if rec && (click_on || beat < cin) {
                        self.click_left = CLICK_FRAMES;
                        self.click_hz = if bi.rem_euclid(4) == 0 { 1600.0 } else { 1000.0 };
                    }
                }
            } else {
                self.last_beat_i = i64::MIN;
            }
            // the fader
            let want = if !snap.running {
                live_fader
            } else if rec {
                live_fader
            } else if cells > 0 {
                let lp = (beat / seq_len).floor();
                let phase = (beat - lp * seq_len).max(0.0);
                let x = (phase * RES as f64).min(cells as f64 - 1e-6);
                let c = x as usize;
                let f = (x - c as f64) as f32;
                let bank = (lp as i64 & 1) as usize;
                let a = f32::from_bits(sh.ftab[bank][c].load(Relaxed));
                let b = f32::from_bits(sh.ftab[bank][(c + 1).min(cells)].load(Relaxed));
                (a + (b - a) * f).clamp(0.0, 1.0)
            } else {
                0.0
            };
            // the sound at the platter's angle
            pos = cue + (self.ang[i] - zero) * SPR * ratio;
            rate = (self.vel[i] as f64 * SPR / self.sr as f64 * ratio) as f32;
            let mut y = s.read(pos, rate);
            let slow = rate.abs();
            glide(&mut self.rest_g, if slow < 1e-4 { 0.0 } else { (slow / REST_RATE).min(1.0) }, krest);
            if self.rest_g < 1e-5 && slow < 1e-4 {
                self.rest_g = 0.0;
            }
            y *= self.rest_g;
            fad_now = glide(&mut self.fad_g, want, kf);
            y *= fad_now;
            // recording: what the platter and the fader are doing, written into the pass's banks
            if rec && beat >= cin && cells > 0 {
                let rb = beat - cin;
                let pass = (rb / seq_len).floor() as i64;
                let cell = (((rb - pass as f64 * seq_len) * RES as f64) as i64).clamp(0, MAX_CELLS as i64 - 1);
                if cell != self.rec_cell || pass != self.rec_pass {
                    if pass != self.rec_pass && self.rec_pass >= 0 {
                        sh.out.rec_passes.store(pass as u32, Relaxed);
                    }
                    let b = (pass & 1) as usize;
                    let c = cell as usize;
                    if pass != self.rec_pass {
                        // a new pass: what the bank held two passes ago is not this pass's
                        for f in sh.rflag[b].iter() {
                            f.store(0, Relaxed);
                        }
                    }
                    sh.rpos[b][c].store((((self.ang[i] - zero) / TAU) as f32).to_bits(), Relaxed);
                    sh.rfad[b][c].store(want.to_bits(), Relaxed);
                    sh.rflag[b][c].store(super::record::FL_SEEN | if touched { super::record::FL_TOUCH } else { 0 } | if fader_active { super::record::FL_FADER } else { 0 }, Relaxed);
                    self.rec_cell = cell;
                    self.rec_pass = pass;
                    sh.out.rec_cell.store(cell as u32, Relaxed);
                }
            }
            if self.click_left > 0 {
                let k = CLICK_FRAMES - self.click_left;
                let env = (1.0 - k as f32 / CLICK_FRAMES as f32).powi(2);
                y += (std::f32::consts::TAU * self.click_hz * k as f32 / self.sr).sin() * env * click_amp;
                self.click_left -= 1;
            }
            let y = if y.is_finite() { (y * gain).clamp(-1.0, 1.0) } else { 0.0 };
            l[i] = y;
            r[i] = y;
            peak = peak.max(y.abs());
        }
        self.peak = peak;
        sh.out.peak.set(peak);
        sh.out.pos.set((pos.rem_euclid(len) / len) as f32);
        sh.out.rate.set(rate);
        sh.out.fader.set(fad_now);
        sh.out.angle.store(self.ang[n - 1].to_bits(), Relaxed);
        let end = snap.beat_at(n, self.sr);
        sh.out.beat_end.store(end.to_bits(), Relaxed);
        sh.out.blocks.fetch_add(1, Relaxed);
    }
}
