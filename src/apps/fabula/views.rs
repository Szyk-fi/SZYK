//! Fabula's six pictures of a pattern. Each is painted into its own canvas (the plot area) from the real pattern and the real
//! transport position: nothing here is invented, and the playhead is exactly where the audio thread is.
//!
//! TERRAIN (a piano roll with a minimap), SPIRAL (a spiral of beads, with the polyrhythm as polygons), STARS (notes as a
//! constellation), LAB (how the pattern was made), FALL (what plays next, falling onto the keys) and HEAT (where the notes are).
//! Black ground, flat fills and layered translucent discs for light (the software renderer draws no shadows or gradients).

use super::gens::GenInfo;
use super::model::*;
use super::ui::*;
use crate::apps::pedalboard::canvas::{mix, Canvas, Fnt};

pub const LANE_RGB: [u32; 4] = [0xFFB347, 0x6CC4FF, 0xC59BFF, 0x7CE38B];
const ROMAN: [&str; 8] = ["I", "II", "III", "IV", "V", "VI", "VII", "VIII"];

/// Everything a view needs.
pub struct VD<'a> {
    pub pat: &'a Pattern,
    pub info: &'a GenInfo,
    pub spec: &'a Spec,
    /// The loop position in ticks.
    pub pos: f32,
    pub running: bool,
    pub t: f32,
    /// The left edge of the terrain in ticks, and how many ticks it shows.
    pub scroll: f32,
    pub span: f32,
    pub lane: usize,
    pub lane_on: [bool; 4],
    /// The step cursor (lane, tick, pitch) a touch put on the terrain.
    pub cursor: Option<(usize, u32, u8)>,
}

fn hash(a: u32) -> f32 {
    let mut x = a.wrapping_mul(0x9E37_79B1) ^ 0x85EB_CA6B;
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    (x & 0xFFFF) as f32 / 65535.0
}

pub fn lane_rgb(l: u8) -> u32 {
    LANE_RGB[(l & 3) as usize]
}

/// The pitch range of the melodic lanes (0 to 2), padded, at least an octave.
pub fn pitch_range(p: &Pattern) -> (u8, u8) {
    let mut lo = 127u8;
    let mut hi = 0u8;
    for n in p.notes.iter().filter(|n| n.lane < 3) {
        lo = lo.min(n.p);
        hi = hi.max(n.p);
    }
    if hi < lo {
        return (48, 72);
    }
    let lo = lo.saturating_sub(2);
    let mut hi = hi.saturating_add(2).min(127);
    if hi - lo < 12 {
        hi = (lo + 12).min(127);
    }
    (lo, hi)
}

fn drum_row(p: u8) -> usize {
    match p {
        35 | 36 => 0,
        37 | 38 | 39 | 40 => 1,
        42 | 44 | 46 => 2,
        _ => 3,
    }
}

fn sounding(n: &Note, pos: f32, len: u32) -> f32 {
    // how far into the note the playhead is (0..1), or -1 when it is not inside
    let rel = (pos - n.t as f32).rem_euclid(len.max(1) as f32);
    if rel < n.d as f32 {
        rel / n.d.max(1) as f32
    } else {
        -1.0
    }
}

/// How recently the playhead passed `t` (1 just now, falling to 0), wrapping the loop.
fn after_glow(pos: f32, t: f32, len: u32, tau: f32) -> f32 {
    let dist = (pos - t).rem_euclid(len.max(1) as f32);
    (-dist / tau.max(1.0)).exp()
}

fn chord_name(ch: &Chord) -> String {
    format!("{}{}", ROMAN[(ch.deg as usize).min(7)], if ch.seventh { "7" } else { "" })
}

fn panel(c: &mut Canvas, x: i32, y: i32, w: i32, h: i32, title: &str) {
    c.rrect_line(x, y, w, h, 8.0, 1.0, mix(0x000000, DIM, 0.35));
    label(c, title, x + 8, y + 4, Fnt::M, DIM, -1);
}

pub fn paint(c: &mut Canvas, view: usize, d: &VD) {
    c.fill(BG);
    match view {
        0 => terrain(c, d),
        1 => spiral(c, d),
        2 => stars(c, d),
        3 => lab(c, d),
        4 => fall(c, d),
        _ => heat_view(c, d),
    }
    if d.pat.notes.is_empty() {
        label(c, "NOTHING YET: PRESS GENERATE", c.w / 2, c.h / 2 - 8, Fnt::L, DIM, 0);
    }
}

// ---------------------------------------------------------------------------------------------- terrain

/// The terrain's geometry, shared with the touch code so a tap lands on the note it shows.
pub struct TerrainGeo {
    pub top: i32,
    pub roll_h: i32,
    pub drum_y: i32,
    pub drum_h: i32,
    pub lo: u8,
    pub hi: u8,
}

