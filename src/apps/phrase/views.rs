//! Phrase's six pictures of a pattern. Each is painted into its own canvas (the plot area) from the real pattern and the
//! real transport position: nothing here is invented, and the playhead is exactly where the audio thread is.
//!
//! TERRAIN (a piano roll under a strip of the whole loop), SPIRAL (the loop wound into a spiral, with the polyrhythm as
//! polygons), STARS (the notes as points, joined along each line), LAB (how the pattern was made), FALL (what plays
//! next, falling onto the keys) and HEAT (where the notes are). Black ground, flat fills, hairlines; a note has its
//! lane's colour, the playhead the accent, and the one glow is a flat translucent disc behind a sounding note.

use super::gens::GenInfo;
use super::model::*;
use super::ui::*;
use crate::apps::pedalboard::canvas::{mix, Canvas};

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

/// A section of the LAB: its name over a hairline. Returns the body under it (x, y, w, h).
fn section(c: &mut Canvas, r: R, title: &str) -> R {
    text(c, title, r.0, r.1 + 14, Face::R14, DIM, -1, 2.5);
    c.rect(r.0, r.1 + 22, r.2, 1, LINE);
    (r.0, r.1 + 30, r.2, r.3 - 30)
}

pub fn paint(c: &mut Canvas, view: usize, d: &VD) {
    c.fill(BG);
    if d.pat.notes.is_empty() {
        let big = c.h > 200;
        text(c, "NOTHING YET", c.w / 2, c.h / 2 - if big { 4 } else { 0 }, if big { Face::C24 } else { Face::M14 }, DIM, 0, 4.0);
        text(c, "PRESS GENERATE", c.w / 2, c.h / 2 + 22, Face::R14, DIM, 0, 2.5);
        return;
    }
    match view {
        0 => terrain(c, d),
        1 => spiral(c, d),
        2 => stars(c, d),
        3 => lab(c, d),
        4 => fall(c, d),
        _ => heat_view(c, d),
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
    /// The strip at the right edge that belongs to the row names (C6 .. C2, KICK .. PERC): the roll ends before it.
    pub gutter: i32,
}

/// The width of the terrain's name gutter on the full-size picture (the widest name, SNARE, and a margin).
pub const TERRAIN_GUTTER: i32 = 48;

pub fn terrain_geo(p: &Pattern, h: i32) -> TerrainGeo {
    let small = h < 200;
    let top = if small { 24 } else { 52 };
    let has_drums = p.notes.iter().any(|n| n.lane == 3);
    let drum_h = if has_drums { if small { 20 } else { 60 } } else { 0 };
    let (lo, hi) = pitch_range(p);
    let roll_h = h - top - drum_h - 6;
    TerrainGeo { top, roll_h, drum_y: top + roll_h + 4, drum_h, lo, hi, gutter: if small { 0 } else { TERRAIN_GUTTER } }
}

fn tx(d: &VD, t: f32, w: i32) -> f32 {
    (t - d.scroll) / d.span.max(1.0) * w as f32
}

pub const DRUM_ROW_NAMES: [&str; 4] = ["KICK", "SNARE", "HAT", "PERC"];

pub fn terrain(c: &mut Canvas, d: &VD) {
    let (cw, h) = (c.w, c.h);
    let p = d.pat;
    let g = terrain_geo(p, h);
    // the roll: everything in time is drawn in `w`; the names have the gutter to the right of it to themselves
    let w = cw - g.gutter;
    let len = p.len.max(1) as f32;
    let full_h = g.roll_h + g.drum_h + 4;
    // the whole loop on one rule: every note a mark, the part on screen between two brackets
    let my = 14;
    let (v0, v1) = ((d.scroll / len * w as f32) as i32, (((d.scroll + d.span).min(len) / len * w as f32) as i32).max((d.scroll / len * w as f32) as i32 + 6).min(w));
    c.rect_a(v0, 0, v1 - v0, my, INK, 0.07);
    c.rect(0, my, w, 1, LINE2);
    for n in &p.notes {
        let x = n.t as f32 / len * (w - 2) as f32;
        let y = if n.lane == 3 { my - 3 } else { 1 + ((1.0 - (n.p.saturating_sub(g.lo)) as f32 / (g.hi - g.lo).max(1) as f32) * (my - 6) as f32) as i32 };
        c.rect_a(x as i32, y, 2, 2, lane_rgb(n.lane), 0.8);
    }
    for (x, dir) in [(v0, 1), (v1 - 1, -1)] {
        c.rect(x, 0, 1, my + 1, INK);
        c.rect(if dir > 0 { x } else { x - 3 }, 0, 4, 1, INK);
        c.rect(if dir > 0 { x } else { x - 3 }, my, 4, 1, INK);
    }
    c.rect((d.pos / len * (w - 1) as f32) as i32, 0, 1, my, accent());
    // bar and step lines
    let bar = p.bar.max(1) as f32;
    let step = p.step.max(1) as f32;
    let first = (d.scroll / step).floor().max(0.0) as u32;
    let mut k = first;
    while (k as f32 * step) < d.scroll + d.span + step && (k as f32) * step <= len {
        let t = k as f32 * step;
        let x = tx(d, t, w) as i32;
        if x > w {
            break;
        }
        if (t % bar).abs() < 0.5 {
            c.rect(x, g.top, 1, full_h, LINE2);
            if g.top > 40 && x < w - 12 {
                text(c, &format!("{}", (t / bar) as u32 + 1), x + 4, g.top - 6, Face::R14, DIM, -1, 0.5);
            }
        } else if d.span / step < 100.0 {
            c.rect(x, g.top, 1, full_h, 0x141414);
        }
        k += 1;
    }
    // chord names over the bar numbers
    let mut last = -100;
    for ch in &d.info.chords {
        let x = tx(d, ch.t as f32, w) as i32;
        if g.top > 40 && x >= 0 && x < w - 20 && x - last >= 26 {
            text(c, &chord_name(ch), x + 4, g.top - 22, Face::M14, LANE_RGB[2], -1, 0.5);
            last = x;
        }
    }
    // pitch rows: the octave Cs
    let rows = (g.hi - g.lo + 1) as f32;
    let row_h = g.roll_h as f32 / rows;
    for pc in g.lo..=g.hi {
        if pc % 12 == 0 {
            let y = (g.top as f32 + g.roll_h as f32 - (pc - g.lo) as f32 * row_h) as i32;
            c.rect(0, y, w, 1, LINE);
            if g.top > 40 && y - 16 > g.top {
                text(c, &crate::util::note_name(pc as i32), cw - 2, y - 5, Face::R14, DIM, 1, 0.5);
            }
        }
    }
    // the notes: flat dashes in their lane's colour, brighter with velocity, lit while they sound
    let dash = (row_h - 2.0).clamp(3.0, 9.0);
    let drow = g.drum_h as f32 / 4.0;
    for n in &p.notes {
        if !d.lane_on[(n.lane & 3) as usize] {
            continue;
        }
        let x0 = tx(d, n.t as f32, w);
        let x1 = tx(d, n.end() as f32, w);
        if x1 < -20.0 || x0 >= w as f32 - 1.0 {
            continue;
        }
        let col = lane_rgb(n.lane);
        let vel = n.v as f32 / 127.0;
        let live = d.running && sounding(n, d.pos, p.len) >= 0.0;
        // a note that runs past the roll's right edge is cut there, never drawn into the gutter
        let ww = ((x1 - x0) as i32 - 1).max(3).min(w - x0 as i32);
        let (y, hh) = if n.lane == 3 { (g.drum_y as f32 + drum_row(n.p) as f32 * drow + 1.0, (drow - 3.0).clamp(3.0, 6.0)) } else { (g.top as f32 + g.roll_h as f32 - (n.p.saturating_sub(g.lo) as f32 + 1.0) * row_h + (row_h - dash) * 0.5, dash) };
        if live {
            c.rrect_a(x0 as i32, y as i32, ww, hh as i32, (hh / 2.0).min(3.0), mix(col, INK, 0.55), 1.0);
        } else {
            c.rrect_a(x0 as i32, y as i32, ww, hh as i32, (hh / 2.0).min(3.0), col, 0.35 + 0.65 * vel);
        }
        if n.prob < 100 {
            // a note that plays only some of the time has a line under it
            c.rect(x0 as i32, (y + hh) as i32 + 1, ww, 1, INK);
        }
    }
    // past the end of a short loop: dark, with a mark where the loop turns round
    let xe = tx(d, len, w);
    if xe < w as f32 {
        c.rect_a(xe as i32, g.top, w - xe as i32, full_h, 0x000000, 0.75);
        let mut y = g.top;
        while y < g.top + full_h - 4 {
            c.rect(xe as i32, y, 1, 6, TICK);
            y += 12;
        }
        if g.top > 40 {
            text(c, "LOOP", xe as i32 + 8, g.top + 16, Face::R14, DIM, -1, 2.0);
        }
    }
    if d.running {
        let px = tx(d, d.pos, w) as i32;
        if px < w - 1 {
            c.rect(px, g.top - 4, 2, full_h + 4, accent());
        }
    }
    if let Some((l, t, pitch)) = d.cursor {
        let x = tx(d, t as f32, w);
        let y = if l == 3 { g.drum_y as f32 + drum_row(pitch) as f32 * drow } else { g.top as f32 + g.roll_h as f32 - (pitch.saturating_sub(g.lo) as f32 + 1.0) * row_h };
        if (x as i32) < w - 8 {
            c.rrect_line(x as i32 - 2, y as i32 - 2, ((p.step as f32 / d.span * w as f32) as i32).max(10).min(w - x as i32 + 2), (row_h as i32).clamp(8, 24) + 4, 3.0, 1.0, INK);
        }
    }
    if g.gutter > 0 {
        c.rect(w, g.top, 1, full_h, LINE2);
    }
    // the drum rows' names, in the gutter with the octaves
    if g.drum_h >= 56 {
        c.rect(0, g.drum_y - 2, w, 1, LINE);
        for (i, n) in DRUM_ROW_NAMES.iter().enumerate() {
            let y = g.drum_y + (i as f32 * drow) as i32;
            text(c, n, cw - 2, y + 12, Face::C14, DIM, 1, 1.0);
        }
    }
}

// ---------------------------------------------------------------------------------------------- spiral

pub fn spiral(c: &mut Canvas, d: &VD) {
    let (w, h) = (c.w as f32, c.h as f32);
    let p = d.pat;
    let len = p.len.max(1) as f32;
    let (cx, cy) = (w * 0.5, h * 0.5);
    let rmax = (w.min(h) * 0.5 - 10.0).max(40.0);
    let rmin = 58.0f32.min(rmax * 0.4);
    let unit = (p.bar.min(p.len)).max(1) as f32;
    let at = |t: f32| -> (f32, f32, f32) {
        let a = std::f32::consts::TAU * t / unit;
        let r = rmin + (rmax - rmin) * (t / len).clamp(0.0, 1.0);
        (cx + r * a.sin(), cy - r * a.cos(), a)
    };
    // the guide spiral, a hairline
    let n = (len / unit * 72.0).ceil().clamp(24.0, 1200.0) as i32;
    let mut prev = at(0.0);
    for k in 1..=n {
        let cur = at(len * k as f32 / n as f32);
        c.line(prev.0, prev.1, cur.0, cur.1, 1.0, LINE2);
        prev = cur;
    }
    // the polyrhythm as polygons in the middle
    let phase = (d.pos % p.bar.max(1) as f32) / p.bar.max(1) as f32;
    for (k, &n) in d.info.poly.iter().enumerate().take(5) {
        let n = n.clamp(2, 12) as usize;
        let rr = rmin * 0.86 - k as f32 * 9.0;
        if rr < 8.0 {
            break;
        }
        let pt = |i: usize| {
            let a = std::f32::consts::TAU * i as f32 / n as f32;
            (cx + rr * a.sin(), cy - rr * a.cos())
        };
        for i in 0..n {
            let (a, b) = (pt(i), pt((i + 1) % n));
            c.line(a.0, a.1, b.0, b.1, 1.0, LINE2);
        }
        for i in 0..n {
            let (x, y) = pt(i);
            let ph = (phase * n as f32 - i as f32).rem_euclid(n as f32);
            let lit = if d.running { (-ph * 2.4).exp() } else { 0.0 };
            c.circle(x, y, 2.5, TICK);
            if lit > 0.05 {
                c.circle_a(x, y, 2.5 + 1.5 * lit, accent(), lit);
            }
        }
    }
    // the playhead: a hairline from the middle
    let (px, py, a) = at(d.pos);
    if d.running {
        let from = if d.info.poly.is_empty() { rmin * 0.92 } else { rmin * 0.2 };
        c.line(cx + from * a.sin(), cy - from * a.cos(), cx + rmax * a.sin(), cy - rmax * a.cos(), 1.0, mix(0x000000, accent(), 0.45));
    }
    // the notes as beads on the spiral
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
        let live = d.running && sounding(n, d.pos, p.len) >= 0.0;
        let r = (1.8 + vel * 2.6) * if n.lane == 3 { 0.7 } else { 1.0 };
        if live {
            halo(c, x, y, &[(r + 7.0, 0.16)], 0.0, col);
            c.circle(x, y, r + 1.0, mix(col, INK, 0.55));
        } else {
            c.circle(x, y, r, mix(0x000000, col, 0.45 + 0.55 * vel));
        }
    }
    c.circle(px, py, 4.0, accent());
    let bars = format!("{} BAR{}", p.bars(), if p.bars() == 1 { "" } else { "S" });
    if d.info.poly.is_empty() && rmin >= 50.0 {
        // nothing in the middle: the bar the playhead is in, large
        let now = ((d.pos / p.bar.max(1) as f32) as u32).min(p.bars().saturating_sub(1)) + 1;
        text(c, &now.to_string(), cx as i32, cy as i32 + 10, Face::C46, INK, 0, 1.0);
        text(c, &format!("OF {bars}"), cx as i32, cy as i32 + 32, Face::R14, DIM, 0, 2.0);
    } else {
        text(c, &bars, 0, 14, Face::R14, DIM, -1, 2.0);
    }
}

