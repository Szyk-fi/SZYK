//! The pedalboard's artwork: powder-coat and brushed-metal textures, lit balls and chrome, glowing lamps, knob caps
//! with tick scales, patch cables and plugs, and one small original glyph per pedal family. Everything draws into the
//! same anti-aliased `Canvas` as the rest of the picture, on the UI thread only.

use super::canvas::*;
use super::defs::{Cat, Look};
use std::f32::consts::PI;

/// A stable pseudo-random number for a pixel (so a texture does not shimmer from frame to frame).
#[inline]
pub fn hash(x: i32, y: i32, s: i32) -> u32 {
    let mut h = (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA6B) ^ (s as u32).wrapping_mul(0xC2B2_AE35);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297A_2D39);
    h ^ (h >> 15)
}

/// The small "NAM" tag that marks a pedal which holds a neural capture (picker cards, side panel).
pub fn nam_chip(c: &mut Canvas, x: i32, y: i32) {
    c.rrect(x, y, 30, 14, 4.0, 0x0C2A2E);
    c.rrect_line(x, y, 30, 14, 4.0, 1.0, 0x4FD1C5);
    c.text("NAM", x + 15, y + 1, Fnt::S, 1, 0x7FE8DC, 0);
}

/// `c` lightened (t > 0) or darkened (t < 0).
pub fn shade(c: u32, t: f32) -> u32 {
    if t >= 0.0 { mix(c, 0xFFFFFF, t) } else { mix(c, 0x000000, -t) }
}

/// Grey-out a colour: pull it toward its own luma and darken it (a bypassed pedal).
pub fn dull(c: u32, t: f32) -> u32 {
    let (r, g, b) = (((c >> 16) & 255) as f32, ((c >> 8) & 255) as f32, (c & 255) as f32);
    let l = (0.30 * r + 0.59 * g + 0.11 * b) as u32;
    let grey = (l << 16) | (l << 8) | l;
    mix(mix(c, grey, t), 0x0B0C0F, t * 0.45)
}

/// Fine powder-coat speckle and a faint horizontal brushing inside a rounded rect. `k` is the strength (about 1).
pub fn texture(c: &mut Canvas, x: i32, y: i32, w: i32, h: i32, r: f32, seed: i32, k: f32) {
    let (cx, cy) = (x as f32 + w as f32 / 2.0, y as f32 + h as f32 / 2.0);
    for yy in y.max(0)..(y + h).min(c.h) {
        for xx in x.max(0)..(x + w).min(c.w) {
            if sd_rrect(xx as f32 + 0.5 - cx, yy as f32 + 0.5 - cy, w as f32 / 2.0, h as f32 / 2.0, r) > -1.5 {
                continue;
            }
            let n = hash(xx, yy, seed);
            if n % 9 == 0 {
                c.put(xx, yy, 0xFFFFFF, 0.05 * k);
            } else if n % 7 == 0 {
                c.put(xx, yy, 0x000000, 0.07 * k);
            }
            if (yy + seed) % 3 == 0 && n % 2 == 0 {
                c.put(xx, yy, 0xFFFFFF, 0.018 * k);
            }
        }
    }
}

/// A soft round glow (a lamp's bloom): strongest in the middle, nothing at radius `r`.
pub fn glow(c: &mut Canvas, cx: f32, cy: f32, r: f32, col: u32, a: f32) {
    for yy in ((cy - r) as i32).max(0)..((cy + r + 1.0) as i32).min(c.h) {
        for xx in ((cx - r) as i32).max(0)..((cx + r + 1.0) as i32).min(c.w) {
            let d = (((xx as f32 + 0.5 - cx).powi(2) + (yy as f32 + 0.5 - cy).powi(2)).sqrt() / r).min(1.0);
            let f = 1.0 - d;
            c.put(xx, yy, col, a * f * f);
        }
    }
}

