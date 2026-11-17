//! Anemone's picture: the orbit seen from above on black, painted into an RGBA canvas (720 x 432 for the Rove, 320 x 240
//! for the SNAP). Everything that glows is a soft falloff added to the dark (`(1 - (d / r)^2)^2`, zero slope at the edge),
//! so no dot, ring or line has a hard edge and nothing is a gradient fill: the notes are lights on their rings, the
//! trigger dots on the boundary flare softly when a note fires, and a rung bell sends one slow ring out from the middle.
//!
//! No text is under 14 px (the 8 x 16 font); every touch target is at least 48 px each way.

use crate::app::BloomVisual;
use crate::apps::pedalboard::canvas::{mix, Canvas, Fnt};
use crate::apps::tidepool::ui::{glow, soft_line, soft_ring};

pub const W: i32 = 720;
pub const H: i32 = 432;
pub const SNAP_W: i32 = 320;
pub const SNAP_H: i32 = 240;

/// The Rove's orbit picture: x, y and side; the orbit is drawn inside it.
pub const ORBIT: (i32, i32, i32) = (30, 4, 264);
/// The SNAP's.
pub const SNAP_ORBIT: (i32, i32, i32) = (4, 2, 200);
/// The eight shape tiles (4 across, 2 down): first x, first y, width, height.
pub const TILE: (i32, i32, i32, i32) = (12, 270, 75, 48);
/// The two buttons under them: RUN and STOP ALL (y, height, each width, gap).
pub const UTIL: (i32, i32, i32, i32) = (366, 48, 147, 6);
/// The paged rows: x, first y, width, height (48 each way).
pub const ROW_X: i32 = 330;
pub const ROW_W: i32 = 378;
pub const ROW_H: i32 = 48;
pub const ROW_Y: i32 = 6;

pub const BG: u32 = 0x000000;
pub const INK: u32 = 0xF6ECF0;
pub const DIM: u32 = 0xA8949E;
pub const ROSE: u32 = 0xFF8FB0;
pub const GOLD: u32 = 0xFFC46B;
pub const TEAL: u32 = 0x7FE8D0;
const FAINT: u32 = 0x7A5666;
const PANEL: u32 = 0x2E2229;

pub struct RowText {
    pub label: String,
    pub value: String,
    /// Where the value sits on its range, 0 to 1; none for a choice that has no range (and for actions).
    pub frac: Option<f32>,
}

/// The things the screen needs from the app each frame.
pub struct Scene<'a> {
    pub vis: &'a BloomVisual,
    pub flash_outer: &'a [f32],
    pub flash_dot: &'a [f32],
    /// Seconds since the bell was rung (large when it has not been).
    pub bell_age: f32,
    pub rows: &'a [RowText],
    pub focus: usize,
    pub page: usize,
    pub page_name: &'a str,
    pub running: [bool; 8],
    pub hint: &'a str,
    pub dials: &'a str,
    pub shift: bool,
    pub keys: [[&'a str; 4]; 2],
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum HitId {
    Orbit,
    Tile(usize),
    Run,
    StopAll,
    Row(usize),
}

#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub id: HitId,
}
impl Hit {
    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px < self.x + self.w && py >= self.y && py < self.y + self.h
    }
}

/// The touch targets of the Rove screen. Buttons and rows come before the orbit so the orbit's square never covers one.
pub fn hits() -> Vec<Hit> {
    let mut v = Vec::new();
    for i in 0..8 {
        v.push(Hit { x: ROW_X as f32, y: (ROW_Y + i as i32 * ROW_H) as f32, w: ROW_W as f32, h: ROW_H as f32, id: HitId::Row(i) });
    }
    for i in 0..8 {
        v.push(Hit { x: (TILE.0 + (i as i32 % 4) * TILE.2) as f32, y: (TILE.1 + (i as i32 / 4) * TILE.3) as f32, w: TILE.2 as f32, h: TILE.3 as f32, id: HitId::Tile(i) });
    }
    v.push(Hit { x: TILE.0 as f32, y: UTIL.0 as f32, w: UTIL.2 as f32, h: UTIL.1 as f32, id: HitId::Run });
    v.push(Hit { x: (TILE.0 + UTIL.2 + UTIL.3) as f32, y: UTIL.0 as f32, w: UTIL.2 as f32, h: UTIL.1 as f32, id: HitId::StopAll });
    v.push(Hit { x: ORBIT.0 as f32, y: ORBIT.1 as f32, w: ORBIT.2 as f32, h: ORBIT.2 as f32, id: HitId::Orbit });
    v
}

