//! PHASE: two copies of one sequence, and the platter is how far the second is from the first.
//!
//! Both copies play the same steps (Scribble's own short sequence, written with the pads, or STEP's pattern) on
//! Scribble's own tine voice. The first is on the transport's sixteenths. The second is ahead of it by the platter's
//! angle: a sixteenth of a turn is one step, so sixteen notches a turn are the offsets where the two lock together,
//! and between two notches the platter is free and the second copy falls between the first one's steps.
//!
//! * `Phase drift` lets the motor turn the platter slowly by itself (steps a minute; 0 is off), so the two slide in
//!   and out of phase with nobody touching it. A hand on the platter always wins.
//! * LOCK takes the platter to the nearest notch. RESET makes where it is "no offset". HALF and DOUBLE run the second
//!   copy at half or twice the speed. PAN SPLIT puts the first copy on the left and the second on the right.
//! * Stopped, turning the platter steps the second copy through the sequence by hand.

use super::super::engine::Io;
use super::super::shared::Shared;
use super::crank::{ring_note, CrankEng};
use super::step::steps_of;
use super::*;
use crate::platter::Haptic;
use std::f64::consts::TAU;
use std::sync::atomic::Ordering::Relaxed;

pub const SOURCES: [&str; 2] = ["OWN", "STEP"];
pub const PANS: [&str; 2] = ["MIDDLE", "SPLIT"];
pub const SPEEDS: [&str; 3] = ["HALF", "SAME", "DOUBLE"];
const SPEED: [f64; 3] = [0.5, 1.0, 2.0];
/// Platter radians to one step of offset: sixteen steps a turn.
pub const STEP_RADS: f64 = TAU / 16.0;
/// How far either side of a notch it reaches (radians), its pull at 100 (mN m a radian) and its damping.
const NOTCH_REACH: f64 = 0.08;
const NOTCH_MNM: f32 = 14.0;
const NOTCH_DRAG: f32 = 0.2;
const TORQUE: f32 = 2.0;
/// The sequence PHASE opens with: eight steps of the scale.
pub const OPENING: [u8; 16] = [1, 3, 5, 2, 4, 3, 5, 2, 0, 0, 0, 0, 0, 0, 0, 0];

/// How many steps the sequence has: the own one's length row, or STEP's.
pub fn len_of(sh: &Shared) -> usize {
    if sh.get(PH_SRC) == 1 {
        steps_of(sh)
    } else {
        sh.get(PH_LEN).clamp(2, 16) as usize
    }
}

/// The pads' notes on step `s`, a bit each.
fn notes_at(sh: &Shared, s: usize) -> u8 {
    if sh.get(PH_SRC) == 1 {
        sh.step_cells[s % 32].load(Relaxed)
    } else {
        match sh.phase_seq[s % 16].load(Relaxed) {
            0 => 0,
            k => 1 << (k - 1).min(7),
        }
    }
}

pub struct PhaseEng {
    voice: [CrankEng; 2],
    last: [i64; 2],
    hit_seen: [u32; 8],
    was_running: bool,
    live: bool,
}

impl PhaseEng {
    pub fn new() -> PhaseEng {
        PhaseEng { voice: [CrankEng::new(), CrankEng::new()], last: [0; 2], hit_seen: [0; 8], was_running: false, live: false }
    }
    pub fn panic(&mut self) {
        for v in self.voice.iter_mut() {
            v.panic();
        }
    }

    fn fire(&mut self, sh: &Shared, copy: usize, pos: i64, sr: f32) {
        let len = len_of(sh) as i64;
        let step = pos.rem_euclid(len) as usize;
        sh.out.phase_step[copy].store(step as u32, Relaxed);
        if !sh.armed.load(Relaxed) {
            return;
        }
        let cells = notes_at(sh, step);
        for k in 0..8 {
            if cells >> k & 1 != 0 {
                let note = (ring_note(sh.get(P_ROOT), sh.get(P_SCALE) as usize, k) + 12 * sh.get(PH_OCT)).clamp(0, 127);
                self.voice[copy].pluck(note, 0.7, sh.get(C_TONE) as f32 / 100.0, sr);
                sh.out.phase_notes[copy].fetch_add(1, Relaxed);
            }
        }
    }

