//! JUGGLE: two copies of the sound on the platter, decks A and B, and only one of them is heard.
//!
//! The sounding deck runs with the transport, at the project's tempo when the sound's own tempo is known. The
//! platter always holds the other one, the silent deck, stopped: one turn is one bar of it, either way. Pull it back
//! to where it should come in (a notch marks every bar line of the sound, so the downbeat is found by feel), then
//! SWITCH: on the next beat the held deck starts from where the platter put it and the platter now holds the one that
//! was sounding, where it stopped.
//!
//! * Pads: A 1 to A 3 and B 1 to B 3 are each deck's cue points (a pad with no cue sets it where its deck is; a set
//!   one sends its deck there; L1 + pad sets it anew). The fourth pad of each row is SWITCH.
//! * A pass of the left hand over its sensor is SWITCH too.
//! * LOOP keeps the sounding deck going round half a bar or a bar from where it came in.
//! * CUT silences, SNAP rounds the place a deck comes in to the nearest sixteenth, NOW switches at once instead of
//!   on the beat, RESET puts both decks on their first cue with A sounding.

use super::super::engine::{glide, glide_k, Io};
use super::super::shared::Shared;
use super::super::sounds::{self, Sound};
use super::*;
use crate::platter::Haptic;
use std::f64::consts::TAU;
use std::sync::atomic::Ordering::Relaxed;

pub const LOOPS: [&str; 3] = ["OFF", "1/2 BAR", "1 BAR"];
pub const QUANT: [&str; 3] = ["NOW", "BEAT", "BAR"];
/// A jump, a loop's seam and a switch are crossfaded over this long.
const XF_S: f32 = 0.003;
/// How far either side of a bar line its notch reaches (radians), and its pull at 100 (mN m per radian).
const NOTCH_REACH: f64 = 0.3;
const NOTCH_MNM: f32 = 8.0;
const NOTCH_DRAG: f32 = 0.2;
const TORQUE: f32 = 3.0;
/// The drag of the held deck at 100, mN m per rad/s.
const DRAG: f32 = 0.1;

/// One beat of the sound in its own samples: from its own tempo, or the project's when it has none.
pub fn beat_len(s: &Sound, bpm: f32) -> f64 {
    60.0 / (if s.bpm > 0.0 { s.bpm } else { bpm.max(20.0) }) as f64 * sounds::RATE as f64
}

pub struct JuggleEng {
    pos: [f64; 2],
    loop_at: [f64; 2],
    sounding: usize,
    /// The held deck is at `base` when the platter is at `ang0`.
    base: f64,
    ang0: f64,
    tail: f64,
    xf: f32,
    pending: bool,
    last_beat: f64,
    seen: [u32; 3],
    run_g: f32,
    cut_g: f32,
    live: bool,
}

impl JuggleEng {
    pub fn new() -> JuggleEng {
        JuggleEng { pos: [0.0; 2], loop_at: [0.0; 2], sounding: 0, base: 0.0, ang0: 0.0, tail: 0.0, xf: 0.0, pending: false, last_beat: 0.0, seen: [0; 3], run_g: 0.0, cut_g: 1.0, live: false }
    }
    pub fn new_sound(&mut self) {
        self.pos = [0.0; 2];
        self.loop_at = [0.0; 2];
        self.sounding = 0;
        self.live = false;
    }
    pub fn panic(&mut self) {
        self.pending = false;
    }

    fn switch(&mut self, sh: &Shared, ang: f64, len: f64, beat: f64) {
        let (old, new) = (self.sounding, 1 - self.sounding);
        let mut p = self.pos[new];
        if sh.jug_snap.load(Relaxed) {
            let q = beat / 4.0;
            p = (p / q).round() * q;
        }
        self.tail = self.pos[old];
        self.xf = 1.0;
        self.pos[new] = p.rem_euclid(len);
        self.loop_at[new] = self.pos[new];
        self.sounding = new;
        self.base = self.pos[old].rem_euclid(len);
        self.ang0 = ang;
        self.pending = false;
        sh.out.jug_switches.fetch_add(1, Relaxed);
    }

