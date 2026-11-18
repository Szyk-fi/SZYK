//! View 4, AURORA: curtains of light that follow the real sound (the eight bands of the output), and particles that the
//! two hands pull and swirl. A hand's height is its closeness, its colour its pitch; each hand trails a ribbon of where
//! it has been over the last two seconds. The particles' trails are a persistent layer that fades.

use super::live::*;
use super::model::*;
use super::ui::*;
use crate::apps::pedalboard::canvas::{mix, Canvas, Fnt};

const MAX_LIFE: f32 = 2.2;

fn anchor(h: usize, t: f32, v: f32) -> (f32, f32) {
    let x = if h == 0 { 0.26 } else { 0.74 } * PW as f32 + 22.0 * (t * 0.8 + h as f32 * 2.0).sin();
    let y = PH as f32 * (0.90 - 0.78 * v);
    (x, y)
}

pub fn update(vs: &mut Visuals, live: &Live, dt: f32) {
    fade(&mut vs.trail, 238);
    let t = vs.t;
    // emit
    for h in 0..2 {
        if !live.present[h] {
            continue;
        }
        let (ax, ay) = anchor(h, t, live.v[h]);
        let n = 2 + (live.v[h] * 5.0) as usize;
        for _ in 0..n {
            if vs.parts.len() >= MAX_PARTS {
                break;
            }
            let (a, r) = (vs.rand() * std::f32::consts::TAU, vs.rand() * 14.0);
            let hue = hue_of(live.semis[h]) + (vs.rand() - 0.5) * 0.1;
            let sp = 30.0 + vs.rand() * 60.0;
            let ang = vs.rand() * std::f32::consts::TAU;
            let lf = MAX_LIFE * (0.6 + 0.4 * vs.rand());
            vs.parts.push(Particle { x: ax + a.cos() * r, y: ay + a.sin() * r, vx: ang.cos() * sp, vy: ang.sin() * sp - 20.0, life: lf, hue });
        }
    }
    // the sound itself throws sparks up from the bottom
    let sparks = (live.level * 40.0).min(6.0) as usize;
    for _ in 0..sparks {
        if vs.parts.len() >= MAX_PARTS {
            break;
        }
        let x = vs.rand() * PW as f32;
        let hue = 0.42 + 0.3 * x / PW as f32;
        let vy = -40.0 - vs.rand() * 80.0;
        let (vx, lf) = ((vs.rand() - 0.5) * 20.0, 1.2 + vs.rand());
        vs.parts.push(Particle { x, y: PH as f32 - 4.0, vx, vy, life: lf, hue });
    }
    // move
    let anchors: [Option<(f32, f32, f32)>; 2] = std::array::from_fn(|h| if live.present[h] { let (x, y) = anchor(h, t, live.v[h]); Some((x, y, live.v[h])) } else { None });
    let mut i = 0;
    while i < vs.parts.len() {
        let p = &mut vs.parts[i];
        p.life -= dt;
        if p.life <= 0.0 {
            vs.parts.swap_remove(i);
            continue;
        }
        let ang = ((p.x * 0.011 + t * 0.5).sin() + (p.y * 0.013 - t * 0.4).cos()) * 3.0;
        p.vx += ang.cos() * 36.0 * dt;
        p.vy += ang.sin() * 36.0 * dt;
        for a in anchors.iter().flatten() {
            let (dx, dy) = (a.0 - p.x, a.1 - p.y);
            let r = (dx * dx + dy * dy).sqrt() + 28.0;
            let f = 5200.0 * (0.4 + a.2) / (r * r);
            p.vx += (dx / r * f + (-dy / r) * f * 0.8) * dt * 60.0 * 0.5;
            p.vy += (dy / r * f + (dx / r) * f * 0.8) * dt * 60.0 * 0.5;
        }
        let drag = (1.0 - 1.6 * dt).max(0.0);
        p.vx *= drag;
        p.vy *= drag;
        p.x += p.vx * dt;
        p.y += p.vy * dt;
        let lf = (p.life / MAX_LIFE).clamp(0.0, 1.0);
        let (x, y, hue) = (p.x, p.y, p.hue);
        glow(&mut vs.trail, x, y, 3.0 + 4.0 * lf, hsv(hue, 0.7, 1.0), 0.30 * lf.sqrt());
        i += 1;
    }
}