// ---------------------------------------------------------------------------------------------- stars

pub fn stars(c: &mut Canvas, d: &VD) {
    let (w, h) = (c.w as f32, c.h as f32);
    let p = d.pat;
    let len = p.len.max(1) as f32;
    let (lo, hi) = pitch_range(p);
    let small = h < 200.0;
    let (pad, top, bot) = (12.0, if small { 22.0 } else { 34.0 }, h - if small { 30.0 } else { 56.0 });
    let pos = |n: &Note| -> (f32, f32) {
        let x = pad + n.t as f32 / len * (w - 2.0 * pad);
        let y = if n.lane == 3 { bot + 14.0 + drum_row(n.p) as f32 * if small { 3.0 } else { 9.0 } } else { bot - (n.p.saturating_sub(lo) as f32 / (hi - lo).max(1) as f32) * (bot - top) };
        (x, y)
    };
    // the lines: the lead's path, the bass's path, and each chord as a small polygon
    for lane in [0usize, 1] {
        if !d.lane_on[lane] {
            continue;
        }
        let ns = p.lane_notes(lane);
        for pair in ns.windows(2) {
            let (a, b) = (pos(&pair[0]), pos(&pair[1]));
            let live = if d.running { after_glow(d.pos, pair[1].t as f32, p.len, 70.0) } else { 0.0 };
            c.line(a.0, a.1, b.0, b.1, 1.0, mix(0x000000, LANE_RGB[lane], 0.22 + 0.5 * live));
        }
    }
    let ch = p.lane_notes(2);
    let mut i = 0;
    while i < ch.len() && d.lane_on[2] {
        let mut j = i;
        while j + 1 < ch.len() && ch[j + 1].t == ch[i].t {
            j += 1;
        }
        for a in i..=j {
            for b in a + 1..=j {
                let (pa, pb) = (pos(&ch[a]), pos(&ch[b]));
                c.line(pa.0, pa.1, pb.0, pb.1, 1.0, mix(0x000000, LANE_RGB[2], 0.25));
            }
        }
        i = j + 1;
    }
    if d.running {
        let x = pad + d.pos / len * (w - 2.0 * pad);
        c.rect(x as i32, top as i32 - 8, 1, (h - top) as i32, mix(0x000000, accent(), 0.6));
    }
    for n in &p.notes {
        if !d.lane_on[(n.lane & 3) as usize] {
            continue;
        }
        let (x, y) = pos(n);
        let col = lane_rgb(n.lane);
        let vel = n.v as f32 / 127.0;
        let live = d.running && sounding(n, d.pos, p.len) >= 0.0;
        let r = (1.6 + vel * 2.8) * if n.lane == 3 { 0.65 } else { 1.0 };
        if live {
            halo(c, x, y, &[(r + 8.0, 0.16)], 0.0, col);
            c.circle(x, y, r + 1.0, mix(col, INK, 0.55));
        } else {
            c.circle(x, y, r, mix(0x000000, col, 0.45 + 0.55 * vel));
        }
    }
    text(c, &format!("{} NOTES", p.notes.len()), 0, 14, Face::R14, DIM, -1, 2.0);
}

