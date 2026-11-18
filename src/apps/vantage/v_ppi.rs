//! View 1, CLASSIC LIDAR: a plan position indicator. The middle is the device; the two sensors' beams are drawn as two
//! 27 degree cones; an arm sweeps round and, when it crosses a beam that has a hand in it, paints an arc of phosphor at
//! the measured range, which then fades over a second or so. Next to it the console: each hand's range as a number and
//! a bar, and a strip of both ranges over the last six seconds.
//!
//! What is real: the range of each hand, the notes it asks for, the time it takes. What is a drawing: the arm (it is a
//! scan-converter's sweep, each sensor reports one range with no bearing, so the arc spans the cone), and the angle
//! the two cones are fanned out to (the sensors really look the same way).

use super::depth::REACH_CM;
use super::live::*;
use super::ui::*;
use crate::apps::chisel::model::closeness;
use crate::zones::Layout;
use crate::apps::pedalboard::canvas::{mix, Canvas, Fnt};
use std::f32::consts::TAU;

/// The radar's middle and radius, in the plot's own pixels.
pub const CX: f32 = 232.0;
pub const CY: f32 = 166.0;
pub const R: f32 = 156.0;
const GREEN: [u32; 2] = [0x3CFF8E, 0xA8FF4C];
const GRID: u32 = 0x1FA85A;

fn range_px(v: f32) -> f32 {
    R * (0.06 + 0.94 * (1.0 - v.clamp(0.0, 1.0)))
}

/// Where a zone's return sits on the radar: the bearing is the sensor's beam plus the zone's own angle (the beams are fanned
/// out for legibility, the angles within a beam are real) and the range is the zone's distance in the playing window.
fn zone_polar(live: &Live, s: usize, k: usize) -> Option<(f32, f32, f32)> {
    let d = &live.depth;
    let l = Layout::new(d.frame.grid[s]);
    let c = &d.frame.cells[s][k];
    if !c.ok {
        return None;
    }
    let (i, _) = l.cell(k);
    let cl = closeness(c.d_cm, REACH_CM);
    Some((BEAM_AT[s] + l.angle_x(i).to_radians(), range_px(1.0 - cl), cl))
}

/// With zone grids the sweep reads real returns: every zone paints an arc of its own width at its own range when the arm
/// passes its bearing, and a faint mark stays where it was measured.
fn depth_returns(vs: &mut Visuals, live: &Live, a0: f32, a1: f32) {
    for s in 0..2 {
        if !live.depth.frame.have[s] {
            continue;
        }
        let l = Layout::new(live.depth.frame.grid[s]);
        let half = l.half_x().to_radians();
        for k in 0..l.zones() {
            let Some((a, r, cl)) = zone_polar(live, s, k) else { continue };
            let swept = wrap_pi(a - a0).rem_euclid(TAU) <= (a1 - a0).max(0.0) + 0.001;
            let bright = 0.5 + 0.5 * cl;
            soft_arc(&mut vs.phos, CX, CY, r, a - half * 0.8, a + half * 0.8, 3.0, GREEN[s], 0.16 * bright);
            if swept {
                soft_arc(&mut vs.phos, CX, CY, r, a - half * 0.9, a + half * 0.9, 7.0, GREEN[s], 0.12 * bright);
                soft_arc(&mut vs.phos, CX, CY, r, a - half * 0.9, a + half * 0.9, 3.0, mix(GREEN[s], 0xFFFFFF, 0.3), 0.7);
            }
        }
    }
}

pub fn update(vs: &mut Visuals, live: &Live, dt: f32) {
    fade(&mut vs.phos, 254);
    let a0 = vs.sweep;
    let a1 = a0 + SWEEP_REV_S * TAU * dt;
    vs.sweep = a1 % TAU;
    if live.depth.on() {
        depth_returns(vs, live, a0, a1);
        return;
    }
    for b in 0..2 {
        if !live.present[b] {
            continue;
        }
        let centre = BEAM_AT[b];
        let r = range_px(live.v[b]);
        let ra0 = wrap_pi(a0 - centre);
        let ra1 = ra0 + (a1 - a0);
        let (s, e) = (ra0.max(-BEAM_HALF), ra1.min(BEAM_HALF));
        if s < e {
            let bright = 0.55 + 0.45 * live.v[b];
            soft_arc(&mut vs.phos, CX, CY, r, centre + s, centre + e, 8.0, GREEN[b], 0.20 * bright);
            soft_arc(&mut vs.phos, CX, CY, r, centre + s, centre + e, 3.0, GREEN[b], 1.0 * bright);
            if s <= 0.0 && e >= 0.0 {
                // the arm crossing the middle of the beam: a bright return
                glow(&mut vs.phos, CX + r * centre.sin(), CY - r * centre.cos(), 22.0, mix(GREEN[b], 0xFFFFFF, 0.5), 0.9);
            }
        }
    }
}

