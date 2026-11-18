//! View 5, RINGS: the pitch wheel. The scale is laid out as a spiral staircase, one turn an octave, the root straight up;
//! every note of the scale is a small light, the root brighter. The notes you play light up with a ripple, each hand
//! leaves a comet of where its pitch has been, and round the outside a ring of bars is the real spectrum of the sound.

use super::live::*;
use super::model::*;
use super::ui::*;
use crate::apps::pedalboard::canvas::{mix, Canvas, Fnt};
use std::f32::consts::TAU;

const CX: f32 = 360.0;
const R_IN: f32 = 34.0;
const R_SPAN: f32 = 84.0;
const R_BARS: f32 = 128.0;

fn cy() -> f32 {
    PY as f32 + PH as f32 / 2.0
}

/// The spiral's place for a (possibly fractional) note.
pub fn spot(live: &Live, note: f32) -> (f32, f32, f32) {
    let span = (12 * live.range.clamp(1, 5)) as f32;
    let r = R_IN + R_SPAN * ((note - live.low as f32) / span).clamp(-0.05, 1.08);
    let a = (note - live.root as f32) / 12.0 * TAU;
    (CX + r * a.sin(), cy() - r * a.cos(), r)
}

pub fn update(vs: &mut Visuals, live: &Live, dt: f32) {
    for r in vs.ripples.iter_mut() {
        r.age += dt;
    }
    vs.ripples.retain(|r| r.age < 1.4);
    for i in 0..live.notes.len() {
        let n = live.notes[i];
        if n >= 0 && n != vs.last_notes[i] && vs.ripples.len() < MAX_RIPPLES {
            vs.ripples.push(Ripple { note: n as f32, age: 0.0, hue: hue_of(n as f32) });
        }
    }
}

pub fn paint(vs: &mut Visuals, c: &mut Canvas, live: &Live, bars: &Bars) {
    let cy = cy();
    // the spectrum ring: 72 bars, the low bands at the top and the high ones at the bottom, mirrored left and right
    let spin = vs.t * 0.05;
    for k in 0..72 {
        let a = k as f32 / 72.0 * TAU;
        let u = (wrap_pi(a) / std::f32::consts::PI).abs();
        let f = u * 7.0;
        let i = (f as usize).min(6);
        let tt = f - i as f32;
        let e = (live.bands[i] * (1.0 - tt) + live.bands[i + 1] * tt).min(0.5);
        let len = 5.0 + 60.0 * e;
        let col = hsv(0.55 + 0.35 * u, 0.55, 1.0);
        let aa = a + spin * 0.0;
        let (x0, y0) = (CX + R_BARS * aa.sin(), cy - R_BARS * aa.cos());
        let (x1, y1) = (CX + (R_BARS + len) * aa.sin(), cy - (R_BARS + len) * aa.cos());
        soft_line(c, x0, y0, x1, y1, 2.0, col, 0.55);
        glow(c, x1, y1, 5.0, col, 0.2 + 0.6 * e);
    }
    soft_ring(c, CX, cy, R_BARS - 3.0, 1.0, 0x3A4A7A, 0.4);
    // the spiral guide and its notes
    let low = live.low;
    let span = 12 * live.range.clamp(1, 5);
    let mask = ScaleMask::new(live.scale, live.root);
    let mut prev: Option<(f32, f32)> = None;
    for n in (low * 4)..=((low + span) * 4) {
        let note = n as f32 / 4.0;
        let (x, y, _) = spot(live, note);
        if let Some((px, py)) = prev {
            soft_line(c, px, py, x, y, 0.8, 0x6A5CC8, 0.22);
        }
        prev = Some((x, y));
    }
    for n in low..=(low + span) {
        let in_scale = live.scale <= 0 || mask.has(n);
        let is_root = (n - live.root).rem_euclid(12) == 0;
        let (x, y, _) = spot(live, n as f32);
        let hue = hue_of(n as f32);
        if in_scale {
            let col = hsv(hue, 0.55, 1.0);
            glow(c, x, y, if is_root { 15.0 } else { 9.0 }, col, if is_root { 0.75 } else { 0.5 });
            if is_root {
                glow(c, x, y, 5.0, 0xFFFFFF, 0.8);
            }
        } else {
            glow(c, x, y, 3.5, 0x4A4A6A, 0.45);
        }
    }
    for n in (low..=(low + span)).filter(|n| (n - live.root).rem_euclid(12) == 0) {
        let (x, y, _) = spot(live, n as f32);
        label(c, &note_name(n), x as i32, y as i32 + 8, Fnt::M, mix(0x000000, 0xFF7FC6, 0.9), 0);
    }
    // the comets: where each hand's pitch has been in the last second and a half
    for h in 0..2 {
        let mut prev: Option<(f32, f32)> = None;
        for age in (0..90).step_by(2) {
            let (v, semis) = vs.hist[h].ago(age);
            if v < 0.0 {
                prev = None;
                continue;
            }
            let (x, y, _) = spot(live, semis);
            if let Some((px, py)) = prev {
                soft_line(c, px, py, x, y, 2.4 * (1.0 - age as f32 / 90.0) + 0.4, hsv(hue_of(semis), 0.65, 1.0), 0.65 * (1.0 - age as f32 / 90.0));
            }
            prev = Some((x, y));
        }
    }
    // the ripples of notes struck
    for r in &vs.ripples {
        let (x, y, _) = spot(live, r.note);
        let k = r.age / 1.4;
        let fade_a = (1.0 - k) * (1.0 - k);
        soft_ring(c, x, y, 8.0 + 70.0 * k.sqrt(), 3.0, hsv(r.hue, 0.6, 1.0), 0.7 * fade_a);
    }
    // what sounds now
    for i in 0..live.notes.len() {
        let n = live.notes[i];
        if n < 0 {
            continue;
        }
        let (x, y, _) = spot(live, n as f32);
        let col = hsv(hue_of(n as f32), 0.5, 1.0);
        glow(c, x, y, 30.0 + 40.0 * live.amps[i].min(1.0), col, 0.55);
        glow(c, x, y, 9.0, 0xFFFFFF, 0.95);
    }
    // each hand's own pitch, continuous, before it is snapped
    for h in 0..2 {
        if !live.present[h] {
            continue;
        }
        let (x, y, _) = spot(live, live.semis[h]);
        soft_ring(c, x, y, 11.0, 1.8, 0xFFFFFF, 0.85);
        let (lx, ly) = if h == 0 { (x - 18.0, y - 8.0) } else { (x + 18.0, y - 8.0) };
        label(c, if h == 0 { "L" } else { "R" }, lx as i32, ly as i32, Fnt::M, 0xFFFFFF, 0);
    }
    // the middle: what it is tuned to
    glow(c, CX, cy, 26.0 + 30.0 * live.level.min(1.0), 0xB58CFF, 0.2);
    label(c, bars.root, CX as i32, cy as i32 - 12, Fnt::L, INK, 0);
    label(c, &format!("{}  {}", bars.scale, bars.voice), 20, PY + 8, Fnt::M, DIM, -1);
    label(c, "ONE TURN = ONE OCTAVE", 700, PY + 8, Fnt::M, mix(0x000000, 0xFF7FC6, 0.55), 1);
}