    pub fn run(&mut self, sh: &Shared, io: &Io, l: &mut [f32], r: &mut [f32]) {
        let n = l.len();
        let zero = f64::from_bits(sh.phase_zero.load(Relaxed));
        let speed = SPEED[sh.get(PH_SPEED).clamp(0, 2) as usize];
        let running = io.snap.running;
        let bps = io.snap.beats_per_sample(io.sr);
        let off = |ang: f64| if zero.is_finite() { (ang - zero) / STEP_RADS } else { 0.0 };
        if io.fresh || !self.live {
            self.live = true;
            self.last = [(io.snap.beat * 4.0).floor() as i64, (io.snap.beat * 4.0 * speed + off(io.ang[0])).floor() as i64];
            self.was_running = false;
            for k in 0..8 {
                self.hit_seen[k] = sh.hits[k].load(Relaxed);
            }
        }
        // a pad sounds its note as it is pressed
        if sh.armed.load(Relaxed) {
            for k in 0..8 {
                let h = sh.hits[k].load(Relaxed);
                if h != self.hit_seen[k] {
                    self.hit_seen[k] = h;
                    if sh.get(PH_SRC) == 0 {
                        let note = (ring_note(sh.get(P_ROOT), sh.get(P_SCALE) as usize, k) + 12 * sh.get(PH_OCT)).clamp(0, 127);
                        self.voice[0].pluck(note, 0.7, sh.get(C_TONE) as f32 / 100.0, io.sr);
                    }
                }
            }
        }
        if running && !self.was_running {
            // the step the clock starts on is played by both
            self.last[0] = (io.snap.beat * 4.0).floor() as i64 - 1;
            self.last[1] = (io.snap.beat * 4.0 * speed + off(io.ang[0])).floor() as i64 - 1;
        }
        self.was_running = running;
        let split = if sh.get(PH_PAN) == 1 { sh.get(PH_SPLIT).clamp(0, 100) as f32 / 100.0 } else { 0.0 };
        let ring_s = 0.3 + sh.get(C_DECAY) as f32 / 100.0 * 2.5;
        let (d1, d2) = ((-1.0 / (ring_s * io.sr)).exp(), (-1.0 / (0.06 * io.sr)).exp());
        let mut p2 = 0.0;
        for i in 0..n {
            let b = io.snap.beat + if running { i as f64 * bps } else { 0.0 };
            if running {
                let s = (b * 4.0).floor() as i64;
                if s != self.last[0] {
                    self.last[0] = s;
                    self.fire(sh, 0, s, io.sr);
                }
            }
            // the second copy: the same clock at its own speed, moved on by the platter (stopped, by the platter alone)
            p2 = b * 4.0 * speed + off(io.ang[i]);
            let s = p2.floor() as i64;
            if s != self.last[1] {
                // going forwards a step sounds as it is reached; turned back by hand, as it is passed
                self.last[1] = s;
                self.fire(sh, 1, s, io.sr);
            }
            let (a, c) = (self.voice[0].sample(d1, d2), self.voice[1].sample(d1, d2));
            l[i] = a + c * (1.0 - split);
            r[i] = a * (1.0 - split) + c;
        }
        let len = len_of(sh) as f64;
        sh.out.phase_at[0].set(((io.snap.beat * 4.0).rem_euclid(len) / len) as f32);
        sh.out.phase_at[1].set((p2.rem_euclid(len) / len) as f32);
    }
}

pub struct Phase {
    zero: Option<f64>,
    /// LOCK: the motor is taking the platter to this notch.
    lock: Option<f64>,
    /// LOCK was pressed with a hand on the platter: it locks when the hand lets go.
    lock_wanted: bool,
    was_touched: bool,
    /// The angle the drifting motor is holding now.
    drift_at: Option<f64>,
    /// Where the next pad writes its note.
    pub cursor: usize,
    flash: [u32; 8],
}

impl Phase {
    pub fn new() -> Phase {
        Phase { zero: None, lock: None, lock_wanted: false, was_touched: false, drift_at: None, cursor: 0, flash: [0; 8] }
    }
    /// The offset in steps (any number: it goes on round the sequence).
    fn offset(&self, angle: f64) -> f64 {
        self.zero.map_or(0.0, |z| (angle - z) / STEP_RADS)
    }
    /// The offset as it is shown: 0 up to the length of the sequence.
    fn shown(&self, sh: &Shared, angle: f64) -> f64 {
        let len = len_of(sh) as f64;
        let o = self.offset(angle).rem_euclid(len);
        if o > len - 0.005 {
            0.0
        } else {
            o
        }
    }
    fn rezero(&mut self, sh: &Shared, angle: f64) {
        self.zero = Some(angle);
        self.lock = None;
        self.lock_wanted = false;
        self.drift_at = None;
        sh.phase_zero.store(angle.to_bits(), Relaxed);
    }
}