/// A lit ball: light from the upper left, `hi` at the highlight and `lo` at the shadow side.
pub fn sphere(c: &mut Canvas, cx: f32, cy: f32, r: f32, lo: u32, hi: u32) {
    let (lx, ly) = (cx - r * 0.35, cy - r * 0.4);
    for yy in ((cy - r - 1.0) as i32).max(0)..((cy + r + 2.0) as i32).min(c.h) {
        for xx in ((cx - r - 1.0) as i32).max(0)..((cx + r + 2.0) as i32).min(c.w) {
            let (px, py) = (xx as f32 + 0.5 - cx, yy as f32 + 0.5 - cy);
            let a = (0.5 - ((px * px + py * py).sqrt() - r)).clamp(0.0, 1.0);
            if a <= 0.0 {
                continue;
            }
            let t = (((xx as f32 + 0.5 - lx).powi(2) + (yy as f32 + 0.5 - ly).powi(2)).sqrt() / (r * 1.6)).clamp(0.0, 1.0);
            c.put(xx, yy, mix(hi, lo, t), a);
        }
    }
}

/// A chrome footswitch cap: brushed conic ring, a domed centre and a knurled rim.
pub fn chrome(c: &mut Canvas, cx: f32, cy: f32, r: f32) {
    c.circle_a(cx, cy + 3.0, r + 3.0, 0x000000, 0.55);
    c.circle(cx, cy, r + 1.5, 0x2A2D34);
    for yy in ((cy - r - 1.0) as i32).max(0)..((cy + r + 2.0) as i32).min(c.h) {
        for xx in ((cx - r - 1.0) as i32).max(0)..((cx + r + 2.0) as i32).min(c.w) {
            let (px, py) = (xx as f32 + 0.5 - cx, yy as f32 + 0.5 - cy);
            let rr = (px * px + py * py).sqrt();
            let a = (0.5 - (rr - r)).clamp(0.0, 1.0);
            if a <= 0.0 {
                continue;
            }
            let s = 0.5 + 0.5 * (2.0 * py.atan2(px) - 0.7).cos();
            let base = mix(0x6C717D, 0xF2F4F8, s);
            let rim = (rr / r).powi(4) * 0.35;
            c.put(xx, yy, mix(base, 0x20232A, rim), a);
        }
    }
    for i in 0..28 {
        let a = i as f32 * 2.0 * PI / 28.0;
        c.line(cx + a.cos() * r * 0.83, cy + a.sin() * r * 0.83, cx + a.cos() * r * 0.95, cy + a.sin() * r * 0.95, 1.0, 0x4F5460);
    }
    c.ring(cx, cy - 0.5, r * 0.66, 1.3, 0x5B606C);
    sphere(c, cx, cy - 0.5, r * 0.64, 0x9AA0AC, 0xFBFCFE);
}

/// A lamp in a dark bezel. `on` lights it with a bloom; off it is a dull lens.
pub fn jewel(c: &mut Canvas, cx: f32, cy: f32, r: f32, col: u32, on: bool) {
    if on {
        glow(c, cx, cy, r * 3.4, col, 0.5);
    }
    c.circle(cx, cy, r + 3.0, 0x0B0C0E);
    c.ring(cx, cy, r + 2.2, 1.4, 0x535966);
    if on {
        sphere(c, cx, cy, r, mix(col, 0x000000, 0.35), mix(col, 0xFFFFFF, 0.6));
    } else {
        sphere(c, cx, cy, r, 0x101115, mix(col, 0x23242A, 0.82));
    }
    c.circle_a(cx - r * 0.3, cy - r * 0.35, r * 0.25, 0xFFFFFF, if on { 0.85 } else { 0.22 });
}

/// A polyline with round joints.
pub fn poly(c: &mut Canvas, pts: &[(f32, f32)], t: f32, col: u32) {
    for w in pts.windows(2) {
        c.line(w[0].0, w[0].1, w[1].0, w[1].1, t, col);
    }
    for p in pts {
        c.circle(p.0, p.1, t * 0.5, col);
    }
}

/// A corner-rounded copy of a polyline (quadratic corners of radius up to `r`).
pub fn rounded(pts: &[(f32, f32)], r: f32) -> Vec<(f32, f32)> {
    if pts.len() < 3 {
        return pts.to_vec();
    }
    let mut out = vec![pts[0]];
    for i in 1..pts.len() - 1 {
        let (a, b, d) = (pts[i - 1], pts[i], pts[i + 1]);
        let d1 = (b.0 - a.0).hypot(b.1 - a.1).max(1e-3);
        let d2 = (d.0 - b.0).hypot(d.1 - b.1).max(1e-3);
        let rr = r.min(d1 * 0.5).min(d2 * 0.5);
        let p0 = (b.0 + (a.0 - b.0) / d1 * rr, b.1 + (a.1 - b.1) / d1 * rr);
        let p1 = (b.0 + (d.0 - b.0) / d2 * rr, b.1 + (d.1 - b.1) / d2 * rr);
        for k in 0..=6 {
            let t = k as f32 / 6.0;
            let u = 1.0 - t;
            out.push((u * u * p0.0 + 2.0 * u * t * b.0 + t * t * p1.0, u * u * p0.1 + 2.0 * u * t * b.1 + t * t * p1.1));
        }
    }
    out.push(*pts.last().unwrap());
    out
}

