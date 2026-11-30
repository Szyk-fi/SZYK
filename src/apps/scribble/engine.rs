//! Scribble's sound, on the audio thread. Nothing here waits, allocates or frees: every buffer is made in `new`, the
//! settings and the platter's readings come in as atomics, and the sound on the platter arrives through a slot that
//! is only tried.
//!
//! Each callback the platter's newest reading goes through a `Follower`, which gives every sample an angle and a
//! speed. The mode on screen is the one that sounds; changing mode fades the old one out in 5 ms and the new one in.

use super::model::*;
use super::modes::bow::BowEng;
use super::modes::crank::CrankEng;
use super::modes::flip::FlipEng;
use super::modes::grain::GrainEng;
use super::modes::juggle::JuggleEng;
use super::modes::phase::PhaseEng;
use super::modes::reel::ReelEng;
use super::modes::riser::RiserEng;
use super::modes::roll::RollEng;
use super::modes::scratch::ScratchEng;
use super::modes::step::StepEng;
use crate::note_bus::NoteOut;
use super::shared::Shared;
use super::sounds::{self, Sound};
use crate::clock::Snap;
use crate::platter::{Follower, Reading};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::Arc;

/// Frames rendered per call (a longer callback is rendered in parts).
pub const CHUNK: usize = 1024;
const FADE_FRAMES: f32 = 240.0;

/// What a mode's engine is given for one part of a callback.
pub struct Io<'a> {
    pub sr: f32,
    /// The platter's angle (radians, unwrapped) and speed (rad/s) at every sample.
    pub ang: &'a [f64],
    pub vel: &'a [f32],
    pub snap: Snap,
    pub sound: &'a Sound,
    /// What the app hears from another app for these samples (REEL); shorter than the block where there is none.
    pub src: &'a [f32],
    /// True on the first call after the mode came on screen or a new sound arrived.
    pub fresh: bool,
}

/// A one-pole glide toward a value: `g += k * (to - g)`.
#[inline]
pub fn glide(g: &mut f32, to: f32, k: f32) -> f32 {
    *g += k * (to - *g);
    *g
}
/// The `k` of `glide` for a time constant in seconds.
pub fn glide_k(seconds: f32, sr: f32) -> f32 {
    1.0 - (-1.0 / (seconds.max(1e-4) * sr)).exp()
}

/// A hit that plays once from its start: the one-shots, the kit.
#[derive(Clone, Copy, Default)]
pub struct Shot {
    at: f64,
    step: f64,
    gain: f32,
    on: bool,
}

impl Shot {
    pub fn fire(&mut self, gain: f32, speed: f64) {
        *self = Shot { at: 0.0, step: speed, gain, on: true };
    }
    pub fn stop(&mut self) {
        // a short way to silence: the caller fades what is left
        self.gain = 0.0;
        self.on = false;
    }
    pub fn on(&self) -> bool {
        self.on
    }
    #[inline]
    pub fn next(&mut self, data: &[f32], sr: f32) -> f32 {
        if !self.on {
            return 0.0;
        }
        let i = self.at as usize;
        if i + 1 >= data.len() {
            self.on = false;
            return 0.0;
        }
        let f = (self.at - i as f64) as f32;
        let y = data[i] + (data[i + 1] - data[i]) * f;
        self.at += self.step * (sounds::RATE / sr) as f64;
        y * self.gain
    }
}

pub struct Engine {
    pub sr: f32,
    follower: Follower,
    ang: Box<[f64]>,
    vel: Box<[f32]>,
    mode: i32,
    fade: f32,
    fresh: bool,
    level: f32,
    sound: Arc<Sound>,
    panic_seen: u32,
    peak: f32,
    pub scratch: ScratchEng,
    pub reel: ReelEng,
    pub crank: CrankEng,
    pub bow: BowEng,
    pub grain: GrainEng,
    pub step: StepEng,
    pub juggle: JuggleEng,
    pub flip: FlipEng,
    pub roll: RollEng,
    pub riser: RiserEng,
    pub phase: PhaseEng,
}

