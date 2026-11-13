//! Each camera app's own face: palette, frame, bar language and the overlay drawn over the real camera frame.
//! Face = cool glass HUD over a landmark mesh, Gesture = hand skeleton with glowing fingertip trails, Crowd = a big
//! headcount plate with a pip gauge, Color/Motion = spectrum chips and a motion heat map. Everything here runs on
//! the UI thread and is driven by the latest `Analysis`; nothing touches the audio thread.

use super::analysis::Analysis;
use super::camapp::Painter;
use crate::apps::kids_kit::{self as kit, Size2};
use crate::display::FrameBuffer;
use embedded_graphics::pixelcolor::Rgb565;
use std::cell::RefCell;
use std::collections::VecDeque;

#[derive(Clone, Copy)]
pub struct Look {
    pub bg: Rgb565,
    pub panel: Rgb565,
    pub dim: Rgb565,
    /// 0 solid, 1 thin glass with ticks, 2 pips, 3 spectrum, 4 chunky gauge.
    pub bar: u8,
    /// 0 plain, 1 corner brackets, 2 double border, 3 spectrum underline.
    pub frame: u8,
    /// Corner radius of the rows and buttons.
    pub radius: u32,
    /// Title colour.
    pub title: Rgb565,
}

pub fn look(id: &str) -> Look {
    let c = |r, g, b| kit::rgb(r, g, b);
    match id {
        "face" => Look { bg: c(5, 11, 20), panel: c(14, 28, 44), dim: c(128, 160, 190), bar: 1, frame: 1, radius: 3, title: c(150, 235, 255) },
        "gesture" => Look { bg: c(4, 12, 9), panel: c(14, 32, 24), dim: c(130, 175, 150), bar: 2, frame: 1, radius: 8, title: c(170, 255, 190) },
        "crowd" => Look { bg: c(14, 10, 6), panel: c(40, 30, 18), dim: c(180, 160, 128), bar: 4, frame: 2, radius: 5, title: c(255, 205, 100) },
        "color_motion" => Look { bg: c(10, 8, 14), panel: c(30, 26, 40), dim: c(165, 155, 185), bar: 3, frame: 3, radius: 10, title: c(255, 160, 215) },
        _ => Look { bg: c(12, 13, 16), panel: c(30, 32, 40), dim: c(140, 146, 160), bar: 0, frame: 0, radius: 5, title: kit::WHITE },
    }
}