/// A patch cable along `pts`. `flow` (0..1) is the signal in it: the core glows amber when music is passing.
pub fn cable(c: &mut Canvas, pts: &[(f32, f32)], flow: f32) {
    let p = rounded(pts, 9.0);
    let sh: Vec<(f32, f32)> = p.iter().map(|q| (q.0 + 1.0, q.1 + 2.0)).collect();
    poly(c, &sh, 6.5, 0x050607);
    poly(c, &p, 5.2, 0x17191E);
    let core = mix(0x333743, 0xFFB02E, (flow * 0.95).clamp(0.0, 1.0));
    poly(c, &p, 3.0, core);
    let hi: Vec<(f32, f32)> = p.iter().map(|q| (q.0 - 0.6, q.1 - 0.9)).collect();
    poly(c, &hi, 1.0, mix(core, 0xFFFFFF, 0.3));
}

/// A 1/4-inch plug whose tip ends at `tip_x`; `dir` +1 means the tip points right (the body extends to the left).
pub fn plug(c: &mut Canvas, tip_x: f32, y: f32, dir: f32) {
    let (b0, b1) = if dir > 0.0 { (tip_x - 8.0, tip_x) } else { (tip_x, tip_x + 8.0) };
    let boot_x = if dir > 0.0 { b0 - 9.0 } else { b1 };
    c.rrect(boot_x as i32, (y - 5.5) as i32, 9, 11, 3.0, 0x1B1D22);
    c.rect_a(boot_x as i32 + 1, (y - 4.5) as i32, 7, 1, 0xFFFFFF, 0.18);
    c.rrect(b0 as i32, (y - 4.0) as i32, 8, 8, 2.0, 0xB6BBC6);
    c.rect_a(b0 as i32 + 1, (y - 3.0) as i32, 6, 1, 0xFFFFFF, 0.8);
    c.rect_a(b0 as i32 + 1, (y + 2.0) as i32, 6, 1, 0x000000, 0.35);
}

