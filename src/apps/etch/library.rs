//! Etch's library: 24 patterns for the techniques scratch DJs have common names for.
//!
//! **The library is original.** Techniques and their names belong to the DJ community. These patterns were written for
//! Etch from a general understanding of how each technique moves the record and the fader, in Etch's own format.
//! They are not transcriptions of anyone's notation or of any book (in particular not of the TTM booklet, whose
//! notation is (c) 2000 its authors), they do not claim to match any player's routine, and nothing here was traced
//! or copied. Each entry says `origin: original`.
//!
//! The data is this table: a pattern is a line of nodes (`t:p`, a trailing `l` makes the segment to the next node a
//! straight line) and a line of gates (`t0-t1`, then optionally `@level` and `~ramp`), times in beats and positions in
//! turns. Every pattern begins and ends at position 0, so it repeats without a jump, and every one is checked by a test.

use super::model::*;
use std::sync::OnceLock;

pub const CATEGORIES: [&str; 3] = ["BASIC", "FADER", "COMBO"];
pub const ORIGIN: &str = "original";

pub struct Entry {
    pub name: &'static str,
    pub category: usize,
    /// 1 (first lesson) to 5 (needs practice).
    pub difficulty: u8,
    pub description: String,
    pub origin: &'static str,
    pub pattern: Pattern,
}

fn nodes(s: &str) -> Vec<Node> {
    s.split_whitespace()
        .map(|tok| {
            let (tok, smooth) = match tok.strip_suffix('l') {
                Some(x) => (x, false),
                None => (tok, true),
            };
            let (t, p) = tok.split_once(':').expect("t:p");
            Node { t: t.parse().expect("t"), p: p.parse().expect("p"), smooth }
        })
        .collect()
}

fn gates(s: &str) -> Vec<Gate> {
    s.split_whitespace()
        .map(|tok| {
            let (span, mut rest) = tok.split_at(tok.find(['@', '~']).unwrap_or(tok.len()));
            let (a, b) = span.split_once('-').expect("t0-t1");
            let (mut level, mut ramp) = (1.0f32, 0.0f32);
            while !rest.is_empty() {
                let kind = rest.as_bytes()[0];
                let end = rest[1..].find(['@', '~']).map_or(rest.len(), |i| i + 1);
                let v: f32 = rest[1..end].parse().expect("number");
                if kind == b'@' {
                    level = v;
                } else {
                    ramp = v;
                }
                rest = &rest[end..];
            }
            Gate { t0: a.parse().expect("t0"), t1: b.parse().expect("t1"), level, attack: ramp, release: ramp }
        })
        .collect()
}

/// Alternating `lo` and `hi` nodes every `step` beats from `t0`, ending on `lo` at `t1`.
fn zig(t0: f32, t1: f32, step: f32, lo: f32, hi: f32) -> String {
    let n = ((t1 - t0) / step).round() as i32;
    (0..=n).map(|k| format!("{}:{}", t0 + k as f32 * step, if k % 2 == 0 { lo } else { hi })).collect::<Vec<_>>().join(" ")
}
/// A gate of `len` beats every `every` beats, `count` times from `t0`.
fn taps(t0: f32, every: f32, len: f32, count: usize) -> String {
    (0..count).map(|k| format!("{}-{}", t0 + k as f32 * every, t0 + k as f32 * every + len)).collect::<Vec<_>>().join(" ")
}

struct Spec {
    name: &'static str,
    category: usize,
    difficulty: u8,
    description: &'static str,
    sound: &'static str,
    bpm: u16,
    nodes: String,
    gates: String,
}

fn build(s: Spec) -> Entry {
    let mut p = Pattern { name: s.name.to_string(), sound: s.sound.to_string(), bpm: s.bpm, swing: 0, bars: 1, nodes: nodes(&s.nodes), gates: gates(&s.gates) };
    p.sanitise();
    Entry { name: s.name, category: s.category, difficulty: s.difficulty, description: s.description.to_string(), origin: ORIGIN, pattern: p }
}