pub fn terrain_geo(p: &Pattern, h: i32) -> TerrainGeo {
    let small = h < 200;
    let top = if small { 28 } else { 52 };
    let has_drums = p.notes.iter().any(|n| n.lane == 3);
    let drum_h = if has_drums { if small { 24 } else { 52 } } else { 0 };
    let (lo, hi) = pitch_range(p);
    let roll_h = h - top - drum_h - 6;
    TerrainGeo { top, roll_h, drum_y: top + roll_h + 4, drum_h, lo, hi }
}

fn tx(d: &VD, t: f32, w: i32) -> f32 {
    (t - d.scroll) / d.span.max(1.0) * w as f32
}

pub fn terrain(c: &mut Canvas, d: &VD) {
    let (w, h) = (c.w, c.h);
    let p = d.pat;
    let g = terrain_geo(p, h);
    let len = p.len.max(1) as f32;
    // minimap of the whole loop
    let (mx, mw, mh) = (8, w - 16, 22);
    c.rrect_line(mx, 2, mw, mh, 4.0, 1.0, mix(0x000000, DIM, 0.3));
    for n in &p.notes {
        let x = mx as f32 + 2.0 + n.t as f32 / len * (mw - 4) as f32;
        let y = if n.lane == 3 { 2.0 + mh as f32 - 4.0 } else { 4.0 + (1.0 - (n.p.saturating_sub(g.lo)) as f32 / (g.hi - g.lo).max(1) as f32) * (mh - 8) as f32 };
        c.rect(x as i32, y as i32, 2, 2, mix(0x000000, lane_rgb(n.lane), 0.8));
    }
    let (v0, v1) = (mx as f32 + 2.0 + d.scroll / len * (mw - 4) as f32, mx as f32 + 2.0 + (d.scroll + d.span).min(len) / len * (mw - 4) as f32);
    c.rrect_line(v0 as i32, 3, ((v1 - v0) as i32).max(6), mh - 2, 3.0, 1.4, INK);
    let ph = mx as f32 + 2.0 + d.pos / len * (mw - 4) as f32;
    c.rect(ph as i32, 2, 2, mh, ACCENT);
    // bar and step lines
    let bar = p.bar.max(1) as f32;
    let step = p.step.max(1) as f32;
    let first = (d.scroll / step).floor().max(0.0) as u32;
    let mut k = first;
    while (k as f32 * step) < d.scroll + d.span + step && (k as f32) * step <= len {
        let t = k as f32 * step;
        let x = tx(d, t, w) as i32;
        if (t % bar).abs() < 0.5 {
            c.rect(x, g.top, 2, g.roll_h + g.drum_h + 4, mix(0x000000, INK, 0.28));
            if g.top > 40 {
                label(c, &format!("{}", (t / bar) as u32 + 1), x + 4, g.top - 18, Fnt::M, DIM, -1);
            }
        } else if d.span / step < 160.0 {
            c.rect(x, g.top, 1, g.roll_h + g.drum_h + 4, mix(0x000000, INK, 0.07));
        }
        k += 1;
    }
    // chord labels
    for ch in &d.info.chords {
        let x = tx(d, ch.t as f32, w);
        if g.top > 40 && x > -80.0 && x < w as f32 {
            label(c, &chord_name(ch), x as i32 + 4, g.top - 34, Fnt::M, mix(0x000000, LANE_RGB[2], 0.95), -1);
        }
    }
    // pitch rows: octave Cs
    let rows = (g.hi - g.lo + 1) as f32;
    let row_h = g.roll_h as f32 / rows;
    for pc in g.lo..=g.hi {
        if pc % 12 == 0 {
            let y = g.top as f32 + g.roll_h as f32 - (pc - g.lo) as f32 * row_h;
            c.rect(0, y as i32, w, 1, mix(0x000000, INK, 0.10));
            label(c, &crate::util::note_name(pc as i32), w - 6, y as i32 - 16, Fnt::M, mix(0x000000, DIM, 0.8), 1);
        }
    }
    // playhead trail
    let px = tx(d, d.pos, w);
    if d.running {
        for k in 1..18 {
            let a = 0.10 * (1.0 - k as f32 / 18.0);
            c.rect((px - k as f32 * 3.0) as i32, g.top, 3, g.roll_h + g.drum_h + 4, mix(0x000000, ACCENT, a * 2.0));
        }
    }
    // notes
    let mut ridge = Canvas::new(w as usize, h as usize);
    ridge.fill(0x000000);
    for n in &p.notes {
        if !d.lane_on[(n.lane & 3) as usize] {
            continue;
        }
        let x0 = tx(d, n.t as f32, w);
        let x1 = tx(d, n.end() as f32, w);
        if x1 < -20.0 || x0 > w as f32 + 20.0 {
            continue;
        }
        let col = lane_rgb(n.lane);
        let vel = n.v as f32 / 127.0;
        let live = if d.running { sounding(n, d.pos, p.len) } else { -1.0 };
        let boost = if live >= 0.0 { 1.0 } else { after_glow(d.pos, n.t as f32, p.len, 60.0) * if d.running { 0.5 } else { 0.0 } };
        let ww = ((x1 - x0) as i32 - 1).max(3);
        let (y, hh) = if n.lane == 3 {
            let r = drum_row(n.p) as f32;
            (g.drum_y as f32 + r * (g.drum_h as f32 / 4.0), (g.drum_h as f32 / 4.0 - 3.0).max(4.0))
        } else {
            (g.top as f32 + g.roll_h as f32 - (n.p.saturating_sub(g.lo) as f32 + 1.0) * row_h, (row_h - 2.0).clamp(4.0, 22.0))
        };
        let a = (0.35 + 0.65 * vel + boost * 0.4).min(1.0);
        if n.lane != 3 {
            // the ridge below the note: a faint column to the floor
            ridge.rect(x0 as i32, (y + hh) as i32, ww, (g.top + g.roll_h) - (y + hh) as i32, mix(0x000000, col, 0.16 * vel));
        }
        c.rrect_a(x0 as i32, y as i32, ww, hh as i32, (hh / 2.0).min(6.0), col, a);
        if n.prob < 100 {
            c.rrect_line(x0 as i32, y as i32, ww, hh as i32, (hh / 2.0).min(6.0), 1.0, INK);
        }
        if vel > 0.55 || boost > 0.2 {
            glow(c, x0 + ww as f32 * 0.5, y + hh * 0.5, 8.0 + vel * 12.0 + boost * 10.0, col, 0.10 + 0.12 * boost);
        }
    }
    add_layer(c, &ridge, 0, 0);
    // past the end of a short loop: dark, with a mark where the loop turns round
    let xe = tx(d, len, w);
    if xe < w as f32 {
        c.rect_a(xe as i32, g.top, w - xe as i32, g.roll_h + g.drum_h + 4, 0x000000, 0.75);
        let mut y = g.top;
        while y < g.top + g.roll_h + g.drum_h {
            c.rect(xe as i32, y, 2, 6, mix(0x000000, ACCENT, 0.6));
            y += 12;
        }
        label(c, "LOOP", xe as i32 + 6, g.top + 4, Fnt::M, mix(0x000000, ACCENT, 0.8), -1);
    }
    if d.running {
        c.rect(px as i32, g.top - 4, 2, g.roll_h + g.drum_h + 8, ACCENT);
        glow(c, px, g.top as f32, 14.0, ACCENT, 0.2);
    }
    if let Some((l, t, pitch)) = d.cursor {
        let x = tx(d, t as f32, w);
        let y = if l == 3 { g.drum_y as f32 + drum_row(pitch) as f32 * (g.drum_h as f32 / 4.0) } else { g.top as f32 + g.roll_h as f32 - (pitch.saturating_sub(g.lo) as f32 + 1.0) * row_h };
        c.rrect_line(x as i32 - 2, y as i32 - 2, ((p.step as f32 / d.span * w as f32) as i32).max(10), (row_h as i32).clamp(8, 24) + 4, 4.0, 1.4, INK);
    }
    // lane legend
    if g.drum_h > 0 {
        for (i, n) in ["KICK", "SNARE", "HAT", "PERC"].iter().enumerate() {
            label(c, n, 6, g.drum_y + i as i32 * (g.drum_h / 4) - 1, Fnt::S, mix(0x000000, DIM, 0.8), -1);
        }
    }
}