// ------------------------------------------------------------------------------------------------ the orbit

fn paint_orbit(c: &mut Canvas, orbit: (i32, i32, i32), sc: &Scene, snap: bool) {
    let side = orbit.2 as f32;
    let (cx, cy) = (orbit.0 as f32 + side / 2.0, orbit.1 as f32 + side / 2.0);
    let r = side * 0.45;
    let v = sc.vis;
    let live = if v.running { 1.0 } else { 0.5 };
    // the boundary: a faint ring on a faint halo
    glow(c, cx, cy, r * 1.12, 0x2A1620, 0.55 * live);
    soft_ring(c, cx, cy, r, if snap { 1.4 } else { 1.8 }, FAINT, 0.6 * live);
    // the bell: one slow ring out from the middle, fading as it goes
    if sc.bell_age < 9.0 {
        let t = sc.bell_age / 9.0;
        soft_ring(c, cx, cy, 6.0 + t * r * 1.05, 4.0 + t * 10.0, TEAL, 0.30 * (1.0 - t) * (1.0 - t));
        glow(c, cx, cy, 30.0 + 40.0 * (1.0 - t), TEAL, 0.18 * (1.0 - t));
    }
    // the spiral through the notes
    for d in 1..v.inner.len() {
        let (a, b) = (v.inner[d - 1], v.inner[d]);
        soft_line(c, cx + a.0 * r, cy + a.1 * r, cx + b.0 * r, cy + b.1 * r, if snap { 1.2 } else { 1.6 }, 0xB56A84, 0.20 * live);
    }
    // the trigger dots on the boundary
    for (o, &(x, y, active, _lit)) in v.outer.iter().enumerate() {
        let (px, py) = (cx + x * r, cy + y * r);
        let flash = sc.flash_outer.get(o).copied().unwrap_or(0.0).clamp(0.0, 1.0);
        if active {
            soft_line(c, cx, cy, px, py, 1.4, ROSE, 0.08 * live + 0.40 * flash);
            glow(c, px, py, if snap { 11.0 } else { 17.0 }, ROSE, 0.30 * live);
            glow(c, px, py, if snap { 4.5 } else { 7.0 }, 0xFFE3EC, 0.90 * live);
            if flash > 0.0 {
                glow(c, px, py, (if snap { 26.0 } else { 40.0 }) * (0.7 + 0.3 * flash), GOLD, 0.60 * flash);
                soft_ring(c, px, py, 8.0 + (1.0 - flash) * if snap { 18.0 } else { 30.0 }, 2.5, GOLD, 0.45 * flash);
            }
        } else {
            soft_ring(c, px, py, if snap { 3.5 } else { 5.0 }, 1.2, FAINT, 0.55 * live);
        }
    }
    // the notes, each on its own ring, flat colour by height (rose low, gold high)
    let dense = v.inner.len() > 16;
    for (d, &(x, y, _lit, frac)) in v.inner.iter().enumerate() {
        let (px, py) = (cx + x * r, cy + y * r);
        let col = mix(ROSE, GOLD, frac.clamp(0.0, 1.0));
        let base = if snap { 3.0 } else if dense { 3.5 } else { 5.0 };
        let flash = sc.flash_dot.get(d).copied().unwrap_or(0.0).clamp(0.0, 1.0);
        glow(c, px, py, base * 3.2, col, 0.32 * live);
        glow(c, px, py, base * 1.5, col, 0.95 * live);
        if flash > 0.0 {
            glow(c, px, py, base * 7.0, 0xFFF1D0, 0.65 * flash);
        }
    }
    if !snap {
        let name: String = v.pattern_name.to_uppercase().chars().take(30).collect();
        c.text(&name, orbit.0 + orbit.2 / 2, orbit.1 + 2, Fnt::M, 1, mix(DIM, INK, 0.5), 0);
        let line = if v.running { format!("{} TRIGGERS  {} NOTES", v.outer.len(), v.inner.len()) } else { "STOPPED: TAP TO START".to_string() };
        c.text(&line, orbit.0 + orbit.2 / 2, orbit.1 + orbit.2 - 18, Fnt::M, 1, if v.running { DIM } else { GOLD }, 0);
    }
}

