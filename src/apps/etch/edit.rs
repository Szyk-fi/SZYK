//! EDIT: what can be done to a pattern, or to a range of it. Every function takes a pattern and gives it back whole
//! (`sanitise`d), so the app can keep what it was in the undo list. Times are beats, `(a, b)` is a range of them.

use super::model::*;

pub type Range = (f32, f32);

/// A piece of a pattern, with its times counted from its own start.
#[derive(Clone, PartialEq, Debug)]
pub struct Clip {
    pub len: f32,
    pub nodes: Vec<Node>,
    pub gates: Vec<Gate>,
}

/// `t` on the grid (`grid` 0: as it is), kept inside the pattern.
pub fn snap(t: f32, grid: f32, len: f32) -> f32 {
    let v = if grid > 0.0 { (t / grid).round() * grid } else { t };
    v.clamp(0.0, len)
}

fn ordered(r: Range, len: f32) -> Range {
    let (a, b) = (r.0.min(r.1).clamp(0.0, len), r.0.max(r.1).clamp(0.0, len));
    if b - a < MIN_GAP {
        (0.0, len)
    } else {
        (a, b)
    }
}

/// A node at `t` on the curve as it is, so a range can be cut there without changing the shape.
fn boundary(p: &mut Pattern, t: f32) {
    if t <= MIN_GAP * 0.5 || t >= p.len() - MIN_GAP * 0.5 {
        return;
    }
    if p.nodes.iter().any(|n| (n.t - t).abs() < MIN_GAP) {
        return;
    }
    let v = Rendered::grid(p).pos_grid(t);
    let i = p.nodes.iter().position(|n| n.t > t).unwrap_or(p.nodes.len());
    let smooth = if i > 0 { p.nodes[i - 1].smooth } else { true };
    p.nodes.insert(i, Node { t, p: v, smooth });
}

/// Splits the gate that spans `t` in two, so a range can be cut there.
fn split_gate(p: &mut Pattern, t: f32) {
    if let Some(i) = p.gates.iter().position(|g| g.t0 + MIN_GATE < t && t < g.t1 - MIN_GATE) {
        let g = p.gates[i];
        p.gates[i] = Gate { t1: t, release: 0.0, ..g };
        p.gates.insert(i + 1, Gate { t0: t, attack: 0.0, ..g });
    }
}

pub fn quantise(p: &Pattern, r: Range, grid: f32) -> Pattern {
    quantise_by(p, r, grid, 1.0)
}

/// Like `quantise`, but each time goes only `strength` (0..1) of the way to the grid: 1 puts it on the grid, a half
/// tightens it by half.
pub fn quantise_by(p: &Pattern, r: Range, grid: f32, strength: f32) -> Pattern {
    let k = if strength.is_finite() { strength.clamp(0.0, 1.0) } else { 1.0 };
    let pull = |t: f32, len: f32| t + (snap(t, grid, len) - t) * k;
    let mut q = p.clone();
    if grid <= 0.0 {
        return q;
    }
    let (a, b) = ordered(r, q.len());
    let len = q.len();
    let last = q.nodes.len() - 1;
    for (i, n) in q.nodes.iter_mut().enumerate() {
        if i != 0 && i != last && n.t >= a && n.t <= b {
            n.t = pull(n.t, len);
        }
    }
    for g in q.gates.iter_mut() {
        if g.t0 >= a && g.t0 <= b {
            g.t0 = pull(g.t0, len);
        }
        if g.t1 >= a && g.t1 <= b {
            g.t1 = pull(g.t1, len);
        }
    }
    q.sanitise();
    q
}

/// The range `r` made `factor` times as long (STRETCH over 1, SQUASH under 1); what is after it moves with its end.
/// What no longer fits in the pattern is cut off; a shorter pattern ends on its last position.
pub fn stretch(p: &Pattern, r: Range, factor: f32) -> Pattern {
    let factor = if factor.is_finite() { factor.clamp(0.25, 4.0) } else { 1.0 };
    let mut q = p.clone();
    let len = q.len();
    let (a, b) = ordered(r, len);
    boundary(&mut q, a);
    boundary(&mut q, b);
    split_gate(&mut q, a);
    split_gate(&mut q, b);
    let nb = a + (b - a) * factor;
    let map = |t: f32| if t <= a { t } else if t <= b { a + (t - a) * factor } else { t + (nb - b) };
    let nodes: Vec<Node> = q.nodes.iter().map(|n| Node { t: map(n.t), ..*n }).collect();
    let gates: Vec<Gate> = q.gates.iter().map(|g| Gate { t0: map(g.t0), t1: map(g.t1), ..*g }).collect();
    q.nodes = fit_nodes(nodes, len);
    q.gates = gates.into_iter().filter(|g| g.t0 < len - MIN_GATE).map(|g| Gate { t1: g.t1.min(len), ..g }).collect();
    q.sanitise();
    q
}