// ---------------------------------------------------------------------------------------------- the lab

/// LAB: how the pattern was made. Only the engines this pattern used are shown (a Euclidean ring, the automaton's
/// rows, the Markov table), over the tension curve and the motifs.
pub fn lab(c: &mut Canvas, d: &VD) {
    let (w, h) = (c.w, c.h);
    let p = d.pat;
    let bar = p.bar.max(1) as f32;
    let cur_bar = (d.pos / bar) as usize;
    let eu = &d.info.euclid;
    let euclid = if eu.is_empty() { None } else { eu.get(cur_bar % eu.len()).copied() };
    let mut upper: Vec<u8> = Vec::new();
    if euclid.is_some() {
        upper.push(0);
    }
    if !d.info.ca.is_empty() {
        upper.push(1);
    }
    if d.info.markov.is_some() {
        upper.push(2);
    }
    let mut lower: Vec<u8> = Vec::new();
    if !d.info.tension.is_empty() {
        lower.push(3);
    }
    if !d.info.motif.is_empty() {
        lower.push(4);
    }
    const GAP: i32 = 24;
    let rows = [&upper, &lower].iter().filter(|r| !r.is_empty()).count() as i32;
    if rows == 0 {
        text(c, "THIS PATTERN LEFT NOTHING TO SHOW HERE", w / 2, h / 2, Face::R14, DIM, 0, 2.0);
        return;
    }
    let rh = (h - (rows - 1) * GAP) / rows;
    let mut y = 0;
    for row in [&upper, &lower] {
        if row.is_empty() {
            continue;
        }
        // the tension curve takes a third beside the motifs; everything else shares its row equally
        let unit = if row.len() == 2 && row[0] == 3 { 3 } else { row.len() as i32 };
        let mut x = 0;
        for &s in row.iter() {
            let share = if unit == 3 && row.len() == 2 { if s == 3 { 1 } else { 2 } } else { 1 };
            let sw = (w + GAP) * share / unit - GAP;
            let r = (x, y, sw, rh);
            match s {
                0 => lab_euclid(c, d, r, euclid.unwrap_or((0, 1, 0))),
                1 => lab_automaton(c, d, r, cur_bar),
                2 => lab_markov(c, d, r),
                3 => lab_tension(c, d, r, cur_bar),
                _ => lab_motifs(c, d, r, cur_bar),
            }
            x += sw + GAP;
        }
        y += rh + GAP;
    }
}