// ------------------------------------------------------------------------------------------------ the Rove screen

fn paint_buttons(c: &mut Canvas, sc: &Scene) {
    for i in 0..8 {
        let (x, y) = (TILE.0 + (i as i32 % 4) * TILE.2, TILE.1 + (i as i32 / 4) * TILE.3);
        let on = i == sc.vis.shape_index;
        c.rrect_a(x + 3, y + 3, TILE.2 - 6, TILE.3 - 6, 12.0, if on { ROSE } else { PANEL }, if on { 0.22 } else { 0.55 });
        if on {
            glow(c, (x + TILE.2 / 2) as f32, (y + TILE.3 / 2) as f32, 46.0, ROSE, 0.22);
        }
        c.text(&format!("{}", i + 1), x + 24, y + 12, Fnt::L, 1, if on { INK } else { DIM }, 0);
        let (lx, ly) = ((x + TILE.2 - 20) as f32, (y + TILE.3 / 2) as f32);
        if sc.running[i] {
            glow(c, lx, ly, 13.0, TEAL, 0.55);
            glow(c, lx, ly, 5.0, 0xD8FFF4, 0.95);
        } else {
            soft_ring(c, lx, ly, 4.5, 1.2, FAINT, 0.7);
        }
    }
    let run = sc.running[sc.vis.shape_index.min(7)];
    for (k, (label, x)) in [(if run { "STOP" } else { "RUN" }, TILE.0), ("STOP ALL", TILE.0 + UTIL.2 + UTIL.3)].into_iter().enumerate() {
        c.rrect_a(x + 3, UTIL.0 + 3, UTIL.2 - 6, UTIL.1 - 6, 12.0, PANEL, 0.55);
        if k == 0 && !run {
            glow(c, (x + UTIL.2 / 2) as f32, (UTIL.0 + UTIL.1 / 2) as f32, 52.0, TEAL, 0.16);
        }
        c.text(label, x + UTIL.2 / 2, UTIL.0 + 16, Fnt::M, 1, INK, 0);
    }
}

fn paint_rows(c: &mut Canvas, sc: &Scene) {
    for (i, row) in sc.rows.iter().enumerate() {
        let y = ROW_Y + i as i32 * ROW_H;
        let on = i == sc.focus;
        if on {
            c.rrect_a(ROW_X, y + 3, ROW_W, ROW_H - 6, 14.0, ROSE, 0.14);
            glow(c, (ROW_X + 12) as f32, (y + ROW_H / 2) as f32, 26.0, ROSE, 0.35);
        }
        c.text(&row.label, ROW_X + 22, y + 8, Fnt::M, 1, if on { INK } else { DIM }, -1);
        c.text(&row.value, ROW_X + ROW_W - 22, y + 8, Fnt::M, 1, if on { INK } else { mix(DIM, INK, 0.5) }, 1);
        if let Some(f) = row.frac {
            let (bx, bw) = (ROW_X + 22, ROW_W - 44);
            c.rrect_a(bx, y + ROW_H - 14, bw, 4, 2.0, 0x4A3540, 0.6);
            let w = (bw as f32 * f.clamp(0.0, 1.0)) as i32;
            if w > 3 {
                c.rrect_a(bx, y + ROW_H - 14, w, 4, 2.0, if on { ROSE } else { 0x9A5E74 }, 0.9);
                glow(c, (bx + w) as f32, (y + ROW_H - 12) as f32, 9.0, ROSE, if on { 0.4 } else { 0.15 });
            }
        }
        if on {
            c.text("<", ROW_X + 4, y + 8, Fnt::M, 1, INK, -1);
            c.text(">", ROW_X + ROW_W - 12, y + 8, Fnt::M, 1, INK, -1);
        }
    }
}

