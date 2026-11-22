//! MERGE EDITS: when a pattern made by a technique has been edited by hand and one of the technique's numbers is
//! moved, the hand edits can be replayed on top of the curve the new numbers make.
//!
//! The edits are a list of operations RELATIVE TO THE GENERATED CURVE, found by comparing the pattern as it is now
//! with the curve its (old) numbers make (`diff`): a node moved by a time and a position, a node's segment shape
//! changed, a node added (between two generated nodes, at a fraction of the way, so many beats above the curve), a
//! node deleted, a gate changed (by what each of its five numbers moved), added (a distance from a generated node)
//! or deleted. Nothing about them has to be stored: the old numbers are kept with the pattern, so the operations are
//! found again whenever they are needed, whichever tool made the edit (a drag, the number pad, QUANTISE, a recording).
//!
//! `merge` then replays them on the curve the new numbers make. A generated node is found again by its INDEX in
//! the technique's structure when the new numbers make as many nodes as the old ones did, and otherwise by the
//! nearest node in time (within half a beat, each new node taken by one old node at most). An edit whose target no
//! longer exists is DROPPED, and listed (`MergeResult::dropped`), never silently.

use super::model::*;

/// One hand edit, in terms of the generated pattern's nodes and gates (0-based indices into the old generated lists).
#[derive(Clone, Debug, PartialEq)]
pub enum EditOp {
    /// Generated node `i` was moved by `dt` beats and `dp` turns.
    NodeMove { i: usize, dt: f32, dp: f32 },
    /// The segment after generated node `i` was made smooth or linear.
    NodeShape { i: usize, smooth: bool },
    /// A node was added `frac` of the way from generated node `prev` to generated node `next`, `dp` turns above the
    /// generated curve there.
    NodeAdd { prev: usize, next: usize, frac: f32, dp: f32, smooth: bool },
    NodeDelete { i: usize },
    /// Generated gate `i`'s start, end, level, attack and release moved by these amounts.
    GateChange { i: usize, d: [f32; 5] },
    /// A gate was added: `dt0` and `dt1` beats from generated node `at`.
    GateAdd { at: usize, dt0: f32, dt1: f32, level: f32, attack: f32, release: f32 },
    GateDelete { i: usize },
}

impl EditOp {
    /// A few capital words for the list of what was dropped (1-based numbers, as the screen counts).
    pub fn describe(&self) -> String {
        match self {
            EditOp::NodeMove { i, dt, dp } => format!("NODE {} MOVED {:+.2} BEAT {:+.2} TURN", i + 1, dt, dp),
            EditOp::NodeShape { i, smooth } => format!("NODE {} SEGMENT MADE {}", i + 1, if *smooth { "SMOOTH" } else { "LINEAR" }),
            EditOp::NodeAdd { prev, next, .. } => format!("NODE ADDED BETWEEN {} AND {}", prev + 1, next + 1),
            EditOp::NodeDelete { i } => format!("NODE {} DELETED", i + 1),
            EditOp::GateChange { i, .. } => format!("GATE {} CHANGED", i + 1),
            EditOp::GateAdd { at, dt0, .. } => format!("GATE ADDED NEAR NODE {} ({:+.2} BEAT)", at + 1, dt0),
            EditOp::GateDelete { i } => format!("GATE {} DELETED", i + 1),
        }
    }
}

const NODE_GAP: f32 = 0.6;
const GATE_GAP: f32 = 1.0;
const EPS: f32 = 1e-4;
/// A generated node is found again by time (when the counts differ) only this close, beats.
const NEAR: f32 = 0.5;

/// The cheapest order-keeping pairing of `n` things with `m` things: pairs `(Some(i), Some(j))` matched, `(Some(i),
/// None)` left over in the first list, `(None, Some(j))` left over in the second. `cost(i, j)` is what pairing them
/// costs and `gap` what leaving one over costs, so two things further apart than two gaps are left over, not paired.
fn align(n: usize, m: usize, cost: &dyn Fn(usize, usize) -> f32, gap: f32) -> Vec<(Option<usize>, Option<usize>)> {
    let mut d = vec![vec![0.0f32; m + 1]; n + 1];
    for (i, row) in d.iter_mut().enumerate() {
        row[0] = i as f32 * gap;
    }
    for j in 0..=m {
        d[0][j] = j as f32 * gap;
    }
    for i in 1..=n {
        for j in 1..=m {
            d[i][j] = (d[i - 1][j - 1] + cost(i - 1, j - 1)).min(d[i - 1][j] + gap).min(d[i][j - 1] + gap);
        }
    }
    let (mut i, mut j) = (n, m);
    let mut out = Vec::with_capacity(n + m);
    while i > 0 || j > 0 {
        if i > 0 && j > 0 && (d[i][j] - (d[i - 1][j - 1] + cost(i - 1, j - 1))).abs() < 1e-5 {
            out.push((Some(i - 1), Some(j - 1)));
            i -= 1;
            j -= 1;
        } else if i > 0 && (d[i][j] - (d[i - 1][j] + gap)).abs() < 1e-5 {
            out.push((Some(i - 1), None));
            i -= 1;
        } else {
            out.push((None, Some(j - 1)));
            j -= 1;
        }
    }
    out.reverse();
    out
}