impl Mode for Phase {
    fn panel(&self, cx: &Cx, p: &Reading) -> Panel {
        let sh = cx.sh;
        let own = sh.get(PH_SRC) == 0;
        let len = len_of(sh);
        let mut tiles: [Tile; 8] = Default::default();
        for k in 0..8 {
            tiles[k] = Tile::new(note_name(ring_note(sh.get(P_ROOT), sh.get(P_SCALE) as usize, k) + 12 * sh.get(PH_OCT)), self.flash[k] > 0);
        }
        let off = self.shown(sh, p.angle);
        let drift = sh.get(PH_DRIFT);
        let speed = sh.get(PH_SPEED);
        Panel {
            sub: format!("{} STEPS  \u{b7}  SECOND COPY {}", len, SPEEDS[speed.clamp(0, 2) as usize]),
            tiles,
            seg_cap: "PAN",
            seg: PANS.to_vec(),
            seg_on: Some(sh.get(PH_PAN).clamp(0, 1) as usize),
            words: ["LOCK", "RESET", "HALF", "DOUBLE"],
            words_on: [self.lock.is_some() || self.lock_wanted, false, speed == 0, speed == 2],
            foot_cap: "FROM",
            foot: SOURCES[sh.get(PH_SRC).clamp(0, 1) as usize].to_string(),
            hint: if own { format!("PAD WRITES STEP {}  \u{b7}  L1 = REST", self.cursor % len + 1) } else { "STEP'S PATTERN, WRITTEN IN STEP".into() },
            left: format!("SECOND IS {:.2} STEPS ON", off),
            right: if drift > 0 { format!("DRIFT {}/MIN", drift) } else { "DRIFT OFF".into() },
        }
    }

    fn pad(&mut self, cx: &mut Cx, k: usize, down: bool) {
        if !down {
            return;
        }
        self.flash[k] = 6;
        if cx.sh.get(PH_SRC) == 1 {
            cx.say("STEP'S PATTERN IS WRITTEN IN STEP");
            return;
        }
        let len = len_of(cx.sh);
        let at = self.cursor % len;
        cx.sh.phase_seq[at].store(if cx.shift { 0 } else { k as u8 + 1 }, Relaxed);
        self.cursor = (at + 1) % len;
    }

    fn seg(&mut self, cx: &mut Cx, k: usize) {
        cx.sh.t.set(PH_PAN, k.min(1) as i32);
    }

    fn word(&mut self, cx: &mut Cx, k: usize) {
        match k {
            0 => {
                // the notch is chosen as the hand lets go (at once when no hand is on the platter)
                self.lock_wanted = true;
                self.drift_at = None;
            }
            1 => self.rezero(cx.sh, cx.angle),
            2 => cx.sh.t.set(PH_SPEED, if cx.sh.get(PH_SPEED) == 0 { 1 } else { 0 }),
            _ => cx.sh.t.set(PH_SPEED, if cx.sh.get(PH_SPEED) == 2 { 1 } else { 2 }),
        }
    }

    fn foot(&mut self, cx: &mut Cx, d: i32) {
        if d != 0 {
            cx.sh.t.set(PH_SRC, 1 - cx.sh.get(PH_SRC).clamp(0, 1));
        }
    }

    fn frame(&mut self, cx: &mut Cx, p: &Reading, _hands: [f32; 2]) -> Motor {
        for f in self.flash.iter_mut() {
            *f = f.saturating_sub(1);
        }
        let sh = cx.sh;
        let zero = match self.zero {
            Some(z) => z,
            None => {
                self.rezero(sh, p.angle);
                p.angle
            }
        };
        let touched = p.touched || sh.touched.load(Relaxed);
        if touched {
            self.drift_at = None;
            if !self.was_touched {
                // a hand taking the platter ends a LOCK that is on its way
                self.lock = None;
            }
        } else if self.lock_wanted {
            self.lock_wanted = false;
            self.lock = Some(zero + ((p.angle - zero) / STEP_RADS).round() * STEP_RADS);
        }
        self.was_touched = touched;
        if let Some(to) = self.lock {
            if (p.angle - to).abs() < 0.004 && p.velocity.abs() < 0.05 {
                self.lock = None;
            } else if !touched {
                return Motor { torque: TORQUE, hold: Some(to), ..Motor::OFF };
            }
        }
        let drift = sh.get(PH_DRIFT);
        if drift > 0 && cx.running && !touched {
            // the motor moves the angle it holds on by so many steps a minute
            let at = self.drift_at.unwrap_or(p.angle) + drift as f64 / 60.0 * STEP_RADS * TICK_S;
            self.drift_at = Some(at);
            return Motor { torque: TORQUE, hold: Some(at), ..Motor::OFF };
        }
        self.drift_at = None;
        let pull = sh.get(PH_DETENT) as f32 / 100.0 * NOTCH_MNM;
        let centre = zero + ((p.angle - zero) / STEP_RADS).round() * STEP_RADS;
        if pull > 0.0 && (p.angle - centre).abs() < NOTCH_REACH {
            Motor { torque: TORQUE, drag: NOTCH_DRAG, haptic: Haptic::Spring { centre, strength: pull }, ..Motor::OFF }
        } else {
            Motor { torque: TORQUE, drag: 0.05, ..Motor::OFF }
        }
    }