fn hsv(h: f32, s: f32, v: f32) -> Rgb565 {
    let h = h.rem_euclid(1.0) * 6.0;
    let (i, f) = (h.floor() as i32, h - h.floor());
    let (p, q, t) = (v * (1.0 - s), v * (1.0 - s * f), v * (1.0 - s * (1.0 - f)));
    let (r, g, b) = match i % 6 {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    kit::rgb((r * 255.0) as u8, (g * 255.0) as u8, (b * 255.0) as u8)
}

/// The frame around the preview rectangle.
pub fn frame(fb: &mut FrameBuffer, l: &Look, x: i32, y: i32, w: i32, h: i32, accent: Rgb565) {
    match l.frame {
        1 => corners(fb, x, y, w - 1, h - 1, accent),
        2 => {
            kit::outline(fb, x - 2, y - 2, w + 4, h + 4, 0, 1, accent);
            kit::outline(fb, x - 5, y - 5, w + 10, h + 10, 0, 1, kit::blend(accent, l.bg, 0.6));
        }
        3 => {
            let n = 16;
            for i in 0..n {
                kit::rect(fb, x + i * w / n, y + h + 1, w / n - 1, 3, hsv(i as f32 / n as f32, 0.7, 0.95));
            }
        }
        _ => {}
    }
}

/// A live 0..1 bar in the app's own language, from `x` to `x + w`.
pub fn cv_bar(fb: &mut FrameBuffer, l: &Look, x: i32, y: i32, w: i32, frac: f32, accent: Rgb565) {
    let f = frac.clamp(0.0, 1.0);
    let well = kit::blend(l.bg, l.panel, 0.4);
    match l.bar {
        1 => {
            kit::rect(fb, x, y + 2, w, 4, well);
            kit::rect(fb, x, y + 2, (f * w as f32) as i32, 4, accent);
            for i in 0..=10 {
                kit::rect(fb, x + i * (w - 1) / 10, y, 1, 8, kit::blend(l.panel, l.dim, 0.5));
            }
            kit::rect(fb, x + (f * (w - 2) as f32) as i32, y - 1, 2, 10, kit::WHITE);
        }
        2 => {
            let n = 20;
            let lit = (f * n as f32).round() as i32;
            for i in 0..n {
                kit::round_rect(fb, x + i * w / n, y, (w / n - 2).max(2), 8, 2, if i < lit { kit::blend(accent, kit::WHITE, if i == lit - 1 { 0.5 } else { 0.0 }) } else { well });
            }
        }
        3 => {
            kit::rect(fb, x, y, w, 8, well);
            let cols = (f * w as f32) as i32;
            for i in 0..cols {
                kit::rect(fb, x + i, y, 1, 8, hsv(i as f32 / w as f32, 0.75, 1.0));
            }
        }
        4 => {
            kit::rect(fb, x, y - 1, w, 10, well);
            kit::rect(fb, x, y - 1, (f * w as f32) as i32, 10, accent);
            for i in 1..8 {
                kit::rect(fb, x + i * w / 8, y - 1, 1, 10, l.bg);
            }
        }
        _ => {
            kit::rect(fb, x, y, w, 8, well);
            kit::rect(fb, x, y, (f * w as f32) as i32, 8, accent);
        }
    }
}

fn plate(p: &mut Painter, x: i32, y: i32, w: i32, h: i32, edge: Rgb565) {
    kit::round_rect(p.fb, x, y, w, h, 4, kit::rgb(4, 8, 14));
    kit::outline(p.fb, x, y, w, h, 4, 1, edge);
}

/// Face: a landmark mesh (neighbouring landmarks joined) in cool glass, corner brackets on the face box and a
/// yaw / pitch / roll HUD.
pub fn face(a: &Analysis, p: &mut Painter) {
    let c = p.color;
    let mesh_c = kit::blend(c, kit::rgb(5, 11, 20), 0.55);
    for b in &a.faces_seen {
        let (x0, y0) = p.px(b[0], b[1]);
        let (x1, y1) = p.px(b[2], b[3]);
        corners(p.fb, x0, y0, x1 - x0, y1 - y0, c);
    }
    let Some(f) = &a.face else { return };
    let m = &f.mesh;
    if m.len() < 8 {
        return;
    }
    let (mut x0, mut y0, mut x1, mut y1) = (1.0f32, 1.0f32, 0.0f32, 0.0f32);
    for q in m {
        x0 = x0.min(q[0]);
        y0 = y0.min(q[1]);
        x1 = x1.max(q[0]);
        y1 = y1.max(q[1]);
    }
    let thr = (0.07 * (x1 - x0).max(0.05)).powi(2);
    let mut drawn = 0;
    'outer: for i in 0..m.len() {
        for j in (i + 1)..m.len() {
            let (dx, dy) = (m[i][0] - m[j][0], m[i][1] - m[j][1]);
            if dx * dx + dy * dy < thr {
                p.line((m[i][0], m[i][1]), (m[j][0], m[j][1]), mesh_c);
                drawn += 1;
                if drawn > 1600 {
                    break 'outer;
                }
            }
        }
    }
    for (i, q) in m.iter().enumerate() {
        if i % 6 == 0 {
            p.dot(q[0], q[1], 1, c);
        }
    }
    let (bx0, by0) = p.px(x0, y0);
    let (bx1, by1) = p.px(x1, y1);
    corners(p.fb, bx0 - 4, by0 - 4, bx1 - bx0 + 8, by1 - by0 + 8, kit::WHITE);
    // HUD.
    let (hx, hy) = (p.x + 6, p.y + p.h - 46);
    plate(p, hx, hy, 104, 40, mesh_c);
    let mt = &f.metrics;
    for (i, (name, v, span)) in [("YAW", mt.yaw.to_degrees(), 45.0f32), ("PIT", mt.pitch.to_degrees(), 35.0), ("ROL", mt.roll.to_degrees(), 35.0)].into_iter().enumerate() {
        let ry = hy + 5 + i as i32 * 11;
        kit::text(p.fb, name, hx + 5, ry - 1, Size2::Small, kit::rgb(150, 190, 220), -1);
        let (gx, gw) = (hx + 34, 64);
        kit::rect(p.fb, gx, ry + 3, gw, 1, mesh_c);
        kit::rect(p.fb, gx + gw / 2, ry, 1, 7, kit::rgb(150, 190, 220));
        let n = (v / span).clamp(-1.0, 1.0);
        kit::rect(p.fb, gx + gw / 2 + (n * gw as f32 / 2.0) as i32 - 1, ry, 3, 7, c);
    }
}