// ---------------------------------------------------------------------------------------------- spiral

pub fn spiral(c: &mut Canvas, d: &VD) {
    let (w, h) = (c.w as f32, c.h as f32);
    let p = d.pat;
    let len = p.len.max(1) as f32;
    let (cx, cy) = (w * 0.5, h * 0.5);
    let rmax = (w.min(h) * 0.5 - 14.0).max(40.0);
    let rmin = 58.0f32.min(rmax * 0.4);
    let unit = (p.bar.min(p.len)).max(1) as f32;
    let at = |t: f32| -> (f32, f32, f32) {
        let a = std::f32::consts::TAU * t / unit;
        let r = rmin + (rmax - rmin) * (t / len).clamp(0.0, 1.0);
        (cx + r * a.sin(), cy - r * a.cos(), a)
    };
    // the guide spiral
    let steps = (len / unit * 72.0).ceil().clamp(24.0, 1200.0) as i32;
    let mut prev = at(0.0);
    for k in 1..=steps {
        let cur = at(len * k as f32 / steps as f32);
        soft_line(c, prev.0, prev.1, cur.0, cur.1, 0.8, DIM, 0.28);
        prev = cur;
    }
    // bar marks
    let nb = (len / p.bar.max(1) as f32).ceil() as i32;
    for k in 0..nb.min(16) {
        let (x, y, _) = at(k as f32 * p.bar as f32);
        glow(c, x, y, 5.0, INK, 0.08);
    }
    // polyrhythm polygons in the middle
    let phase = (d.pos % p.bar.max(1) as f32) / p.bar.max(1) as f32;
    for (k, &n) in d.info.poly.iter().enumerate().take(5) {
        let n = n.clamp(2, 12) as usize;
        let rr = rmin * 0.86 - k as f32 * 9.0;
        if rr < 8.0 {
            break;
        }
        let col = [0xFF8FB8, 0x7CE38B, 0x6CC4FF, 0xFFE06B, 0xC59BFF][k % 5];
        let pt = |i: usize| {
            let a = std::f32::consts::TAU * i as f32 / n as f32;
            (cx + rr * a.sin(), cy - rr * a.cos())
        };
        for i in 0..n {
            let (a, b) = (pt(i), pt((i + 1) % n));
            soft_line(c, a.0, a.1, b.0, b.1, 0.9, col, 0.35);
        }
        for i in 0..n {
            let (x, y) = pt(i);
            let ph = (phase * n as f32 - i as f32).rem_euclid(n as f32);
            let lit = if d.running { (-ph * 2.4).exp() } else { 0.0 };
            glow(c, x, y, 4.0 + 7.0 * lit, col, 0.18 + 0.5 * lit);
        }
    }
    // beads
    let gap = (rmax - rmin) / (len / unit).max(1.0);
    for n in &p.notes {
        if !d.lane_on[(n.lane & 3) as usize] {
            continue;
        }
        let (x, y, a) = at(n.t as f32);
        let off = if n.lane == 3 { 0.0 } else { ((n.p as f32 - 60.0) / 24.0).clamp(-0.5, 0.5) * gap.min(14.0) };
        let (x, y) = (x + off * a.sin(), y - off * a.cos());
        let col = lane_rgb(n.lane);
        let vel = n.v as f32 / 127.0;
        let live = if d.running { sounding(n, d.pos, p.len) } else { -1.0 };
        let hot = if live >= 0.0 { 1.0 } else { after_glow(d.pos, n.t as f32, p.len, 50.0) * if d.running { 1.0 } else { 0.0 } };
        let r = 2.0 + vel * 3.0 + hot * 2.5;
        glow(c, x, y, r * 3.2, col, 0.10 + 0.2 * hot);
        c.circle(x, y, r, mix(0x000000, col, 0.55 + 0.45 * vel.max(hot)));
        // the note's length as a short arc
        let end = (n.t + n.d).min(p.len);
        let (x2, y2, _) = at(end as f32);
        if (x2 - x).abs() + (y2 - y).abs() > 6.0 {
            soft_line(c, x, y, x2, y2, 1.0, col, 0.25);
        }
    }
    // the playhead
    let (px, py, a) = at(d.pos);
    if d.running {
        soft_line(c, cx + rmin * 0.2 * a.sin(), cy - rmin * 0.2 * a.cos(), cx + (rmax + 8.0) * a.sin(), cy - (rmax + 8.0) * a.cos(), 1.0, ACCENT, 0.22);
        for k in 1..26 {
            let t = (d.pos - k as f32 * unit / 120.0).rem_euclid(len);
            let (x, y, _) = at(t);
            glow(c, x, y, 5.0, ACCENT, 0.14 * (1.0 - k as f32 / 26.0));
        }
    }
    glow(c, px, py, 16.0, ACCENT, if d.running { 0.35 } else { 0.15 });
    c.circle(px, py, 3.0, INK);
    label(c, &format!("{} BARS", p.bars()), 8, 4, Fnt::M, DIM, -1);
}