/// One small original glyph per pedal family, drawn inside a box of half-size `s` around (cx, cy).
pub fn glyph(c: &mut Canvas, cat: Cat, cx: f32, cy: f32, s: f32, t: f32, col: u32) {
    let p = |u: f32, v: f32| (cx + u * s, cy + v * s);
    match cat {
        Cat::Drive => {
            // a sine pushed into clipping
            let pts: Vec<(f32, f32)> = (0..=24).map(|i| {
                let u = -1.0 + 2.0 * i as f32 / 24.0;
                p(u, -((u * PI * 1.5).sin() * 1.8).clamp(-0.62, 0.62))
            }).collect();
            poly(c, &pts, t, col);
        }
        Cat::Dynamics => {
            // a compressor's transfer curve with its knee
            poly(c, &[p(-1.0, 0.8), p(-0.1, -0.05), p(1.0, -0.5)], t, col);
            c.circle(cx - 0.1 * s, cy - 0.05 * s, t * 0.9, col);
        }
        Cat::Modulation => {
            let a: Vec<(f32, f32)> = (0..=24).map(|i| { let u = -1.0 + 2.0 * i as f32 / 24.0; p(u, 0.5 * (u * PI * 2.0).sin()) }).collect();
            let b: Vec<(f32, f32)> = (0..=24).map(|i| { let u = -1.0 + 2.0 * i as f32 / 24.0; p(u, 0.5 * (u * PI * 2.0 + 1.3).sin()) }).collect();
            poly(c, &a, t, col);
            poly(c, &b, (t * 0.65).max(1.0), mix(col, 0x000000, 0.25));
        }
        Cat::Delay => {
            for (i, h) in [1.0f32, 0.68, 0.44, 0.26].iter().enumerate() {
                let u = -0.9 + 0.6 * i as f32;
                let (a, b) = (p(u, -0.8 * h), p(u, 0.8 * h));
                c.line(a.0, a.1, b.0, b.1, t * 1.5, col);
            }
        }
        Cat::Reverb => {
            for k in 0..3 {
                let r = (0.55 + 0.45 * k as f32) * s;
                c.arc(cx - 0.9 * s, cy, r, t, PI / 2.0 - 0.8, PI / 2.0 + 0.8, col);
            }
        }
        Cat::Pitch => {
            for (u, up) in [(-0.5f32, true), (0.5, false)] {
                let d = if up { -1.0 } else { 1.0 };
                poly(c, &[p(u, 0.75 * -d), p(u, 0.75 * d)], t, col);
                poly(c, &[p(u - 0.38, 0.25 * d), p(u, 0.78 * d), p(u + 0.38, 0.25 * d)], t, col);
            }
        }
        Cat::Filter => {
            poly(c, &[p(-1.0, -0.3), p(-0.35, -0.3), p(-0.1, -0.75), p(0.12, -0.2), p(0.5, 0.4), p(1.0, 0.75)], t, col);
        }
        Cat::Looper => {
            c.arc(cx, cy, 0.8 * s, t, 0.5, PI * 2.0 - 0.5, col);
            poly(c, &[p(0.55, -0.1), p(0.8, 0.3), p(1.1, -0.05)], t, col);
        }
        Cat::Utility => {
            poly(c, &[p(-1.0, 0.0), p(1.0, 0.0)], t, col);
            poly(c, &[p(-0.6, -0.4), p(-1.0, 0.0), p(-0.6, 0.4)], t, col);
            poly(c, &[p(0.6, -0.4), p(1.0, 0.0), p(0.6, 0.4)], t, col);
        }
        Cat::Amp => {
            c.arc(cx, cy, 0.95 * s, t, 0.0, 2.0 * PI, col);
            c.arc(cx, cy, 0.5 * s, t, 0.0, 2.0 * PI, col);
            c.arc(cx, cy, 0.12 * s, t * 1.5, 0.0, 2.0 * PI, col);
        }
        Cat::LoFi => {
            poly(c, &[p(-1.0, 0.7), p(-1.0, 0.35), p(-0.5, 0.35), p(-0.5, 0.0), p(0.0, 0.0), p(0.0, -0.35), p(0.5, -0.35), p(0.5, -0.7), p(1.0, -0.7)], t, col);
        }
    }
}

/// The accent colour of a pedal family (browser tabs, card edges).
pub fn cat_colour(cat: Cat) -> u32 {
    match cat {
        Cat::Drive => 0xFF8A3D,
        Cat::Dynamics => 0xFF5A6B,
        Cat::Modulation => 0xB08CFF,
        Cat::Delay => 0x5CE08A,
        Cat::Reverb => 0x5AA9FF,
        Cat::Pitch => 0xFFD84F,
        Cat::Filter => 0x4FD1C5,
        Cat::LoFi => 0xFF7ACB,
        Cat::Looper => 0xC3F25C,
        Cat::Utility => 0xA7B4C8,
        Cat::Amp => 0xE0603A,
    }
}