fn corners(fb: &mut FrameBuffer, x: i32, y: i32, w: i32, h: i32, c: Rgb565) {
    let n = (w.min(h) / 4).clamp(4, 14);
    for (cx, cy, sx, sy) in [(x, y, 1, 1), (x + w, y, -1, 1), (x, y + h, 1, -1), (x + w, y + h, -1, -1)] {
        kit::rect(fb, cx.min(cx + sx * n), cy.min(cy + 1), n, 2, c);
        kit::rect(fb, cx.min(cx + 1), cy.min(cy + sy * n), 2, n, c);
    }
}

thread_local! {
    static TRAIL: RefCell<[VecDeque<(f32, f32)>; 2]> = RefCell::new([VecDeque::new(), VecDeque::new()]);
}

/// Gesture: a glowing hand skeleton, joined fingertips and a fading trail behind each index finger.
pub fn gesture(a: &Analysis, p: &mut Painter, skeleton: &[(usize, usize)]) {
    let bg = kit::rgb(4, 12, 9);
    let mut seen = [false; 2];
    for h in &a.hands {
        let slot = h.slot.min(1);
        seen[slot] = true;
        let col = if slot == 0 { kit::rgb(120, 255, 170) } else { kit::rgb(255, 205, 100) };
        let glow = kit::blend(col, bg, 0.72);
        for &(i, j) in skeleton {
            let (x0, y0) = p.px(h.pts[i][0], h.pts[i][1]);
            let (x1, y1) = p.px(h.pts[j][0], h.pts[j][1]);
            kit::line(p.fb, x0, y0, x1, y1, 4, glow);
        }
        for &(i, j) in skeleton {
            let (x0, y0) = p.px(h.pts[i][0], h.pts[i][1]);
            let (x1, y1) = p.px(h.pts[j][0], h.pts[j][1]);
            kit::line(p.fb, x0, y0, x1, y1, 1, col);
        }
        for (i, pt) in h.pts.iter().enumerate() {
            let tip = [4, 8, 12, 16, 20].contains(&i);
            p.dot(pt[0], pt[1], if tip { 4 } else { 2 }, if tip { glow } else { bg });
            p.dot(pt[0], pt[1], if tip { 2 } else { 1 }, if i == 4 || i == 8 { kit::WHITE } else { col });
        }
        TRAIL.with(|t| {
            let mut t = t.borrow_mut();
            t[slot].push_back((h.pts[8][0], h.pts[8][1]));
            while t[slot].len() > 22 {
                t[slot].pop_front();
            }
        });
        let (lx, ly) = p.px(h.center[0] - 0.08, h.center[1] + 0.12);
        let label = format!("{} {}", if slot == 0 { "L" } else { "R" }, h.feat.gesture.name());
        let tw = kit::text_width(&label, Size2::Small) + 8;
        let (lx, ly) = (lx.clamp(p.x, p.x + p.w - tw), ly.clamp(p.y, p.y + p.h - 16));
        plate(p, lx, ly, tw, 15, col);
        kit::text(p.fb, &label, lx + 4, ly + 2, Size2::Small, col, -1);
    }
    TRAIL.with(|t| {
        let mut t = t.borrow_mut();
        for slot in 0..2 {
            if !seen[slot] {
                t[slot].pop_front();
            }
            let col = if slot == 0 { kit::rgb(120, 255, 170) } else { kit::rgb(255, 205, 100) };
            let n = t[slot].len();
            for (k, (x, y)) in t[slot].iter().enumerate() {
                let age = (k + 1) as f32 / n.max(1) as f32;
                p.dot(*x, *y, 1 + (age * 3.0) as i32, kit::blend(bg, col, age * 0.85));
            }
        }
    });
    for (slot, s) in &a.swipes {
        let txt = format!("{} swipe {s:?}", if *slot == 0 { "L" } else { "R" });
        let tw = kit::text_width(&txt, Size2::Small) + 8;
        plate(p, p.x + p.w / 2 - tw / 2, p.y + 6, tw, 15, p.color);
        kit::text(p.fb, &txt, p.x + p.w / 2, p.y + 8, Size2::Small, p.color, 0);
    }
}

