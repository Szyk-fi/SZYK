//! View 3, TERRAIN: the last four seconds of both hands as a ridge-line landscape, newest row in front, older rows
//! receding and hiding the ones behind them. Each row is the two readings of one moment drawn as two peaks of a fixed
//! width at the left and right: the height is the hand's closeness and the colour is its pitch. The ridge between them
//! is not measured (there is no sensor there); a small ripple on each row is the real audio spectrum of that moment.

use super::depth::REACH_CM;
use super::live::*;
use super::model::*;
use super::ui::*;
use crate::apps::chisel::gfx::height_rgb;
use crate::apps::chisel::model::closeness;
use crate::apps::pedalboard::canvas::{mix, Canvas, Fnt};

const ROWS: usize = 44;
const ROW_STEP: usize = 5;
const BASE: [u32; 2] = [0x2AA9C8, 0xC84AA0];

#[inline]
fn gauss(u: f32, c: f32, s: f32) -> f32 {
    let d = (u - c) / s;
    (-d * d).exp()
}

pub fn paint(vs: &mut Visuals, c: &mut Canvas, live: &Live, bars: &Bars) {
    if live.depth.on() {
        depth_terrain(c, live);
        return;
    }
    let front = (PY + PH - 30) as f32;
    let span = PH as f32 * 0.58;
    for k in (0..ROWS).rev() {
        let age = k * ROW_STEP;
        let near = 1.0 - k as f32 / ROWS as f32;
        let s = 0.52 + 0.48 * near;
        let base_y = front - span * (k as f32 / ROWS as f32).powf(0.85);
        let width = 660.0 * s;
        let x0 = 360.0 - width / 2.0;
        let amp = 150.0 * s;
        let (vl, sl) = vs.hist[0].ago(age);
        let (vr, sr) = vs.hist[1].ago(age);
        let (vl, vr) = (vl.max(0.0), vr.max(0.0));
        let (hl, hr) = (hue_of(sl), hue_of(sr));
        let bands = &vs.band_hist[(vs.band_head + BAND_ROWS - (age / ROW_STEP).min(BAND_ROWS - 1)) % BAND_ROWS];
        let cols = (width / 3.0) as i32;
        // the ridge first (its points and colours), so the black that hides the rows behind can be one smooth fill
        struct Pt {
            x: f32,
            y: f32,
            col: u32,
            wsum: f32,
        }
        let mut ridge: Vec<Pt> = Vec::with_capacity(cols as usize + 1);
        for i in 0..=cols {
            let u = i as f32 / cols as f32;
            let (gl, gr) = (gauss(u, 0.25, 0.085) * vl, gauss(u, 0.75, 0.085) * vr);
            // the real spectrum of that moment, as a small ripple over the whole row
            let bf = u * 7.0;
            let bi = (bf as usize).min(6);
            let bt = bf - bi as f32;
            let ripple = (bands[bi] * (1.0 - bt) + bands[bi + 1] * bt).min(0.5) * 0.9;
            let h = amp * (gl + gr + ripple * 0.16 * (1.0 - 0.6 * (gl + gr).min(1.0)));
            let x = x0 + u * width;
            let y = base_y - h;
            // the colour: pitch where a hand's peak is, a cool baseline elsewhere
            let wsum = gl + gr;
            let col = if wsum > 0.04 {
                let wl = gl / wsum;
                let hue = if (hl - hr).abs() > 0.5 { if wl > 0.5 { hl } else { hr } } else { hl * wl + hr * (1.0 - wl) };
                mix(0x1C4F63, hsv(hue, 0.7, 1.0), wsum.min(1.0).sqrt())
            } else {
                mix(0x143C4C, 0x2A7A8C, ripple.min(1.0))
            };
            ridge.push(Pt { x, y, col, wsum });
        }
        // hide what is behind: black from the ridge down to this row's floor, its top edge anti-aliased
        let top: Vec<(f32, f32)> = ridge.iter().map(|p| (p.x, p.y.max(PY as f32))).collect();
        c.fill_under(&top, (base_y + 3.0).min((PY + PH) as f32), 0x000000, 1.0);
        for (i, p) in ridge.iter().enumerate() {
            if i > 0 {
                let q = &ridge[i - 1];
                soft_line(c, q.x, q.y, p.x, p.y, 1.15, p.col, (0.38 + 0.62 * near).min(1.0) * (0.5 + 0.5 * (p.wsum.min(1.0))));
            }
            if p.wsum > 0.35 && k < 14 && i % 3 == 0 {
                glow(c, p.x, p.y, 9.0 + 6.0 * near, p.col, 0.05 * p.wsum.min(1.2) * near);
            }
        }
    }
    // the front: the hands as they are now
    for h in 0..2 {
        if !live.present[h] {
            continue;
        }
        let u = if h == 0 { 0.25 } else { 0.75 };
        let x = 360.0 - 330.0 + u * 660.0;
        let y = front - 150.0 * live.v[h];
        glow(c, x, y, 28.0, BASE[h], 0.5);
        glow(c, x, y, 8.0, 0xFFFFFF, 0.9);
        let tag = if bars.pitch_hand == h || live.mode == 1 { bars.note[h].clone() } else { format!("{}%", ((1.0 - live.v[h]) * 100.0).round() as i32) };
        label(c, &tag, x as i32, y as i32 - 28, Fnt::M, 0xFFFFFF, 0);
    }
    label(c, "NOW", 32, (front + 4.0) as i32, Fnt::M, mix(0x000000, 0xFFB86B, 0.8), -1);
    label(c, "4 S AGO", 32, (front - span) as i32 - 6, Fnt::M, mix(0x000000, 0xFFB86B, 0.5), -1);
    label(c, "HEIGHT = CLOSENESS  COLOUR = PITCH", 700, PY + 6, Fnt::M, mix(0x000000, 0xFFB86B, 0.55), 1);
}

