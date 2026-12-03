//! PLANETS: six bodies circle a centre, each on its own orbit with its own period (in steps of the **Timing grid**).
//! Each body sounds its note as it passes the mark at the top of its orbit, so six periods make one long
//! polyrhythm. Big, slow orbits are low and small, quick ones are high (the defaults; any body can be given any
//! note and any period). It follows the engine's count, so it is always on the grid, whether the band plays or not.
//!
//! On the surface (the approved "Orbit" design, its "Planets" look; Encore's ORBIT mode is the bouncing balls):
//! - RUN starts and stops the orbits (a pad starts them too); MUTE silences the chosen body; ALIGN puts every body
//!   back on its mark so that they all sound together on the next bar line; BODIES steps how many bodies there are
//!   (1 to 6).
//! - Tap a body to choose it; tap the chosen body again to mute it (or bring it back).
//! - The STEPS strip at the right edge is the chosen body's period, 1 to 32 steps (stick up / down too).
//! - The NOTE strip along the bottom is the chosen body's note: the columns of the key, as in GLIDE (stick left /
//!   right too). On a HITS lane the columns are the eight hits.
//! - Play pads 1 to 6 choose a body and sound its note; pad 7 shortens its period by a step, pad 8 lengthens it.
//!
//! It holds its notes the way a pad does, so what the bodies play is remembered and KEEP keeps it like pad notes.
//! The hands are left to the lane's two controls. Nothing sounds until RUN (or a pad): choosing the mode is silent.

use super::glide::columns;
use super::{Ctx, Play, Surface, Touch, AH, AW, AX, AY};
use crate::app::music_scales;
use crate::apps::encore::model::{degree_semis, note_name, BAR_TICKS, HIT_NAMES, HIT_NOTES};
use crate::apps::pedalboard::canvas::Canvas;
use crate::ui_kit::{text, Face};
use std::f32::consts::TAU;

/// How many bodies there are at most.
pub const N: usize = 6;
/// The four words along the top: RUN, MUTE, ALIGN, BODIES. `top_rect(k)` is word `k`'s touch target.
pub const W_RUN: usize = 0;
pub const W_MUTE: usize = 1;
pub const W_ALIGN: usize = 2;
pub const W_BODIES: usize = 3;
pub const WORDS: [&str; 4] = ["RUN", "MUTE", "ALIGN", "BODIES"];
pub fn top_rect(k: usize) -> (i32, i32, i32, i32) {
    (k as i32 * AW / 4, 2, AW / 4, 48)
}
/// The orbits' field, the STEPS strip at its right and the NOTE strip under both: (x, y, w, h) on the surface.
pub const FIELD: (i32, i32, i32, i32) = (0, 54, AW - 56, AH - 54 - 58);
pub const PER: (i32, i32, i32, i32) = (AW - 48, 54, 48, AH - 54 - 58);
pub const NOTE: (i32, i32, i32, i32) = (0, AH - 54, AW, 54);
/// The longest period, in steps.
pub const PMAX: i32 = 32;
/// The outermost orbit's radius; the others step in towards the centre.
pub const R0: f32 = (FIELD.3 / 2 - 14) as f32;
/// The default periods (outer, slow, to inner, quick) and notes (columns of the key, low to high).
pub const PERIODS: [i32; N] = [13, 11, 9, 7, 5, 4];
pub const DEGREES: [i32; N] = [0, 2, 4, 6, 7, 9];
/// Frames a body's note is held.
pub const RING: u8 = 7;
/// Frames a body stays swollen after it sounds.
const SWELL: u8 = 10;
const VEL: u8 = 100;
/// How close to a body a tap must be to choose it, in pixels.
const PICK: f32 = 24.0;

