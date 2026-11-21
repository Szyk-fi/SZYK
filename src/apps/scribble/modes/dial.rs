//! DIAL: the platter as a control wheel for any other app. This is how an app gets a wheel now that the stick is
//! going.
//!
//! Eight wheels, one a pad. The platter turns the one that is chosen; the others keep their values. Each wheel
//! * is a modulation source on the mod bus ("Scribble: Dial 1" to "Dial 8", 0..1), which any app's dial can be given
//!   in its mod sheet or on the Patch map, like any other source; and
//! * can be sent straight to one input of another app (TO, the chevrons): it then adds to that input, nothing at
//!   the wheel's middle, the input's whole range down at 0 and up at 1 (times `Dial amount`).
//!
//! FEEL is what the motor makes the wheel feel like: SMOOTH (free), DETENT (clicks, and the value moves in
//! `Dial steps` steps), SPRING (it returns to the middle when let go: a pitch-bend wheel), STOPS (walls at 0 and 1).
//!
//! The values are written by the screen thread, thirty times a second. That is a control, not an audio-rate signal.

use super::super::shared::Shared;
use super::*;
use crate::modbus::{CableOut, ModBus};
use crate::platter::Haptic;
use std::f64::consts::TAU;
use std::sync::atomic::Ordering::Relaxed;

pub const WHEELS: usize = 8;
pub const FEELS: [&str; 4] = ["SMOOTH", "DETENT", "SPRING", "STOPS"];
/// How far the platter turns for the whole range, in turns, for each choice of `Dial turn`.
pub const TURNS: [(&str, f64); 4] = [("1/4 TURN", 0.25), ("1/2 TURN", 0.5), ("1 TURN", 1.0), ("2 TURNS", 2.0)];
/// DETENT has this many clicks a turn.
const CLICKS: u16 = 24;
const FEEL_TORQUE: f32 = 6.0;

pub fn source_name(w: usize) -> String {
    format!("Scribble: Dial {}", w + 1)
}

pub struct Dial {
    pub chosen: usize,
    /// Each wheel's destination: the name of an input on the mod bus ("" = none).
    pub to: [String; WHEELS],
    cables: [CableOut; WHEELS],
    pub invert: [bool; WHEELS],
    /// Where the chosen wheel was picked up: the platter's angle and the wheel's value then.
    anchor: Option<(f64, f32)>,
    /// The mod-bus sources of the eight wheels.
    pub sources: [Option<usize>; WHEELS],
}

impl Dial {
    pub fn new() -> Dial {
        Dial { chosen: 0, to: std::array::from_fn(|_| String::new()), cables: std::array::from_fn(|_| CableOut::default()), invert: [false; WHEELS], anchor: None, sources: [None; WHEELS] }
    }
    fn span(sh: &Shared) -> f64 {
        TURNS[sh.get(D_TURN).clamp(0, 3) as usize].1 * TAU
    }
    fn set(&mut self, sh: &Shared, w: usize, v: f32) {
        sh.dials[w].set(v.clamp(0.0, 1.0));
        if w == self.chosen {
            self.anchor = None;
        }
    }
    /// The inputs a wheel can be sent to: every input on the bus but the Mixer's and Scribble's own.
    pub fn choices(mb: &ModBus) -> Vec<String> {
        mb.names().into_iter().filter(|n| !n.is_empty() && !n.starts_with("Mixer: ") && !n.starts_with("Scribble")).collect()
    }
    /// Writes every wheel to its source and its destination.
    fn publish(&mut self, sh: &Shared, mb: Option<&ModBus>) {
        let Some(mb) = mb else { return };
        let amount = sh.get(D_AMOUNT) as f32 / 100.0;
        for w in 0..WHEELS {
            let v = sh.dials[w].get();
            let v = if self.invert[w] { 1.0 - v } else { v };
            if self.sources[w].is_none() {
                self.sources[w] = mb.source_index(&source_name(w));
            }
            if let Some(i) = self.sources[w] {
                mb.set_source(i, v);
            }
            let target = if self.to[w].is_empty() { 0 } else { mb.index_of(&self.to[w]).map_or(0, |i| i + 1) };
            self.cables[w].write(mb, target, (v - 0.5) * 2.0 * amount);
        }
    }
}

