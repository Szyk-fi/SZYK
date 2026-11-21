//! The catch: turning the last 1, 2, 4 or 8 bars of what was played on a lane into that lane's loop.
//!
//! Runs on the audio thread (it is the one that knows the beat), so it allocates nothing: it reads the history's
//! atomics and fills a `Loop` the engine owns.
//!
//! * **Cut on bar lines.** The loop is the `bars` bars that end on the bar line `end`. A note that starts up to half
//!   a grid step before the window belongs to the window's first step (a slightly early downbeat is still the
//!   downbeat); one that starts in the last half step before `end` belongs to the bar after, so it is left out.
//! * **Timing pull.** Every start moves toward the nearest grid line by `pull` (0 = as played, 1 = on the grid).
//! * **Key.** On a SCALE lane with Key snap on, every note moves to the nearest note of the key.
//! * **The join.** A note never runs longer than the loop, and each control line's last eighth of a bar is blended
//!   toward its first point, so the line is continuous where the loop comes round. (The engine also slews every
//!   control, so a control can never step.)

use super::model::*;
use super::shared::History;

pub struct Spec {
    pub lane: u8,
    pub bars: u8,
    /// The bar line the loop ends on, in ticks.
    pub end: i64,
    /// The tick the catch happens on (`end`, or up to a bar later).
    pub now: i64,
    /// 0..1.
    pub pull: f32,
    /// The grid in ticks.
    pub grid: i64,
    /// Key note and scale to move the notes onto, or `None` (a HITS lane, or Key snap off).
    pub key: Option<(i32, usize)>,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Caught {
    pub notes: usize,
    /// Control points that hold a hand's value.
    pub points: usize,
    /// More notes were played than a loop holds (the first `MAXN` were kept), or than the history remembers (the
    /// oldest were already gone).
    pub full: bool,
}

/// Where a start `p` (ticks from the window's start, may be a little negative) lands after the pull.
pub fn pulled(p: i64, grid: i64, pull: f32) -> i64 {
    let grid = grid.max(1);
    let q = (p + grid / 2).div_euclid(grid) * grid;
    p + ((q - p) as f32 * pull.clamp(0.0, 1.0)).round() as i64
}

pub fn catch(hist: &History, spec: &Spec, out: &mut Loop) -> Caught {
    *out = Loop::EMPTY;
    let mut res = Caught::default();
    if !KEEP_BARS.contains(&spec.bars) {
        return res;
    }
    out.bars = spec.bars;
    let len = out.ticks();
    let w0 = spec.end - len;
    let early = spec.grid.max(1) / 2;
    // The history ring is not in time order, so the notes are gathered first (insertion keeps them sorted).
    for slot in 0..super::shared::HN {
        let Some(h) = hist.get(slot) else { continue };
        if h.lane != spec.lane || h.on < w0 - early || h.on >= spec.end - early {
            continue;
        }
        let at = pulled(h.on - w0, spec.grid, spec.pull).rem_euclid(len);
        let dur = h.len.unwrap_or(spec.now - h.on).clamp(6, len - 3);
        let note = match spec.key {
            Some((root, scale)) => snap_to_scale(h.note as i32, root, scale) as u8,
            None => h.note,
        };
        // two notes that land on the same tick and pitch are one note: the louder, the longer
        if let Some(same) = out.notes[..out.n as usize].iter_mut().find(|n| n.at as i64 == at && n.note == note) {
            same.vel = same.vel.max(h.vel);
            same.len = same.len.max(dur as u16);
            continue;
        }
        if !out.push(Note { at: at as u16, len: dur as u16, note, vel: h.vel.max(1) }) {
            res.full = true;
        }
    }
    // the history holds 256 notes over all lanes: if it has already dropped one of this lane's that started inside
    // the window, the loop is short of it
    if hist.lost(spec.lane) >= w0 - early {
        res.full = true;
    }
    res.notes = out.n as usize;
    // the hands: only points made while this lane was the one in the player's hands, and only those the ring still holds
    let points = out.points();
    let first = w0.div_euclid(CTL_TICKS);
    let oldest = spec.now.div_euclid(CTL_TICKS) - super::shared::HCTL as i64 + 1;
    for i in 0..points {
        let idx = first + i as i64;
        if idx < oldest {
            continue;
        }
        let (lane, v) = hist.ctl_at(idx);
        if lane != spec.lane {
            continue;
        }
        for h in 0..HANDS {
            out.ctl[h][i] = v[h];
            if v[h] != CTL_NONE {
                res.points += 1;
            }
        }
    }
    for h in 0..HANDS {
        smooth_join(&mut out.ctl[h][..points]);
    }
    if res.notes == 0 && res.points == 0 {
        *out = Loop::EMPTY;
    }
    res
}

/// Blends the end of a control line toward its first point so the loop's join is continuous.
pub fn smooth_join(line: &mut [u8]) {
    let n = line.len();
    if n < 16 || line[0] == CTL_NONE || line[n - 1] == CTL_NONE {
        return;
    }
    let fade = CTL_PER_BAR / 8;
    let target = line[0] as f32;
    for k in 0..fade {
        let i = n - fade + k;
        if line[i] != CTL_NONE {
            let w = (k + 1) as f32 / (fade + 1) as f32;
            line[i] = (line[i] as f32 + (target - line[i] as f32) * w).round().clamp(0.0, 254.0) as u8;
        }
    }
}

/// LAYER: what the lane's loop already held stays under the new take. A shorter old loop is repeated to fill the new
/// one; a longer one gives its first bars. Where the new take has no hand, the old line stays.
pub fn layer(new: &mut Loop, old: &Loop) -> bool {
    if old.is_empty() || new.is_empty() {
        return false;
    }
    let (nt, ot) = (new.ticks(), old.ticks());
    let mut full = false;
    let mut k = 0;
    while k * ot < nt {
        for o in old.notes() {
            let at = o.at as i64 + k * ot;
            if at >= nt {
                continue;
            }
            if new.notes().iter().any(|n| n.at as i64 == at && n.note == o.note) {
                continue;
            }
            if !new.push(Note { at: at as u16, len: (o.len as i64).min(nt - 3) as u16, note: o.note, vel: o.vel }) {
                full = true;
            }
        }
        k += 1;
    }
    let op = old.points().max(1);
    for h in 0..HANDS {
        for i in 0..new.points() {
            if new.ctl[h][i] == CTL_NONE {
                new.ctl[h][i] = old.ctl[h][i % op];
            }
        }
    }
    full
}