/// A knob: tick scale, value arc, optional expression markers, a lit cap with a knurled rim and a pointer.
/// `small` drops the ticks and the knurl (the board's miniature knobs); `dim` greys the lit parts (a bypassed pedal).
#[allow(clippy::too_many_arguments)]
pub fn knob(c: &mut Canvas, cx: f32, cy: f32, r: f32, n: f32, look: &Look, sel: bool, toe: Option<f32>, live: Option<f32>, small: bool, dim: bool) {
    let (a0, a1) = (-0.75 * PI, 0.75 * PI);
    let lit = if dim { mix(look.led, look.body, 0.7) } else { look.led };
    if sel {
        glow(c, cx, cy, r + 22.0, 0xFFB02E, 0.28);
        c.ring(cx, cy, r + if small { 9.0 } else { 14.0 }, 2.5, 0xFFB02E);
    }
    if !small {
        for i in 0..=10 {
            let a = a0 + (a1 - a0) * i as f32 / 10.0;
            let on = i as f32 / 10.0 <= n + 0.001;
            let major = i % 5 == 0;
            let (r0, r1) = (r + 7.5, r + if major { 12.5 } else { 11.0 });
            c.line(cx + a.sin() * r0, cy - a.cos() * r0, cx + a.sin() * r1, cy - a.cos() * r1, if major { 2.4 } else { 1.8 }, if on { lit } else { mix(look.ink, look.body, 0.72) });
        }
    }
    let ar = r + if small { 3.2 } else { 4.2 };
    let aw = if small { 2.0 } else { 2.6 };
    c.arc(cx, cy, ar, aw, a0, a1, mix(look.body, 0x000000, 0.5));
    if n > 0.003 {
        c.arc(cx, cy, ar, aw, a0, a0 + (a1 - a0) * n, lit);
    }
    if let Some(t) = toe {
        let a = a0 + (a1 - a0) * t.clamp(0.0, 1.0);
        c.circle(cx + a.sin() * ar, cy - a.cos() * ar, 3.0, 0x4FD1C5);
    }
    // the cap
    c.circle_a(cx, cy + 2.0, r + 1.5, 0x000000, 0.55);
    c.circle(cx, cy, r + 0.8, mix(look.knob, 0x000000, 0.5));
    sphere(c, cx, cy - 0.5, r - 0.8, mix(look.knob, 0x000000, 0.4), mix(look.knob, 0xFFFFFF, 0.30));
    if !small && r >= 14.0 {
        for i in 0..28 {
            let a = i as f32 * 2.0 * PI / 28.0;
            c.line(cx + a.cos() * (r - 3.4), cy + a.sin() * (r - 3.4), cx + a.cos() * (r - 1.4), cy + a.sin() * (r - 1.4), 1.0, mix(look.knob, 0x000000, 0.55));
        }
        c.circle_a(cx, cy - 0.5, r * 0.58, 0xFFFFFF, 0.07);
    }
    let a = a0 + (a1 - a0) * n;
    c.line(cx + a.sin() * r * 0.22, cy - a.cos() * r * 0.22, cx + a.sin() * (r - 3.0), cy - a.cos() * (r - 3.0), if small { 2.4 } else { 3.2 }, look.mark);
    if let Some(l) = live {
        let a = a0 + (a1 - a0) * l.clamp(0.0, 1.0);
        c.circle(cx + a.sin() * ar, cy - a.cos() * ar, 3.6, 0xFFFFFF);
    }
}

/// A recessed jack nub on the side of an enclosure (the input or output socket), drawn centred on (x, y).
pub fn side_jack(c: &mut Canvas, x: i32, y: i32, left: bool) {
    let (bx, w) = if left { (x - 11, 14) } else { (x - 3, 14) };
    c.rrect(bx, y - 12, w, 24, 4.0, 0x1A1C21);
    c.rrect(bx + 1, y - 11, w - 2, 22, 3.0, 0x6A707C);
    c.rect_a(bx + 2, y - 10, w - 4, 2, 0xFFFFFF, 0.45);
    let nx = if left { bx + 2 } else { bx + w - 5 };
    c.circle((nx + 1) as f32, y as f32, 3.5, 0x0A0A0C);
}

/// A dashed rounded outline (an empty slot).
pub fn dashed(c: &mut Canvas, x: i32, y: i32, w: i32, h: i32, r: f32, col: u32) {
    let ri = r as i32;
    let mut run = |x0: i32, y0: i32, x1: i32, y1: i32| {
        let (dx, dy) = ((x1 - x0).signum(), (y1 - y0).signum());
        let n = (x1 - x0).abs().max((y1 - y0).abs());
        let mut t = 0;
        while t < n {
            let e = (t + 8).min(n);
            c.line((x0 + dx * t) as f32, (y0 + dy * t) as f32, (x0 + dx * e) as f32, (y0 + dy * e) as f32, 2.0, col);
            t += 14;
        }
    };
    run(x + ri, y + 1, x + w - ri, y + 1);
    run(x + ri, y + h - 1, x + w - ri, y + h - 1);
    run(x + 1, y + ri, x + 1, y + h - ri);
    run(x + w - 1, y + ri, x + w - 1, y + h - ri);
    for (cx, cy) in [(x + ri, y + ri), (x + w - ri, y + ri), (x + ri, y + h - ri), (x + w - ri, y + h - ri)] {
        c.circle(cx as f32, cy as f32, 2.0, col);
    }
}
