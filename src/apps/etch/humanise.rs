//! Humanise: what makes a pattern played by the motor sound like a hand and not a machine.
//!
//! It is applied when a pattern is played, never to the pattern itself (the drawn curve is left as it was), and it is
//! deterministic: a take is made from the pattern, the settings and a seed, with `Rng`, so the same seed makes the
//! same take. With `each` on, every repeat of the pattern is a new take (the seed is mixed with the take's number);
//! otherwise every repeat is the same take.
//!
//! Each amount is a percentage; at 100 the effect is as large as the constants below.
//!
//! * TIMING: each node moves earlier or later by up to `MAX_TIMING` beats (a 1/16 note).
//! * DRIFT: the position wanders slowly (two sines, periods of a few beats) by up to `MAX_DRIFT` turns.
//! * PUSH (-100..100): the whole pattern leans early (negative) or late by up to `MAX_PUSH` beats against the beat.
//! * FADER LAG: each gate's edges move by up to `MAX_LAG_SLOP` beats and its ramps are softened by up to
//!   `MAX_LAG_SOFT` beats.
//! * GHOSTS: small extra touches between nodes: a segment of a quarter beat or more may gain one extra node that
//!   bumps the record by up to `MAX_GHOST` turns.
//! * TIRED HAND: over the bars played since the start, the timing and fader slop grow (up to three times) and the
//!   strokes shrink (by up to `TIRED_SHRINK`); it is at full after 16 bars.

use super::model::*;
use crate::apps::voice_kit::Table;

pub const MAX_TIMING: f32 = 0.0625;
pub const MAX_DRIFT: f32 = 0.08;
pub const MAX_PUSH: f32 = 0.05;
pub const MAX_LAG_SLOP: f32 = 0.03;
pub const MAX_LAG_SOFT: f32 = 0.06;
pub const MAX_GHOST: f32 = 0.04;
pub const TIRED_SHRINK: f32 = 0.2;
pub const TIRED_BARS: f32 = 16.0;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Humanise {
    pub on: bool,
    pub timing: i32,
    pub drift: i32,
    pub push: i32,
    pub lag: i32,
    pub ghost: i32,
    pub tired: i32,
    pub each: bool,
    pub seed: u32,
}

impl Humanise {
    pub const OFF: Humanise = Humanise { on: false, timing: 0, drift: 0, push: 0, lag: 0, ghost: 0, tired: 0, each: false, seed: 1 };
    pub fn read(t: &Table<NP>) -> Humanise {
        Humanise { on: t.get(H_ON) != 0, timing: t.get(H_TIMING), drift: t.get(H_DRIFT), push: t.get(H_PUSH), lag: t.get(H_LAG), ghost: t.get(H_GHOST), tired: t.get(H_TIRED), each: t.get(H_EACH) != 0, seed: t.get(H_SEED).max(1) as u32 }
    }
    /// Whether anything would change.
    pub fn active(&self) -> bool {
        self.on && (self.timing != 0 || self.drift != 0 || self.push != 0 || self.lag != 0 || self.ghost != 0 || self.tired != 0)
    }
}

/// The seed of take number `take`.
pub fn take_seed(seed: u32, take: u32) -> u64 {
    (seed as u64) << 32 ^ (take as u64).wrapping_mul(0xD1B5_4A32_D192_ED03) ^ 0x51ED_270B
}

