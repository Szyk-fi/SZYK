//! Etch's pattern: what is drawn, recorded, saved and played, and the settings every part agrees on.
//!
//! A pattern is two lanes over one to four bars. Time is in beats (quarter notes, from the start of the pattern) and
//! position is in TURNS of the record: one turn is `TURN_SECONDS` of the sound at the platter's 33 1/3 rpm, as in
//! Scribble, so a position of 0.25 is a quarter of a turn forward of where the pattern began.
//!
//! * The position lane is a list of nodes. A segment from a node to the next is `smooth` (a monotone cubic through
//!   the nodes: it never goes past a node, so the platter never overshoots a drawn extreme) or linear.
//! * The fader lane is a list of gates: the fader is open at `level` (0..1) from `t0` to `t1`, with an attack and a
//!   release ramp (in beats), and shut everywhere else.

use crate::apps::voice_kit::Def;

pub use crate::apps::scribble::model::{RPM_33, TURN_SECONDS};

/// Beats to a bar (the pattern is in 4/4).
pub const BEATS_PER_BAR: f32 = 4.0;
/// Cells a beat is cut into for the fader table the audio thread reads and for recording (a 1/32 note is 12).
pub const RES: usize = 96;
pub const MIN_BARS: u8 = 1;
pub const MAX_BARS: u8 = 4;
pub const MAX_CELLS: usize = MAX_BARS as usize * 4 * RES;
pub const MAX_NODES: usize = 128;
pub const MAX_GATES: usize = 64;
/// The range of a position, turns.
pub const POS_MIN: f32 = -4.0;
pub const POS_MAX: f32 = 4.0;
/// The closest two nodes may be, beats (a 1/64 note).
pub const MIN_GAP: f32 = 1.0 / 64.0;
pub const MIN_GATE: f32 = 1.0 / 64.0;
pub const MAX_RAMP: f32 = 0.5;
pub const NAME_MAX: usize = 20;
pub const SLOTS: usize = 16;
pub const CHAIN: usize = 4;
pub const NO_SLOT: u8 = 255;
/// The highlight this app is drawn with when the owner has chosen nothing else.
pub const NATIVE_ACCENT: u32 = 0xCC2C00;
/// The highlight now: the app's own colour, the shared accent when apps follow it, else `NATIVE_ACCENT` (docs/THEME.md).
pub fn accent() -> u32 {
    crate::theme::accent_for("Etch", NATIVE_ACCENT)
}

/// The four modes on the rail.
pub const MODES: usize = 4;
pub const MODE_NAMES: [&str; MODES] = ["DRAW", "REC", "PLAY", "EDIT"];
pub const M_DRAW: i32 = 0;
pub const M_REC: i32 = 1;
pub const M_PLAY: i32 = 2;
pub const M_EDIT: i32 = 3;

/// The snap grids, in beats: 1/4, 1/8, 1/16, 1/32, then OFF (0).
pub const SNAPS: [&str; 5] = ["1/4", "1/8", "1/16", "1/32", "OFF"];
pub const SNAP_BEATS: [f32; 5] = [1.0, 0.5, 0.25, 0.125, 0.0];

// ---------------------------------------------------------------------------------------------- the random numbers

/// A small deterministic generator (splitmix64). A humanised take is made from one of these, seeded per take, so the
/// same seed gives the same take; nothing in Etch uses a global generator.
#[derive(Clone, Copy, Debug)]
pub struct Rng(pub u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed ^ 0x9E37_79B9_7F4A_7C15)
    }
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    /// 0..1
    pub fn unit(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / (1u64 << 24) as f32
    }
    /// -1..1
    pub fn sym(&mut self) -> f32 {
        self.unit() * 2.0 - 1.0
    }
}