/// Nodes (any times, in order) cut to a pattern of `len` beats: those past its end go, and its last node is on the
/// curve at `len`.
fn fit_nodes(mut nodes: Vec<Node>, len: f32) -> Vec<Node> {
    let long = nodes.last().map_or(0.0, |n| n.t).max(len);
    if nodes.last().is_some_and(|n| n.t > len) {
        let tang = tangents(&nodes);
        let r = Rendered { nodes: nodes.clone(), gates: vec![], tang, len: long, swing: 0.0, drift: Drift::default(), push: 0.0 };
        let v = r.pos_grid(len);
        let smooth = nodes.iter().rev().find(|n| n.t < len).map_or(true, |n| n.smooth);
        nodes.retain(|n| n.t < len - MIN_GAP);
        nodes.push(Node { t: len, p: v, smooth });
    }
    nodes
}

/// The range played backwards. Where the range does not start and end at one position there is a jump at its edges.
pub fn reverse(p: &Pattern, r: Range) -> Pattern {
    let mut q = p.clone();
    let len = q.len();
    let (a, b) = ordered(r, len);
    boundary(&mut q, a);
    boundary(&mut q, b);
    split_gate(&mut q, a);
    split_gate(&mut q, b);
    let eps = MIN_GAP * 0.5;
    let (pre, rest): (Vec<Node>, Vec<Node>) = q.nodes.iter().partition(|n| n.t < a - eps);
    let (mid, post): (Vec<Node>, Vec<Node>) = rest.into_iter().partition(|n| n.t <= b + eps);
    let n = mid.len();
    let mut out = pre;
    for j in 0..n {
        let src = mid[n - 1 - j];
        let smooth = if j + 1 < n { mid[n - 2 - j].smooth } else { mid[n - 1].smooth };
        out.push(Node { t: (a + b - src.t).clamp(a, b), p: src.p, smooth });
    }
    out.extend(post);
    q.nodes = out;
    for g in q.gates.iter_mut() {
        if g.t0 >= a - eps && g.t1 <= b + eps {
            *g = Gate { t0: a + b - g.t1, t1: a + b - g.t0, level: g.level, attack: g.release, release: g.attack };
        }
    }
    q.sanitise();
    q
}

pub fn copy(p: &Pattern, r: Range) -> Clip {
    let mut q = p.clone();
    let (a, b) = ordered(r, q.len());
    boundary(&mut q, a);
    boundary(&mut q, b);
    split_gate(&mut q, a);
    split_gate(&mut q, b);
    let eps = MIN_GAP * 0.5;
    let mut nodes: Vec<Node> = q.nodes.iter().filter(|n| n.t >= a - eps && n.t <= b + eps).map(|n| Node { t: (n.t - a).clamp(0.0, b - a), ..*n }).collect();
    if nodes.first().map_or(true, |n| n.t > 0.0) {
        nodes.insert(0, Node { t: 0.0, p: Rendered::grid(&q).pos_grid(a), smooth: true });
    }
    if nodes.last().map_or(true, |n| n.t < b - a - eps) {
        nodes.push(Node { t: b - a, p: Rendered::grid(&q).pos_grid(b), smooth: true });
    }
    let gates = q.gates.iter().filter(|g| g.t0 >= a - eps && g.t1 <= b + eps).map(|g| Gate { t0: (g.t0 - a).max(0.0), t1: (g.t1 - a).min(b - a), ..*g }).collect();
    Clip { len: b - a, nodes, gates }
}

/// The clip put in at beat `at`, over what was there.
pub fn paste(p: &Pattern, clip: &Clip, at: f32) -> Pattern {
    let mut q = p.clone();
    let len = q.len();
    let at = at.clamp(0.0, len - MIN_GAP);
    let end = (at + clip.len).min(len);
    let eps = MIN_GAP * 0.5;
    let mut nodes: Vec<Node> = q.nodes.iter().filter(|n| n.t < at - eps).copied().collect();
    nodes.extend(clip.nodes.iter().filter(|n| at + n.t <= end + eps).map(|n| Node { t: at + n.t, ..*n }));
    nodes.extend(q.nodes.iter().filter(|n| n.t > end + eps).copied());
    q.nodes = nodes;
    let mut gates: Vec<Gate> = Vec::new();
    for g in q.gates.iter() {
        if g.t1 <= at || g.t0 >= end {
            gates.push(*g);
        } else {
            if g.t0 < at {
                gates.push(Gate { t1: at, release: 0.0, ..*g });
            }
            if g.t1 > end {
                gates.push(Gate { t0: end, attack: 0.0, ..*g });
            }
        }
    }
    gates.extend(clip.gates.iter().filter(|g| at + g.t0 < end).map(|g| Gate { t0: at + g.t0, t1: (at + g.t1).min(end), ..*g }));
    q.gates = gates;
    q.sanitise();
    q
}