// ---------------------------------------------------------------------------------------------- stars

pub fn stars(c: &mut Canvas, d: &VD) {
    let (w, h) = (c.w as f32, c.h as f32);
    let p = d.pat;
    let len = p.len.max(1) as f32;
    // the dust: fixed, faint, twinkling
    for i in 0..110u32 {
        let (x, y) = (hash(i * 3 + 1) * w, hash(i * 3 + 2) * h);
        let tw = 0.5 + 0.5 * (d.t * (0.6 + hash(i * 3 + 3) * 1.4) + i as f32).sin();
        c.put(x as i32, y as i32, INK, 0.12 + 0.2 * tw);
    }
    let (lo, hi) = pitch_range(p);
    let (pad, top, bot) = (28.0, 36.0, h - 70.0);
    let pos = |n: &Note| -> (f32, f32) {
        let x = pad + n.t as f32 / len * (w - 2.0 * pad);
        let y = if n.lane == 3 { h - 36.0 + drum_row(n.p) as f32 * 7.0 } else { bot - (n.p.saturating_sub(lo) as f32 / (hi - lo).max(1) as f32) * (bot - top) };
        (x, y)
    };
    // the lines: the lead's path, the bass's path, and each chord as a small polygon
    for lane in [0usize, 1] {
        let ns = p.lane_notes(lane);
        for pair in ns.windows(2) {
            let (a, b) = (pos(&pair[0]), pos(&pair[1]));
            let live = if d.running { after_glow(d.pos, pair[1].t as f32, p.len, 70.0) } else { 0.0 };
            soft_line(c, a.0, a.1, b.0, b.1, 0.9, LANE_RGB[lane], 0.14 + 0.35 * live);
        }
    }
    let ch = p.lane_notes(2);
    let mut i = 0;
    while i < ch.len() {
        let mut j = i;
        while j + 1 < ch.len() && ch[j + 1].t == ch[i].t {
            j += 1;
        }
        for a in i..=j {
            for b in a + 1..=j {
                let (pa, pb) = (pos(&ch[a]), pos(&ch[b]));
                soft_line(c, pa.0, pa.1, pb.0, pb.1, 0.8, LANE_RGB[2], 0.16);
            }
        }
        i = j + 1;
    }
    for n in &p.notes {
        if !d.lane_on[(n.lane & 3) as usize] {
            continue;
        }
        let (x, y) = pos(n);
        let col = lane_rgb(n.lane);
        let vel = n.v as f32 / 127.0;
        let live = if d.running { sounding(n, d.pos, p.len) } else { -1.0 };
        let hot = if live >= 0.0 { 1.0 } else if d.running { after_glow(d.pos, n.t as f32, p.len, 90.0) } else { 0.0 };
        let tw = 0.85 + 0.15 * (d.t * 2.0 + n.t as f32).sin();
        let r = (1.8 + vel * 3.2) * tw + hot * 2.0;
        glow(c, x, y, r * 4.0 + hot * 14.0, col, 0.08 + 0.22 * hot);
        let spike = r * 3.0 + hot * 10.0;
        soft_line(c, x - spike, y, x + spike, y, 0.8, col, 0.25 + 0.4 * hot);
        soft_line(c, x, y - spike, x, y + spike, 0.8, col, 0.25 + 0.4 * hot);
        c.circle(x, y, r, mix(col, INK, 0.5 + 0.4 * hot));
    }
    if d.running {
        let x = pad + d.pos / len * (w - 2.0 * pad);
        c.rect(x as i32, 28, 1, (h - 56.0) as i32, mix(0x000000, ACCENT, 0.5));
        glow(c, x, 28.0, 12.0, ACCENT, 0.25);
    }
    label(c, &format!("{} NOTES", p.notes.len()), 8, 4, Fnt::M, DIM, -1);
}