fn lab_euclid(c: &mut Canvas, d: &VD, r: R, (k, n, rot): (u32, u32, u32)) {
    let (x, y, w, h) = section(c, r, "EUCLID");
    let n = n.clamp(1, 32);
    let bar = d.pat.bar.max(1) as f32;
    let (cx, cy) = ((x + w / 2) as f32, (y + (h - 24) / 2) as f32);
    let rad = ((h - 24) as f32 * 0.5 - 8.0).min(w as f32 * 0.4).max(12.0);
    let hits = super::theory::euclid(k, n, rot);
    let phase = (d.pos % bar) / bar * n as f32;
    let lit: Vec<f32> = (0..n as usize)
        .map(|i| {
            if !hits.get(i).copied().unwrap_or(false) {
                0.0
            } else if d.running {
                0.5 + 0.5 * (-(phase - i as f32).rem_euclid(n as f32) * 1.2).exp()
            } else {
                0.7
            }
        })
        .collect();
    steps(c, cx, cy, rad, 7.0, &lit, accent(), 3.0);
    if d.running {
        let a = std::f32::consts::TAU * phase / n as f32;
        c.line(cx + (rad - 9.0) * a.sin(), cy - (rad - 9.0) * a.cos(), cx + (rad + 9.0) * a.sin(), cy - (rad + 9.0) * a.cos(), 2.0, INK);
    }
    text(c, &format!("{k} IN {n}"), cx as i32, cy as i32 + 9, Face::C24, INK, 0, 2.0);
    text(c, &format!("TURNED {rot}"), x + w / 2, y + h - 4, Face::R14, DIM, 0, 2.0);
}

