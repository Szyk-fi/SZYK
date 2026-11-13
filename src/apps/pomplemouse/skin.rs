//! The look of POMPLEMOUSE: a sunset over a grapefruit. Warm pink, coral and orange light on deep plum, cream type, a
//! chrome-lettered logo, a faint segmented-fruit sun and scanlines. Everything is drawn here from scratch on the software
//! canvas; the backdrop is drawn once and copied each frame.

use crate::apps::pedalboard::canvas::*;
use std::f32::consts::{PI, TAU};

pub const PW: usize = 800;
pub const PH: usize = 480;

pub const PLUM_DEEP: u32 = 0x1E0A25;
pub const PLUM: u32 = 0x3A1442;
pub const PLUM_HI: u32 = 0x5A2160;
pub const PINK: u32 = 0xFF5E8A;
pub const CORAL: u32 = 0xFF7A59;
pub const ORANGE: u32 = 0xFFA24D;
pub const GOLD: u32 = 0xFFD27A;
pub const CREAM: u32 = 0xFFF1DC;
pub const DIM: u32 = 0xD9B3C8;
pub const TEAL: u32 = 0x6FE3D3;
pub const WHITE: u32 = 0xFFFFFF;
pub const BLACK: u32 = 0x000000;

/// The sunset behind everything: plum at the top, pink and orange at the horizon, a grapefruit sun with segments.
pub fn backdrop() -> Canvas {
    let mut c = Canvas::new(PW, PH);
    for y in 0..PH as i32 {
        let t = y as f32 / PH as f32;
        let col = if t < 0.55 { mix(0x240B2C, 0x6A2468, t / 0.55) } else { mix(0x6A2468, 0xC8465F, (t - 0.55) / 0.45) };
        c.rect(0, y, PW as i32, 1, col);
    }
    // the sun: a big fruit, cut across, low on the right
    let (cx, cy, r) = (640.0f32, 250.0f32, 190.0f32);
    c.circle_a(cx, cy, r + 26.0, ORANGE, 0.06);
    c.circle_a(cx, cy, r + 12.0, CORAL, 0.10);
    c.circle_a(cx, cy, r, PINK, 0.20);
    c.circle_a(cx, cy, r - 14.0, CORAL, 0.20);
    c.circle_a(cx, cy, r - 22.0, GOLD, 0.12);
    for y in (cy - r) as i32..(cy + r) as i32 {
        for x in (cx - r) as i32..(cx + r) as i32 {
            let (dx, dy) = (x as f32 - cx, y as f32 - cy);
            let d = (dx * dx + dy * dy).sqrt();
            if d < r - 22.0 {
                let th = dy.atan2(dx) + PI;
                let seg = (th / (TAU / 10.0)).fract();
                let edge = seg.min(1.0 - seg) * d;
                if edge < 1.6 || d < 9.0 {
                    c.put(x, y, CREAM, 0.20);
                }
            }
        }
    }
    // horizon stripes under the sun
    for k in 0..7 {
        let y = 330 + k * 14;
        c.rect_a(0, y, PW as i32, 1 + k / 2, PLUM_DEEP, 0.18 + k as f32 * 0.04);
    }
    c
}

/// A raised plum plate with a pink hairline.
pub fn plate(c: &mut Canvas, x: i32, y: i32, w: i32, h: i32, rad: f32, glow: u32) {
    c.rrect_a(x, y + 3, w, h, rad + 1.0, BLACK, 0.28);
    c.rrect_a(x, y, w, h, rad, PLUM_DEEP, 0.80);
    c.rrect_line(x, y, w, h, rad, 1.2, mix(PLUM_HI, glow, 0.45));
    c.rect_a(x + rad as i32, y + 1, w - 2 * rad as i32, 1, WHITE, 0.10);
}

/// A recessed dark display.
pub fn well(c: &mut Canvas, x: i32, y: i32, w: i32, h: i32, rad: f32) {
    c.rrect(x, y, w, h, rad, 0x12051A);
    c.rrect_line(x, y, w, h, rad, 1.0, 0x6B2F63);
    c.rect_a(x + 3, y + 1, w - 6, 1, BLACK, 0.7);
}

/// Letters with a chrome sheen: cream at the top, pink, a dark band, then orange, on a plum drop shadow.
pub fn chrome(c: &mut Canvas, s: &str, x: i32, y: i32, f: Fnt, k: i32, align: i8) {
    let (w, h) = (text_w(s, f, k) + 4, f.ch() * k + 4);
    let mut t = Canvas::new(w as usize, h as usize);
    t.fill(BLACK);
    t.text(s, 2, 2, f, k, WHITE, -1);
    let x0 = match align {
        0 => x - w / 2,
        a if a > 0 => x - w,
        _ => x,
    };
    for yy in 0..h {
        let u = (yy - 2) as f32 / (h - 4).max(1) as f32;
        let col = if u < 0.45 { mix(CREAM, PINK, u / 0.45) } else if u < 0.55 { mix(PINK, 0x7A2A66, (u - 0.45) / 0.10) } else { mix(0x7A2A66, ORANGE, (u - 0.55) / 0.45) };
        for xx in 0..w {
            let a = t.get(xx, yy) & 255;
            if a > 0 {
                let al = a as f32 / 255.0;
                c.put(x0 + xx + 2, y + yy + 2, 0x12051A, al * 0.8);
                c.put(x0 + xx, y + yy, col, al);
            }
        }
    }
}