/// The hand edits that turn `base` (the pattern its numbers make) into `edited`.
pub fn diff(base: &Pattern, edited: &Pattern) -> Vec<EditOp> {
    let mut ops = Vec::new();
    let (bn, en) = (&base.nodes, &edited.nodes);
    if bn.len() >= 2 && en.len() >= 2 {
        // the first and the last node are the same node on both sides; the ones between are paired by cost
        let (nb, ne) = (bn.len() - 2, en.len() - 2);
        let pairs = align(nb, ne, &|i, j| (bn[i + 1].t - en[j + 1].t).abs() + (bn[i + 1].p - en[j + 1].p).abs(), NODE_GAP);
        let mut all: Vec<(Option<usize>, Option<usize>)> = vec![(Some(0), Some(0))];
        all.extend(pairs.into_iter().map(|(a, b)| (a.map(|x| x + 1), b.map(|x| x + 1))));
        all.push((Some(bn.len() - 1), Some(en.len() - 1)));
        let curve = Rendered::grid(base);
        for (k, (a, b)) in all.iter().enumerate() {
            match (a, b) {
                (Some(i), Some(j)) => {
                    let (x, y) = (bn[*i], en[*j]);
                    let ends = *i == 0 || *i == bn.len() - 1;
                    let dt = if ends { 0.0 } else { y.t - x.t };
                    if dt.abs() > EPS || (y.p - x.p).abs() > EPS {
                        ops.push(EditOp::NodeMove { i: *i, dt, dp: y.p - x.p });
                    }
                    if *i + 1 < bn.len() && y.smooth != x.smooth {
                        ops.push(EditOp::NodeShape { i: *i, smooth: y.smooth });
                    }
                }
                (Some(i), None) => ops.push(EditOp::NodeDelete { i: *i }),
                (None, Some(j)) => {
                    // between the nearest paired generated nodes before and after it
                    let prev = all[..k].iter().rev().find_map(|(a, _)| *a).unwrap_or(0);
                    let next = all[k + 1..].iter().find_map(|(a, _)| *a).unwrap_or(bn.len() - 1);
                    let y = en[*j];
                    let h = (bn[next].t - bn[prev].t).max(1e-6);
                    ops.push(EditOp::NodeAdd { prev, next, frac: ((y.t - bn[prev].t) / h).clamp(0.0, 1.0), dp: y.p - curve.pos_grid(y.t), smooth: y.smooth });
                }
                (None, None) => {}
            }
        }
    }
    let (bg, eg) = (&base.gates, &edited.gates);
    let pairs = align(bg.len(), eg.len(), &|i, j| (bg[i].t0 - eg[j].t0).abs() + (bg[i].t1 - eg[j].t1).abs() + 0.5 * (bg[i].level - eg[j].level).abs(), GATE_GAP);
    for (a, b) in pairs {
        match (a, b) {
            (Some(i), Some(j)) => {
                let (x, y) = (bg[i], eg[j]);
                let d = [y.t0 - x.t0, y.t1 - x.t1, y.level - x.level, y.attack - x.attack, y.release - x.release];
                if d.iter().any(|v| v.abs() > EPS) {
                    ops.push(EditOp::GateChange { i, d });
                }
            }
            (Some(i), None) => ops.push(EditOp::GateDelete { i }),
            (None, Some(j)) => {
                let y = eg[j];
                let at = bn.iter().rposition(|n| n.t <= y.t0 + EPS).unwrap_or(0);
                ops.push(EditOp::GateAdd { at, dt0: y.t0 - bn[at].t, dt1: y.t1 - bn[at].t, level: y.level, attack: y.attack, release: y.release });
            }
            (None, None) => {}
        }
    }
    ops
}