/// The whole Rove screen. The touch targets are `hits()`.
pub fn paint_rove(c: &mut Canvas, sc: &Scene) {
    c.fill(BG);
    paint_orbit(c, ORBIT, sc, false);
    paint_buttons(c, sc);
    paint_rows(c, sc);
    c.text(&sc.dials.chars().take(47).collect::<String>(), ROW_X + ROW_W / 2, 396, Fnt::M, 1, DIM, 0);
    c.text(&sc.hint.chars().take(47).collect::<String>(), ROW_X + ROW_W / 2, 414, Fnt::M, 1, mix(DIM, INK, 0.6), 0);
}

// ------------------------------------------------------------------------------------------------ the SNAP screen

pub fn paint_snap(c: &mut Canvas, sc: &Scene) {
    use crate::snap_input::{fit, fkey_cell, FKEY_CHARS};
    c.fill(BG);
    paint_orbit(c, SNAP_ORBIT, sc, true);
    // the eight shapes under the orbit: a number each, lit when running, ringed when focused
    for i in 0..8 {
        let x = 4 + i as i32 * 25;
        let on = i == sc.vis.shape_index;
        if sc.running[i] {
            glow(c, (x + 12) as f32, 212.0, 15.0, TEAL, 0.40);
        }
        if on {
            soft_ring(c, (x + 12) as f32, 204.0 + 8.0, 12.0, 1.4, ROSE, 0.9);
        }
        c.text(&format!("{}", i + 1), x + 12, 196, Fnt::M, 1, if on { INK } else { DIM }, 0);
    }
    let x = 210;
    let run = sc.running[sc.vis.shape_index.min(7)];
    c.text(&format!("SHAPE {}", sc.vis.shape_index + 1), x, 2, Fnt::M, 1, INK, -1);
    c.text(if run { "RUNNING" } else { "STOPPED" }, x, 20, Fnt::M, 1, if run { TEAL } else { GOLD }, -1);
    c.text(&fit(sc.page_name, 13), x, 44, Fnt::M, 1, ROSE, -1);
    if let Some(r) = sc.rows.get(sc.focus) {
        c.text(&fit(&r.label, 13), x, 64, Fnt::M, 1, DIM, -1);
        c.text(&fit(&r.value, 13), x, 82, Fnt::M, 1, INK, -1);
        if let Some(f) = r.frac {
            let w = (100.0 * f.clamp(0.0, 1.0)) as i32;
            c.rrect_a(x, 104, 100, 4, 2.0, 0x4A3540, 0.7);
            if w > 3 {
                c.rrect_a(x, 104, w, 4, 2.0, ROSE, 0.9);
            }
        }
    }
    c.text(&fit(&sc.vis.pattern_name.to_uppercase(), 13), x, 120, Fnt::M, 1, DIM, -1);
    c.text(&format!("{} TRIG", sc.vis.outer.len()), x, 140, Fnt::M, 1, DIM, -1);
    c.text(&format!("{} NOTES", sc.vis.inner.len()), x, 158, Fnt::M, 1, DIM, -1);
    // the four soft keys, and their second names with SHIFT held
    let names = if sc.shift { sc.keys[1] } else { sc.keys[0] };
    for (i, name) in names.iter().enumerate() {
        let (x, y, w, h) = fkey_cell(i);
        c.rrect_a(x as i32, y as i32, w as i32, h as i32, 6.0, if sc.shift { ROSE } else { PANEL }, if sc.shift { 0.4 } else { 0.7 });
        c.text(&fit(name, FKEY_CHARS), (x + w / 2.0) as i32, y as i32 + 2, Fnt::M, 1, INK, 0);
    }
}