impl Engine {
    pub fn new(sr: f32) -> Box<Engine> {
        // the kit and the one-shots are made here, on the thread that builds the engine, never on the audio thread
        let _ = (sounds::kit(), sounds::extras());
        Box::new(Engine {
            sr,
            follower: Follower::new(),
            ang: vec![0.0; CHUNK].into_boxed_slice(),
            vel: vec![0.0; CHUNK].into_boxed_slice(),
            mode: -1,
            fade: 0.0,
            fresh: true,
            level: 0.0,
            sound: Arc::clone(&sounds::builtins()[0]),
            panic_seen: 0,
            peak: 0.0,
            scratch: ScratchEng::new(),
            reel: ReelEng::new(),
            crank: CrankEng::new(),
            bow: BowEng::new(),
            grain: GrainEng::new(),
            step: StepEng::new(),
            juggle: JuggleEng::new(),
            flip: FlipEng::new(),
            roll: RollEng::new(),
            riser: RiserEng::new(),
            phase: PhaseEng::new(),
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
                    self.fresh = true;
                    self.scratch.new_sound();
                    self.juggle.new_sound();
                    self.flip.new_sound();
                }
                sh.sound_ack.store(g, Relaxed);
            }
        }
    }

    /// Renders `l.len()` frames (at most `CHUNK`) into `l` and `r`.
    pub fn run(&mut self, sh: &Shared, snap: &Snap, src: &[f32], out: &mut NoteOut, l: &mut [f32], r: &mut [f32]) {
        let n = l.len().min(r.len()).min(CHUNK);
        let dt = 1.0 / self.sr as f64;
        for i in 0..n {
            let (a, v) = self.follower.next(dt);
            self.ang[i] = a;
            self.vel[i] = v as f32;
            l[i] = 0.0;
            r[i] = 0.0;
        }
        let want = sh.mode();
        if self.mode < 0 {
            self.mode = want;
            self.fresh = true;
        }
        let p = sh.panic.load(Relaxed);
        if p != self.panic_seen {
            self.panic_seen = p;
            self.scratch.panic();
            self.reel.panic();
            self.crank.panic();
            self.bow.panic();
            self.grain.panic();
            self.step.panic();
            self.juggle.panic();
            self.flip.panic();
            self.roll.panic();
            self.riser.panic();
            self.phase.panic();
            out.all_off();
        }
        {
            let io = Io { sr: self.sr, ang: &self.ang[..n], vel: &self.vel[..n], snap: *snap, sound: &self.sound, src, fresh: self.fresh };
            match self.mode {
                M_SCRATCH => self.scratch.run(sh, &io, &mut l[..n], &mut r[..n]),
                M_REEL => self.reel.run(sh, &io, &mut l[..n], &mut r[..n]),
                M_CRANK => self.crank.run(sh, &io, &mut l[..n], &mut r[..n]),
                M_BOW => self.bow.run(sh, &io, &mut l[..n], &mut r[..n]),
                M_GRAIN => self.grain.run(sh, &io, &mut l[..n], &mut r[..n]),
                M_STEP => self.step.run(sh, &io, out, &mut l[..n], &mut r[..n]),
                M_JUGGLE => self.juggle.run(sh, &io, &mut l[..n], &mut r[..n]),
                M_FLIP => self.flip.run(sh, &io, &mut l[..n], &mut r[..n]),
                M_ROLL => self.roll.run(sh, &io, out, &mut l[..n], &mut r[..n]),
                M_RISER => self.riser.run(sh, &io, &mut l[..n], &mut r[..n]),
                M_PHASE => self.phase.run(sh, &io, &mut l[..n], &mut r[..n]),
                _ => {}
            }
            self.fresh = false;
            if !matches!(self.mode, M_STEP | M_ROLL) {
                // notes STEP or ROLL sent to another instrument end on time after the mode is left
                out.advance(n as u32);
            }
        }
        let lv = sh.get(P_LEVEL) as f32 / 100.0;
        // Level 80 (the default) is unity, so what REEL and RISER hear passes through at its own level. The headroom that
        // keeps a one-shot over a break off the clamp below (and the Mixer's tanh after it) is in the sounds Scribble
        // makes itself: see `sounds::HEADROOM`.
        let target = lv * lv / 0.64;
        let k = glide_k(0.01, self.sr);
        let mut peak = self.peak * 0.97;
        for i in 0..n {
            // the mode on screen changed: down in 5 ms, change, up in 5 ms
            let to = if self.mode == want { 1.0 } else { 0.0 };
            self.fade = (self.fade + (to - self.fade).clamp(-1.0 / FADE_FRAMES, 1.0 / FADE_FRAMES)).clamp(0.0, 1.0);
            let g = glide(&mut self.level, target, k) * self.fade;
            // held to full scale: many tines at once (CRANK, STEP) can add up to a little more
            l[i] = if l[i].is_finite() { (l[i] * g).clamp(-1.0, 1.0) } else { 0.0 };
            r[i] = if r[i].is_finite() { (r[i] * g).clamp(-1.0, 1.0) } else { 0.0 };
            peak = peak.max(l[i].abs()).max(r[i].abs());
        }
        if self.mode != want && self.fade <= 0.0 {
            self.mode = want;
            self.fresh = true;
        }
        self.peak = peak;
        sh.out.peak.set(peak);
    }
}
