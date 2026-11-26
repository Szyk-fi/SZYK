//! FLIP: dig through a sound with the platter, pin places to the pads, play them.
//!
//! The motor is off. The platter reads the sound as SCRATCH does (it is heard as it turns and silent at rest), but
//! slowly: a turn is one, two or four seconds of it. The hits in the sound are found when it arrives, and each is a
//! fine notch, so the platter clicks into every hit as it passes.
//!
//! * A pad with no chop takes the place the platter is at (L1 + pad takes it anew). After that the pad plays its
//!   chop: from its place to the next pad's place, or to the end of the sound.
//! * While a pad that has a chop is held, the platter does not dig: it tunes that pad, a semitone a notch, an
//!   octave either way.
//! * AUTO gives the eight pads the eight strongest hits, in the order they come in the sound. HOLD plays a chop only
//!   while its pad is down. CHOKE lets a new chop silence the one before. CLEAR empties the pads.

use super::super::engine::{glide, glide_k, Io};
use super::super::shared::Shared;
use super::super::sounds::{self, Sound};
use super::*;
use crate::platter::Haptic;
use std::f64::consts::TAU;
use std::sync::atomic::Ordering::Relaxed;

pub const TURNS: [&str; 3] = ["1 S", "2 S", "4 S"];
const TURN_S: [f64; 3] = [1.0, 2.0, 4.0];
/// Under this read rate the dug sound's level falls with the speed (as SCRATCH).
const REST_RATE: f32 = 0.03;
/// The pull of a hit's notch at 100 (mN m a radian), how far it reaches at most (radians), and its damping.
const NOTCH_MNM: f32 = 12.0;
const NOTCH_REACH: f64 = 0.1;
const NOTCH_DRAG: f32 = 0.15;
const TORQUE: f32 = 2.0;
/// The most hits kept for a sound.
pub const MAX_HITS: usize = 64;

/// Sound samples to one radian of platter.
pub fn spr(sh: &Shared) -> f64 {
    sounds::RATE as f64 * TURN_S[sh.get(F_TURN).clamp(0, 2) as usize] / TAU
}

