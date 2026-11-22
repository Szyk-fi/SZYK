//! REC: from what the audio thread wrote down while the hand moved the platter, to a pattern that can be edited.
//!
//! The audio thread writes, `RES` times a beat, the platter's position (turns, from where REC began), the fader's
//! level and what the hand was doing (`FL_TOUCH`: a hand on the platter; `FL_FADER`: the fader held or moved).
//! Here that becomes nodes by node reduction (Ramer-Douglas-Peucker: keep a point only if leaving it out would move
//! the curve by more than a small amount) and gates by cutting the fader's level into runs.
//!
//! With OVERDUB a new pass changes only where the hand was: the position where it was on the platter, the fader where
//! it was held or moved. Everything else stays as it was.

use super::model::*;

pub const FL_SEEN: u8 = 1;
pub const FL_TOUCH: u8 = 2;
pub const FL_FADER: u8 = 4;

/// What one pass wrote down, a cell for each 1/`RES` of a beat.
pub struct Take<'a> {
    pub pos: &'a [f32],
    pub fad: &'a [f32],
    pub flags: &'a [u8],
}

/// The indices of the points of `series` (one a cell) that must be kept so no other point is further than `eps` from
/// the straight lines between those kept. The first and last are always kept.
pub fn reduce(series: &[f32], eps: f32) -> Vec<usize> {
    let n = series.len();
    if n <= 2 {
        return (0..n).collect();
    }
    let mut keep = vec![false; n];
    keep[0] = true;
    keep[n - 1] = true;
    let mut stack = vec![(0usize, n - 1)];
    while let Some((a, b)) = stack.pop() {
        if b <= a + 1 {
            continue;
        }
        let (mut worst, mut at) = (0.0f32, a);
        for i in a + 1..b {
            let y = series[a] + (series[b] - series[a]) * (i - a) as f32 / (b - a) as f32;
            let e = (series[i] - y).abs();
            if e > worst {
                (worst, at) = (e, i);
            }
        }
        if worst > eps {
            keep[at] = true;
            stack.push((a, at));
            stack.push((at, b));
        }
    }
    (0..n).filter(|i| keep[*i]).collect()
}

/// Nodes for a position series (cell `c` is beat `c / RES`; the pattern's last node is at `len` on the last value).
/// If `eps` leaves more nodes than a pattern can hold it is doubled until they fit.
pub fn nodes_from_series(series: &[f32], len: f32, eps: f32) -> Vec<Node> {
    if series.is_empty() {
        return vec![Node { t: 0.0, p: 0.0, smooth: true }, Node { t: len, p: 0.0, smooth: true }];
    }
    let mut ext: Vec<f32> = series.iter().map(|v| if v.is_finite() { v.clamp(POS_MIN, POS_MAX) } else { 0.0 }).collect();
    // the last node is at the end of the pattern: one more cell, on the last value
    ext.push(*ext.last().unwrap());
    let mut e = eps.max(1e-4);
    loop {
        let idx = reduce(&ext, e);
        if idx.len() <= MAX_NODES || e > 4.0 {
            return idx.into_iter().take(MAX_NODES).map(|i| Node { t: (i as f32 / RES as f32).min(len), p: ext[i], smooth: true }).collect();
        }
        e *= 2.0;
    }
}

/// Gates for a fader series: levels under 0.1 are shut, the rest are cut to quarters, a run of one level is a gate,
/// and an opening shorter than 3 cells (a 1/32 of a beat) is noise and goes. Over `MAX_GATES` the shortest go.
pub fn gates_from_levels(levels: &[f32]) -> Vec<Gate> {
    let q: Vec<u8> = levels.iter().map(|v| if !v.is_finite() || *v < 0.1 { 0 } else { ((v.clamp(0.0, 1.0) * 4.0).round() as u8).max(1) }).collect();
    let mut out: Vec<Gate> = Vec::new();
    let mut i = 0;
    while i < q.len() {
        let l = q[i];
        let mut j = i;
        while j < q.len() && q[j] == l {
            j += 1;
        }
        if l > 0 && j - i >= 3 {
            let (t0, t1) = (i as f32 / RES as f32, j as f32 / RES as f32);
            out.push(Gate { t0, t1, level: l as f32 / 4.0, attack: 0.01_f32.min((t1 - t0) / 2.0), release: 0.01_f32.min((t1 - t0) / 2.0) });
        }
        i = j;
    }
    while out.len() > MAX_GATES {
        let k = (0..out.len()).min_by(|a, b| (out[*a].t1 - out[*a].t0).total_cmp(&(out[*b].t1 - out[*b].t0))).unwrap();
        out.remove(k);
    }
    out
}

/// The pattern `old` with a pass written over it (or, without OVERDUB, in place of what it had).
pub fn merge(old: &Pattern, take: &Take, overdub: bool, simplify: usize) -> Pattern {
    merge_eps(old, take, overdub, SIMPLIFY_EPS[simplify.min(3)])
}

/// Like `merge`, with the tolerance of the reduction in turns (the most a point of the take may be from the nodes).
pub fn merge_eps(old: &Pattern, take: &Take, overdub: bool, eps: f32) -> Pattern {
    let cells = old.cells().min(take.pos.len()).min(take.fad.len()).min(take.flags.len());
    let r = Rendered::grid(old);
    let mut pos = Vec::with_capacity(cells);
    let mut fad = Vec::with_capacity(cells);
    let mut last = 0.0f32;
    for c in 0..cells {
        let t = c as f32 / RES as f32;
        let f = take.flags[c];
        let seen = f & FL_SEEN != 0;
        let p = if overdub {
            if seen && f & FL_TOUCH != 0 {
                take.pos[c]
            } else {
                r.pos_grid(t)
            }
        } else if seen {
            take.pos[c]
        } else {
            last
        };
        last = p;
        pos.push(p);
        fad.push(if overdub {
            if seen && f & FL_FADER != 0 {
                take.fad[c]
            } else {
                r.fader_grid(t)
            }
        } else if seen {
            take.fad[c]
        } else {
            0.0
        });
    }
    let mut q = old.clone();
    q.nodes = nodes_from_series(&pos, old.len(), eps.clamp(0.0005, 0.2));
    q.gates = gates_from_levels(&fad);
    q.sanitise();
    q
}