/// A pattern of two bars made from two of one bar, the second after the first (both end where they began).
fn fill(name: &'static str, desc: &'static str, a: &Entry, b: &Entry, difficulty: u8) -> Entry {
    let shift = a.pattern.len();
    let mut p = a.pattern.clone();
    p.name = name.to_string();
    p.bars = 2;
    p.nodes.pop();
    p.nodes.extend(b.pattern.nodes.iter().map(|n| Node { t: n.t + shift, ..*n }));
    p.gates.extend(b.pattern.gates.iter().map(|g| Gate { t0: g.t0 + shift, t1: g.t1 + shift, ..*g }));
    p.sanitise();
    Entry { name, category: 2, difficulty, description: desc.to_string(), origin: ORIGIN, pattern: p }
}

/// The library, in the order the list shows it (BASIC, then FADER, then COMBO).
pub fn all() -> &'static [Entry] {
    static L: OnceLock<Vec<Entry>> = OnceLock::new();
    L.get_or_init(|| {
        let sp = |name, category, difficulty, description, sound, nodes: String, gates: String| Spec { name, category, difficulty, description, sound, bpm: 92, nodes, gates };
        let mut v: Vec<Entry> = Vec::new();
        // ---- BASIC
        v.push(build(sp("BABY", 0, 1, "Even pushes and pulls, a stroke a beat, the fader left open.", "AH", "0:0 1:0.3 2:0 3:0.3 4:0".into(), "0-4".into())));
        v.push(build(sp("BABY 16THS", 0, 2, "Short quick strokes, four to a beat, the fader left open.", "AH", zig(0.0, 4.0, 0.25, 0.0, 0.12), "0-4".into())));
        v.push(build(sp("FORWARD", 0, 2, "Open on the push, shut on the pull: sound on the push only.", "AH", "0:0 0.5:0.3 1:0 1.5:0.3 2:0 2.5:0.3 3:0 3.5:0.3 4:0".into(), "0-0.5~0.02 1-1.5~0.02 2-2.5~0.02 3-3.5~0.02".into())));
        v.push(build(sp("BACKSPIN-FORWARD", 0, 3, "A push, a spin back of a turn and a half, then forward.", "AH", "0:0 1:0.25 1.5:0.25 2.5:-1.4 3.2:-1.4 4:0".into(), "0-2.6~0.03 3.3-4~0.03".into())));
        v.push(build(sp("TEAR", 0, 2, "Each stroke made in two halves with a stop between.", "AH", "0:0 0.5:0.2 0.75:0.2 1.25:0.4 2:0 2.5:0.2 2.75:0.2 3.25:0.4 4:0".into(), "0-4".into())));
        v.push(build(sp("SCRIBBLE", 0, 3, "Tiny fast shakes, thirty-two to a bar, fader open.", "AH", format!("{} 4:0", zig(0.0, 3.0, 0.125, 0.0, 0.05)), "0-3.25~0.01".into())));
        v.push(build(sp("DRAG", 0, 2, "A slow pull back over three beats, then a quick catch-up.", "AH", "0:0 3:-0.35 4:0".into(), "0-3.9".into())));
        v.push(build(sp("HYDROPLANE", 0, 3, "Light fast shakes that die away, fader half open.", "AH", {
            let mut s = String::from("0:0");
            for k in 0..16 {
                s += &format!(" {}:{}", 0.125 + k as f32 * 0.25, if k % 2 == 0 { 0.08 * (1.0 - k as f32 / 18.0) } else { 0.0 });
            }
            s += " 4:0";
            s
        }, "0-4@0.5~0.05".into())));
        // ---- FADER
        v.push(build(sp("CHIRP", 1, 2, "A push, the fader opened for a short burst at its top.", "AH", "0:0 0.5:0.3 1:0 1.5:0.3 2:0 2.5:0.3 3:0 3.5:0.3 4:0".into(), "0.3-0.5~0.02 1.3-1.5~0.02 2.3-2.5~0.02 3.3-3.5~0.02".into())));
        v.push(build(sp("STAB", 1, 2, "The record creeps on; the fader is hit on the beat.", "STAB", "0:0 3:0.55 4:0".into(), "0-0.18 1-1.18 2-2.18 2.5-2.68".into())));
        v.push(build(sp("STAB 8THS", 1, 3, "The same creep with a stab on every eighth note.", "STAB", "0:0 3.5:0.65 4:0".into(), taps(0.0, 0.5, 0.18, 7))));
        v.push(build(sp("TRANSFORMER", 1, 3, "Slow record, the fader cut on and off every eighth.", "AH", "0:0 2:0.5 4:0".into(), taps(0.0, 0.5, 0.25, 8))));
        v.push(build(sp("FLARE 1-CLICK", 1, 4, "The fader shuts once mid-push, so a push sounds twice.", "AH", "0:0 1:0.4 2:0 3:0.4 4:0".into(), "0-0.45 0.55-1 2-2.45 2.55-3".into())));
        v.push(build(sp("FLARE 2-CLICK", 1, 5, "The fader shuts twice a push: three sounds a push.", "AH", "0:0 1:0.4 2:0 3:0.4 4:0".into(), "0-0.3 0.4-0.6 0.7-1 2-2.3 2.4-2.6 2.7-3".into())));
        v.push(build(sp("TWIDDLE", 1, 4, "A small fast shake with a quick fader tap on each stroke.", "AH", format!("{} 4:0", zig(0.0, 2.0, 0.125, 0.0, 0.06)), taps(0.0, 0.125, 0.0625, 16))));
        v.push(build(sp("CRAB", 1, 5, "Four quick fader taps a beat while the record creeps on.", "AH", "0:0 2:0.5 4:0".into(), (0..4).map(|b| taps(b as f32, 0.125, 0.0625, 4)).collect::<Vec<_>>().join(" "))));
        // ---- COMBO
        v.push(build(sp("ORBIT", 2, 4, "A flare on the push and another on the pull.", "AH", "0:0 1:0.4 2:0 3:0.4 4:0".into(), "0-0.45 0.55-1 1-1.45 1.55-2 2-2.45 2.55-3 3-3.45 3.55-4".into())));
        v.push(build(sp("CHIRP-FLARE", 2, 4, "Two chirps, then a one-click flare: half a bar of each.", "AH", "0:0 0.5:0.3 1:0 1.5:0.3 2:0 3:0.4 4:0".into(), "0.3-0.5~0.02 1.3-1.5~0.02 2-2.45 2.55-3".into())));
        let get = |v: &Vec<Entry>, n: &str| v.iter().position(|e| e.name == n).unwrap_or(0);
        let pairs: [(&'static str, &'static str, &str, &str, u8); 6] = [
            ("BABY>CHIRP FILL", "A bar of baby, then a bar of chirps to finish the phrase.", "BABY", "CHIRP", 2),
            ("FWD>TEAR FILL", "A bar of forwards, then a bar of tears.", "FORWARD", "TEAR", 3),
            ("SCRIB>STAB FILL", "A bar of scribble, then stabs on the beat.", "SCRIBBLE", "STAB", 3),
            ("BACKSPIN>BABY FILL", "A backspin that drops into a bar of baby.", "BACKSPIN-FORWARD", "BABY", 3),
            ("TRANS>FLARE FILL", "A bar of transformer, then a bar of one-click flares.", "TRANSFORMER", "FLARE 1-CLICK", 4),
            ("CRAB>HYDRO FILL", "A bar of crabs, then a bar of hydroplane.", "CRAB", "HYDROPLANE", 5),
        ];
        for (name, desc, a, b, d) in pairs {
            let e = fill(name, desc, &v[get(&v, a)], &v[get(&v, b)], d);
            v.push(e);
        }
        v
    })
}

pub fn count_of(category: usize) -> usize {
    all().iter().filter(|e| e.category == category).count()
}

/// The indices (into `all()`) of one category, in list order.
pub fn of_category(category: usize) -> Vec<usize> {
    (0..all().len()).filter(|i| all()[*i].category == category).collect()
}