/// The hits in a sound: where each starts (0..1 of the sound) and how strong it is, in the order they come.
///
/// The level is measured over 21 ms (long enough that a low drum's own wave is not taken for a new hit), every
/// 5 ms. A hit is where that level rises by 40 % or more over the 16 ms before, by at least 8 % of the loudest level
/// in the sound, and more than anywhere within 48 ms either side. Its start is then looked for sample by sample:
/// the first place the wave's peak passes what the 20 ms before it held.
pub fn find_hits(s: &Sound) -> Vec<(f32, f32)> {
    const HOP: usize = 256;
    const WIN: usize = 1024;
    const GAP: usize = 9;
    const FINE: isize = 64;
    const BEFORE: usize = 15;
    let x = &s.lv[0];
    let n = x.len();
    let frames = n / HOP;
    if frames < 16 {
        return Vec::new();
    }
    // the sound is a loop: every read goes round its ends
    let xs = |j: isize| x[j.rem_euclid(n as isize) as usize];
    let e: Vec<f32> = (0..frames).map(|i| ((0..WIN).map(|t| xs((i * HOP + t) as isize)).map(|v| v * v).sum::<f32>() / WIN as f32).sqrt()).collect();
    let top = e.iter().fold(0.0f32, |m, v| m.max(*v));
    if top < 1e-4 {
        return Vec::new();
    }
    let at = |i: isize| e[i.rem_euclid(frames as isize) as usize];
    let before = |i: isize| (at(i - 1) + at(i - 2) + at(i - 3)) / 3.0;
    let rise: Vec<f32> = (0..frames as isize).map(|i| if at(i) > 1.4 * before(i) { (at(i) - before(i)).max(0.0) } else { 0.0 }).collect();
    let mut found: Vec<(f32, f32)> = Vec::new();
    for i in 0..frames {
        if rise[i] < 0.08 * top {
            continue;
        }
        let biggest = (i.saturating_sub(GAP)..(i + GAP + 1).min(frames)).all(|j| j == i || rise[j] < rise[i] || (rise[j] == rise[i] && j > i));
        if !biggest {
            continue;
        }
        // the start, to the sample: peaks of 64 samples from 21 ms before the frame to its end, each against the
        // highest of the 20 ms before it
        let f0 = (i as isize - 4) * HOP as isize / FINE - BEFORE as isize;
        let count = (4 * HOP + WIN) / FINE as usize + BEFORE;
        let fine: Vec<f32> = (0..count).map(|j| (0..FINE).fold(0.0f32, |m, t| m.max(xs((f0 + j as isize) * FINE + t).abs()))).collect();
        let score: Vec<f32> = (BEFORE..count).map(|j| (fine[j] - fine[j - BEFORE..j].iter().fold(0.0f32, |m, v| m.max(*v))).max(0.0)).collect();
        let most = score.iter().fold(0.0f32, |m, v| m.max(*v));
        let first = match score.iter().position(|v| *v > 0.25 * most) {
            Some(j) if most > 0.0 => (f0 + (BEFORE + j) as isize) * FINE - 16,
            _ => (i * HOP) as isize,
        };
        // a start found a little before the sound's first sample is its first sample
        // (the level frames at the very end of a loop already hold the hit at its start)
        let first = if (first < 0 && first > -(WIN as isize)) || (first >= n as isize - 80 && first < n as isize) { 0 } else { first.rem_euclid(n as isize) };
        found.push((first as f32 / n as f32, rise[i] / top));
    }
    if found.len() > MAX_HITS {
        found.sort_by(|p, q| q.1.total_cmp(&p.1));
        found.truncate(MAX_HITS);
    }
    found.sort_by(|p, q| p.0.total_cmp(&q.0));
    found.dedup_by(|p, q| (p.0 - q.0).abs() * n as f32 <= HOP as f32);
    found
}

#[derive(Clone, Copy, Default)]
struct Voice {
    pos: f64,
    end: f64,
    g: f32,
    to: f32,
    pad: u8,
    on: bool,
}

pub struct FlipEng {
    origin: f64,
    keep: f64,
    spr: f64,
    live: bool,
    holding: bool,
    rest_g: f32,
    dig_g: f32,
    v: [Voice; 16],
    next: [u8; 8],
    seen: [u32; 8],
}

impl FlipEng {
    pub fn new() -> FlipEng {
        FlipEng { origin: 0.0, keep: 0.0, spr: 1.0, live: false, holding: false, rest_g: 0.0, dig_g: 1.0, v: [Voice::default(); 16], next: [0; 8], seen: [0; 8] }
    }
    pub fn new_sound(&mut self) {
        self.keep = 0.0;
        self.live = false;
        self.panic();
    }
    pub fn panic(&mut self) {
        for v in self.v.iter_mut() {
            v.to = 0.0;
        }
    }