impl Mode for Dial {
    fn panel(&self, cx: &Cx, _p: &Reading) -> Panel {
        let mut tiles: [Tile; 8] = Default::default();
        for w in 0..WHEELS {
            tiles[w] = Tile { text: format!("{:.0}", cx.sh.dials[w].get() * 100.0), on: w == self.chosen, dot: (!self.to[w].is_empty()).then_some(CUE_RGB[w % 4]) };
        }
        let to = &self.to[self.chosen];
        Panel {
            sub: format!("WHEEL {}  \u{b7}  {}", self.chosen + 1, TURNS[cx.sh.get(D_TURN).clamp(0, 3) as usize].0),
            tiles,
            seg_cap: "FEEL",
            seg: FEELS.to_vec(),
            seg_on: Some(cx.sh.get(D_FEEL).clamp(0, 3) as usize),
            words: ["CENTRE", "ZERO", "FULL", "INVERT"],
            words_on: [false, false, false, self.invert[self.chosen]],
            foot_cap: "TO",
            foot: if to.is_empty() { "NOTHING".into() } else { to.clone() },
            hint: "ALSO A SOURCE: SCRIBBLE: DIAL 1 TO 8".into(),
            left: if cx.modbus.is_none() { "NO MOD BUS HERE: THE WHEELS GO NOWHERE".into() } else if to.is_empty() { format!("SOURCE {}", source_name(self.chosen).to_uppercase()) } else { format!("MOVES {}", to.to_uppercase()) },
            right: String::new(),
        }
    }

    fn pad(&mut self, _cx: &mut Cx, k: usize, down: bool) {
        if down && k != self.chosen {
            self.chosen = k;
            self.anchor = None;
        }
    }

    fn seg(&mut self, cx: &mut Cx, k: usize) {
        cx.sh.t.set(D_FEEL, k as i32);
        self.anchor = None;
    }

    fn word(&mut self, cx: &mut Cx, k: usize) {
        let w = self.chosen;
        match k {
            0 => self.set(cx.sh, w, 0.5),
            1 => self.set(cx.sh, w, 0.0),
            2 => self.set(cx.sh, w, 1.0),
            _ => self.invert[w] = !self.invert[w],
        }
    }

    fn foot(&mut self, cx: &mut Cx, d: i32) {
        let Some(mb) = cx.modbus else {
            cx.say("NO MOD BUS HERE");
            return;
        };
        let mut list = vec![String::new()];
        list.extend(Self::choices(mb));
        let at = list.iter().position(|n| *n == self.to[self.chosen]).unwrap_or(0) as i32;
        self.to[self.chosen] = list[(at + d.signum()).rem_euclid(list.len() as i32) as usize].clone();
    }

    fn frame(&mut self, cx: &mut Cx, p: &Reading, _hands: [f32; 2]) -> Motor {
        let sh = cx.sh;
        let w = self.chosen;
        let feel = sh.get(D_FEEL).clamp(0, 3);
        let span = Self::span(sh);
        let click = TAU / CLICKS as f64;
        let steps = sh.get(D_STEPS).clamp(2, 32);
        let (a0, v0) = *self.anchor.get_or_insert((if feel == 1 { (p.angle / click).round() * click } else { p.angle }, sh.dials[w].get()));
        let v = match feel {
            // one click, one step of the value
            1 => {
                let moved = ((p.angle - a0) / click).round() as f32;
                ((v0 * (steps - 1) as f32).round() + moved) / (steps - 1) as f32
            }
            _ => v0 + ((p.angle - a0) / span) as f32,
        };
        let clamped = v.clamp(0.0, 1.0);
        if clamped != v && feel != 3 {
            // turned past the end: the wheel is picked up again here, so turning back answers at once
            self.anchor = Some((if feel == 1 { (p.angle / click).round() * click } else { p.angle }, clamped));
        }
        sh.dials[w].set(clamped);
        self.publish(sh, cx.modbus);
        let strength = sh.get(D_STRENGTH) as f32 / 100.0;
        let haptic = match feel {
            1 => Haptic::Detents { count: CLICKS, strength: 3.0 * strength },
            // the middle of the wheel is where the spring rests
            2 => Haptic::Spring { centre: a0 + (0.5 - v0) as f64 * span, strength: 6.0 * strength },
            3 => Haptic::Stops { lo: a0 - v0 as f64 * span, hi: a0 + (1.0 - v0) as f64 * span, strength: FEEL_TORQUE },
            _ => Haptic::Free,
        };
        Motor { haptic, torque: FEEL_TORQUE, drag: 0.03, ..Motor::OFF }
    }