/// The design's flat palette (its "Planets" look), light and dark.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pal {
    pub bg: u32,
    pub fg: u32,
    pub dim: u32,
    pub hair: u32,
    pub card: u32,
    pub card2: u32,
    /// The bodies' colours, round robin.
    pub cols: [u32; 4],
}
pub const LIGHT: Pal = Pal { bg: 0xf2ecf3, fg: 0x1e1320, dim: 0x776e79, hair: 0xd0c9d1, card: 0xe3dde4, card2: 0xd6d0d8, cols: [0x941ba7, 0x8f2b1e, 0x469325, 0x274a9b] };
pub const DARK: Pal = Pal { bg: 0x120b13, fg: 0xf3f1f4, dim: 0x959096, hair: 0x363037, card: 0x221b23, card2: 0x2f2930, cols: [0xdf45f7, 0xf05742, 0x72ea3e, 0x5f8bf2] };
impl Pal {
    pub fn body(&self, l: usize) -> u32 {
        self.cols[l % 4]
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Body {
    /// Steps of the timing grid for one turn, 1..=PMAX.
    pub per: i32,
    /// The note: a column of the key (or a hit on a HITS lane).
    pub deg: i32,
    /// Where on its orbit it started, in steps.
    pub off: i64,
    pub mute: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Drag {
    Per,
    Note,
}

pub struct Planets {
    /// How many bodies there are, 1..=N (the BODIES word steps it).
    pub n: usize,
    pub bodies: [Body; N],
    /// The chosen body.
    pub sel: usize,
    pub running: bool,
    /// Which of the design's two palettes is used (Encore's screen is dark).
    pub dark: bool,
    /// The turn each body was on at the last frame (`None`: count again without sounding).
    last: [Option<i64>; N],
    /// Notes ringing, one per body: note, frames left, velocity, and a frame of silence first (struck while held).
    ring: [(u8, u8, u8, bool); N],
    /// Frames since each body last sounded.
    flash: [u8; N],
    drag: Option<Drag>,
    stick_was: [i8; 2],
}

fn inside(r: (i32, i32, i32, i32), x: f32, y: f32) -> bool {
    x >= r.0 as f32 && x < (r.0 + r.2) as f32 && y >= r.1 as f32 && y < (r.1 + r.3) as f32
}

/// The rail of the STEPS strip, top and bottom, on the surface.
pub fn per_rail() -> (f32, f32) {
    ((PER.1 + 30) as f32, (PER.1 + PER.3 - 30) as f32)
}

/// The period a touch at height `y` on the STEPS strip gives: PMAX at the top, 1 at the bottom.
pub fn per_at(y: f32) -> i32 {
    let (g0, g1) = per_rail();
    let v = 1.0 - ((y - g0) / (g1 - g0)).clamp(0.0, 1.0);
    1 + (v * (PMAX - 1) as f32).round() as i32
}

/// The column a touch at `x` on the NOTE strip gives.
pub fn deg_at(cx: &Ctx, x: f32) -> i32 {
    let n = columns(cx);
    ((x / AW as f32 * n as f32) as i32).clamp(0, n as i32 - 1)
}

/// The note column `deg` plays on this lane.
pub fn note_of(cx: &Ctx, deg: i32) -> u8 {
    let d = deg.clamp(0, columns(cx) as i32 - 1);
    if cx.hits {
        HIT_NOTES[d as usize % 8]
    } else {
        (cx.tonic + degree_semis(cx.scale, d)).clamp(0, 127) as u8
    }
}

fn name_of(cx: &Ctx, deg: i32) -> String {
    let d = deg.clamp(0, columns(cx) as i32 - 1);
    if cx.hits {
        HIT_NAMES[d as usize % 8].chars().take(4).collect()
    } else {
        note_name(cx.tonic + degree_semis(cx.scale, d))
    }
}

/// Orbit `l`'s radius: the outer orbit is body 0.
pub fn orbit_r(l: usize) -> f32 {
    R0 * (0.3 + 0.7 * (N - l) as f32 / N as f32)
}

/// The middle of the orbits on the surface.
pub fn centre() -> (f32, f32) {
    ((FIELD.0 + FIELD.2 / 2) as f32, (FIELD.1 + FIELD.3 / 2) as f32)
}



impl Planets {
    pub fn new() -> Planets {
        let mut bodies = [Body { per: 1, deg: 0, off: 0, mute: false }; N];
        for l in 0..N {
            bodies[l] = Body { per: PERIODS[l], deg: DEGREES[l], off: 0, mute: false };
        }
        Planets { n: N, bodies, sel: 0, running: false, dark: true, last: [None; N], ring: [(0, 0, 0, false); N], flash: [255; N], drag: None, stick_was: [0; 2] }
    }
    pub fn pal(&self) -> &'static Pal {
        if self.dark {
            &DARK
        } else {
            &LIGHT
        }
    }
    /// Where body `l` is on its turn, 0..1 (0: on its mark at the top).
    pub fn phase(&self, l: usize, cx: &Ctx) -> f32 {
        let b = &self.bodies[l];
        let s = cx.now as f64 / cx.grid.max(1) as f64 + b.off as f64;
        (s / b.per.max(1) as f64).rem_euclid(1.0) as f32
    }
    /// Body `l`'s centre on the surface.
    pub fn pos(&self, l: usize, cx: &Ctx) -> (f32, f32) {
        let (ox, oy) = centre();
        let (u, r) = (self.phase(l, cx), orbit_r(l));
        (ox + (u * TAU).sin() * r, oy - (u * TAU).cos() * r)
    }
    /// Which turn body `l` is on.
    fn turn(&self, l: usize, cx: &Ctx) -> i64 {
        let b = &self.bodies[l];
        let g = cx.grid.max(1);
        (cx.now + b.off * g).div_euclid(b.per.max(1) as i64 * g)
    }
    pub fn set_per(&mut self, l: usize, per: i32) {
        self.bodies[l].per = per.clamp(1, PMAX);
        self.last[l] = None;
    }
    pub fn set_deg(&mut self, l: usize, deg: i32, cx: &Ctx) {
        self.bodies[l].deg = deg.clamp(0, columns(cx) as i32 - 1);
    }
    /// Every body back on its mark at the next bar line.
    pub fn align(&mut self, cx: &Ctx) {
        let g = cx.grid.max(1);
        let bar = (cx.now.div_euclid(BAR_TICKS) + 1) * BAR_TICKS / g;
        for l in 0..N {
            self.bodies[l].off = (-bar).rem_euclid(self.bodies[l].per.max(1) as i64);
            self.last[l] = None;
        }
    }
    pub fn start(&mut self) {
        if !self.running {
            self.running = true;
            self.last = [None; N];
        }
    }
    pub fn stop(&mut self) {
        self.running = false;
        self.ring = [(0, 0, 0, false); N];
    }
    fn sound(&mut self, l: usize, cx: &Ctx) {
        let note = note_of(cx, self.bodies[l].deg);
        let gap = self.ring.iter().any(|r| r.1 > 0 && r.0 == note);
        self.ring[l] = (note, RING, VEL, gap);
        self.flash[l] = 0;
    }
    /// The body nearest (x, y) on the surface, if one is close enough.
    pub fn pick(&self, x: f32, y: f32, cx: &Ctx) -> Option<usize> {
        let mut best: Option<(usize, f32)> = None;
        for l in 0..self.n.clamp(1, N) {
            let (px, py) = self.pos(l, cx);
            let d = ((px - x).powi(2) + (py - y).powi(2)).sqrt();
            if d <= PICK && best.map_or(true, |b| d < b.1) {
                best = Some((l, d));
            }
        }
        best.map(|b| b.0)
    }
    /// How swollen body `l` is, 1 just as it sounds, 0 after.
    fn swell(&self, l: usize) -> f32 {
        if self.flash[l] < SWELL {
            1.0 - self.flash[l] as f32 / SWELL as f32
        } else {
            0.0
        }
    }
}

impl Surface for Planets {
    fn touch(&mut self, t: Touch, cx: &Ctx) {
        match t {
            Touch::Down(x, y) => {
                if let Some(k) = (0..4).find(|k| inside(top_rect(*k), x, y)) {
                    match k {
                        W_RUN => {
                            if self.running {
                                self.stop()
                            } else {
                                self.start()
                            }
                        }
                        W_MUTE => self.bodies[self.sel].mute = !self.bodies[self.sel].mute,
                        W_ALIGN => self.align(cx),
                        _ => self.n = if self.n >= N { 1 } else { self.n + 1 },
                    }
                } else if inside(PER, x, y) {
                    self.drag = Some(Drag::Per);
                    self.set_per(self.sel, per_at(y));
                } else if inside(NOTE, x, y) {
                    self.drag = Some(Drag::Note);
                    self.set_deg(self.sel, deg_at(cx, x), cx);
                } else if let Some(l) = self.pick(x, y, cx) {
                    if l == self.sel {
                        self.bodies[l].mute = !self.bodies[l].mute;
                    } else {
                        self.sel = l;
                    }
                }
            }
            Touch::Move(x, y) => match self.drag {
                Some(Drag::Per) => {
                    let p = per_at(y);
                    if p != self.bodies[self.sel].per {
                        self.set_per(self.sel, p);
                    }
                }
                Some(Drag::Note) => self.set_deg(self.sel, deg_at(cx, x), cx),
                None => {}
            },
            Touch::Up => self.drag = None,
        }
    }
    fn tick(&mut self, cx: &Ctx, out: &mut Play) {
        out.own_stick = true;
        let n = self.n.clamp(1, N);
        if self.sel >= n {
            self.sel = n - 1;
        }
        // the play pads: 1..6 choose a body and sound it, 7 and 8 shorten and lengthen its period
        for k in 0..8 {
            if !cx.pad_hit[k] {
                continue;
            }
            match k {
                0..=5 if k < n => {
                    self.sel = k;
                    self.start();
                    self.sound(k, cx);
                }
                6 => self.set_per(self.sel, self.bodies[self.sel].per - 1),
                7 => self.set_per(self.sel, self.bodies[self.sel].per + 1),
                _ => {}
            }
        }
        // the stick: up / down is the period, left / right the note, a step each push
        let dir = |v: f32| if v > 0.5 { 1i8 } else if v < -0.5 { -1 } else { 0 };
        let (sx, sy) = (dir(cx.stick[0]), dir(cx.stick[1]));
        if sy != 0 && sy != self.stick_was[1] {
            self.set_per(self.sel, self.bodies[self.sel].per + sy as i32);
        }
        if sx != 0 && sx != self.stick_was[0] {
            let d = self.bodies[self.sel].deg + sx as i32;
            self.set_deg(self.sel, d, cx);
        }
        self.stick_was = [sx, sy];
        // a body that has started a new turn since the last frame has passed its mark
        for l in 0..N {
            let k = self.turn(l, cx);
            if let Some(k0) = self.last[l] {
                if k > k0 && self.running && l < n && !self.bodies[l].mute {
                    self.sound(l, cx);
                }
            }
            self.last[l] = Some(k);
            self.flash[l] = self.flash[l].saturating_add(1);
        }
        out.clocked = self.running;
        for r in self.ring.iter_mut() {
            if r.1 > 0 {
                if r.3 {
                    r.3 = false;
                } else {
                    out.notes[r.0 as usize] = out.notes[r.0 as usize].max(r.2);
                }
                r.1 -= 1;
            }
        }
    }
    fn paint(&self, c: &mut Canvas, cx: &Ctx) {
        let p = self.pal();
        let n = self.n.clamp(1, N);
        let sel = self.sel.min(n - 1);
        if !self.dark {
            c.rect(AX, AY, AW, AH, p.bg);
        }
        // the four words
        for k in 0..4 {
            let r = top_rect(k);
            let mid = AX + r.0 + r.2 / 2;
            let on = match k {
                W_RUN => self.running,
                W_MUTE => self.bodies[sel].mute,
                _ => false,
            };
            let label = if k == W_BODIES { format!("BODIES {n}") } else { WORDS[k].to_string() };
            text(c, &label, mid, AY + 31, Face::M14, if on || k >= W_ALIGN { p.fg } else { p.dim }, 0, 2.0);
            if on {
                c.rect(mid - 15, AY + 40, 30, 2, p.body(sel));
            }
        }
        // the orbits: a hairline from the marks down, each orbit with its mark at the top, the body on it
        let (ox, oy) = (AX as f32 + centre().0, AY as f32 + centre().1);
        c.line(ox, oy - R0 - 8.0, ox, oy - R0 * 0.2, 2.0, p.hair);
        for l in (0..N).rev() {
            let r = orbit_r(l);
            let on = l < n && !self.bodies[l].mute;
            c.ring(ox, oy, r, 2.5, if on { p.hair } else { p.card });
            c.ring(ox, oy - r, 5.0, 2.0, p.fg);
        }
        for l in (0..n).rev() {
            let (bx, by) = self.pos(l, cx);
            let (bx, by) = (AX as f32 + bx, AY as f32 + by);
            let rad = 8.0 + self.swell(l) * 8.0;
            if self.bodies[l].mute {
                c.ring(bx, by, 7.0, 2.0, p.dim);
            } else {
                c.circle(bx, by, rad, p.body(l));
                text(c, &name_of(cx, self.bodies[l].deg), bx as i32 + 14, by as i32 - 8, Face::M14, p.fg, -1, 1.0);
            }
            if l == sel {
                c.ring(bx, by, rad + 5.0, 2.0, p.fg);
            }
        }
        c.circle(ox, oy, 9.0, p.fg);
        // STEPS: a rule down the strip filled from the bottom in the chosen body's colour, a dot at the value
        let b = self.bodies[sel];
        let gx = AX + PER.0 + PER.2 / 2;
        let (g0, g1) = per_rail();
        let (g0, g1) = (AY + g0 as i32, AY + g1 as i32);
        c.rect(gx, g0, 1, g1 - g0, p.hair);
        let gy = g1 - ((g1 - g0) as f32 * (b.per - 1) as f32 / (PMAX - 1) as f32) as i32;
        c.rect(gx - 1, gy, 3, g1 - gy, p.body(sel));
        c.circle(gx as f32, gy as f32, 6.0, p.fg);
        text(c, "STEPS", gx, AY + PER.1 + 16, Face::R14, p.dim, 0, 1.0);
        text(c, &b.per.to_string(), gx, AY + PER.1 + PER.3 - 6, Face::M14, p.fg, 0, 1.0);
        // NOTE: the key's columns, the bodies' notes as dots, the chosen one's column lit and named
        let cols = columns(cx);
        let cw = AW as f32 / cols as f32;
        let (ny, nx) = (AY + NOTE.1, AX + NOTE.0);
        let d = b.deg.clamp(0, cols as i32 - 1);
        c.rect(nx + (d as f32 * cw) as i32, ny + 24, cw.ceil() as i32, 12, p.card2);
        let per = music_scales::intervals(cx.scale).len();
        for i in 0..cols {
            let x = nx as f32 + i as f32 * cw;
            if i > 0 {
                c.rect(x as i32, ny + 24, 1, 12, p.hair);
            }
            let tonic = !cx.hits && i % per == 0;
            if tonic || cx.hits && cw >= 30.0 {
                let name = if cx.hits { HIT_NAMES[i].chars().take(4).collect() } else { note_name(cx.tonic + degree_semis(cx.scale, i as i32)) };
                text(c, &name, (x + cw / 2.0) as i32, AY + AH - 3, Face::M14, p.dim, 0, 1.0);
            }
        }
        for l in 0..n {
            let x = nx as f32 + (self.bodies[l].deg.clamp(0, cols as i32 - 1) as f32 + 0.5) * cw;
            let col = if self.bodies[l].mute { p.dim } else { p.body(l) };
            c.circle(x, (ny + 30) as f32, if l == sel { 5.0 } else { 3.0 }, col);
        }
        let w = text(c, &format!("BODY {}", sel + 1), nx + 4, ny + 16, Face::R14, p.dim, -1, 1.5);
        let label = format!("{}  {} STEPS{}", name_of(cx, b.deg), b.per, if b.mute { "  MUTED" } else { "" });
        text(c, &label, nx + 4 + w + 12, ny + 16, Face::M14, p.fg, -1, 1.0);
        if !self.running {
            text(c, "RUN OR A PAD STARTS", AX + AW - 4, ny + 16, Face::R14, p.dim, 1, 1.0);
        }
    }
    fn let_go(&mut self) {
        self.stop();
        self.drag = None;
        self.last = [None; N];
    }
    fn takes_pads(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs the orbit for `frames` frames of `step` ticks; returns (frame, note) for every note that went down.
    fn run(o: &mut Planets, cx: &mut Ctx, frames: usize, step: i64) -> Vec<(usize, u8)> {
        let mut prev = [0u8; 128];
        let mut ons = Vec::new();
        for f in 0..frames {
            let mut out = Play::new();
            o.tick(cx, &mut out);
            for k in 0..128 {
                if out.notes[k] > 0 && prev[k] == 0 {
                    ons.push((f, k as u8));
                }
            }
            prev = out.notes;
            cx.now += step;
        }
        ons
    }

    fn cx() -> Ctx {
        Ctx::plain()
    }

    #[test]
    fn silent_until_run_then_each_body_sounds_once_a_turn_on_its_own_period() {
        let (mut o, mut c) = (Planets::new(), cx());
        assert!(run(&mut o, &mut c, 400, 4).is_empty(), "choosing the mode is silent");
        o.start();
        // 52 turns of the 4-step body: 52 * 4 * 24 ticks, 4 ticks a frame
        let frames = (52 * 4 * 24 / 4) as usize;
        let ons = run(&mut o, &mut c, frames, 4);
        for l in 0..N {
            let note = note_of(&c, o.bodies[l].deg);
            let got = ons.iter().filter(|o| o.1 == note).count() as i64;
            let want = (frames as i64 * 4) / (PERIODS[l] as i64 * 24);
            assert!((got - want).abs() <= 1, "body {l}: {got} notes, want {want}");
        }
        // big, slow orbits are low; small, quick ones are high
        for l in 1..N {
            assert!(note_of(&c, o.bodies[l].deg) > note_of(&c, o.bodies[l - 1].deg));
            assert!(orbit_r(l) < orbit_r(l - 1) && PERIODS[l] < PERIODS[l - 1]);
        }
    }

    #[test]
    fn a_body_sounds_as_it_passes_its_mark() {
        let (mut o, mut c) = (Planets::new(), cx());
        o.start();
        let ons = run(&mut o, &mut c, 300, 4);
        let note = note_of(&c, o.bodies[5].deg);
        // body 5 turns every 4 steps of 24 ticks: on frames 24, 48, ...
        let frames: Vec<usize> = ons.iter().filter(|x| x.1 == note).map(|x| x.0).take(3).collect();
        assert_eq!(frames, vec![24, 48, 72]);
        c.now = 4 * 24 * 5;
        assert!(o.phase(5, &c) < 1e-4, "on the mark at the top");
        let (x, y) = o.pos(5, &c);
        assert!((x - centre().0).abs() < 0.01 && y < centre().1);
    }

    #[test]
    fn tap_chooses_a_body_and_tapping_it_again_mutes_it() {
        let (mut o, mut c) = (Planets::new(), cx());
        c.now = 37;
        let (x, y) = o.pos(3, &c);
        o.touch(Touch::Down(x, y), &c);
        o.touch(Touch::Up, &c);
        assert_eq!(o.sel, 3);
        assert!(!o.bodies[3].mute);
        o.touch(Touch::Down(x, y), &c);
        o.touch(Touch::Up, &c);
        assert!(o.bodies[3].mute);
        o.start();
        let n3 = note_of(&c, o.bodies[3].deg);
        assert!(run(&mut o, &mut c, 2000, 4).iter().all(|x| x.1 != n3), "a muted body is silent");
        // MUTE on the top row brings it back
        let r = top_rect(W_MUTE);
        o.touch(Touch::Down((r.0 + r.2 / 2) as f32, 20.0), &c);
        assert!(!o.bodies[3].mute);
    }

    #[test]
    fn the_strips_the_stick_and_the_pads_set_the_chosen_bodys_period_and_note() {
        let (mut o, mut c) = (Planets::new(), cx());
        o.sel = 2;
        let (g0, g1) = per_rail();
        o.touch(Touch::Down((PER.0 + 24) as f32, g0), &c);
        assert_eq!(o.bodies[2].per, PMAX);
        o.touch(Touch::Move((PER.0 + 24) as f32, g1 + 20.0), &c);
        o.touch(Touch::Up, &c);
        assert_eq!(o.bodies[2].per, 1);
        o.touch(Touch::Down(AW as f32 - 1.0, (NOTE.1 + 20) as f32), &c);
        o.touch(Touch::Up, &c);
        assert_eq!(o.bodies[2].deg, columns(&c) as i32 - 1);
        // the stick: one step a push
        c.stick = [0.0, 1.0];
        for _ in 0..5 {
            o.tick(&c, &mut Play::new());
        }
        assert_eq!(o.bodies[2].per, 2);
        c.stick = [-1.0, 0.0];
        o.tick(&c, &mut Play::new());
        assert_eq!(o.bodies[2].deg, columns(&c) as i32 - 2);
        c.stick = [0.0; 2];
        // pad 5 chooses body 4, starts the orbits and sounds it; pad 8 lengthens its period, pad 7 shortens it
        c.pad_hit[4] = true;
        let mut out = Play::new();
        o.tick(&c, &mut out);
        assert!(o.running && o.sel == 4);
        assert!(out.notes[note_of(&c, o.bodies[4].deg) as usize] > 0);
        c.pad_hit = [false; 8];
        c.pad_hit[7] = true;
        o.tick(&c, &mut Play::new());
        assert_eq!(o.bodies[4].per, PERIODS[4] + 1);
        c.pad_hit = [false; 8];
        c.pad_hit[6] = true;
        o.tick(&c, &mut Play::new());
        assert_eq!(o.bodies[4].per, PERIODS[4]);
        assert!(o.takes_pads());
    }

    #[test]
    fn bodies_steps_the_row_and_fewer_bodies_play_fewer_notes() {
        let (mut o, mut c) = (Planets::new(), cx());
        let r = top_rect(W_BODIES);
        o.touch(Touch::Down((r.0 + 10) as f32, 20.0), &c);
        assert_eq!(o.n, 1, "six wraps to one");
        o.touch(Touch::Down((r.0 + 10) as f32, 20.0), &c);
        assert_eq!(o.n, 2);
        o.start();
        let ons = run(&mut o, &mut c, 3000, 4);
        let allowed = [note_of(&c, o.bodies[0].deg), note_of(&c, o.bodies[1].deg)];
        assert!(!ons.is_empty() && ons.iter().all(|x| allowed.contains(&x.1)), "{ons:?}");
    }

    #[test]
    fn align_brings_every_body_to_its_mark_on_the_next_bar_line() {
        let (mut o, mut c) = (Planets::new(), cx());
        c.now = BAR_TICKS * 3 + 50;
        o.align(&c);
        c.now = BAR_TICKS * 4;
        for l in 0..N {
            assert!(o.phase(l, &c) < 1e-4, "body {l} at {}", o.phase(l, &c));
        }
        // and all of them sound together there
        c.now = BAR_TICKS * 4 - 8;
        o.start();
        let ons = run(&mut o, &mut c, 4, 4);
        assert_eq!(ons.iter().filter(|x| x.0 == 2).count(), N, "{ons:?}");
    }

    #[test]
    fn the_palettes_are_the_designs_and_the_light_one_paints_its_ground() {
        assert_eq!(DARK.cols[0], 0xdf45f7);
        assert_eq!(LIGHT.bg, 0xf2ecf3);
        let (mut o, c) = (Planets::new(), cx());
        let mut a = Canvas::new(800, 432);
        a.fill(0);
        o.paint(&mut a, &c);
        o.dark = false;
        let mut b = Canvas::new(800, 432);
        b.fill(0);
        o.paint(&mut b, &c);
        assert_eq!(b.get(AX + 2, AY + FIELD.1 + 2), LIGHT.bg);
        assert_eq!(a.get(AX + 2, AY + FIELD.1 + 2), 0, "dark: Encore's own ground shows through");
        // the middle dot is the palette's ink
        let (ox, oy) = centre();
        assert_eq!(a.get(AX + ox as i32, AY + oy as i32), DARK.fg);
        assert_eq!(b.get(AX + ox as i32, AY + oy as i32), LIGHT.fg);
    }
}
