//! STEP: a sequence of 16 or 32 steps round the circle, and the platter is its playhead.
//!
//! Each step holds any of the eight pads' notes. The notes go wherever the `Plays` row says: Scribble's own tine
//! voice (CRANK's), or any instrument on the note bus.
//!
//! * Running, the steps are timed by the clock (sixteenths, exact to the sample) and the motor turns the platter
//!   once round the sequence in step with it: one turn a bar for 16 steps, one every two bars for 32. The platter
//!   then shows where the sequence is; a hand on it does not move the timing.
//! * Stopped, the platter has one detent a step and turning it by hand steps through the sequence, each step
//!   sounding as it arrives.
//! * A pad puts its note on the step at the playhead, or takes it off.
//!
//! Notes to another app are sent from the audio thread at the sample the step falls on; the other app plays them in
//! its next block.

use super::super::engine::Io;
use super::super::shared::Shared;
use super::crank::{ring_note, CrankEng};
use super::*;
use crate::note_bus::NoteOut;
use crate::platter::Haptic;
use std::f64::consts::TAU;
use std::sync::atomic::Ordering::Relaxed;

pub const LENGTHS: [&str; 2] = ["16", "32"];
const SLACK: f64 = 0.08;
/// The strongest detent, mN m, and the torque the motor may use for it.
const DETENT_MNM: f32 = 3.0;
const DETENT_TORQUE: f32 = 4.0;

pub fn steps_of(sh: &Shared) -> usize {
    if sh.get(ST_LEN) == 0 {
        16
    } else {
        32
    }
}

pub struct StepEng {
    voice: CrankEng,
    clock_step: i64,
    cell: i64,
    live: bool,
    was_running: bool,
    hit_seen: [u32; 8],
}

impl StepEng {
    pub fn new() -> StepEng {
        StepEng { voice: CrankEng::new(), clock_step: 0, cell: 0, live: false, was_running: false, hit_seen: [0; 8] }
    }
    pub fn panic(&mut self) {
        self.voice.panic();
    }

    fn play(&mut self, sh: &Shared, out: &mut NoteOut, k: usize, gate: u32, sr: f32) {
        let note = (ring_note(sh.get(P_ROOT), sh.get(P_SCALE) as usize, k) + 12 * sh.get(ST_OCT)).clamp(0, 127);
        if out.internal() {
            self.voice.pluck(note, 0.8, sh.get(C_TONE) as f32 / 100.0, sr);
        } else {
            out.trigger(note as u8, 100, gate);
        }
        sh.out.step_notes.fetch_add(1, Relaxed);
    }

    fn fire(&mut self, sh: &Shared, out: &mut NoteOut, step: usize, gate: u32, sr: f32) {
        sh.out.step_now.store(step as u32, Relaxed);
        if sh.step_mute.load(Relaxed) {
            return;
        }
        let cells = sh.step_cells[step % 32].load(Relaxed);
        for k in 0..8 {
            if cells >> k & 1 != 0 {
                self.play(sh, out, k, gate, sr);
            }
        }
    }