fn lab_automaton(c: &mut Canvas, d: &VD, r: R, cur_bar: usize) {
    let (x, y, w, h) = section(c, r, &format!("AUTOMATON  \u{b7}  {}", super::theory::rule_name(d.info.ca_rule)));
    let rows = d.info.ca.len().min(16);
    let cols = d.info.ca.iter().map(|r| r.len()).max().unwrap_or(1).clamp(1, 48);
    let cell = ((w - 16) / cols as i32).min(h / rows.max(1) as i32).clamp(3, 14);
    let (ox, oy) = (x + (w - cell * cols as i32) / 2, y + (h - cell * rows as i32) / 2);
    for (ry, row) in d.info.ca.iter().take(rows).enumerate() {
        let cur = ry == cur_bar % rows.max(1);
        for (q, &on) in row.iter().take(cols).enumerate() {
            let (cx, cy) = (ox + q as i32 * cell, oy + ry as i32 * cell);
            c.rect(cx, cy, cell - 1, cell - 1, if on { mix(0x000000, accent(), if cur { 1.0 } else { 0.5 }) } else { TILE });
        }
        if cur {
            c.rect(ox - 6, oy + ry as i32 * cell, 2, cell - 1, INK);
        }
    }
}

fn lab_markov(c: &mut Canvas, d: &VD, r: R) {
    let (x, y, w, h) = section(c, r, "MARKOV");
    let Some(m) = &d.info.markov else { return };
    let n = m.n.clamp(1, 12);
    let cell = ((h - 24) / n as i32).min((w - 16) / n as i32).clamp(6, 22);
    let (ox, oy) = (x + (w - cell * n as i32) / 2, y + ((h - 24) - cell * n as i32) / 2);
    for r in 0..n {
        let sum: f32 = m.m[r][..n].iter().sum::<f32>().max(1e-6);
        for q in 0..n {
            let v = m.m[r][q] / sum;
            c.rect(ox + q as i32 * cell, oy + r as i32 * cell, cell - 1, cell - 1, mix(TILE, accent(), (v * 2.5).min(1.0)));
        }
    }
    for &(a, b) in d.info.markov_path.iter().take(64) {
        let (a, b) = ((a as usize).min(n - 1), (b as usize).min(n - 1));
        c.rect(ox + b as i32 * cell + cell / 2 - 1, oy + a as i32 * cell + cell / 2 - 1, 2, 2, INK);
    }
    text(c, "FROM DOWN  \u{b7}  TO ACROSS", x + w / 2, y + h - 4, Face::R14, DIM, 0, 2.0);
}