/// Crowd: head boxes in amber, a big headcount plate and a 20-pip gauge.
pub fn crowd(a: &Analysis, p: &mut Painter) {
    let amber = p.color;
    let count = a.crowd.as_ref().map(|c| c.count).unwrap_or(0);
    if let Some(cr) = &a.crowd {
        for b in &cr.heads {
            let (x0, y0) = p.px(b[0], b[1]);
            let (x1, y1) = p.px(b[2], b[3]);
            corners(p.fb, x0, y0, x1 - x0, y1 - y0, amber);
        }
        for b in &cr.face_boxes {
            p.rect(*b, kit::rgb(255, 255, 255));
        }
    }
    let (x, y) = (p.x + 6, p.y + 6);
    plate(p, x, y, 92, 58, amber);
    kit::text(p.fb, &count.to_string(), x + 46, y + 4, Size2::Huge, kit::WHITE, 0);
    kit::text(p.fb, if count == 1 { "PERSON" } else { "PEOPLE" }, x + 46, y + 42, Size2::Small, amber, 0);
    let gx = p.x + 6;
    let gy = p.y + p.h - 14;
    let pw = (p.w - 12) / 20;
    plate(p, gx - 2, gy - 4, pw * 20 + 4, 14, kit::blend(amber, kit::rgb(4, 8, 14), 0.5));
    for i in 0..20 {
        let on = (i as usize) < count.min(20);
        kit::rect(p.fb, gx + i * pw, gy, pw - 2, 6, if on { amber } else { kit::rgb(50, 38, 20) });
    }
    if let Some(m) = &a.motion {
        let (mx, my) = (p.x + p.w - 62, p.y + 6);
        kit::text(p.fb, "MOTION", mx, my, Size2::Small, amber, -1);
        kit::rect(p.fb, mx, my + 14, 56, 5, kit::rgb(50, 38, 20));
        kit::rect(p.fb, mx, my + 14, (m.energy.clamp(0.0, 1.0) * 56.0) as i32, 5, amber);
    }
}