// ---------------------------------------------------------------------------------------------- the lab

pub fn lab(c: &mut Canvas, d: &VD) {
    let (w, h) = (c.w, c.h);
    let p = d.pat;
    let bar = p.bar.max(1) as f32;
    let cur_bar = (d.pos / bar) as usize;
    let (pw, ph) = ((w - 24) / 3, (h - 12) / 2);
    // 1: the Euclidean rhythm
    let (x0, y0) = (4, 2);
    panel(c, x0, y0, pw, ph, "EUCLID");
    let eu = &d.info.euclid;
    if let Some(&(k, n, rot)) = eu.get(cur_bar % eu.len().max(1)) {
        let n = n.clamp(1, 32);
        let (cx, cy) = ((x0 + pw / 2) as f32, (y0 + ph / 2 + 10) as f32);
        let r = (ph as f32 * 0.5 - 28.0).min(pw as f32 * 0.4);
        let hits = super::theory::euclid(k, n, rot);
        let pt = |i: usize| {
            let a = std::f32::consts::TAU * i as f32 / n as f32;
            (cx + r * a.sin(), cy - r * a.cos())
        };
        let on: Vec<usize> = (0..n as usize).filter(|&i| hits.get(i).copied().unwrap_or(false)).collect();
        for i in 0..n as usize {
            let (x, y) = pt(i);
            c.circle(x, y, 1.6, mix(0x000000, DIM, 0.7));
        }
        for (a, &i) in on.iter().enumerate() {
            let j = on[(a + 1) % on.len()];
            let (pa, pb) = (pt(i), pt(j));
            soft_line(c, pa.0, pa.1, pb.0, pb.1, 1.0, LANE_RGB[3], 0.3);
        }
        let phase = (d.pos % bar) / bar * n as f32;
        for &i in &on {
            let (x, y) = pt(i);
            let lit = if d.running { (-(phase - i as f32).rem_euclid(n as f32) * 1.6).exp() } else { 0.0 };
            glow(c, x, y, 6.0 + 8.0 * lit, LANE_RGB[3], 0.25 + 0.4 * lit);
            c.circle(x, y, 3.0, INK);
        }
        label(c, &format!("E({k},{n}) TURN {rot}"), x0 + pw / 2, y0 + ph - 20, Fnt::M, INK, 0);
    } else {
        label(c, "NOT USED BY THIS PATTERN", x0 + pw / 2, y0 + ph / 2, Fnt::M, DIM, 0);
    }
    // 2: the automaton
    let x1 = x0 + pw + 8;
    panel(c, x1, y0, pw, ph, &format!("AUTOMATON {}", if d.info.ca.is_empty() { String::new() } else { super::theory::rule_name(d.info.ca_rule).to_string() }));
    if !d.info.ca.is_empty() {
        let rows = d.info.ca.len().min(16);
        let cols = d.info.ca.iter().map(|r| r.len()).max().unwrap_or(1).clamp(1, 48);
        let cell = (((pw - 16) / cols as i32).min((ph - 36) / rows as i32)).clamp(3, 14);
        let (ox, oy) = (x1 + (pw - cell * cols as i32) / 2, y0 + 26);
        for (ry, row) in d.info.ca.iter().take(rows).enumerate() {
            let cur = ry == cur_bar % rows;
            for (cx, &on) in row.iter().take(cols).enumerate() {
                let (x, y) = (ox + cx as i32 * cell, oy + ry as i32 * cell);
                if on {
                    c.rect(x, y, cell - 1, cell - 1, mix(0x000000, LANE_RGB[0], if cur { 1.0 } else { 0.6 }));
                } else {
                    c.rect(x, y, cell - 1, cell - 1, 0x0A0A0A);
                }
            }
            if cur {
                c.rrect_line(ox - 2, oy + ry as i32 * cell - 1, cell * cols as i32 + 3, cell + 1, 2.0, 1.0, INK);
            }
        }
    } else {
        label(c, "NOT USED BY THIS PATTERN", x1 + pw / 2, y0 + ph / 2, Fnt::M, DIM, 0);
    }
    // 3: the Markov chain
    let x2 = x1 + pw + 8;
    panel(c, x2, y0, pw, ph, "MARKOV");
    if let Some(m) = &d.info.markov {
        let n = m.n.clamp(1, 12);
        let cell = ((ph - 52) / n as i32).min((pw - 40) / n as i32).clamp(6, 22);
        let (ox, oy) = (x2 + (pw - cell * n as i32) / 2 + 8, y0 + 28);
        let mut top = 0.0f32;
        for r in 0..n {
            for q in 0..n {
                top = top.max(m.m[r][q]);
            }
        }
        for r in 0..n {
            let sum: f32 = m.m[r][..n].iter().sum::<f32>().max(1e-6);
            for q in 0..n {
                let v = m.m[r][q] / sum;
                c.rect(ox + q as i32 * cell, oy + r as i32 * cell, cell - 1, cell - 1, mix(0x0A0A0A, 0xFF8FB8, (v * 2.5).min(1.0)));
            }
            label(c, &format!("{}", r + 1), ox - 10, oy + r as i32 * cell + (cell - 16) / 2, Fnt::S, DIM, 1);
        }
        for &(a, b) in d.info.markov_path.iter().take(64) {
            let (a, b) = ((a as usize).min(n - 1), (b as usize).min(n - 1));
            c.rect(ox + b as i32 * cell + cell / 2 - 1, oy + a as i32 * cell + cell / 2 - 1, 3, 3, INK);
        }
        label(c, "FROM (DOWN) TO (ACROSS)", x2 + pw / 2, y0 + ph - 20, Fnt::M, DIM, 0);
    } else {
        label(c, "NOT USED BY THIS PATTERN", x2 + pw / 2, y0 + ph / 2, Fnt::M, DIM, 0);
    }
    // 4: the tension curve
    let y1 = y0 + ph + 8;
    panel(c, x0, y1, pw, ph, "TENSION");
    let tn = &d.info.tension;
    if !tn.is_empty() {
        let (gx, gy, gw, gh) = (x0 + 12, y1 + 28, pw - 24, ph - 56);
        let nb = tn.len();
        let bw = gw as f32 / nb as f32;
        let mut prev: Option<(f32, f32)> = None;
        for (i, &v) in tn.iter().enumerate() {
            let x = gx as f32 + (i as f32 + 0.5) * bw;
            let y = gy as f32 + gh as f32 * (1.0 - v.clamp(0.0, 1.0));
            let cur = i == cur_bar % nb;
            c.rect((x - bw * 0.35) as i32, y as i32, (bw * 0.7).max(2.0) as i32, (gy + gh) - y as i32, mix(0x000000, LANE_RGB[0], if cur { 0.55 } else { 0.2 }));
            if let Some(pv) = prev {
                soft_line(c, pv.0, pv.1, x, y, 1.2, ACCENT, 0.7);
            }
            prev = Some((x, y));
            glow(c, x, y, 5.0, ACCENT, if cur { 0.5 } else { 0.2 });
        }
        label(c, TENSIONS[d.spec.g(P_TENS) as usize % 6], x0 + pw / 2, y1 + ph - 20, Fnt::M, INK, 0);
    }
    // 5: the motif tree
    let wide = pw * 2 + 8;
    panel(c, x1, y1, wide, ph, "MOTIFS");
    let rows = d.info.motif.len().min(8);
    if rows == 0 {
        label(c, "NO MOTIFS: THIS ENGINE DOES NOT USE THEM", x1 + wide / 2, y1 + ph / 2, Fnt::M, DIM, 0);
    }
    let rh = ((ph - 34) / rows.max(1) as i32).clamp(14, 22);
    for (r, m) in d.info.motif.iter().take(rows).enumerate() {
        let y = y1 + 28 + r as i32 * rh;
        let cur = m.bar == cur_bar;
        label(c, &format!("{}", m.bar + 1), x1 + 24, y, Fnt::M, if cur { INK } else { DIM }, 1);
        let lab: String = m.label.chars().take(22).collect();
        label(c, &lab, x1 + 34, y, Fnt::M, if cur { ACCENT } else { DIM }, -1);
        let (gx, gw) = (x1 + 232, wide - 252);
        let span = m.notes.iter().map(|n| n.off + n.dur).max().unwrap_or(1).max(1) as f32;
        for n in &m.notes {
            let x = gx as f32 + n.off as f32 / span * gw as f32;
            let wd = (n.dur as f32 / span * gw as f32 - 1.0).max(2.0);
            let y = y as f32 + 8.0 - n.step as f32 * 1.4;
            c.rect(x as i32, y as i32, wd as i32, 3, mix(0x000000, LANE_RGB[0], if cur { 1.0 } else { 0.6 }));
        }
        if m.repeat_of.is_some() {
            label(c, "=", gx - 14, y, Fnt::M, mix(0x000000, INK, 0.6), 0);
        }
    }
}