/// A knob: a dark cap, a lit arc to the value, a cream pointer. `norm` 0..1; `steps` > 1 draws detent ticks.
pub fn knob(c: &mut Canvas, cx: f32, cy: f32, r: f32, norm: f32, steps: usize, col: u32, focused: bool) {
    let (a0, a1) = (-0.75 * PI, 0.75 * PI);
    let a = a0 + (a1 - a0) * norm;
    c.circle_a(cx, cy + 2.0, r + 4.0, BLACK, 0.35);
    c.arc(cx, cy, r + 3.0, 3.0, a0, a1, 0x3A1440);
    if norm > 0.005 {
        c.arc(cx, cy, r + 3.0, 3.0, a0, a.max(a0 + 0.04), col);
    }
    if steps > 1 && steps <= 9 {
        for i in 0..steps {
            let ang = a0 + (a1 - a0) * i as f32 / (steps - 1) as f32;
            let (s, co) = (ang.sin(), -ang.cos());
            c.line(cx + s * (r + 6.0), cy + co * (r + 6.0), cx + s * (r + 9.0), cy + co * (r + 9.0), 1.6, if i as f32 / (steps - 1) as f32 <= norm + 0.001 { col } else { 0x6B2F63 });
        }
    }
    c.circle(cx, cy, r, 0x14061B);
    c.circle(cx, cy, r - 1.5, mix(PLUM_HI, PLUM, 0.5));
    c.circle_a(cx - r * 0.2, cy - r * 0.25, r * 0.62, WHITE, 0.10);
    let (s, co) = (a.sin(), -a.cos());
    c.line(cx + s * r * 0.25, cy + co * r * 0.25, cx + s * (r - 2.5), cy + co * (r - 2.5), 3.0, if focused { WHITE } else { CREAM });
    if focused {
        c.ring(cx, cy, r + 8.0, 1.5, WHITE);
    }
}

/// The ten-segment fruit pictogram used as a small mark.
pub fn fruit(c: &mut Canvas, cx: f32, cy: f32, r: f32, col: u32) {
    c.circle(cx, cy, r, mix(col, BLACK, 0.35));
    c.circle(cx, cy, r - 1.5, col);
    c.circle(cx, cy, r - 3.0, mix(col, CREAM, 0.55));
    for i in 0..8 {
        let a = i as f32 * TAU / 8.0 + 0.2;
        c.line(cx, cy, cx + a.cos() * (r - 3.0), cy + a.sin() * (r - 3.0), 1.2, col);
    }
}