    pub fn run(&mut self, sh: &Shared, io: &Io, out: &mut NoteOut, l: &mut [f32], r: &mut [f32]) {
        let n = l.len();
        let steps = steps_of(sh);
        let per = steps as f64 / TAU;
        let running = io.snap.running;
        if io.fresh || !self.live {
            self.cell = (io.ang[0] * per).round() as i64;
            self.live = true;
            self.was_running = false;
            for k in 0..8 {
                self.hit_seen[k] = sh.hits[k].load(Relaxed);
            }
        }
        let step_len = 60.0 / io.snap.bpm.max(20.0) / 4.0 * io.sr;
        let gate = (step_len * sh.get(ST_GATE).clamp(10, 100) as f32 / 100.0) as u32;
        // a pad sounds its note as it is pressed
        if sh.armed.load(Relaxed) {
            for k in 0..8 {
                let h = sh.hits[k].load(Relaxed);
                if h != self.hit_seen[k] {
                    self.hit_seen[k] = h;
                    self.play(sh, out, k, gate, io.sr);
                }
            }
        }
        if running && !self.was_running {
            // the step the clock is on plays as the transport starts
            self.clock_step = (io.snap.beat * 4.0).floor() as i64 - 1;
        }
        self.was_running = running;
        let ring_s = 0.3 + sh.get(C_DECAY) as f32 / 100.0 * 2.5;
        let (d1, d2) = ((-1.0 / (ring_s * io.sr)).exp(), (-1.0 / (0.06 * io.sr)).exp());
        let bps = io.snap.beats_per_sample(io.sr);
        for i in 0..n {
            if running {
                let s = ((io.snap.beat + i as f64 * bps) * 4.0).floor() as i64;
                if s != self.clock_step {
                    self.clock_step = s;
                    self.fire(sh, out, s.rem_euclid(steps as i64) as usize, gate, io.sr);
                }
                self.cell = (io.ang[i] * per).round() as i64;
            } else {
                // by hand: a step sounds as the platter arrives at it (a little past half way, so a platter resting
                // in a detent never chatters)
                let sf = io.ang[i] * per;
                let mut guard = 0;
                while (sf - self.cell as f64).abs() > 0.5 + SLACK && guard < 4 {
                    guard += 1;
                    self.cell += if sf > self.cell as f64 { 1 } else { -1 };
                    self.fire(sh, out, self.cell.rem_euclid(steps as i64) as usize, gate, io.sr);
                }
                if guard == 4 {
                    self.cell = sf.round() as i64;
                }
            }
            let y = self.voice.sample(d1, d2);
            l[i] = y;
            r[i] = y;
        }
        if !running {
            sh.out.step_now.store(self.cell.rem_euclid(steps as i64) as u32, Relaxed);
        }
        out.advance(n as u32);
    }
}

pub struct Step {
    flash: [u32; 8],
}

impl Step {
    pub fn new() -> Step {
        Step { flash: [0; 8] }
    }
    fn any(sh: &Shared) -> bool {
        sh.step_cells.iter().any(|c| c.load(Relaxed) != 0)
    }
}

impl Mode for Step {
    fn panel(&self, cx: &Cx, _p: &Reading) -> Panel {
        let (root, scale) = (cx.sh.get(P_ROOT), cx.sh.get(P_SCALE) as usize);
        let steps = steps_of(cx.sh);
        let now = cx.sh.out.step_now.load(Relaxed) as usize % steps;
        let here = cx.sh.step_cells[now].load(Relaxed);
        let mut tiles: [Tile; 8] = Default::default();
        for k in 0..8 {
            tiles[k] = Tile { text: note_name(ring_note(root, scale, k) + 12 * cx.sh.get(ST_OCT)), on: self.flash[k] > 0, dot: (here >> k & 1 != 0).then_some(accent()) };
        }
        let count: u32 = cx.sh.step_cells[..steps].iter().map(|c| c.load(Relaxed).count_ones()).sum();
        Panel {
            sub: format!("{:.0} BPM  \u{b7}  {} STEPS  \u{b7}  {count} NOTES", cx.bpm, steps),
            tiles,
            seg_cap: "LENGTH",
            seg: LENGTHS.to_vec(),
            seg_on: Some(cx.sh.get(ST_LEN).clamp(0, 1) as usize),
            words: ["CLEAR", "ERASE", "OCT", "MUTE"],
            words_on: [false, false, cx.sh.get(ST_OCT) != 0, cx.sh.step_mute.load(Relaxed)],
            foot_cap: "PLAYS",
            foot: cx.plays.to_string(),
            hint: "PAD = A NOTE ON THIS STEP".into(),
            left: if cx.running { "THE MOTOR IS THE PLAYHEAD".into() } else { "TURN IT: ONE CLICK A STEP".into() },
            right: format!("STEP {} OF {steps}", now + 1),
        }
    }

    fn pad(&mut self, cx: &mut Cx, k: usize, down: bool) {
        if !down {
            return;
        }
        self.flash[k] = 6;
        let steps = steps_of(cx.sh);
        let now = if cx.running { cx.sh.out.step_now.load(Relaxed) as usize % steps } else { (cx.angle * steps as f64 / TAU).round().rem_euclid(steps as f64) as usize };
        cx.sh.step_cells[now].fetch_xor(1 << k, Relaxed);
    }

    fn seg(&mut self, cx: &mut Cx, k: usize) {
        cx.sh.t.set(ST_LEN, k as i32);
    }