    pub fn run(&mut self, sh: &Shared, io: &Io, l: &mut [f32], r: &mut [f32]) {
        let n = l.len();
        if n == 0 {
            return;
        }
        let s = io.sound;
        let len = s.len().max(1) as f64;
        let beat = beat_len(s, io.snap.bpm);
        let bar = 4.0 * beat;
        let now = [sh.jug_switch.load(Relaxed), sh.jug_jump.load(Relaxed), sh.jug_reset.load(Relaxed)];
        if io.fresh || !self.live {
            self.live = true;
            self.seen = now;
            self.pending = false;
            self.base = self.pos[1 - self.sounding];
            self.ang0 = io.ang[0];
            self.xf = 0.0;
            self.run_g = 0.0;
            self.last_beat = io.snap.beat;
        }
        if now[2] != self.seen[2] {
            self.seen[2] = now[2];
            self.tail = self.pos[self.sounding];
            self.xf = 1.0;
            for d in 0..2 {
                self.pos[d] = sh.jug_cues[d * 3].get().max(0.0) as f64 * len;
                self.loop_at[d] = self.pos[d];
            }
            self.sounding = 0;
            self.base = self.pos[1];
            self.ang0 = io.ang[0];
            self.pending = false;
        }
        if now[1] != self.seen[1] {
            self.seen[1] = now[1];
            let (d, c) = ((now[1] >> 2 & 1) as usize, (now[1] & 3).min(2) as usize);
            let cue = sh.jug_cues[d * 3 + c].get();
            if cue >= 0.0 {
                let to = cue as f64 * len;
                if d == self.sounding {
                    self.tail = self.pos[d];
                    self.xf = 1.0;
                    self.pos[d] = to;
                    self.loop_at[d] = to;
                } else {
                    self.base = to;
                    self.ang0 = io.ang[0];
                }
            }
        }
        if now[0] != self.seen[0] {
            self.seen[0] = now[0];
            self.pending = true;
        }
        let running = io.snap.running;
        let quant = sh.get(J_QUANT);
        let ratio = if s.bpm > 0.0 { (io.snap.bpm.max(20.0) / s.bpm) as f64 } else { 1.0 };
        let step = ratio * (sounds::RATE / io.sr) as f64;
        let loop_len = [0.0, 2.0 * beat, bar][sh.get(J_LOOP).clamp(0, 2) as usize];
        let bps = io.snap.beats_per_sample(io.sr);
        let xstep = 1.0 / (XF_S * io.sr);
        let (kr, kc) = (glide_k(0.005, io.sr), glide_k(0.002, io.sr));
        let cut_to = if sh.jug_cut.load(Relaxed) { 0.0 } else { 1.0 };
        let run_to = if running { 1.0 } else { 0.0 };
        for i in 0..n {
            self.pos[1 - self.sounding] = self.base + (io.ang[i] - self.ang0) / TAU * bar;
            if running {
                let b = io.snap.beat + i as f64 * bps;
                if self.pending {
                    let due = match quant {
                        0 => true,
                        1 => b.floor() != self.last_beat.floor(),
                        _ => (b / 4.0).floor() != (self.last_beat / 4.0).floor(),
                    };
                    if due {
                        self.switch(sh, io.ang[i], len, beat);
                    }
                }
                self.last_beat = b;
                let d = self.sounding;
                self.pos[d] += step;
                if loop_len > 0.0 && self.pos[d] - self.loop_at[d] >= loop_len {
                    self.tail = self.pos[d];
                    self.xf = 1.0;
                    self.pos[d] = self.loop_at[d] + (self.pos[d] - self.loop_at[d]) % loop_len;
                }
            } else if self.pending {
                self.switch(sh, io.ang[i], len, beat);
            }
            let mut y = s.read(self.pos[self.sounding], step as f32);
            if self.xf > 0.0 {
                let old = s.read(self.tail, step as f32);
                y += (old - y) * self.xf;
                self.xf = (self.xf - xstep).max(0.0);
                if running {
                    self.tail += step;
                }
            }
            let g = glide(&mut self.run_g, run_to, kr) * glide(&mut self.cut_g, cut_to, kc);
            // shut is silence, not a number too small to hear
            y *= if g < 1e-6 { 0.0 } else { g };
            l[i] = y;
            r[i] = y;
        }
        if !running && self.run_g < 1e-4 {
            self.run_g = 0.0;
        }
        let d = self.sounding;
        if self.pos[d] >= len && self.xf <= 0.0 {
            // the same place, a whole number of loops nearer
            let k = (self.pos[d] / len).floor() * len;
            self.pos[d] -= k;
            self.loop_at[d] -= k;
        }
        for d in 0..2 {
            sh.out.jug_pos[d].set((self.pos[d].rem_euclid(len) / len) as f32);
        }
        sh.out.jug_sounding.store(self.sounding as u32, Relaxed);
        sh.out.jug_pending.store(self.pending, Relaxed);
        // the platter angle at which the held deck is on a bar line of the sound
        sh.out.jug_zero.set((self.ang0 - self.base / bar * TAU).rem_euclid(TAU) as f32);
    }
}

pub struct Juggle {
    flash: [u32; 8],
    hand_was: bool,
}

impl Juggle {
    pub fn new() -> Juggle {
        Juggle { flash: [0; 8], hand_was: false }
    }
}