/// Pictograms for the twelve models in a box of side `s` centred on (cx, cy).
pub fn picto(c: &mut Canvas, m: usize, cx: f32, cy: f32, s: f32, col: u32, t: f32) {
    let h = s / 2.0;
    let th = 2.4;
    match m {
        0 => {
            // a ladder: two rails and rungs that climb
            c.line(cx - h * 0.5, cy - h, cx - h * 0.5, cy + h, th, col);
            c.line(cx + h * 0.5, cy - h, cx + h * 0.5, cy + h, th, col);
            for i in 0..5 {
                let y = cy - h * 0.8 + i as f32 * h * 0.4;
                c.line(cx - h * 0.5, y, cx + h * 0.5, y, th * 0.8, mix(col, CREAM, i as f32 / 5.0));
            }
        }
        1 => {
            for k in 0..3 {
                let mut px = 0.0;
                let mut py = 0.0;
                for i in 0..=24 {
                    let u = i as f32 / 24.0;
                    let x = cx - h + u * s;
                    let y = cy + (u * TAU * 1.5 + k as f32 * 0.7 + t).sin() * h * 0.45 + (k as f32 - 1.0) * h * 0.45;
                    if i > 0 {
                        c.line(px, py, x, y, th * 0.8, mix(col, CREAM, k as f32 / 3.0));
                    }
                    px = x;
                    py = y;
                }
            }
        }
        2 => {
            for k in 0..3 {
                let y = cy + (k as f32 - 1.0) * h * 0.5;
                c.rrect_a((cx - h) as i32, (y - h * 0.18) as i32, s as i32, (h * 0.36) as i32, h * 0.18, col, 0.9 - k as f32 * 0.25);
            }
            c.circle_a(cx, cy - h * 0.6, h * 0.25, CREAM, 0.8);
        }
        3 => {
            let pts = 8;
            for i in 0..pts * 2 {
                let a = i as f32 * PI / pts as f32 - PI / 2.0;
                let r = if i % 2 == 0 { h } else { h * 0.42 };
                let b = (i + 1) as f32 * PI / pts as f32 - PI / 2.0;
                let r2 = if (i + 1) % 2 == 0 { h } else { h * 0.42 };
                c.line(cx + a.cos() * r, cy + a.sin() * r, cx + b.cos() * r2, cy + b.sin() * r2, th, col);
            }
        }
        4 => {
            let d = h * 0.8;
            let top = [(cx, cy - d), (cx + d, cy - d * 0.5), (cx, cy), (cx - d, cy - d * 0.5)];
            for i in 0..4 {
                let (a, b) = (top[i], top[(i + 1) % 4]);
                c.line(a.0, a.1, b.0, b.1, th, CREAM);
            }
            c.line(cx - d, cy - d * 0.5, cx - d, cy + d * 0.5, th, col);
            c.line(cx + d, cy - d * 0.5, cx + d, cy + d * 0.5, th, col);
            c.line(cx, cy, cx, cy + d, th, col);
            c.line(cx - d, cy + d * 0.5, cx, cy + d, th, col);
            c.line(cx + d, cy + d * 0.5, cx, cy + d, th, col);
        }
        5 => {
            c.ring(cx - h * 0.35, cy, h * 0.62, th, col);
            c.ring(cx + h * 0.35, cy, h * 0.62, th, CREAM);
        }
        6 => {
            for i in 0..7 {
                let x = cx - h + (i as f32 + 0.5) * s / 7.0;
                c.rrect((x - s / 16.0) as i32, (cy - h * 0.8) as i32, (s / 8.0) as i32, (h * 1.6) as i32, 2.0, CREAM);
            }
            for i in [0, 1, 3, 4, 5] {
                let x = cx - h + (i as f32 + 1.0) * s / 7.0;
                c.rrect((x - s / 22.0) as i32, (cy - h * 0.8) as i32, (s / 11.0) as i32, (h * 1.0) as i32, 1.5, col);
            }
        }
        7 => {
            for i in 0..7 {
                let x = cx - h + (i as f32 + 0.5) * s / 7.0;
                let hh = h * (0.3 + 0.7 * ((i as f32 * 1.3 + t * 2.0).sin() * 0.5 + 0.5));
                c.rrect((x - 3.0) as i32, (cy - hh) as i32, 6, (hh * 2.0) as i32, 2.0, mix(col, CREAM, i as f32 / 7.0));
            }
        }
        8 => {
            c.rrect_line((cx - h * 0.7) as i32, (cy - h) as i32, (h * 1.4) as i32, (h * 2.0) as i32, 6.0, th, col);
            c.rect((cx - h * 0.45) as i32, (cy - h * 0.8) as i32, (h * 0.9) as i32, (h * 0.8) as i32, mix(col, BLACK, 0.4));
            for i in 0..3 {
                c.circle(cx - h * 0.3 + i as f32 * h * 0.3, cy + h * 0.5, 3.0, CREAM);
            }
        }
        9 => {
            c.ring(cx, cy, h, th, col);
            c.ring(cx, cy, h * 0.66, th, mix(col, CREAM, 0.5));
            c.circle(cx, cy, h * 0.3, CREAM);
        }
        10 => {
            for i in 0..12 {
                let a = i as f32 * TAU / 12.0;
                c.line(cx + a.cos() * h * 0.35, cy + a.sin() * h * 0.35, cx + a.cos() * h, cy + a.sin() * h, th, if i % 2 == 0 { col } else { CREAM });
            }
        }
        _ => {
            // a lid raised over the keys
            c.line(cx - h, cy + h * 0.3, cx + h, cy - h * 0.7, th, col);
            c.line(cx + h, cy - h * 0.7, cx + h, cy + h * 0.3, th, col);
            c.line(cx - h, cy + h * 0.3, cx + h, cy + h * 0.3, th, col);
            for i in 0..6 {
                let x = cx - h + (i as f32 + 0.5) * s / 6.0;
                c.rect((x - 2.0) as i32, (cy + h * 0.35) as i32, 4, (h * 0.6) as i32, CREAM);
            }
        }
    }
}

/// Darkens every other row a little: the scanlines.
pub fn scanlines(c: &mut Canvas) {
    let w = c.w as usize * 4;
    for y in (1..c.h as usize).step_by(2) {
        for p in c.px[y * w..(y + 1) * w].chunks_exact_mut(4) {
            p[0] = (p[0] as u32 * 235 / 256) as u8;
            p[1] = (p[1] as u32 * 235 / 256) as u8;
            p[2] = (p[2] as u32 * 235 / 256) as u8;
        }
    }
}