    pub fn run(&mut self, sh: &Shared, io: &Io, l: &mut [f32], r: &mut [f32]) {
        let n = l.len();
        if n == 0 {
            return;
        }
        let s = io.sound;
        let len = s.len().max(1) as f64;
        let spr = spr(sh);
        let armed = sh.armed.load(Relaxed);
        let pin = |k: usize| sh.flip_pins[k].get();
        let holding = armed && (0..8).any(|k| sh.pads[k].load(Relaxed) && pin(k) >= 0.0);
        if io.fresh || !self.live || spr != self.spr || (self.holding && !holding) {
            // the dig goes on from where it was, wherever the platter is now
            self.origin = io.ang[0] - self.keep / spr;
            self.spr = spr;
            if io.fresh || !self.live {
                for k in 0..8 {
                    self.seen[k] = sh.flip_fire[k].load(Relaxed);
                }
            }
            self.live = true;
        }
        self.holding = holding;
        let hold = sh.flip_hold.load(Relaxed);
        let choke = sh.flip_choke.load(Relaxed);
        for k in 0..8 {
            let f = sh.flip_fire[k].load(Relaxed);
            if f == self.seen[k] {
                continue;
            }
            self.seen[k] = f;
            let p = pin(k);
            if !armed || p < 0.0 {
                continue;
            }
            if choke {
                self.panic();
            } else {
                self.v[k * 2 + self.next[k] as usize].to = 0.0;
            }
            self.next[k] ^= 1;
            // the chop runs to the next pad's place, or to the end of the sound
            let mut end = 1.0f32;
            for j in 0..8 {
                let q = pin(j);
                if q > p + 1e-4 && q < end {
                    end = q;
                }
            }
            self.v[k * 2 + self.next[k] as usize] = Voice { pos: p as f64 * len, end: end as f64 * len, g: 0.0, to: 1.0, pad: k as u8, on: true };
            sh.out.flip_plays.fetch_add(1, Relaxed);
        }
        let per = (sounds::RATE / io.sr) as f64;
        let release = sh.get(F_RELEASE).clamp(1, 500) as f32 * 0.001;
        let (ka, kr, krest, kdig) = (glide_k(0.001, io.sr), glide_k(release / 3.0, io.sr), glide_k(0.015, io.sr), glide_k(0.004, io.sr));
        let mut rates = [0.0f64; 16];
        let mut mask = 0u32;
        for (j, v) in self.v.iter_mut().enumerate() {
            let k = v.pad as usize & 7;
            rates[j] = 2f64.powf(sh.flip_pitch[k].load(Relaxed).clamp(-12, 12) as f64 / 12.0) * per;
            if v.on && v.to > 0.0 && hold && !sh.pads[k].load(Relaxed) {
                v.to = 0.0;
            }
            if v.on && v.to > 0.0 {
                mask |= 1 << k;
            }
        }
        let dig_to = if holding { 0.0 } else { 1.0 };
        let tail = (release * sounds::RATE) as f64;
        for i in 0..n {
            let mut y = 0.0;
            if !holding {
                self.keep = (io.ang[i] - self.origin) * spr;
            }
            let rate = if holding { 0.0 } else { (io.vel[i] as f64 * spr / io.sr as f64) as f32 };
            let slow = rate.abs();
            glide(&mut self.rest_g, if slow < 1e-4 { 0.0 } else { (slow / REST_RATE).min(1.0) }, krest);
            if self.rest_g < 1e-5 && slow < 1e-4 {
                self.rest_g = 0.0;
            }
            let g = self.rest_g * glide(&mut self.dig_g, dig_to, kdig);
            if g > 0.0 {
                y += s.read(self.keep, rate) * g;
            }
            for (j, v) in self.v.iter_mut().enumerate() {
                if !v.on {
                    continue;
                }
                let k = if v.to > v.g { ka } else { kr };
                y += s.read(v.pos, rates[j] as f32) * glide(&mut v.g, v.to, k);
                v.pos += rates[j];
                if v.pos >= v.end - tail * rates[j] {
                    v.to = 0.0;
                }
                if v.to == 0.0 && v.g < 1e-4 {
                    v.on = false;
                    v.g = 0.0;
                }
            }
            l[i] = y;
            r[i] = y;
        }
        if self.keep.abs() > len * 64.0 {
            let shift = (self.keep / len).floor() * len;
            self.keep -= shift;
            self.origin += shift / spr;
        }
        sh.out.flip_pos.set((self.keep.rem_euclid(len) / len) as f32);
        sh.out.flip_zero.set(self.origin.rem_euclid(len / spr) as f32);
        sh.out.flip_on.store(mask, Relaxed);
    }
}