/// The pattern as it is played in take `take`, `age_bars` bars after the performance began.
pub fn apply(p: &Pattern, h: &Humanise, take: u32, age_bars: f32) -> Rendered {
    if !h.active() {
        return Rendered::plain(p);
    }
    let len = p.len();
    let mut rng = Rng::new(take_seed(h.seed, if h.each { take } else { 0 }));
    let tired = (h.tired.clamp(0, 100) as f32 / 100.0) * (age_bars / TIRED_BARS).clamp(0.0, 1.0);
    let f = |v: i32| v.clamp(0, 100) as f32 / 100.0;
    let slop = 1.0 + 2.0 * tired;

    // the nodes: timing, then the strokes shrink, then ghosts between them
    let n = p.nodes.len();
    let amp = MAX_TIMING * f(h.timing) * slop;
    let mut t: Vec<f32> = p.nodes.iter().map(|x| x.t).collect();
    for i in 1..n.saturating_sub(1) {
        let j = rng.sym() * amp;
        let lo = t[i - 1] + MIN_GAP;
        let hi = len - MIN_GAP * (n - 1 - i) as f32;
        t[i] = (p.nodes[i].t + j).clamp(lo, hi.max(lo));
    }
    let anchor = p.nodes.first().map_or(0.0, |x| x.p);
    let shrink = 1.0 - TIRED_SHRINK * tired;
    let mut nodes: Vec<Node> = p.nodes.iter().zip(t.iter()).map(|(x, t)| Node { t: *t, p: (anchor + (x.p - anchor) * shrink).clamp(POS_MIN, POS_MAX), smooth: x.smooth }).collect();
    if h.ghost > 0 {
        let prob = 0.6 * f(h.ghost);
        let mut out = Vec::with_capacity(nodes.len() * 2);
        for i in 0..nodes.len() {
            out.push(nodes[i]);
            if i + 1 < nodes.len() {
                let (a, b) = (nodes[i], nodes[i + 1]);
                if b.t - a.t >= 0.25 {
                    // the draws are always taken, so a take does not change when an earlier segment gains no ghost
                    let (r0, r1, r2, r3) = (rng.unit(), rng.unit(), rng.unit(), rng.sym());
                    if r0 < prob {
                        let at = a.t + (b.t - a.t) * (0.35 + 0.3 * r1);
                        let mid = a.p + (b.p - a.p) * (at - a.t) / (b.t - a.t);
                        let bump = r3.signum() * MAX_GHOST * f(h.ghost) * (0.5 + 0.5 * r2);
                        out.push(Node { t: at, p: (mid + bump).clamp(POS_MIN, POS_MAX), smooth: true });
                    }
                }
            }
        }
        nodes = out;
    }

    // the fader: edges slip, ramps soften
    let slip = MAX_LAG_SLOP * f(h.lag) * slop;
    let soft = MAX_LAG_SOFT * f(h.lag);
    let mut gates: Vec<Gate> = Vec::with_capacity(p.gates.len());
    for g in p.gates.iter() {
        let (j0, j1, s0, s1) = (rng.sym(), rng.sym(), rng.unit(), rng.unit());
        let t0 = if g.t0 <= 0.0 { g.t0 } else { (g.t0 + j0 * slip).clamp(0.0, len) };
        let t1 = if g.t1 >= len { g.t1 } else { (g.t1 + j1 * slip).clamp(0.0, len) };
        let prev = gates.last().map_or(0.0, |l: &Gate| l.t1);
        let t0 = t0.max(prev);
        if t1 - t0 < MIN_GATE {
            continue;
        }
        let half = (t1 - t0) / 2.0;
        gates.push(Gate { t0, t1, level: g.level, attack: (g.attack + soft * (0.5 + 0.5 * s0)).min(MAX_RAMP).min(half), release: (g.release + soft * (0.5 + 0.5 * s1)).min(MAX_RAMP).min(half) });
    }

    // the slow wander and the lean
    let d = MAX_DRIFT * f(h.drift) * (1.0 + tired);
    let mut drift = Drift::default();
    if d > 0.0 {
        let (p0, p1, r0, r1) = (rng.unit(), rng.unit(), rng.unit(), rng.unit());
        drift = Drift { a: [d * 2.0 / 3.0, d / 3.0], period: [3.0 + 3.0 * r0, 7.0 + 6.0 * r1], phase: [p0 * std::f32::consts::TAU, p1 * std::f32::consts::TAU] };
    }
    let push = MAX_PUSH * h.push.clamp(-100, 100) as f32 / 100.0;
    Rendered::new(nodes, gates, len, swing_beats(p.swing), drift, push)
}