/// Color/Motion: a heat map of the flow blocks and a strip of spectrum chips with the live hue lifted.
pub fn color_motion(a: &Analysis, p: &mut Painter) {
    if let Some(m) = &a.motion {
        for (i, v) in m.grid.iter().enumerate() {
            let (cx, cy) = (((i % 8) as f32 + 0.5) / 8.0, ((i / 8) as f32 + 0.5) / 6.0);
            let mag = (v[0] * v[0] + v[1] * v[1]).sqrt();
            if mag > 0.02 {
                let t = (mag * 2.5).clamp(0.0, 1.0);
                let r = 3 + (t * 11.0) as i32;
                let (x, y) = p.px(cx, cy);
                let heat = if t < 0.5 { kit::blend(kit::rgb(60, 40, 200), kit::rgb(255, 60, 160), t * 2.0) } else { kit::blend(kit::rgb(255, 60, 160), kit::rgb(255, 235, 120), (t - 0.5) * 2.0) };
                kit::rect(p.fb, x - r / 2, y - r / 2, r, r, heat);
            }
        }
    }
    let (n, cw) = (12, (p.w - 12) / 12);
    let live = a.color.as_ref().map(|c| c.hsv);
    let (s, v) = live.map(|h| (h[1].max(0.55), h[2].max(0.7))).unwrap_or((0.7, 0.9));
    let top = p.y + p.h - 26;
    kit::rect(p.fb, p.x + 3, top - 4, p.w - 6, 30, kit::rgb(8, 6, 12));
    for i in 0..n {
        let hue = i as f32 / n as f32;
        let near = live.map(|h| ((h[0] - hue + 0.5).rem_euclid(1.0) - 0.5).abs() < 0.5 / n as f32).unwrap_or(false);
        let lift = if near { 8 } else { 0 };
        let x = p.x + 6 + i * cw;
        kit::round_rect(p.fb, x, top - lift, cw - 3, 18 + lift, 3, hsv(hue, s, v));
        if near {
            kit::outline(p.fb, x - 1, top - lift - 1, cw - 1, 20 + lift, 3, 1, kit::WHITE);
        }
    }
    if let Some(c) = &a.color {
        let col = kit::rgb((c.dominant[0] * 255.0) as u8, (c.dominant[1] * 255.0) as u8, (c.dominant[2] * 255.0) as u8);
        let (x, y) = (p.x + p.w - 46, p.y + 6);
        kit::round_rect(p.fb, x, y, 40, 40, 6, kit::WHITE);
        kit::round_rect(p.fb, x + 3, y + 3, 34, 34, 5, col);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera_ai::analysis::{CrowdOut, FaceOut, HandOut};
    use crate::camera_ai::faces::FaceMetrics;
    use crate::camera_ai::scene::{ColorOut, MotionOut};

    fn painter(fb: &mut FrameBuffer) -> Painter<'_> {
        Painter { fb, x: 8, y: 32, w: 320, h: 240, color: kit::rgb(110, 220, 255) }
    }

    fn analysis() -> Analysis {
        let mesh: Vec<[f32; 2]> = (0..478).map(|i| {
            let t = i as f32 / 478.0 * 40.0;
            [0.5 + 0.2 * t.cos() * (0.3 + 0.7 * (i % 7) as f32 / 7.0), 0.5 + 0.28 * t.sin() * (0.3 + 0.7 * (i % 5) as f32 / 5.0)]
        }).collect();
        let mut pts = [[0.0f32; 3]; 21];
        for (i, p) in pts.iter_mut().enumerate() {
            *p = [0.3 + i as f32 * 0.01, 0.4 + (i % 5) as f32 * 0.03, 0.0];
        }
        let hand = |slot| HandOut { slot, pts, conf: 1.0, feat: Default::default(), center: [0.4, 0.5], id: slot as u32 };
        Analysis {
            active: true,
            face: Some(FaceOut { metrics: FaceMetrics::default(), mesh, presence: 1.0, bbox: None }),
            faces_seen: vec![[0.3, 0.2, 0.7, 0.8]],
            hands: vec![hand(0), hand(1)],
            crowd: Some(CrowdOut { count: 7, persons: 5, faces: 3, heads: vec![[0.1, 0.1, 0.2, 0.25]], face_boxes: vec![[0.5, 0.5, 0.6, 0.6]] }),
            color: Some(ColorOut { dominant: [0.9, 0.3, 0.2], hsv: [0.02, 0.8, 0.9], brightness: 0.5, contrast: 0.2 }),
            motion: Some(MotionOut { energy: 0.4, grid: (0..48).map(|i| [(i % 5) as f32 * 0.1, 0.2]).collect(), ..Default::default() }),
            ..Default::default()
        }
    }

    #[test]
    fn every_overlay_draws_inside_the_canvas_without_panicking() {
        let a = analysis();
        for pass in 0..3 {
            let mut fb = FrameBuffer::new();
            face(&a, &mut painter(&mut fb));
            gesture(&a, &mut painter(&mut fb), &[(0, 1), (1, 2), (2, 3)]);
            crowd(&a, &mut painter(&mut fb));
            color_motion(&a, &mut painter(&mut fb));
            let _ = pass;
        }
        // Bars of every language at the extremes.
        let mut fb = FrameBuffer::new();
        for id in ["face", "gesture", "crowd", "color_motion", "other"] {
            let l = look(id);
            for f in [-1.0, 0.0, 0.5, 1.0, 2.0] {
                cv_bar(&mut fb, &l, 10, 10, 190, f, kit::rgb(255, 255, 255));
            }
            frame(&mut fb, &l, 8, 32, 320, 240, kit::WHITE);
        }
    }
}