// ---------------------------------------------------------------------------------------------- fall

pub fn fall(c: &mut Canvas, d: &VD) {
    let (w, h) = (c.w as f32, c.h as f32);
    let p = d.pat;
    let len = p.len.max(1) as f32;
    let (lo, hi) = pitch_range(p);
    let window = (p.bar.max(1) as f32 * 1.0).min(len).max(p.step as f32 * 4.0).min(len);
    let line_y = h - 44.0;
    let top = 6.0;
    let span = (hi - lo + 1) as f32;
    let col_w = (w - 20.0) / span;
    let kx = |pitch: u8| 10.0 + (pitch.saturating_sub(lo)) as f32 * col_w;
    // the lanes' columns, faint
    for pc in lo..=hi {
        if pc % 12 == 0 {
            c.rect(kx(pc) as i32, top as i32, 1, (line_y - top) as i32, mix(0x000000, INK, 0.1));
        }
    }
    for n in &p.notes {
        if n.lane == 3 || !d.lane_on[(n.lane & 3) as usize] {
            continue;
        }
        let rel = (n.t as f32 - d.pos).rem_euclid(len);
        // the part still to come, and the part that is sounding now
        let (r0, r1) = if rel > len - n.d as f32 && d.running { (rel - len, rel - len + n.d as f32) } else { (rel, rel + n.d as f32) };
        if r0 > window {
            continue;
        }
        let y_of = |r: f32| line_y - r / window * (line_y - top);
        let (ya, yb) = (y_of(r1.min(window)), y_of(r0.max(-8.0)));
        let col = lane_rgb(n.lane);
        let vel = n.v as f32 / 127.0;
        let near = (1.0 - (r0.max(0.0) / window)).clamp(0.2, 1.0);
        let x = kx(n.p);
        c.rrect_a(x as i32, ya as i32, (col_w as i32).clamp(4, 40) - 1, ((yb - ya) as i32).max(4), 3.0, col, (0.3 + 0.6 * vel) * near);
        if r0 < 24.0 {
            glow(c, x + col_w * 0.5, yb.min(line_y), 10.0 + vel * 10.0, col, 0.2 * near);
        }
    }
    // drums as small dots in the lower band by kind
    for n in p.notes.iter().filter(|n| n.lane == 3) {
        let rel = (n.t as f32 - d.pos).rem_euclid(len);
        if rel > window {
            continue;
        }
        let y = line_y - rel / window * (line_y - top);
        let x = 20.0 + drum_row(n.p) as f32 * 14.0;
        glow(c, x, y, 5.0 + n.v as f32 / 127.0 * 4.0, LANE_RGB[3], 0.3);
        c.circle(x, y, 2.5, INK);
    }
    // the line and the keys
    glow(c, w / 2.0, line_y, w * 0.5, ACCENT, 0.05);
    c.rect(0, line_y as i32, w as i32, 2, ACCENT);
    for pc in lo..=hi {
        let black = matches!(pc % 12, 1 | 3 | 6 | 8 | 10);
        let x = kx(pc);
        let lit = p.notes.iter().find(|n| n.lane < 3 && n.p == pc && d.lane_on[n.lane as usize] && d.running && sounding(n, d.pos, p.len) >= 0.0);
        let base = if black { 0x151515 } else { 0x2A2A2A };
        let col = match lit {
            Some(n) => lane_rgb(n.lane),
            None => base,
        };
        c.rect(x as i32, line_y as i32 + 4, (col_w as i32).max(2) - 1, if black { 24 } else { 36 }, col);
        if let Some(n) = lit {
            glow(c, x + col_w * 0.5, line_y + 6.0, 14.0, lane_rgb(n.lane), 0.3);
        }
        if pc % 12 == 0 {
            label(c, &crate::util::note_name(pc as i32), x as i32, h as i32 - 18, Fnt::S, DIM, -1);
        }
    }
}