/// With zone grids the terrain is the depth image itself: one ridge for each row of the grid (the far row at the back), each
/// made of the columns of both sensors side by side, height = how close. A zone that returned nothing is a flat gap.
fn depth_terrain(c: &mut Canvas, live: &Live) {
    let d = &live.depth;
    let mut cols: Vec<(usize, usize)> = Vec::with_capacity(16);
    let mut rows = 0;
    for s in 0..2 {
        if d.frame.have[s] {
            for i in 0..d.frame.grid[s].cols() {
                cols.push((s, i));
            }
            rows = rows.max(d.frame.grid[s].rows());
        }
    }
    if cols.is_empty() || rows == 0 {
        return;
    }
    let front = (PY + PH - 34) as f32;
    let span = PH as f32 * 0.52;
    for j in 0..rows {
        let t = (j as f32 + 0.5) / rows as f32;
        let base_y = front - span * (1.0 - t).powf(0.9);
        let s = 0.55 + 0.45 * t;
        let width = 660.0 * s;
        let x0 = 360.0 - width / 2.0;
        let amp = 140.0 * s;
        let mut pts: Vec<(f32, f32, f32)> = Vec::with_capacity(cols.len());
        for (ci, (sd, i)) in cols.iter().enumerate() {
            let g = d.frame.grid[*sd];
            let cl = if j < g.rows() {
                let q = &d.frame.cells[*sd][j * g.cols() + i];
                if q.ok { closeness(q.p[2], REACH_CM) } else { 0.0 }
            } else {
                0.0
            };
            pts.push((x0 + width * (ci as f32 + 0.5) / cols.len() as f32, base_y - amp * cl, cl));
        }
        // hide what is behind: black from the ridge down to this row's floor
        let top: Vec<(f32, f32)> = pts.iter().map(|p| (p.0, p.1.max(PY as f32))).collect();
        c.fill_under(&top, (base_y + 3.0).min((PY + PH) as f32), 0x000000, 1.0);
        for w in pts.windows(2) {
            let (a, b) = (w[0], w[1]);
            let col = height_rgb((a.2 + b.2) / 2.0);
            soft_line(c, a.0, a.1, b.0, b.1, 1.3, col, 0.55 + 0.4 * t);
        }
        for p in &pts {
            if p.2 > 0.0 {
                glow(c, p.0, p.1, 5.0 + 5.0 * t, height_rgb(p.2), 0.5);
            }
        }
    }
    label(c, "ONE RIDGE PER ROW OF THE GRID . HEIGHT = CLOSENESS", 700, PY + 6, Fnt::M, mix(0x000000, 0xFFB86B, 0.55), 1);
    label(c, "FAR ROW", 32, (front - span) as i32 - 6, Fnt::M, mix(0x000000, 0xFFB86B, 0.5), -1);
    label(c, "NEAR ROW", 32, (front + 4.0) as i32, Fnt::M, mix(0x000000, 0xFFB86B, 0.8), -1);
}