pub struct Flip {
    flash: [u32; 8],
    pub hits: Vec<(f32, f32)>,
    analysed: String,
    keep_pins: bool,
    /// The pad being tuned: which, the platter's angle when it went down, and its pitch then.
    held: Option<(usize, f64, i32)>,
    in_notch: bool,
}

impl Flip {
    pub fn new() -> Flip {
        Flip { flash: [0; 8], hits: Vec::new(), analysed: String::new(), keep_pins: false, held: None, in_notch: false }
    }
    fn chops(sh: &Shared) -> usize {
        sh.flip_pins.iter().filter(|p| p.get() >= 0.0).count()
    }
    fn clear(sh: &Shared) {
        for k in 0..8 {
            sh.flip_pins[k].set(-1.0);
            sh.flip_pitch[k].store(0, Relaxed);
        }
    }
    /// Reads the hits of the sound on the platter when it is a new one. A new sound empties the pads (their places
    /// were in the old one), except when a patch has just put both back.
    fn learn(&mut self, cx: &Cx) {
        if cx.sound.name == self.analysed {
            return;
        }
        if !self.analysed.is_empty() && !self.keep_pins {
            Flip::clear(cx.sh);
        }
        self.keep_pins = false;
        self.hits = find_hits(cx.sound);
        self.analysed = cx.sound.name.clone();
    }
}

impl Mode for Flip {
    fn panel(&self, cx: &Cx, _p: &Reading) -> Panel {
        let s = cx.sound;
        let on = cx.sh.out.flip_on.load(Relaxed);
        let mut tiles: [Tile; 8] = Default::default();
        for k in 0..8 {
            let set = cx.sh.flip_pins[k].get() >= 0.0;
            let pitch = cx.sh.flip_pitch[k].load(Relaxed);
            let text = if !set { format!("PIN {}", k + 1) } else if pitch != 0 { format!("{} {:+}", k + 1, pitch) } else { format!("CHOP {}", k + 1) };
            tiles[k] = Tile { text, on: self.flash[k] > 0 || on >> k & 1 != 0, dot: set.then_some(CUE_RGB[k % 4]) };
        }
        let pos = cx.sh.out.flip_pos.get();
        Panel {
            sub: format!("{} HITS FOUND", self.hits.len()),
            tiles,
            seg_cap: "ONE TURN",
            seg: TURNS.to_vec(),
            seg_on: Some(cx.sh.get(F_TURN).clamp(0, 2) as usize),
            words: ["AUTO", "HOLD", "CHOKE", "CLEAR"],
            words_on: [false, cx.sh.flip_hold.load(Relaxed), cx.sh.flip_choke.load(Relaxed), false],
            foot_cap: "SOUND",
            foot: s.name.clone(),
            hint: if self.held.is_some() { "PLATTER TUNES THE HELD PAD".into() } else if Flip::chops(cx.sh) == 8 { "L1 + PAD TAKES THIS PLACE".into() } else { "A PAD TAKES THIS PLACE".into() },
            left: format!("{:.2} OF {:.1} S", pos * s.seconds(), s.seconds()),
            right: format!("{} OF 8 CHOPS", Flip::chops(cx.sh)),
        }
    }

    fn pad(&mut self, cx: &mut Cx, k: usize, down: bool) {
        if !down {
            if self.held.is_some_and(|h| h.0 == k) {
                self.held = None;
            }
            return;
        }
        self.flash[k] = 6;
        let pin = &cx.sh.flip_pins[k];
        if cx.shift || pin.get() < 0.0 {
            pin.set(cx.sh.out.flip_pos.get().clamp(0.0, 1.0));
            cx.say(format!("CHOP {} PINNED", k + 1));
        } else {
            cx.sh.flip_fire[k].fetch_add(1, Relaxed);
            self.held = Some((k, cx.angle, cx.sh.flip_pitch[k].load(Relaxed)));
        }
    }