    fn art(&self, c: &mut Canvas, cx: &Cx, _p: &Reading) {
        let (a0, a1) = (-2.356f32, 2.356f32);
        let at = |v: f32| a0 + (a1 - a0) * v.clamp(0.0, 1.0);
        kit::halo(c, CX, CY, &[(176.0, 0.03), (160.0, 0.035)], 150.0, ACCENT);
        // the chosen wheel: a wide arc from 0 to its value (from the middle for a spring)
        let v = cx.sh.dials[self.chosen].get();
        kit::arc(c, CX, CY, 150.0, 4.0, a0, a1, 0x2C2C2C, 1.0);
        let from: f32 = if cx.sh.get(D_FEEL) == 2 { 0.5 } else { 0.0 };
        let (lo, hi) = (at(from.min(v)), at(from.max(v)));
        if hi - lo > 0.01 {
            kit::arc(c, CX, CY, 150.0, 4.0, lo, hi, ACCENT, 1.0);
        }
        let (x, y) = polar(150.0, at(v));
        c.circle(x, y, 7.0, kit::INK);
        if cx.sh.get(D_FEEL) == 1 {
            let n = cx.sh.get(D_STEPS).clamp(2, 32);
            for k in 0..n {
                let (x0, y0) = polar(160.0, at(k as f32 / (n - 1) as f32));
                let (x1, y1) = polar(168.0, at(k as f32 / (n - 1) as f32));
                c.line(x0, y0, x1, y1, 1.5, kit::TICK);
            }
        }
        // all eight, small, inside
        for w in 0..WHEELS {
            let r = 96.0 + w as f32 * 5.5;
            kit::arc(c, CX, CY, r, 1.0, a0, a1, kit::LINE2, 1.0);
            let (x, y) = polar(r, at(cx.sh.dials[w].get()));
            c.circle(x, y, if w == self.chosen { 3.5 } else { 2.5 }, if w == self.chosen { ACCENT } else { kit::DIM });
        }
    }

    fn disc(&self, cx: &Cx, _p: &Reading) -> (String, bool, String, u32) {
        (format!("{:.0}", cx.sh.dials[self.chosen].get() * 100.0), true, format!("WHEEL {}", self.chosen + 1), kit::DIM)
    }

    fn enter(&mut self, _cx: &mut Cx) {
        self.anchor = None;
    }

    fn leave(&mut self, _cx: &mut Cx) {
        self.anchor = None;
    }

    fn always(&mut self, sh: &Shared, modbus: Option<&ModBus>) {
        self.publish(sh, modbus);
    }

    fn extras(&self, sh: &Shared) -> Vec<Param> {
        let vals: Vec<String> = (0..WHEELS).map(|w| format!("{:.4}", sh.dials[w].get())).collect();
        let inv: Vec<&str> = self.invert.iter().map(|b| if *b { "1" } else { "0" }).collect();
        let mut v = vec![Param { label: "Dial values".into(), value: vals.join(" "), norm: None }, Param { label: "Dial inverted".into(), value: inv.join(" "), norm: None }];
        for w in 0..WHEELS {
            v.push(Param { label: format!("Dial {} to", w + 1), value: self.to[w].clone(), norm: None });
        }
        v
    }

    fn restore(&mut self, sh: &Shared, saved: &[Param]) {
        let find = |what: &str| saved.iter().find(|s| s.norm.is_none() && s.label == what).map(|s| s.value.clone());
        if let Some(t) = find("Dial values") {
            for (w, v) in t.split_whitespace().take(WHEELS).enumerate() {
                if let Ok(f) = v.parse::<f32>() {
                    sh.dials[w].set(if f.is_finite() { f.clamp(0.0, 1.0) } else { 0.5 });
                }
            }
        }
        if let Some(t) = find("Dial inverted") {
            for (w, v) in t.split_whitespace().take(WHEELS).enumerate() {
                self.invert[w] = v == "1";
            }
        }
        for w in 0..WHEELS {
            if let Some(t) = find(&format!("Dial {} to", w + 1)) {
                self.to[w] = t;
            }
        }
        self.anchor = None;
        let _ = Relaxed;
    }
}