fn lab_tension(c: &mut Canvas, d: &VD, r: R, cur_bar: usize) {
    let (x, y, w, h) = section(c, r, "TENSION");
    let tn = &d.info.tension;
    let (gx, gy, gw, gh) = (x + 4, y + 8, w - 8, h - 40);
    let nb = tn.len().max(1);
    let bw = gw as f32 / nb as f32;
    c.rect(x, gy + gh, w, 1, LINE2);
    let pts: Vec<(f32, f32)> = tn.iter().enumerate().map(|(i, v)| (gx as f32 + (i as f32 + 0.5) * bw, gy as f32 + gh as f32 * (1.0 - v.clamp(0.0, 1.0)))).collect();
    if pts.len() == 1 {
        c.rect(gx, pts[0].1 as i32, gw, 1, INK);
    }
    trace(c, &pts, 1.5, INK);
    if let Some(&(px, py)) = pts.get(cur_bar % nb) {
        if pts.len() > 1 {
            c.rect(px as i32, py as i32, 1, (gy + gh) - py as i32, TICK);
        }
        c.circle(px, py, 4.0, accent());
    }
    text(c, TENSIONS[d.spec.g(P_TENS) as usize % 6], x + w / 2, y + h - 4, Face::M14, INK, 0, 2.0);
}