    fn seg(&mut self, cx: &mut Cx, k: usize) {
        cx.sh.t.set(F_TURN, k as i32);
    }

    fn word(&mut self, cx: &mut Cx, k: usize) {
        match k {
            0 => {
                self.learn(cx);
                let mut best = self.hits.clone();
                best.sort_by(|p, q| q.1.total_cmp(&p.1));
                best.truncate(8);
                best.sort_by(|p, q| p.0.total_cmp(&q.0));
                if best.is_empty() {
                    cx.say("NO HITS FOUND IN THIS SOUND");
                    return;
                }
                Flip::clear(cx.sh);
                for (j, h) in best.iter().enumerate() {
                    cx.sh.flip_pins[j].set(h.0);
                }
                cx.say(format!("{} PADS FILLED", best.len()));
            }
            1 => {
                cx.sh.flip_hold.fetch_xor(true, Relaxed);
            }
            2 => {
                cx.sh.flip_choke.fetch_xor(true, Relaxed);
            }
            _ => {
                Flip::clear(cx.sh);
                cx.say("PADS EMPTY");
            }
        }
    }

    fn foot(&mut self, cx: &mut Cx, d: i32) {
        cx.sound_step = d;
    }

    fn frame(&mut self, cx: &mut Cx, p: &Reading, _hands: [f32; 2]) -> Motor {
        for f in self.flash.iter_mut() {
            *f = f.saturating_sub(1);
        }
        self.learn(cx);
        self.in_notch = false;
        if let Some((k, a0, p0)) = self.held {
            if !cx.sh.pads[k].load(Relaxed) {
                self.held = None;
            } else {
                let pitch = (p0 + ((p.angle - a0) / (TAU / 12.0)).round() as i32).clamp(-12, 12);
                cx.sh.flip_pitch[k].store(pitch, Relaxed);
                return Motor { torque: TORQUE, drag: 0.05, haptic: Haptic::Detents { count: 12, strength: 1.0 }, ..Motor::OFF };
            }
        }
        let pull = cx.sh.get(F_DETENT) as f32 / 100.0 * NOTCH_MNM;
        if pull > 0.0 && !self.hits.is_empty() {
            let spr = spr(cx.sh);
            let turn = cx.sound.len().max(1) as f64 / spr;
            let zero = cx.sh.out.flip_zero.get() as f64;
            // where the platter is in the sound, as an angle 0..turn, and the hit nearest to it round the loop
            let here = (p.angle - zero).rem_euclid(turn);
            let mut best = f64::MAX;
            for h in self.hits.iter() {
                let d = (h.0 as f64 * turn - here + turn / 2.0).rem_euclid(turn) - turn / 2.0;
                if d.abs() < best.abs() {
                    best = d;
                }
            }
            if best.abs() < NOTCH_REACH {
                self.in_notch = best.abs() < 0.01;
                return Motor { torque: TORQUE, drag: NOTCH_DRAG, haptic: Haptic::Spring { centre: p.angle + best, strength: pull }, ..Motor::OFF };
            }
        }
        Motor { torque: TORQUE, drag: 0.02, ..Motor::OFF }
    }