    fn art(&self, c: &mut Canvas, cx: &Cx, _p: &Reading) {
        let sh = cx.sh;
        let len = len_of(sh);
        let turn = std::f32::consts::TAU;
        let at = [sh.out.phase_at[0].get(), sh.out.phase_at[1].get()];
        kit::halo(c, CX, CY, &[(176.0, 0.03), (160.0, 0.035)], 150.0, accent());
        // the first copy is the outer ring and stands still; the second is the inner ring, turned so that the steps
        // the two are playing are under the same line
        for copy in 0..2 {
            let (r0, r1) = if copy == 0 { (140.0, 168.0) } else { (100.0, 128.0) };
            let turn_by = at[0] - at[copy];
            let now = (at[copy] * len as f32) as usize % len;
            for s in 0..len {
                let a = (s as f32 / len as f32 + turn_by) * turn;
                let has = notes_at(sh, s) != 0;
                let rgb = if s == now && cx.running { accent() } else if has { if copy == 0 { kit::INK } else { CUE_RGB[1] } } else { kit::OFF };
                let (x0, y0) = polar(if has { r0 } else { r0 + 10.0 }, a);
                let (x1, y1) = polar(if has { r1 } else { r1 - 10.0 }, a);
                c.line(x0, y0, x1, y1, if has { 5.0 } else { 2.0 }, rgb);
            }
        }
        // the line the first copy is on
        let a = at[0] * turn;
        let (x0, y0) = polar(94.0, a);
        let (x1, y1) = polar(174.0, a);
        c.line(x0, y0, x1, y1, 1.5, kit::LINE2);
        // where the next pad writes
        if sh.get(PH_SRC) == 0 {
            let (x, y) = polar(174.0, (self.cursor % len) as f32 / len as f32 * turn);
            c.circle(x, y, 3.0, kit::INK);
        }
        c.ring(CX, CY, 90.0, 1.0, kit::LINE2);
    }

    fn disc(&self, cx: &Cx, p: &Reading) -> (String, bool, String, u32) {
        let off = self.shown(cx.sh, p.angle);
        let near = (off - off.round()).abs() < 0.02;
        let small = if self.lock.is_some() {
            ("LOCKING".to_string(), accent())
        } else if self.drift_at.is_some() {
            ("DRIFTING".to_string(), accent())
        } else if near {
            ("LOCKED".to_string(), kit::DIM)
        } else {
            ("BETWEEN".to_string(), accent())
        };
        (format!("{:.2}", off), false, small.0, small.1)
    }

    fn enter(&mut self, cx: &mut Cx) {
        // where the platter is as the mode comes on screen is "no offset" (told to the audio thread before it starts)
        self.rezero(cx.sh, cx.angle);
        self.cursor = 0;
    }

    fn extras(&self, sh: &Shared) -> Vec<Param> {
        let seq: Vec<String> = sh.phase_seq.iter().map(|c| format!("{}", c.load(Relaxed))).collect();
        vec![Param { label: "Phase steps".into(), value: seq.join(" "), norm: None }]
    }

    fn restore(&mut self, sh: &Shared, saved: &[Param]) {
        if let Some(t) = saved.iter().find(|s| s.norm.is_none() && s.label == "Phase steps") {
            for (k, v) in t.value.split_whitespace().take(16).enumerate() {
                if let Ok(i) = v.parse::<u8>() {
                    sh.phase_seq[k].store(i.min(8), Relaxed);
                }
            }
        }
        self.zero = None;
        self.cursor = 0;
    }
}