/// Every position in the range moved by `dp` turns.
pub fn transpose(p: &Pattern, r: Range, dp: f32) -> Pattern {
    let mut q = p.clone();
    let (a, b) = ordered(r, q.len());
    for n in q.nodes.iter_mut() {
        if n.t >= a - 1e-4 && n.t <= b + 1e-4 {
            n.p = (n.p + dp).clamp(POS_MIN, POS_MAX);
        }
    }
    q.sanitise();
    q
}

/// The pattern twice as long (up to four bars): what it has, played twice. `None` at four bars.
pub fn double(p: &Pattern) -> Option<Pattern> {
    if p.bars >= MAX_BARS {
        return None;
    }
    let mut q = p.clone();
    let len = p.len();
    let copy: Vec<Node> = p.nodes.iter().skip(1).map(|n| Node { t: n.t + len, ..*n }).collect();
    q.bars = (p.bars * 2).min(MAX_BARS);
    q.nodes.extend(copy);
    q.nodes = fit_nodes(q.nodes.clone(), q.len());
    let g: Vec<Gate> = p.gates.iter().map(|g| Gate { t0: g.t0 + len, t1: g.t1 + len, ..*g }).collect();
    q.gates.extend(g);
    // three bars becomes four: the last of the copy is cut
    q.sanitise();
    Some(q)
}

/// The pattern half as long: its first half. `None` at one bar.
pub fn halve(p: &Pattern) -> Option<Pattern> {
    if p.bars <= MIN_BARS {
        return None;
    }
    let mut q = p.clone();
    q.bars = p.bars.div_ceil(2);
    let nl = q.len();
    q.nodes = fit_nodes(q.nodes.clone(), nl);
    q.gates = q.gates.iter().filter(|g| g.t0 < nl - MIN_GATE).map(|g| Gate { t1: g.t1.min(nl), ..*g }).collect();
    q.sanitise();
    Some(q)
}

/// The pattern made `bars` bars long: a longer one repeats what it was to fill the new length, a shorter one is cut.
pub fn with_bars(p: &Pattern, bars: u8) -> Pattern {
    let bars = bars.clamp(MIN_BARS, MAX_BARS);
    let mut q = p.clone();
    if bars == p.bars {
        return q;
    }
    let (old, new) = (p.len(), bars as f32 * BEATS_PER_BAR);
    let reps = if new > old { (new / old).ceil() as usize } else { 1 };
    let (mut nodes, mut gates) = (Vec::new(), Vec::new());
    for k in 0..reps {
        let sh = k as f32 * old;
        for (i, n) in p.nodes.iter().enumerate() {
            if k > 0 && i == 0 {
                continue;
            }
            nodes.push(Node { t: n.t + sh, ..*n });
        }
        gates.extend(p.gates.iter().map(|g| Gate { t0: g.t0 + sh, t1: g.t1 + sh, ..*g }));
    }
    q.bars = bars;
    q.nodes = fit_nodes(nodes, new);
    q.gates = gates.into_iter().filter(|g| g.t0 < new - MIN_GATE).map(|g| Gate { t1: g.t1.min(new), ..g }).collect();
    q.sanitise();
    q
}

/// A pattern with what made it, as the undo list keeps it (so UNDO brings the numbers of a technique back too).
#[derive(Clone, PartialEq, Debug)]
pub struct Snap {
    pub pat: Pattern,
    pub tech: Option<super::techniques::TechState>,
}

/// The undo and redo lists.
#[derive(Default)]
pub struct History {
    undo: Vec<Snap>,
    redo: Vec<Snap>,
}

impl History {
    pub const DEPTH: usize = 32;
    /// `before` is what the pattern was, about to change.
    pub fn push(&mut self, before: &Pattern) {
        self.push_snap(Snap { pat: before.clone(), tech: None });
    }
    pub fn push_snap(&mut self, before: Snap) {
        if self.undo.last() == Some(&before) {
            return;
        }
        self.undo.push(before);
        if self.undo.len() > Self::DEPTH {
            self.undo.remove(0);
        }
        self.redo.clear();
    }
    pub fn undo(&mut self, now: &Pattern) -> Option<Pattern> {
        self.undo_snap(Snap { pat: now.clone(), tech: None }).map(|s| s.pat)
    }
    pub fn undo_snap(&mut self, now: Snap) -> Option<Snap> {
        let p = self.undo.pop()?;
        self.redo.push(now);
        Some(p)
    }
    pub fn redo(&mut self, now: &Pattern) -> Option<Pattern> {
        self.redo_snap(Snap { pat: now.clone(), tech: None }).map(|s| s.pat)
    }
    pub fn redo_snap(&mut self, now: Snap) -> Option<Snap> {
        let p = self.redo.pop()?;
        self.undo.push(now);
        Some(p)
    }
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
    pub fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
    }
}