fn deck_name(d: usize) -> &'static str {
    ["A", "B"][d & 1]
}

/// "2.3": the bar and the beat of a place in the sound.
fn bar_beat(s: &Sound, bpm: f32, pos: f32) -> String {
    let beats = pos as f64 * s.len() as f64 / beat_len(s, bpm);
    format!("{}.{}", (beats / 4.0) as i32 + 1, beats as i32 % 4 + 1)
}

impl Mode for Juggle {
    fn panel(&self, cx: &Cx, _p: &Reading) -> Panel {
        let s = cx.sound;
        let o = &cx.sh.out;
        let live = o.jug_sounding.load(Relaxed) as usize & 1;
        let mut tiles: [Tile; 8] = Default::default();
        for d in 0..2 {
            for c in 0..3 {
                let set = cx.sh.jug_cues[d * 3 + c].get() >= 0.0;
                tiles[d * 4 + c] = Tile { text: format!("{} {}", deck_name(d), c + 1), on: self.flash[d * 4 + c] > 0, dot: set.then_some(CUE_RGB[c]) };
            }
            tiles[d * 4 + 3] = Tile::new("SWITCH", self.flash[d * 4 + 3] > 0 || o.jug_pending.load(Relaxed));
        }
        Panel {
            sub: if s.bpm > 0.0 { format!("{:.0} BPM  \u{b7}  {:.0} BARS", s.bpm, s.beats / 4.0) } else { format!("{:.1} S  \u{b7}  NO TEMPO", s.seconds()) },
            tiles,
            seg_cap: "LOOP",
            seg: LOOPS.to_vec(),
            seg_on: Some(cx.sh.get(J_LOOP).clamp(0, 2) as usize),
            words: ["CUT", "SNAP", "NOW", "RESET"],
            words_on: [cx.sh.jug_cut.load(Relaxed), cx.sh.jug_snap.load(Relaxed), cx.sh.get(J_QUANT) == 0, false],
            foot_cap: "SOUND",
            foot: s.name.clone(),
            hint: "OUTER RING A, INNER RING B".into(),
            left: format!("{} PLAYS  \u{b7}  {}", deck_name(live), bar_beat(s, cx.bpm, o.jug_pos[live].get())),
            right: format!("{} HELD  \u{b7}  {}", deck_name(1 - live), bar_beat(s, cx.bpm, o.jug_pos[1 - live].get())),
        }
    }

    fn pad(&mut self, cx: &mut Cx, k: usize, down: bool) {
        if !down {
            return;
        }
        self.flash[k] = 6;
        let (d, c) = (k / 4, k % 4);
        if c == 3 {
            cx.sh.jug_switch.fetch_add(1, Relaxed);
            return;
        }
        let cue = &cx.sh.jug_cues[d * 3 + c];
        if cx.shift || cue.get() < 0.0 {
            cue.set(cx.sh.out.jug_pos[d].get().clamp(0.0, 1.0));
            cx.say(format!("{} CUE {} SET", deck_name(d), c + 1));
        } else {
            let n = (cx.sh.jug_jump.load(Relaxed) >> 8).wrapping_add(1) & 0xFF_FFFF;
            cx.sh.jug_jump.store(n << 8 | (d as u32) << 2 | c as u32, Relaxed);
        }
    }

    fn seg(&mut self, cx: &mut Cx, k: usize) {
        cx.sh.t.set(J_LOOP, k as i32);
    }

    fn word(&mut self, cx: &mut Cx, k: usize) {
        match k {
            0 => {
                cx.sh.jug_cut.fetch_xor(true, Relaxed);
            }
            1 => {
                cx.sh.jug_snap.fetch_xor(true, Relaxed);
            }
            2 => cx.sh.t.set(J_QUANT, if cx.sh.get(J_QUANT) == 0 { 1 } else { 0 }),
            _ => {
                cx.sh.jug_reset.fetch_add(1, Relaxed);
            }
        }
    }

    fn foot(&mut self, cx: &mut Cx, d: i32) {
        cx.sound_step = d;
    }