fn lab_motifs(c: &mut Canvas, d: &VD, r: R, cur_bar: usize) {
    let (x, y, w, h) = section(c, r, "MOTIFS");
    let rows = d.info.motif.len().min(8).min((h / 18).max(1) as usize);
    let rh = (h / rows.max(1) as i32).clamp(18, 26);
    let lw = (w * 11 / 20).min(300);
    let (gx, gw) = (x + lw, w - lw - 4);
    for (k, m) in d.info.motif.iter().take(rows).enumerate() {
        let base = y + k as i32 * rh + 14;
        let cur = m.bar == cur_bar;
        text(c, &format!("{}", m.bar + 1), x + 20, base, Face::M14, if cur { INK } else { DIM }, 1, 0.5);
        text(c, &clip(&m.label.to_uppercase(), Face::R14, 1.0, gx - x - 56), x + 32, base, Face::R14, if cur { accent() } else { SOFT }, -1, 1.0);
        if m.repeat_of.is_some() {
            text(c, "=", gx - 14, base, Face::M14, DIM, 0, 0.0);
        }
        let span = m.notes.iter().map(|n| n.off + n.dur).max().unwrap_or(1).max(1) as f32;
        for n in &m.notes {
            let nx = gx as f32 + n.off as f32 / span * gw as f32;
            let wd = (n.dur as f32 / span * gw as f32 - 1.0).max(2.0);
            let ny = (base - 5) as f32 - n.step as f32 * 1.4;
            c.rect_a(nx as i32, ny as i32, wd as i32, 2, LANE_RGB[0], if cur { 1.0 } else { 0.5 });
        }
    }
}

// ---------------------------------------------------------------------------------------------- fall

/// The width of FALL's drum strip (four columns of discs, 10 px apart from x = 6).
pub const FALL_GUTTER: i32 = 46;