    fn word(&mut self, cx: &mut Cx, k: usize) {
        match k {
            0 => {
                if Self::any(cx.sh) {
                    for c in cx.sh.step_cells.iter() {
                        c.store(0, Relaxed);
                    }
                    cx.say("EVERY STEP EMPTIED");
                } else {
                    cx.say("NOTHING TO CLEAR");
                }
            }
            1 => {
                let now = cx.sh.out.step_now.load(Relaxed) as usize % steps_of(cx.sh);
                cx.sh.step_cells[now].store(0, Relaxed);
            }
            2 => {
                let next = match cx.sh.get(ST_OCT) {
                    0 => 1,
                    1 => -1,
                    _ => 0,
                };
                cx.sh.t.set(ST_OCT, next);
            }
            _ => {
                cx.sh.step_mute.fetch_xor(true, Relaxed);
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
        let steps = steps_of(cx.sh);
        if cx.running {
            // one turn of the platter is once round the sequence; it is kept in step with the clock by running a
            // little fast or slow (at most a third) when it is behind or ahead
            let nominal = cx.bpm * 4.0 / steps as f32;
            let want = (cx.beat * 4.0 / steps as f64).rem_euclid(1.0);
            let have = (p.angle / TAU).rem_euclid(1.0);
            let err = ((want - have + 0.5).rem_euclid(1.0) - 0.5) as f32;
            let rpm = nominal + (err * 120.0).clamp(-nominal / 3.0, nominal / 3.0);
            return Motor::spin(rpm, torque_of(cx.sh.get(P_TORQUE)).max(1.0));
        }
        let strength = DETENT_MNM * cx.sh.get(ST_DETENT) as f32 / 100.0;
        Motor { haptic: Haptic::Detents { count: steps as u16, strength }, torque: DETENT_TORQUE, drag: 0.02, ..Motor::OFF }
    }

    fn art(&self, c: &mut Canvas, cx: &Cx, p: &Reading) {
        let steps = steps_of(cx.sh);
        let tau = std::f32::consts::TAU;
        let now = cx.sh.out.step_now.load(Relaxed) as usize % steps;
        for s in 0..steps {
            let cells = cx.sh.step_cells[s].load(Relaxed);
            let a = s as f32 / steps as f32 * tau;
            let half = 0.36 / steps as f32 * tau;
            // the ring of steps: the one at the playhead in ink, those with notes in the accent
            let (rgb, w) = if s == now { (kit::INK, 6.0) } else if cells != 0 { (accent(), 6.0) } else { (0x2C2C2C, 2.0) };
            kit::arc(c, CX, CY, 164.0, w, a - half, a + half, rgb, 1.0);
            for k in 0..8 {
                if cells >> k & 1 != 0 {
                    let (x, y) = polar(98.0 + k as f32 * 7.5, a);
                    c.circle(x, y, 3.0, if s == now { kit::INK } else { accent() });
                }
            }
        }
        c.ring(CX, CY, 90.0, 1.0, kit::LINE2);
        // the playhead is the platter
        let a = p.angle.rem_euclid(TAU) as f32;
        let (x0, y0) = polar(84.0, a);
        let (x1, y1) = polar(156.0, a);
        c.line(x0, y0, x1, y1, 2.0, kit::INK);
    }

    fn disc(&self, cx: &Cx, _p: &Reading) -> (String, bool, String, u32) {
        let steps = steps_of(cx.sh);
        let now = cx.sh.out.step_now.load(Relaxed) as usize % steps;
        let small = if cx.sh.touched.load(Relaxed) { ("HAND ON".to_string(), accent()) } else if cx.running { ("PLAYING".to_string(), kit::DIM) } else { (format!("OF {steps}"), kit::DIM) };
        (format!("{}", now + 1), true, small.0, small.1)
    }

    fn extras(&self, sh: &Shared) -> Vec<Param> {
        let cells: Vec<String> = sh.step_cells.iter().map(|c| format!("{:02x}", c.load(Relaxed))).collect();
        vec![Param { label: "Step notes".into(), value: cells.join(""), norm: None }]
    }

    fn restore(&mut self, sh: &Shared, saved: &[Param]) {
        if let Some(t) = saved.iter().find(|s| s.norm.is_none() && s.label == "Step notes") {
            for (i, c) in sh.step_cells.iter().enumerate() {
                c.store(t.value.get(i * 2..i * 2 + 2).and_then(|h| u8::from_str_radix(h, 16).ok()).unwrap_or(0), Relaxed);
            }
        }
        sh.step_mute.store(false, Relaxed);
    }
}