    fn frame(&mut self, cx: &mut Cx, p: &Reading, hands: [f32; 2]) -> Motor {
        for f in self.flash.iter_mut() {
            *f = f.saturating_sub(1);
        }
        // the left hand passing over its sensor is the crossfader thrown across
        let hand = if self.hand_was { hands[0] > 0.4 } else { hands[0] > 0.5 };
        if hand && !self.hand_was {
            cx.sh.jug_switch.fetch_add(1, Relaxed);
        }
        self.hand_was = hand;
        // the held deck: a light drag, and a notch on every bar line of the sound
        let zero = cx.sh.out.jug_zero.get() as f64;
        let centre = zero + ((p.angle - zero) / TAU).round() * TAU;
        let pull = cx.sh.get(J_DETENT) as f32 / 100.0 * NOTCH_MNM;
        let drag = cx.sh.get(J_DRAG) as f32 / 100.0 * DRAG;
        if pull > 0.0 && (p.angle - centre).abs() < NOTCH_REACH {
            // inside a notch the platter is damped as well, so it settles there instead of swinging through
            Motor { torque: TORQUE, drag: drag.max(NOTCH_DRAG), haptic: Haptic::Spring { centre, strength: pull }, ..Motor::OFF }
        } else {
            Motor { torque: TORQUE, drag, haptic: Haptic::Free, ..Motor::OFF }
        }
    }

    fn art(&self, c: &mut Canvas, cx: &Cx, _p: &Reading) {
        let s = cx.sound;
        let o = &cx.sh.out;
        let live = o.jug_sounding.load(Relaxed) as usize & 1;
        kit::halo(c, CX, CY, &[(176.0, 0.03), (160.0, 0.035)], 150.0, accent());
        let n = sounds::PEAKS;
        // deck A is the outer ring, deck B the inner; each turns so that the place it is at is under the line at the top
        for d in 0..2 {
            let (r0, reach) = if d == 0 { (136.0, 34.0) } else { (96.0, 30.0) };
            let pos = o.jug_pos[d].get();
            for i in 0..n {
                let a = (i as f32 / n as f32 - pos) * std::f32::consts::TAU;
                let len = 4.0 + s.peaks[i].max(0.1) * reach;
                let (x0, y0) = polar(r0, a);
                let (x1, y1) = polar(r0 + len.min(reach), a);
                let played = (i as f32 + 0.5) / n as f32 <= pos;
                let rgb = if d == live { if played { accent() } else { 0x8A3A22 } } else if played { kit::DIM } else { kit::OFF };
                c.line(x0, y0, x1, y1, 2.0, rgb);
            }
            for k in 0..3 {
                let cue = cx.sh.jug_cues[d * 3 + k].get();
                if cue >= 0.0 {
                    let (x, y) = polar(r0 - 5.0, (cue - pos) * std::f32::consts::TAU);
                    c.circle(x, y, 3.5, CUE_RGB[k]);
                }
            }
        }
        c.ring(CX, CY, 88.0, 1.0, kit::LINE2);
        let (x0, y0) = polar(84.0, 0.0);
        let (x1, y1) = polar(174.0, 0.0);
        c.line(x0, y0, x1, y1, 2.5, kit::INK);
    }

    fn disc(&self, cx: &Cx, _p: &Reading) -> (String, bool, String, u32) {
        let o = &cx.sh.out;
        let live = o.jug_sounding.load(Relaxed) as usize & 1;
        let small = if o.jug_pending.load(Relaxed) {
            ("ON THE BEAT".to_string(), accent())
        } else if cx.sh.touched.load(Relaxed) {
            ("HAND ON".to_string(), accent())
        } else if !cx.running {
            ("STOPPED".to_string(), kit::DIM)
        } else {
            (format!("{} PLAYS", deck_name(live)), kit::DIM)
        };
        (format!("HOLD {}", deck_name(1 - live)), false, small.0, small.1)
    }

    fn enter(&mut self, _cx: &mut Cx) {
        self.hand_was = false;
    }

    fn extras(&self, sh: &Shared) -> Vec<Param> {
        let cues: Vec<String> = sh.jug_cues.iter().map(|c| format!("{:.5}", c.get())).collect();
        vec![
            Param { label: "Juggle cues".into(), value: cues.join(" "), norm: None },
            Param { label: "Juggle words".into(), value: format!("{} {}", sh.jug_cut.load(Relaxed) as u8, sh.jug_snap.load(Relaxed) as u8), norm: None },
        ]
    }

    fn restore(&mut self, sh: &Shared, saved: &[Param]) {
        let find = |what: &str| saved.iter().find(|s| s.norm.is_none() && s.label == what).map(|s| s.value.clone());
        if let Some(t) = find("Juggle cues") {
            for (k, v) in t.split_whitespace().take(6).enumerate() {
                if let Ok(f) = v.parse::<f32>() {
                    sh.jug_cues[k].set(if f.is_finite() && f >= 0.0 { f.min(1.0) } else { -1.0 });
                }
            }
        }
        if let Some(t) = find("Juggle words") {
            let b: Vec<bool> = t.split_whitespace().map(|v| v == "1").collect();
            if b.len() == 2 {
                sh.jug_cut.store(b[0], Relaxed);
                sh.jug_snap.store(b[1], Relaxed);
            }
        }
    }
}