    fn art(&self, c: &mut Canvas, cx: &Cx, _p: &Reading) {
        use super::scratch::NEEDLE;
        let s = cx.sound;
        let pos = cx.sh.out.flip_pos.get();
        let on = cx.sh.out.flip_on.load(Relaxed);
        kit::halo(c, CX, CY, &[(176.0, 0.03), (160.0, 0.035)], 150.0, accent());
        let n = sounds::PEAKS;
        let turn = std::f32::consts::TAU;
        for i in 0..n {
            let a = NEEDLE + (i as f32 / n as f32 - pos) * turn;
            let len = 6.0 + s.peaks[i].max(0.12) * 34.0;
            let (x0, y0) = polar(104.0, a);
            let (x1, y1) = polar(104.0 + len.min(40.0), a);
            c.line(x0, y0, x1, y1, 2.0, kit::OFF);
        }
        // every hit found is a tick inside the ring
        for h in self.hits.iter() {
            let a = NEEDLE + (h.0 - pos) * turn;
            let (x0, y0) = polar(92.0, a);
            let (x1, y1) = polar(100.0, a);
            c.line(x0, y0, x1, y1, 1.5, kit::DIM);
        }
        c.ring(CX, CY, 88.0, 1.0, kit::LINE2);
        for k in 0..8 {
            let pin = cx.sh.flip_pins[k].get();
            if pin < 0.0 {
                continue;
            }
            let (x, y) = polar(160.0, NEEDLE + (pin - pos) * turn);
            let sounding = on >> k & 1 != 0;
            c.circle(x, y, 9.0, if sounding { accent() } else { CUE_RGB[k % 4] });
            kit::text(c, &format!("{}", k + 1), x as i32, y as i32 + 5, Face::S14, 0x000000, 0, 0.0);
        }
        let (x0, y0) = polar(84.0, NEEDLE);
        let (x1, y1) = polar(150.0, NEEDLE);
        c.line(x0, y0, x1, y1, 2.5, kit::INK);
    }

    fn disc(&self, cx: &Cx, _p: &Reading) -> (String, bool, String, u32) {
        let small = if let Some((k, _, _)) = self.held {
            (format!("PAD {} {:+} ST", k + 1, cx.sh.flip_pitch[k].load(Relaxed)), accent())
        } else if self.in_notch {
            ("ON A HIT".to_string(), accent())
        } else if cx.sh.touched.load(Relaxed) {
            ("HAND ON".to_string(), accent())
        } else {
            ("DIG".to_string(), kit::DIM)
        };
        (cx.sound.name.clone(), false, small.0, small.1)
    }

    fn enter(&mut self, _cx: &mut Cx) {
        self.held = None;
    }

    fn extras(&self, sh: &Shared) -> Vec<Param> {
        let pins: Vec<String> = sh.flip_pins.iter().map(|c| format!("{:.7}", c.get())).collect();
        let pitch: Vec<String> = sh.flip_pitch.iter().map(|c| format!("{}", c.load(Relaxed))).collect();
        vec![
            Param { label: "Flip chops".into(), value: pins.join(" "), norm: None },
            Param { label: "Flip pitches".into(), value: pitch.join(" "), norm: None },
            Param { label: "Flip words".into(), value: format!("{} {}", sh.flip_hold.load(Relaxed) as u8, sh.flip_choke.load(Relaxed) as u8), norm: None },
        ]
    }

    fn restore(&mut self, sh: &Shared, saved: &[Param]) {
        let find = |what: &str| saved.iter().find(|s| s.norm.is_none() && s.label == what).map(|s| s.value.clone());
        if let Some(t) = find("Flip chops") {
            for (k, v) in t.split_whitespace().take(8).enumerate() {
                if let Ok(f) = v.parse::<f32>() {
                    sh.flip_pins[k].set(if f.is_finite() && f >= 0.0 { f.min(1.0) } else { -1.0 });
                }
            }
            // the places belong to the sound the same patch puts on the platter
            self.keep_pins = true;
            self.analysed.clear();
            self.analysed.push('?');
        }
        if let Some(t) = find("Flip pitches") {
            for (k, v) in t.split_whitespace().take(8).enumerate() {
                if let Ok(i) = v.parse::<i32>() {
                    sh.flip_pitch[k].store(i.clamp(-12, 12), Relaxed);
                }
            }
        }
        if let Some(t) = find("Flip words") {
            let b: Vec<bool> = t.split_whitespace().map(|v| v == "1").collect();
            if b.len() == 2 {
                sh.flip_hold.store(b[0], Relaxed);
                sh.flip_choke.store(b[1], Relaxed);
            }
        }
    }
}