fn polar(r: f32, a: f32) -> (f32, f32) {
    (CX + r * a.sin(), PY as f32 + CY - r * a.cos())
}

pub fn paint(vs: &mut Visuals, c: &mut Canvas, live: &Live, bars: &Bars) {
    let cy = PY as f32 + CY;
    // the grid: four range rings, spokes every 30 degrees, ticks every 5
    for k in 1..=4 {
        let r = R * k as f32 / 4.0;
        soft_ring(c, CX, cy, r, 1.1, GRID, if k == 4 { 0.55 } else { 0.30 });
    }
    for k in 0..12 {
        let a = k as f32 * TAU / 12.0;
        let (x, y) = polar(R, a);
        soft_line(c, CX, cy, x, y, 0.9, GRID, 0.16);
    }
    for k in 0..72 {
        let a = k as f32 * TAU / 72.0;
        let len = if k % 2 == 0 { 9.0 } else { 5.0 };
        let (x0, y0) = polar(R, a);
        let (x1, y1) = polar(R + len, a);
        soft_line(c, x0, y0, x1, y1, 0.8, GRID, 0.4);
    }
    for (k, name) in ["25", "50", "75", "100"].iter().enumerate() {
        let r = R * (k + 1) as f32 / 4.0;
        label(c, name, CX as i32 + 18, (cy - r) as i32 - 8, Fnt::M, mix(0x000000, 0x4FD98A, 0.8), 0);
    }
    // the two beams: their edges, and a faint light along their middle
    let beam_half = if live.depth.on() { Layout::new(live.depth.frame.grid[if live.depth.frame.have[0] { 0 } else { 1 }]).grid.fov_x_deg().to_radians() / 2.0 } else { BEAM_HALF };
    for b in 0..2 {
        for sgn in [-1.0f32, 1.0] {
            let a = BEAM_AT[b] + sgn * beam_half;
            let (x, y) = polar(R, a);
            soft_line(c, CX, cy, x, y, 1.0, GREEN[b], if live.present[b] { 0.34 } else { 0.14 });
        }
        let (x, y) = polar(R, BEAM_AT[b]);
        soft_line(c, CX, cy, x, y, 0.9, GREEN[b], if live.present[b] { 0.20 } else { 0.07 });
        let (lx, ly) = polar(R + 18.0, BEAM_AT[b]);
        label(c, if b == 0 { "L" } else { "R" }, lx as i32, ly as i32 - 8, Fnt::M, GREEN[b], 0);
    }
    // the arm and its tail
    for k in 0..34 {
        let a = vs.sweep - k as f32 * 0.016;
        let f = 1.0 - k as f32 / 34.0;
        let (x, y) = polar(R, a);
        soft_line(c, CX, cy, x, y, 2.0, 0x2AE07A, 0.17 * f * f);
    }
    let (ax, ay) = polar(R, vs.sweep);
    soft_line(c, CX, cy, ax, ay, 1.3, 0xBFFFD8, 0.75);
    glow(c, ax, ay, 12.0, 0x7CFFB4, 0.55);
    // the phosphor
    add_layer(c, &vs.phos, 0, PY);
    // the device in the middle
    glow(c, CX, cy, 22.0, 0x3CFF8E, 0.45);
    glow(c, CX, cy, 7.0, 0xFFFFFF, 0.6);
    // the contacts: where each hand is right now
    for b in 0..2 {
        if !live.present[b] {
            continue;
        }
        let r = range_px(live.v[b]);
        let (x, y) = polar(r, BEAM_AT[b]);
        glow(c, x, y, 26.0, GREEN[b], 0.35);
        soft_ring(c, x, y, 9.0, 2.0, 0xE8FFF2, 0.9);
        let tag = if bars.pitch_hand == b || live.mode == 1 { format!("{} {}", if b == 0 { "L" } else { "R" }, bars.note[b]) } else { format!("{} {}%", if b == 0 { "L" } else { "R" }, ((1.0 - live.v[b]) * 100.0).round() as i32) };
        let tx = if b == 0 { x as i32 - 22 } else { x as i32 + 22 };
        label(c, &tag, tx, y as i32 - 8, Fnt::M, 0xE8FFF2, if b == 0 { 1 } else { -1 });
    }
    paint_console(vs, c, live, bars);
}