fn band_at(bands: &[f32; 8], u: f32) -> f32 {
    let f = (u.clamp(0.0, 1.0) * 7.0).min(6.999);
    let i = f as usize;
    let t = f - i as f32;
    bands[i] * (1.0 - t) + bands[i + 1] * t
}

pub fn paint(vs: &mut Visuals, c: &mut Canvas, live: &Live, bars: &Bars) {
    let t = vs.t;
    // stars
    for (i, s) in vs.stars.iter().enumerate() {
        let tw = 0.5 + 0.5 * (t * (0.7 + (i % 5) as f32 * 0.31) + i as f32).sin();
        glow(c, s[0], PY as f32 + s[1], 2.4 + s[2], 0xCFE6FF, 0.20 + 0.25 * tw * s[2]);
    }
    // the curtains
    let xs = [
        if live.present[0] { Some(anchor(0, t, live.v[0]).0) } else { None },
        if live.present[1] { Some(anchor(1, t, live.v[1]).0) } else { None },
    ];
    for x in (0..PW).step_by(4) {
        let u = x as f32 / PW as f32;
        let mut e = 0.40 + 2.2 * band_at(&live.bands, u).min(0.5) + 0.07 * (u * 20.0 + t).sin();
        let mut tint = [0.0f32; 2];
        for h in 0..2 {
            if let Some(ax) = xs[h] {
                let g = (-((x as f32 - ax) / 95.0).powi(2)).exp();
                e += g * 1.1 * live.v[h];
                tint[h] = g;
            }
        }
        let yb = PY as f32 + PH as f32 * 0.72 + 22.0 * (x as f32 * 0.011 + t * 0.35).sin() + 13.0 * (x as f32 * 0.027 - t * 0.6).sin();
        let hgt = 36.0 + 150.0 * e.min(1.25);
        let ts = tint[0] + tint[1];
        let tint_rgb = if ts > 0.02 { hsv((hue_of(live.semis[0]) * tint[0] + hue_of(live.semis[1]) * tint[1]) / ts, 0.6, 1.0) } else { 0x2CFF9C };
        let mut j = 0.0;
        while j < hgt {
            let uu = j / hgt;
            let a = (1.0 - uu).powf(1.4) * (0.11 + 0.15 * e.min(1.2)) * (0.6 + 0.4 * ((x as f32) * 0.05 + t * 0.9).sin().abs());
            let col = mix(mix(0x2CFF9C, tint_rgb, ts.min(1.0) * 0.7), 0x6A4CFF, uu.powf(0.8));
            let y = (yb - j) as i32;
            for dx in 0..4 {
                addp(c, x + dx, y, col, a);
                addp(c, x + dx, y + 1, col, a);
            }
            j += 2.0;
        }
    }
    add_layer(c, &vs.trail, 0, PY);
    // the hands: ribbons of where they have been, and the lights that pull the particles
    for h in 0..2 {
        let mut prev: Option<(f32, f32)> = None;
        for age in (0..120).step_by(3) {
            let (v, semis) = vs.hist[h].ago(age);
            if v < 0.0 {
                prev = None;
                continue;
            }
            let dir = if h == 0 { 1.0 } else { -1.0 };
            let x = anchor(h, t, v).0 + dir * age as f32 * 1.9;
            let y = PY as f32 + anchor(h, t, v).1 + 4.0 * (age as f32 * 0.2 + t * 2.0).sin();
            if let Some((px, py)) = prev {
                soft_line(c, px, py, x, y, 2.0, hsv(hue_of(semis), 0.7, 1.0), 0.6 * (1.0 - age as f32 / 120.0));
            }
            prev = Some((x, y));
        }
        if live.present[h] {
            let (ax, ay) = anchor(h, t, live.v[h]);
            let col = hsv(hue_of(live.semis[h]), 0.6, 1.0);
            glow(c, ax, PY as f32 + ay, 60.0, col, 0.22);
            glow(c, ax, PY as f32 + ay, 20.0, col, 0.7);
            glow(c, ax, PY as f32 + ay, 7.0, 0xFFFFFF, 0.9);
            let tag = if bars.pitch_hand == h || live.mode == 1 { bars.note[h].clone() } else { format!("{}%", ((1.0 - live.v[h]) * 100.0).round() as i32) };
            label(c, &tag, ax as i32, PY + ay as i32 - 36, Fnt::M, 0xFFFFFF, 0);
        }
    }
}