// ---------------------------------------------------------------------------------------------- heat map

pub fn ramp(t: f32) -> u32 {
    let t = t.clamp(0.0, 1.0);
    if t < 0.33 {
        mix(0x05060F, 0x3A2A9A, t / 0.33)
    } else if t < 0.66 {
        mix(0x3A2A9A, 0xFF4FA3, (t - 0.33) / 0.33)
    } else {
        mix(0xFF4FA3, 0xFFE9B0, (t - 0.66) / 0.34)
    }
}

pub fn heat_view(c: &mut Canvas, d: &VD) {
    let (w, h) = (c.w, c.h);
    let mel = Pattern { len: d.pat.len, bar: d.pat.bar, step: d.pat.step, notes: d.pat.notes.iter().filter(|n| n.lane < 3 && d.lane_on[n.lane as usize]).cloned().collect() };
    let (lo, hi) = pitch_range(&mel);
    let full = d.pat.len.max(d.pat.bar).max(384);
    let cols = ((full / d.pat.step.max(1)).clamp(1, 96)) as usize;
    let rows = ((hi - lo + 1) as usize).clamp(1, 40);
    let mut grid = super::ops::heat(&mel, cols, rows, lo, hi);
    if d.pat.len < full {
        // cells past the end of a short loop stay empty
        grid = super::ops::heat(&Pattern { len: full, ..mel.clone() }, cols, rows, lo, hi);
    }
    let (gx, gy, gw, gh) = (44, 8, w - 56, h - 44);
    let (cw, ch) = (gw as f32 / cols as f32, gh as f32 / rows as f32);
    for r in 0..rows {
        for q in 0..cols {
            let v = grid[r * cols + q];
            let x = gx as f32 + q as f32 * cw;
            let y = gy as f32 + gh as f32 - (r as f32 + 1.0) * ch;
            c.rect(x as i32, y as i32, (cw as i32).max(2) - 1, (ch as i32).max(2) - 1, if v > 0.0 { ramp(0.15 + v * 0.85) } else { 0x07070B });
            if v > 0.6 {
                glow(c, x + cw * 0.5, y + ch * 0.5, cw.max(ch) * 1.6, ramp(v), 0.10);
            }
        }
    }
    // axes
    for pc in lo..=hi {
        if pc % 12 == 0 {
            let y = gy as f32 + gh as f32 - ((pc - lo) as f32 + 0.5) / (hi - lo + 1) as f32 * gh as f32;
            label(c, &crate::util::note_name(pc as i32), gx - 4, y as i32 - 8, Fnt::M, DIM, 1);
        }
    }
    let nb = (full as f32 / d.pat.bar.max(1) as f32).ceil() as i32;
    for k in 0..nb.min(16) {
        let x = gx as f32 + (k as f32 * d.pat.bar as f32 / full as f32) * gw as f32;
        c.rect(x as i32, gy, 1, gh, mix(0x000000, INK, 0.25));
        label(c, &format!("{}", k + 1), x as i32 + 3, gy + gh + 4, Fnt::M, DIM, -1);
    }
    if d.running {
        let x = gx as f32 + (d.pos % d.pat.len.max(1) as f32) / full as f32 * gw as f32;
        c.rect(x as i32, gy - 2, 2, gh + 4, ACCENT);
        glow(c, x, gy as f32, 12.0, ACCENT, 0.25);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ramp_is_monotone_in_brightness() {
        let lum = |c: u32| ((c >> 16) & 255) + ((c >> 8) & 255) + (c & 255);
        assert!(lum(ramp(0.0)) < lum(ramp(0.5)) && lum(ramp(0.5)) < lum(ramp(1.0)));
    }

    #[test]
    fn range_is_padded_and_at_least_an_octave() {
        let p = Pattern { len: 96, bar: 96, step: 24, notes: vec![Note::new(0, 0, 24, 60, 90)] };
        let (lo, hi) = pitch_range(&p);
        assert!(hi - lo >= 12 && lo <= 58);
    }
}