/// For each old time, the index of the new one it stands for: the same index when both lists are as long as each other,
/// else the nearest in time (within `NEAR` beats; each new one is taken by one old one at most). With `ends`, the
/// first and last are each other's.
fn find_again(old: &[f32], new: &[f32], ends: bool) -> Vec<Option<usize>> {
    if old.len() == new.len() {
        return (0..old.len()).map(Some).collect();
    }
    let mut out: Vec<Option<usize>> = vec![None; old.len()];
    let mut taken = vec![false; new.len()];
    if ends && !old.is_empty() && !new.is_empty() {
        out[0] = Some(0);
        taken[0] = true;
        let (lo, ln) = (old.len() - 1, new.len() - 1);
        if lo > 0 && ln > 0 {
            out[lo] = Some(ln);
            taken[ln] = true;
        }
    }
    let mut cand: Vec<(f32, usize, usize)> = Vec::new();
    for (i, a) in old.iter().enumerate() {
        for (j, b) in new.iter().enumerate() {
            if (a - b).abs() <= NEAR && out[i].is_none() && !taken[j] {
                cand.push(((a - b).abs(), i, j));
            }
        }
    }
    cand.sort_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)).then(x.2.cmp(&y.2)));
    for (_, i, j) in cand {
        if out[i].is_none() && !taken[j] {
            out[i] = Some(j);
            taken[j] = true;
        }
    }
    out
}

/// What a merge did.
#[derive(Clone, Debug)]
pub struct MergeResult {
    /// The curve the new numbers make with the edits on it.
    pub pat: Pattern,
    /// How many edits found their place.
    pub applied: usize,
    /// The edits that found none (and why), one line each.
    pub dropped: Vec<String>,
}

/// The edits that turn `old_base` into `edited`, replayed on `new_base` (what the new numbers make). `Err` when the
/// pattern's length was changed (the edits would not mean the same thing).
pub fn merge(old_base: &Pattern, edited: &Pattern, new_base: &Pattern) -> Result<MergeResult, String> {
    if old_base.bars != edited.bars || old_base.bars != new_base.bars {
        return Err("THE LENGTH WAS CHANGED: MERGE NEEDS THE SAME NUMBER OF BARS".into());
    }
    let ops = diff(old_base, edited);
    replay(&ops, old_base, new_base)
}