// ---------------------------------------------------------------------------------------------- the pattern

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Node {
    /// Beats from the start of the pattern.
    pub t: f32,
    /// Turns of the record.
    pub p: f32,
    /// The segment to the next node is smooth (else a straight line). The last node's flag is not used.
    pub smooth: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Gate {
    pub t0: f32,
    pub t1: f32,
    /// How far open the fader is, 0..1.
    pub level: f32,
    /// Beats to open and to close (0: at once).
    pub attack: f32,
    pub release: f32,
}

impl Gate {
    pub fn open(t0: f32, t1: f32) -> Gate {
        Gate { t0, t1, level: 1.0, attack: 0.0, release: 0.0 }
    }
    /// The level at `t` (0 outside the gate).
    #[inline]
    pub fn at(&self, t: f32) -> f32 {
        if t < self.t0 || t >= self.t1 {
            return 0.0;
        }
        let a = if self.attack > 1e-6 { ((t - self.t0) / self.attack).min(1.0) } else { 1.0 };
        let r = if self.release > 1e-6 { ((self.t1 - t) / self.release).min(1.0) } else { 1.0 };
        self.level * a.min(r)
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Pattern {
    pub name: String,
    /// The sound it is made for (one of Scribble's built-in sounds, or "").
    pub sound: String,
    pub bpm: u16,
    /// Swing, percent: how late the off-beat eighths are (0..40).
    pub swing: u8,
    pub bars: u8,
    pub nodes: Vec<Node>,
    pub gates: Vec<Gate>,
}

/// A name in the characters Etch can draw and save.
pub fn clean_name(s: &str) -> String {
    let t: String = s.to_uppercase().chars().map(|c| if c.is_ascii_alphanumeric() || " >-+'.".contains(c) { c } else { ' ' }).take(NAME_MAX).collect();
    t.trim().to_string()
}

impl Pattern {
    /// An empty pattern: the record at rest and the fader open all the way through.
    pub fn blank(bars: u8) -> Pattern {
        let bars = bars.clamp(MIN_BARS, MAX_BARS);
        let len = bars as f32 * BEATS_PER_BAR;
        Pattern { name: "NEW".into(), sound: String::new(), bpm: 92, swing: 0, bars, nodes: vec![Node { t: 0.0, p: 0.0, smooth: true }, Node { t: len, p: 0.0, smooth: true }], gates: vec![Gate::open(0.0, len)] }
    }
    pub fn len(&self) -> f32 {
        self.bars.clamp(MIN_BARS, MAX_BARS) as f32 * BEATS_PER_BAR
    }
    pub fn cells(&self) -> usize {
        (self.len() * RES as f32).round() as usize
    }

    /// Brings every number inside its range, puts nodes in order, drops what cannot be kept. After this `validate` passes.
    pub fn sanitise(&mut self) {
        self.name = clean_name(&self.name);
        if self.name.is_empty() {
            self.name = "NEW".into();
        }
        self.sound = clean_name(&self.sound);
        self.bpm = self.bpm.clamp(40, 220);
        self.swing = self.swing.min(40);
        self.bars = self.bars.clamp(MIN_BARS, MAX_BARS);
        let len = self.len();
        let fin = |v: f32, d: f32| if v.is_finite() { v } else { d };
        for n in self.nodes.iter_mut() {
            n.t = fin(n.t, 0.0).clamp(0.0, len);
            n.p = fin(n.p, 0.0).clamp(POS_MIN, POS_MAX);
        }
        self.nodes.sort_by(|a, b| a.t.total_cmp(&b.t));
        let mut kept: Vec<Node> = Vec::with_capacity(self.nodes.len());
        for n in self.nodes.drain(..) {
            match kept.last() {
                Some(l) if n.t - l.t < MIN_GAP * 0.999 => {}
                _ => kept.push(n),
            }
        }
        kept.truncate(MAX_NODES);
        if kept.is_empty() {
            kept.push(Node { t: 0.0, p: 0.0, smooth: true });
        }
        if kept[0].t > 0.0 {
            kept[0].t = 0.0;
        }
        if kept.len() == 1 || kept[kept.len() - 1].t < len {
            // the pattern runs to its end: the last node is at `len`
            if len - kept[kept.len() - 1].t < MIN_GAP * 0.999 && kept.len() > 1 {
                let l = kept.len() - 1;
                kept[l].t = len;
            } else {
                let p = kept[kept.len() - 1].p;
                if kept.len() >= MAX_NODES {
                    kept.pop();
                }
                kept.push(Node { t: len, p, smooth: true });
            }
        }
        self.nodes = kept;
        for g in self.gates.iter_mut() {
            g.t0 = fin(g.t0, 0.0).clamp(0.0, len);
            g.t1 = fin(g.t1, 0.0).clamp(0.0, len);
            g.level = fin(g.level, 1.0).clamp(0.0, 1.0);
            g.attack = fin(g.attack, 0.0).clamp(0.0, MAX_RAMP);
            g.release = fin(g.release, 0.0).clamp(0.0, MAX_RAMP);
        }
        self.gates.retain(|g| g.t1 - g.t0 >= MIN_GATE * 0.999);
        self.gates.sort_by(|a, b| a.t0.total_cmp(&b.t0));
        let mut out: Vec<Gate> = Vec::with_capacity(self.gates.len());
        for mut g in self.gates.drain(..) {
            if let Some(l) = out.last() {
                if g.t0 < l.t1 {
                    g.t0 = l.t1;
                }
            }
            if g.t1 - g.t0 >= MIN_GATE * 0.999 {
                // a ramp is never longer than half the gate, so its two ramps do not cross
                let half = (g.t1 - g.t0) / 2.0;
                g.attack = g.attack.min(half);
                g.release = g.release.min(half);
                out.push(g);
            }
        }
        out.truncate(MAX_GATES);
        self.gates = out;
    }

    /// Whether the pattern is whole: nodes in time order inside the pattern, positions in range, the fader between
    /// 0 and 1, and every gate inside the pattern. `Err` says what is wrong.
    pub fn validate(&self) -> Result<(), String> {
        let len = self.len();
        if !(MIN_BARS..=MAX_BARS).contains(&self.bars) {
            return Err(format!("bars {}", self.bars));
        }
        if !(40..=220).contains(&self.bpm) {
            return Err(format!("bpm {}", self.bpm));
        }
        if self.swing > 40 {
            return Err(format!("swing {}", self.swing));
        }
        if self.name.is_empty() || self.name.chars().count() > NAME_MAX {
            return Err("name".into());
        }
        if self.nodes.len() < 2 || self.nodes.len() > MAX_NODES {
            return Err(format!("{} nodes", self.nodes.len()));
        }
        for (i, n) in self.nodes.iter().enumerate() {
            if !n.t.is_finite() || !n.p.is_finite() {
                return Err(format!("node {i} is not a number"));
            }
            if n.t < 0.0 || n.t > len + 1e-4 {
                return Err(format!("node {i} at {} is outside the {len} beats", n.t));
            }
            if !(POS_MIN..=POS_MAX).contains(&n.p) {
                return Err(format!("node {i} position {} out of range", n.p));
            }
            if i > 0 && n.t <= self.nodes[i - 1].t {
                return Err(format!("node {i} is not after node {}", i - 1));
            }
        }
        if self.nodes[0].t.abs() > 1e-4 || (self.nodes[self.nodes.len() - 1].t - len).abs() > 1e-4 {
            return Err("the nodes do not span the pattern".into());
        }
        if self.gates.len() > MAX_GATES {
            return Err("too many gates".into());
        }
        for (i, g) in self.gates.iter().enumerate() {
            if !(g.t0.is_finite() && g.t1.is_finite() && g.level.is_finite() && g.attack.is_finite() && g.release.is_finite()) {
                return Err(format!("gate {i} is not a number"));
            }
            if g.t0 < 0.0 || g.t1 > len + 1e-4 || g.t1 <= g.t0 {
                return Err(format!("gate {i} ({}..{}) does not fit the {len} beats", g.t0, g.t1));
            }
            if !(0.0..=1.0).contains(&g.level) {
                return Err(format!("gate {i} level {}", g.level));
            }
            if g.attack < 0.0 || g.release < 0.0 || g.attack + g.release > g.t1 - g.t0 + 1e-4 {
                return Err(format!("gate {i} ramps"));
            }
            if i > 0 && g.t0 < self.gates[i - 1].t1 - 1e-4 {
                return Err(format!("gate {i} overlaps gate {}", i - 1));
            }
        }
        Ok(())
    }

    // ------------------------------------------------------------------ saving

    /// The pattern as one line of text (a saved setting's value): `NAME|SOUND|BPM|SWING|BARS|nodes|gates`.
    pub fn to_text(&self) -> String {
        let nodes: Vec<String> = self.nodes.iter().map(|n| format!("{:.4}:{:.4}:{}", n.t, n.p, n.smooth as u8)).collect();
        let gates: Vec<String> = self.gates.iter().map(|g| format!("{:.4}:{:.4}:{:.3}:{:.4}:{:.4}", g.t0, g.t1, g.level, g.attack, g.release)).collect();
        format!("{}|{}|{}|{}|{}|{}|{}", self.name, self.sound, self.bpm, self.swing, self.bars, nodes.join(","), gates.join(","))
    }

    /// The pattern a line of text holds, made whole (`None` when it is not a pattern at all).
    pub fn from_text(s: &str) -> Option<Pattern> {
        let f: Vec<&str> = s.split('|').collect();
        if f.len() != 7 {
            return None;
        }
        let nodes = f[5]
            .split(',')
            .filter(|x| !x.is_empty())
            .map(|x| {
                let v: Vec<&str> = x.split(':').collect();
                (v.len() == 3).then(|| Some(Node { t: v[0].parse().ok()?, p: v[1].parse().ok()?, smooth: v[2] == "1" })).flatten()
            })
            .collect::<Option<Vec<_>>>()?;
        let gates = f[6]
            .split(',')
            .filter(|x| !x.is_empty())
            .map(|x| {
                let v: Vec<&str> = x.split(':').collect();
                (v.len() == 5).then(|| Some(Gate { t0: v[0].parse().ok()?, t1: v[1].parse().ok()?, level: v[2].parse().ok()?, attack: v[3].parse().ok()?, release: v[4].parse().ok()? })).flatten()
            })
            .collect::<Option<Vec<_>>>()?;
        let mut p = Pattern { name: f[0].to_string(), sound: f[1].to_string(), bpm: f[2].parse().ok()?, swing: f[3].parse().ok()?, bars: f[4].parse().ok()?, nodes, gates };
        p.sanitise();
        Some(p)
    }
}

// ---------------------------------------------------------------------------------------------- playing a pattern

/// Where a swung beat is: the off-beat eighth (at 0.5 of a beat) is `s` beats late.
pub fn swing_beats(swing: u8) -> f32 {
    swing.min(40) as f32 * 0.5 / 100.0
}
/// A time as the grid has it, to the time it is played at.
pub fn warp(t: f32, s: f32) -> f32 {
    if s <= 0.0 {
        return t;
    }
    let b = t.floor();
    let f = t - b;
    b + if f < 0.5 { f * (0.5 + s) / 0.5 } else { 0.5 + s + (f - 0.5) * (0.5 - s) / 0.5 }
}
/// A time as it is played, to the grid's.
pub fn unwarp(t: f32, s: f32) -> f32 {
    if s <= 0.0 {
        return t;
    }
    let b = t.floor();
    let f = t - b;
    b + if f < 0.5 + s { f * 0.5 / (0.5 + s) } else { 0.5 + (f - 0.5 - s) * 0.5 / (0.5 - s) }
}

/// A slow wander added to the position: two sines.
#[derive(Clone, Copy, Debug, Default)]
pub struct Drift {
    pub a: [f32; 2],
    pub period: [f32; 2],
    pub phase: [f32; 2],
}

impl Drift {
    pub fn at(&self, t: f32) -> f32 {
        let mut v = 0.0;
        for k in 0..2 {
            if self.a[k] != 0.0 {
                v += self.a[k] * (std::f32::consts::TAU * t / self.period[k].max(0.5) + self.phase[k]).sin();
            }
        }
        v
    }
}

/// A pattern ready to be played: nodes with their tangents, the gates, the swing, and what the humanising added
/// (a drift and a push). `Rendered::plain` is the pattern as drawn; `humanise::apply` makes the humanised one.
#[derive(Clone, Debug)]
pub struct Rendered {
    pub nodes: Vec<Node>,
    pub gates: Vec<Gate>,
    pub tang: Vec<f32>,
    pub len: f32,
    pub swing: f32,
    pub drift: Drift,
    /// Beats everything is late (negative: early).
    pub push: f32,
}

impl Rendered {
    pub fn new(nodes: Vec<Node>, gates: Vec<Gate>, len: f32, swing: f32, drift: Drift, push: f32) -> Rendered {
        let tang = tangents(&nodes);
        Rendered { nodes, gates, tang, len, swing, drift, push }
    }
    /// The pattern as drawn, with its swing.
    pub fn plain(p: &Pattern) -> Rendered {
        Rendered::new(p.nodes.clone(), p.gates.clone(), p.len(), swing_beats(p.swing), Drift::default(), 0.0)
    }
    /// The pattern as drawn on the grid, with no swing (what the editor shows).
    pub fn grid(p: &Pattern) -> Rendered {
        Rendered::new(p.nodes.clone(), p.gates.clone(), p.len(), 0.0, Drift::default(), 0.0)
    }
    /// The position (turns) at beat `t` of the performance.
    pub fn pos(&self, t: f32) -> f32 {
        let g = unwarp((t - self.push).clamp(0.0, self.len), self.swing);
        self.pos_grid(g) + self.drift.at(t)
    }
    /// The position at grid time `t`, without swing, push or drift.
    pub fn pos_grid(&self, t: f32) -> f32 {
        let n = &self.nodes;
        if n.is_empty() {
            return 0.0;
        }
        if t <= n[0].t {
            return n[0].p;
        }
        let last = n.len() - 1;
        if t >= n[last].t {
            return n[last].p;
        }
        // the segment: the last node at or before t
        let i = match n.binary_search_by(|x| x.t.total_cmp(&t)) {
            Ok(i) => i.min(last - 1),
            Err(i) => i - 1,
        };
        let (a, b) = (n[i], n[i + 1]);
        let h = b.t - a.t;
        let s = ((t - a.t) / h).clamp(0.0, 1.0);
        if !a.smooth {
            return a.p + (b.p - a.p) * s;
        }
        let (s2, s3) = (s * s, s * s * s);
        let (h00, h10, h01, h11) = (2.0 * s3 - 3.0 * s2 + 1.0, s3 - 2.0 * s2 + s, -2.0 * s3 + 3.0 * s2, s3 - s2);
        h00 * a.p + h10 * h * self.tang[i] + h01 * b.p + h11 * h * self.tang[i + 1]
    }
    /// The fader (0..1) at beat `t` of the performance.
    pub fn fader(&self, t: f32) -> f32 {
        let g = unwarp((t - self.push).clamp(0.0, self.len), self.swing);
        self.fader_grid(g)
    }
    pub fn fader_grid(&self, t: f32) -> f32 {
        let mut v = 0.0f32;
        for g in self.gates.iter() {
            if g.t0 > t {
                break;
            }
            v = v.max(g.at(t));
        }
        v
    }
}

/// Fritsch-Butland tangents (turns a beat): zero at the ends and where the direction turns, so a curve through them
/// never goes past a node.
pub fn tangents(n: &[Node]) -> Vec<f32> {
    let k = n.len();
    let mut m = vec![0.0f32; k];
    if k < 3 {
        return m;
    }
    let d: Vec<f32> = (0..k - 1).map(|i| (n[i + 1].p - n[i].p) / (n[i + 1].t - n[i].t).max(1e-6)).collect();
    for i in 1..k - 1 {
        let (d0, d1) = (d[i - 1], d[i]);
        if d0 * d1 > 0.0 {
            let (h0, h1) = (n[i].t - n[i - 1].t, n[i + 1].t - n[i].t);
            m[i] = 3.0 * (h0 + h1) / ((2.0 * h1 + h0) / d0 + (h1 + 2.0 * h0) / d1);
        }
    }
    m
}

// ---------------------------------------------------------------------------------------------- the settings

const fn d(label: &'static str, min: i32, max: i32, default: i32, step: i32) -> Def {
    Def { label, min, max, default, step, wrap: false }
}
const fn dw(label: &'static str, min: i32, max: i32, default: i32) -> Def {
    Def { label, min, max, default, step: 1, wrap: true }
}

pub const P_MODE: usize = 0;
pub const P_LEVEL: usize = 1;
pub const P_TEMPO: usize = 2;
pub const P_SYNC: usize = 3;
pub const P_TORQUE: usize = 4;
pub const P_CUE: usize = 5;
pub const P_SNAP: usize = 6;
pub const P_CURVE: usize = 7;
pub const P_FHOLD: usize = 8;
pub const P_CLICK: usize = 9;
pub const P_OVERDUB: usize = 10;
pub const P_TAKES: usize = 11;
pub const P_SIMPLIFY: usize = 12;
pub const P_CHAIN: usize = 13;
pub const H_ON: usize = 14;
pub const H_TIMING: usize = 15;
pub const H_DRIFT: usize = 16;
pub const H_PUSH: usize = 17;
pub const H_LAG: usize = 18;
pub const H_GHOST: usize = 19;
pub const H_TIRED: usize = 20;
pub const H_EACH: usize = 21;
pub const H_SEED: usize = 22;
pub const P_TEMPO_FINE: usize = 23;
pub const P_PITCH: usize = 24;
pub const P_GRID: usize = 25;
pub const P_COUNTIN: usize = 26;
pub const P_CLICKLVL: usize = 27;
pub const P_REDUCE: usize = 28;
pub const P_QSTR: usize = 29;
pub const P_STRETCH: usize = 30;
pub const P_SHIFT: usize = 31;
pub const M_LEAD: usize = 32;
pub const M_LEADMS: usize = 33;
pub const M_HOLDK: usize = 34;
pub const M_LAGDEG: usize = 35;
pub const M_INERTIA: usize = 36;
pub const M_CEIL: usize = 37;
// the platter's feel layer (docs/PLATTER.md section 5b), appended after the motor settings
pub const V_ON: usize = 38;
pub const V_INERTIA: usize = 39;
pub const V_START: usize = 40;
pub const V_BRAKE: usize = 41;
pub const V_COAST: usize = 42;
/// Playback length: how long each beat's scratch takes when played, percent of the time it was drawn in.
pub const P_LENGTH: usize = 43;
pub const NP: usize = 44;

pub static DEFS: [Def; NP] = [
    dw("Mode", 0, MODES as i32 - 1, 0),
    d("Level", 0, 100, 80, 5),
    d("Tempo", 40, 220, 92, 1),
    dw("Transport", 0, 1, 0),
    // the most the motor may push for everything it does, as a share of its 8 mN m
    d("Platter torque", 10, 100, 100, 5),
    // where in the sound position 0 is, as a share of the sound
    d("Cue", 0, 100, 0, 1),
    dw("Snap", 0, 4, 2),
    dw("Fader curve", 0, 2, 1),
    dw("Fader hold", 0, 1, 0),
    dw("Click", 0, 1, 1),
    dw("Overdub", 0, 1, 0),
    // one pass, two passes, or until stopped
    dw("Takes", 0, 2, 0),
    dw("Simplify", 0, 3, 2),
    dw("Chain", 0, 1, 0),
    dw("Humanise", 0, 1, 1),
    d("Humanise timing", 0, 100, 10, 1),
    d("Humanise drift", 0, 100, 8, 1),
    d("Humanise push", -100, 100, 0, 1),
    d("Humanise fader lag", 0, 100, 10, 1),
    d("Humanise ghosts", 0, 100, 0, 1),
    d("Humanise tired hand", 0, 100, 0, 1),
    dw("Fresh each loop", 0, 1, 0),
    d("Humanise seed", 1, 999, 1, 1),
    // the settings below were added with the parametric library; the ones above keep their labels, ranges and defaults
    // (a saved patch keeps a setting by its label and its place between the two ends of its range)
    // tenths of a BPM added to the tempo
    d("Tempo fine", 0, 9, 0, 1),
    // semitones: the sound is read faster or slower than its own speed for the same platter angle
    d("Sound pitch", -12, 12, 0, 1),
    // a snap grid of its own in 64ths of a beat (0: the SNAP setting is used)
    d("Snap custom", 0, 256, 0, 1),
    d("Count-in bars", 0, 2, 1, 1),
    d("Click level", 0, 100, 30, 5),
    // the tolerance of REDUCE in thousandths of a turn (0: the level of SIMPLIFY is used)
    d("Reduce custom", 0, 100, 0, 1),
    d("Quantise strength", 10, 100, 100, 5),
    d("Stretch factor", 110, 400, 150, 5),
    // the step of UP and DOWN in 64ths of a turn
    d("Shift step", 1, 64, 8, 1),
    // the motor: the platter follows the curve with a lead (a feed-forward of the curve's speed), and the platter
    // model's estimates (see docs/PLATTER.md)
    dw("Motor lead", 0, 1, 1),
    d("Lead extra", 0, 60, 0, 1),
    // the position loop's stiffness in mN m a radian
    d("Hold stiffness", 10, 600, 300, 10),
    d("Lag flag", 1, 45, 6, 1),
    // tenths of a g cm2 (42 = 4.2 g cm2 = 4.2e-7 kg m2, the real disc and rotor; 2000 is the simulator's old estimate)
    d("Platter inertia", 10, 3000, 42, 1),
    // tenths of a mN m (52 = the BO2008's stall at 7.6 V; 80 is the simulator's old estimate)
    d("Motor ceiling", 10, 80, 52, 1),
    // the feel layer: a heavy virtual platter the controller renders (a Technics SL-1200's by default)
    dw("Feel layer", 0, 1, 1),
    // kg cm2 (295 = 0.0295 kg m2, worked out from the SL-1200's start torque and start time)
    d("Virtual platter", 5, 1000, 295, 5),
    // milliseconds to 33 1/3 rpm from rest
    d("Start time", 100, 3000, 700, 10),
    // milliseconds to stop from 33 1/3 rpm with the full brake
    d("Brake time", 100, 5000, 1000, 10),
    // seconds: the coast's time constant with no drive and no brake
    d("Coast time", 1, 120, 20, 1),
    // playback length: each beat of the pattern is played in this share of the beat and then held until the next
    // beat, so every scratch keeps its start but is played faster and shorter (100: as drawn)
    d("Scratch length", 25, 100, 33, 1),
];

/// The time scale playback applies: 0.25 to 1.0 (P_LENGTH as a fraction).
pub fn length_scale(t: &crate::apps::voice_kit::Table<NP>) -> f32 {
    (t.get(P_LENGTH).clamp(25, 100) as f32) / 100.0
}

/// The pattern time (beats into the loop) played at loop phase `phase` with time scale `s`: each beat's content is
/// played in the first `s` of that beat and then held at the beat's end, so the end of every beat (and of the loop)
/// is where it was, and the position and the fader stay continuous.
pub fn length_warp(phase: f32, s: f32) -> f32 {
    if s >= 0.999 {
        return phase;
    }
    let k = phase.floor();
    k + ((phase - k) / s.max(0.05)).min(1.0)
}

pub const CURVES: [&str; 3] = ["SMOOTH", "SHARP", "CUT"];
pub const FHOLDS: [&str; 2] = ["HOLD CUTS", "HOLD OPENS"];
pub const TAKES: [&str; 3] = ["ONE PASS", "TWO PASSES", "UNTIL STOPPED"];
pub const SIMPLIFY: [&str; 4] = ["OFF", "LOW", "MEDIUM", "HIGH"];
/// The position error (turns) each SIMPLIFY level allows when a take is reduced to nodes.
pub const SIMPLIFY_EPS: [f32; 4] = [0.002, 0.006, 0.015, 0.03];

pub fn is_choice(i: usize) -> bool {
    matches!(i, P_MODE | P_SYNC | P_SNAP | P_CURVE | P_FHOLD | P_CLICK | P_OVERDUB | P_TAKES | P_SIMPLIFY | P_CHAIN | H_ON | H_EACH | M_LEAD | V_ON)
}

/// The torque limit in mN m for the Platter torque setting, as a share of the platter's old ceiling of 8 mN m.
pub fn torque_of(percent: i32) -> f32 {
    crate::platter::MAX_TORQUE_MNM * percent.clamp(10, 100) as f32 / 100.0
}

/// The motor's torque ceiling in mN m, from the MOTOR settings.
pub fn ceiling_mnm(t: &crate::apps::voice_kit::Table<NP>) -> f32 {
    t.get(M_CEIL) as f32 / 10.0
}

/// The torque limit Etch commands: the Platter torque share of the motor's ceiling (with the ceiling at its default
/// this is `torque_of`).
pub fn torque_for(t: &crate::apps::voice_kit::Table<NP>) -> f32 {
    ceiling_mnm(t) * t.get(P_TORQUE).clamp(10, 100) as f32 / 100.0
}

/// The platter model's numbers from the MOTOR and FEEL settings (their defaults are `ModelParams::technics`).
pub fn model_params(t: &crate::apps::voice_kit::Table<NP>) -> crate::platter::ModelParams {
    crate::platter::ModelParams {
        inertia: t.get(M_INERTIA) as f64 / 1.0e8,
        torque_ceiling: ceiling_mnm(t),
        hold_k: t.get(M_HOLDK) as f64 / 1000.0,
        virt_inertia: if t.get(V_ON) != 0 { t.get(V_INERTIA) as f64 / 1.0e4 } else { 0.0 },
        start_s: t.get(V_START) as f64 / 1000.0,
        brake_s: t.get(V_BRAKE) as f64 / 1000.0,
        coast_s: t.get(V_COAST) as f64,
    }
}

/// The whole-feel presets the FEEL page offers: the settings each one sets, in the order
/// (platter inertia, motor ceiling, hold stiffness, feel layer, virtual platter, start, brake, coast).
pub const FEEL_SETTINGS: [usize; 8] = [M_INERTIA, M_CEIL, M_HOLDK, V_ON, V_INERTIA, V_START, V_BRAKE, V_COAST];
pub const FEEL_PRESETS: [(&str, [i32; 8]); 2] = [
    ("TECHNICS SL-1200", [42, 52, 300, 1, 295, 700, 1000, 20]),
    ("SIM ESTIMATE (OLD)", [2000, 80, 300, 0, 295, 700, 1000, 20]),
];
/// The index of the feel preset the settings hold, or `None` (custom).
pub fn feel_preset_at(t: &crate::apps::voice_kit::Table<NP>) -> Option<usize> {
    FEEL_PRESETS.iter().position(|(_, v)| {
        // the four numbers of the feel layer only count while the layer is on
        let n = if t.get(V_ON) != 0 { 8 } else { 4 };
        FEEL_SETTINGS.iter().zip(v).take(n).all(|(s, x)| t.get(*s) == *x)
    })
}

/// The torque ceilings the MOTOR page offers (name, tenths of mN m). The first is the simulator's old estimate; the
/// others are the Constar BO2008NBH2B's figures from the KOCO drawing: stall torque 5.2 mN m at 7.6 V, the nominal
/// 2.8 mN m, and at 5 V a stall of Kt x V / R = 8.9 mN m/A x 5 V / 11.5 ohm = 3.9 mN m (worked out here from the
/// drawing's Kt and resistance, not measured).
pub const TORQUE_PRESETS: [(&str, i32); 4] = [("SIM ESTIMATE (OLD)", 80), ("BO2008 AT 7.6 V (5.2)", 52), ("BO2008 AT 5 V (3.9)", 39), ("BO2008 CONTINUOUS (2.8)", 28)];
/// The platter inertias it offers (name, tenths of g cm2): the old estimate, and the real rotor with the 23 x 1 mm disc
/// as a light one or a steel one.
pub const INERTIA_PRESETS: [(&str, i32); 3] = [("SIM ESTIMATE (200)", 2000), ("LIGHT (2.7 G CM2)", 27), ("STEEL DISC (4.2 G CM2)", 42)];

/// The index of the preset that holds `v`, or `None` (custom).
pub fn preset_at(list: &[(&str, i32)], v: i32) -> Option<usize> {
    list.iter().position(|p| p.1 == v)
}