pub fn fall(c: &mut Canvas, d: &VD) {
    let (w, h) = (c.w as f32, c.h as f32);
    let p = d.pat;
    let len = p.len.max(1) as f32;
    let (lo, hi) = pitch_range(p);
    let window = (p.bar.max(1) as f32 * 1.0).min(len).max(p.step as f32 * 4.0).min(len);
    let line_y = h - 44.0;
    let top = 4.0;
    let span = (hi - lo + 1) as f32;
    // the drums fall down a strip of their own at the left edge; the keys start after it
    let gut = if p.notes.iter().any(|n| n.lane == 3) { FALL_GUTTER as f32 } else { 0.0 };
    let col_w = (w - gut) / span;
    let kx = |pitch: u8| gut + (pitch.saturating_sub(lo)) as f32 * col_w;
    for pc in lo..=hi {
        if pc % 12 == 0 {
            c.rect(kx(pc) as i32, top as i32, 1, (line_y - top) as i32, LINE);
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
        let (ya, yb) = (y_of(r1.min(window)), y_of(r0.max(0.0)));
        let vel = n.v as f32 / 127.0;
        let near = (1.0 - (r0.max(0.0) / window)).clamp(0.25, 1.0);
        let bw = (col_w as i32 - 2).clamp(3, 14);
        c.rrect_a(kx(n.p) as i32 + (col_w as i32 - bw) / 2, ya as i32, bw, ((yb - ya) as i32).max(3), 2.0, lane_rgb(n.lane), (0.3 + 0.7 * vel) * near);
    }
    if gut > 0.0 {
        c.rect(gut as i32 - 3, top as i32, 1, (line_y - top) as i32, LINE2);
    }
    // the drums as small discs down the left edge, a column for each kind
    for n in p.notes.iter().filter(|n| n.lane == 3 && d.lane_on[3]) {
        let rel = (n.t as f32 - d.pos).rem_euclid(len);
        if rel > window {
            continue;
        }
        let y = line_y - rel / window * (line_y - top);
        c.circle_a(6.0 + drum_row(n.p) as f32 * 10.0, y, 2.0 + n.v as f32 / 127.0 * 1.5, LANE_RGB[3], (1.0 - rel / window).clamp(0.3, 1.0));
    }
    // the line and the keys
    c.rect(0, line_y as i32, w as i32, 2, accent());
    for pc in lo..=hi {
        let black = matches!(pc % 12, 1 | 3 | 6 | 8 | 10);
        let x = kx(pc);
        let lit = p.notes.iter().find(|n| n.lane < 3 && n.p == pc && d.lane_on[n.lane as usize] && d.running && sounding(n, d.pos, p.len) >= 0.0);
        let col = match lit {
            Some(n) => lane_rgb(n.lane),
            None => {
                if black {
                    TILE
                } else {
                    LINE2
                }
            }
        };
        c.rect(x as i32, line_y as i32 + 6, (col_w as i32).max(2) - 1, if black { 12 } else { 20 }, col);
        if pc % 12 == 0 {
            text(c, &crate::util::note_name(pc as i32), x as i32, h as i32 - 3, Face::R14, DIM, -1, 0.5);
        }
    }
}

// ---------------------------------------------------------------------------------------------- heat map

/// The colour of a heat-map cell: from the tile's dark to the full accent.
pub fn ramp(t: f32) -> u32 {
    mix(0x101010, accent(), t.clamp(0.0, 1.0))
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
    let (gx, gy, gw, gh) = (36, 2, w - 36, h - 26);
    let (cw, ch) = (gw as f32 / cols as f32, gh as f32 / rows as f32);
    for r in 0..rows {
        for q in 0..cols {
            let v = grid[r * cols + q];
            let x = gx as f32 + q as f32 * cw;
            let y = gy as f32 + gh as f32 - (r as f32 + 1.0) * ch;
            c.rect(x as i32, y as i32, (cw as i32).max(2) - 1, (ch as i32).max(2) - 1, if v > 0.0 { ramp(0.2 + v * 0.8) } else { 0x0B0B0B });
        }
    }
    // axes
    for pc in lo..=hi {
        if pc % 12 == 0 {
            let y = gy as f32 + gh as f32 - ((pc - lo) as f32 + 0.5) / (hi - lo + 1) as f32 * gh as f32;
            text(c, &crate::util::note_name(pc as i32), gx - 8, y as i32 + 5, Face::R14, DIM, 1, 0.5);
        }
    }
    let nb = (full as f32 / d.pat.bar.max(1) as f32).ceil() as i32;
    for k in 0..nb.min(16) {
        let x = gx as f32 + (k as f32 * d.pat.bar as f32 / full as f32) * gw as f32;
        if k > 0 {
            c.rect(x as i32 - 1, gy, 1, gh, 0x000000);
        }
        if h > 150 {
            text(c, &format!("{}", k + 1), x as i32 + 2, gy + gh + 18, Face::R14, DIM, -1, 0.5);
        }
    }
    if d.running {
        let x = gx as f32 + (d.pos % d.pat.len.max(1) as f32) / full as f32 * gw as f32;
        c.rect(x as i32, gy, 2, gh, INK);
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