fn paint_console(vs: &Visuals, c: &mut Canvas, live: &Live, bars: &Bars) {
    let x0 = 440;
    let cap = if live.depth.on() { "ZONE RETURNS" } else { "RETURNS" };
    label(c, cap, x0, PY + 4, Fnt::M, mix(0x000000, 0x4FD98A, 0.9), -1);
    for h in 0..2 {
        let (cx, cy, w, hh) = (x0 + h as i32 * 140, PY + 28, 130, 206);
        let g = GREEN[h];
        let on = live.present[h];
        c.rrect_a(cx, cy, w, hh, 14.0, g, if on { 0.10 } else { 0.04 });
        c.rrect_line(cx, cy, w, hh, 14.0, 1.0, mix(0x000000, g, if on { 0.6 } else { 0.25 }));
        let name = if h == 0 { "LEFT" } else { "RIGHT" };
        label(c, name, cx + 12, cy + 8, Fnt::M, if on { INK } else { DIM }, -1);
        let role = if live.mode == 1 { "VOICE" } else if bars.pitch_hand == h { "PITCH" } else { "CONTROL" };
        label(c, role, cx + 12, cy + 28, Fnt::M, mix(0x000000, g, 0.75), -1);
        let big = if on { format!("{}%", ((1.0 - live.v[h]) * 100.0).round() as i32) } else { "--".to_string() };
        label(c, &big, cx + 12, cy + 62, Fnt::L, if on { 0xE8FFF2 } else { DIM }, -1);
        let st = if on { "LOCK" } else if live.touch[h] { "TOUCH" } else { "NO RETURN" };
        if live.depth.on() && live.depth.pose[h].present {
            let p = &live.depth.pose[h];
            label(c, &format!("OPEN {:.0}%", p.open * 100.0), cx + 12, cy + 148, Fnt::M, mix(0x000000, g, 0.85), -1);
            label(c, &format!("TILT {:+.0}/{:+.0}", p.roll_deg, p.pitch_deg), cx + 12, cy + 168, Fnt::M, mix(0x000000, g, 0.85), -1);
        }
        label(c, st, cx + 12, cy + 94, Fnt::M, if on { g } else { DIM }, -1);
        let nm = if on && (bars.pitch_hand == h || live.mode == 1) { bars.note[h].clone() } else { String::new() };
        label(c, &nm, cx + 12, cy + 120, Fnt::L, 0xFFFFFF, -1);
        // the range bar: the touching end at the bottom, the far end at the top
        let (bx, by, bw, bh) = (cx + w - 30, cy + 40, 14, 150);
        c.rrect_a(bx, by, bw, bh, 7.0, 0x1A3A2A, 0.8);
        if on {
            // the bar is range: empty when the hand touches the sensor, full at the far end
            let y = by as f32 + bh as f32 * live.v[h];
            c.rrect_a(bx, y as i32, bw, (by + bh) - y as i32, 7.0, g, 0.35);
            glow(c, (bx + bw / 2) as f32, y, 14.0, g, 0.8);
            soft_ring(c, (bx + bw / 2) as f32, y, 7.0, 1.8, 0xFFFFFF, 0.9);
        }
        label(c, "FAR", bx + 7, by - 20, Fnt::M, mix(0x000000, g, 0.6), 0);
        label(c, "NEAR", bx + 7, by + bh + 4, Fnt::M, mix(0x000000, g, 0.6), 0);
    }
    // the range strip: the last six seconds of both ranges
    let (sx, sy, sw, sh) = (x0, PY + 262, 270, 56);
    label(c, "LAST 6 SECONDS", sx, PY + 242, Fnt::M, mix(0x000000, 0x4FD98A, 0.7), -1);
    c.rrect_a(sx, sy, sw, sh, 8.0, 0x39FF8A, 0.05);
    c.rrect_line(sx, sy, sw, sh, 8.0, 1.0, mix(0x000000, 0x39FF8A, 0.3));
    for h in 0..2 {
        let mut prev: Option<(f32, f32)> = None;
        for age in (0..HIST).rev().step_by(2) {
            let (v, _) = vs.hist[h].ago(age);
            if v < 0.0 {
                prev = None;
                continue;
            }
            let x = sx as f32 + 4.0 + (sw as f32 - 8.0) * (1.0 - age as f32 / HIST as f32);
            let y = sy as f32 + 4.0 + (sh as f32 - 8.0) * v.clamp(0.0, 1.0);
            if let Some((px, py)) = prev {
                soft_line(c, px, py, x, y, 1.1, GREEN[h], 0.8);
            }
            prev = Some((x, y));
        }
    }
    label(c, "FAR", sx + sw - 6, sy + 2, Fnt::M, mix(0x000000, 0x39FF8A, 0.5), 1);
    label(c, "NEAR", sx + sw - 6, sy + sh - 18, Fnt::M, mix(0x000000, 0x39FF8A, 0.5), 1);
}