/// Replays `ops` (found against `old_base`) on `new_base`.
pub fn replay(ops: &[EditOp], old_base: &Pattern, new_base: &Pattern) -> Result<MergeResult, String> {
    let on: Vec<f32> = old_base.nodes.iter().map(|n| n.t).collect();
    let nn: Vec<f32> = new_base.nodes.iter().map(|n| n.t).collect();
    let nmap = find_again(&on, &nn, true);
    let og: Vec<f32> = old_base.gates.iter().map(|g| (g.t0 + g.t1) / 2.0).collect();
    let ng: Vec<f32> = new_base.gates.iter().map(|g| (g.t0 + g.t1) / 2.0).collect();
    let gmap = find_again(&og, &ng, false);

    struct W {
        n: Node,
        gone: bool,
    }
    let mut nodes: Vec<W> = new_base.nodes.iter().map(|n| W { n: *n, gone: false }).collect();
    let mut gates: Vec<(Gate, bool)> = new_base.gates.iter().map(|g| (*g, false)).collect();
    let curve = Rendered::grid(new_base);
    let len = new_base.len();
    let last = new_base.nodes.len() - 1;
    let (mut applied, mut dropped) = (0usize, Vec::<String>::new());
    let mut adds: Vec<Node> = Vec::new();
    let mut gate_adds: Vec<Gate> = Vec::new();
    for op in ops {
        let miss = |why: &str, dropped: &mut Vec<String>| dropped.push(format!("{}: {}", op.describe(), why));
        match op {
            EditOp::NodeMove { i, dt, dp } => match nmap.get(*i).copied().flatten() {
                Some(j) if !nodes[j].gone => {
                    if j != 0 && j != last {
                        nodes[j].n.t += dt;
                    }
                    nodes[j].n.p += dp;
                    applied += 1;
                }
                _ => miss("GONE", &mut dropped),
            },
            EditOp::NodeShape { i, smooth } => match nmap.get(*i).copied().flatten() {
                Some(j) if !nodes[j].gone && j != last => {
                    nodes[j].n.smooth = *smooth;
                    applied += 1;
                }
                _ => miss("GONE", &mut dropped),
            },
            EditOp::NodeDelete { i } => match nmap.get(*i).copied().flatten() {
                Some(j) if j != 0 && j != last && !nodes[j].gone => {
                    nodes[j].gone = true;
                    applied += 1;
                }
                _ => miss("GONE", &mut dropped),
            },
            EditOp::NodeAdd { prev, next, frac, dp, smooth } => match (nmap.get(*prev).copied().flatten(), nmap.get(*next).copied().flatten()) {
                (Some(a), Some(b)) if a < b => {
                    let t = new_base.nodes[a].t + frac * (new_base.nodes[b].t - new_base.nodes[a].t);
                    adds.push(Node { t, p: curve.pos_grid(t) + dp, smooth: *smooth });
                    applied += 1;
                }
                _ => miss("NO NEIGHBOURS NOW", &mut dropped),
            },
            EditOp::GateChange { i, d } => match gmap.get(*i).copied().flatten() {
                Some(j) if !gates[j].1 => {
                    let g = &mut gates[j].0;
                    g.t0 += d[0];
                    g.t1 += d[1];
                    g.level += d[2];
                    g.attack += d[3];
                    g.release += d[4];
                    applied += 1;
                }
                _ => miss("GONE", &mut dropped),
            },
            EditOp::GateDelete { i } => match gmap.get(*i).copied().flatten() {
                Some(j) if !gates[j].1 => {
                    gates[j].1 = true;
                    applied += 1;
                }
                _ => miss("GONE", &mut dropped),
            },
            EditOp::GateAdd { at, dt0, dt1, level, attack, release } => match nmap.get(*at).copied().flatten() {
                Some(j) => {
                    let t = new_base.nodes[j].t;
                    gate_adds.push(Gate { t0: t + dt0, t1: t + dt1, level: *level, attack: *attack, release: *release });
                    applied += 1;
                }
                None => miss("NO NODE NEAR IT NOW", &mut dropped),
            },
        }
    }
    // the nodes in time order; two that end up closer than a 64th are one (the later is dropped, and said)
    let mut all: Vec<Node> = nodes.iter().filter(|w| !w.gone).map(|w| w.n).collect();
    all.extend(adds);
    for n in all.iter_mut() {
        n.t = n.t.clamp(0.0, len);
        n.p = n.p.clamp(POS_MIN, POS_MAX);
    }
    // the ends stay at the ends
    let first_p = all.first().map(|n| n.p);
    let _ = first_p;
    all.sort_by(|a, b| a.t.total_cmp(&b.t));
    let mut kept: Vec<Node> = Vec::with_capacity(all.len());
    for n in all {
        match kept.last() {
            Some(l) if n.t - l.t < MIN_GAP * 0.999 => dropped.push(format!("A NODE AT {:.2} BEAT LANDED ON ANOTHER: ONE KEPT", n.t)),
            _ => kept.push(n),
        }
    }
    // the gates in order, none over another
    let mut gs: Vec<Gate> = gates.iter().filter(|g| !g.1).map(|g| g.0).collect();
    gs.extend(gate_adds);
    for g in gs.iter_mut() {
        g.t0 = g.t0.clamp(0.0, len);
        g.t1 = g.t1.clamp(0.0, len);
        g.level = g.level.clamp(0.0, 1.0);
        g.attack = g.attack.clamp(0.0, MAX_RAMP);
        g.release = g.release.clamp(0.0, MAX_RAMP);
    }
    gs.sort_by(|a, b| a.t0.total_cmp(&b.t0));
    let mut kept_g: Vec<Gate> = Vec::with_capacity(gs.len());
    for mut g in gs {
        if let Some(l) = kept_g.last() {
            if g.t0 < l.t1 {
                if g.t1 <= l.t1 + MIN_GATE * 0.999 {
                    dropped.push(format!("A GATE AT {:.2} BEAT LAY INSIDE ANOTHER: ONE KEPT", g.t0));
                    continue;
                }
                g.t0 = l.t1;
            }
        }
        if g.t1 - g.t0 < MIN_GATE * 0.999 {
            dropped.push(format!("A GATE AT {:.2} BEAT BECAME TOO SHORT", g.t0));
            continue;
        }
        kept_g.push(g);
    }
    let mut pat = new_base.clone();
    pat.nodes = kept;
    pat.gates = kept_g;
    pat.sanitise();
    pat.validate().map_err(|e| format!("THE MERGE WAS NOT A WHOLE PATTERN ({e})"))?;
    Ok(MergeResult { pat, applied, dropped })
}
