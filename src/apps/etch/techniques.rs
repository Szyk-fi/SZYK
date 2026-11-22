//! Etch's techniques as generators: every library pattern is made from a few named numbers (its parameters).
//!
//! A `Kind` is one way of moving the record and the fader (a baby, a flare, a backspin...). Each kind has a table of
//! `Spec`s, one for every number it takes, with its range, its step and how it is shown. `generate` is a pure
//! function of the kind and the numbers: the same numbers always give the same nodes and gates, nothing else is read.
//! The library says which kind each of its 24 patterns is and the numbers it starts with (its defaults); those give
//! exactly the patterns the library had when it was a table of text (a test keeps that table and compares).
//!
//! Like the library, this is original: the kinds are general shapes (strokes, clicks, taps, a spin back) written for
//! Etch, not transcriptions of anyone's notation.
//!
//! Times are beats in a bar of four, positions are turns, a level is a percent. A generated pattern is an ordinary
//! pattern: once it is made it can be edited like any other (the app then calls it EDITED).

use super::model::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Unit {
    Turns,
    Beats,
    Percent,
    Count,
    Choice,
}

/// One number a technique takes.
#[derive(Clone, Copy, Debug)]
pub struct Spec {
    pub key: &'static str,
    pub label: &'static str,
    pub min: f32,
    pub max: f32,
    pub step: f32,
    pub unit: Unit,
    pub choices: &'static [&'static str],
}

const fn s(key: &'static str, label: &'static str, min: f32, max: f32, step: f32, unit: Unit) -> Spec {
    Spec { key, label, min, max, step, unit, choices: &[] }
}
const fn ch(key: &'static str, label: &'static str, choices: &'static [&'static str]) -> Spec {
    Spec { key, label, min: 0.0, max: (choices.len() - 1) as f32, step: 1.0, unit: Unit::Choice, choices }
}

const SHAPES: &[&str] = &["SMOOTH", "LINEAR"];
const SHAPE: Spec = ch("shape", "SHAPE", SHAPES);
const LEVEL: Spec = s("level", "FADER LEVEL", 10.0, 100.0, 5.0, Unit::Percent);
const FADE: Spec = s("fade", "FADER FADE", 0.0, 0.2, 0.01, Unit::Beats);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Baby,
    Push,
    Backspin,
    Tear,
    Shake,
    Drag,
    Hydro,
    Stab,
    Trans,
    Flare,
    Crab,
    ChirpFlare,
}

pub const STAB_RHYTHMS: [&str; 6] = ["1-2-3-3+", "EIGHTHS", "QUARTERS", "OFFBEATS", "SIXTEENTHS", "HALVES"];
pub const SPIN_SHAPES: [&str; 3] = ["SNAP BACK", "EVEN", "SLOW THEN FAST"];

static BABY: [Spec; 5] = [s("len", "STROKE", 0.05, 1.5, 0.05, Unit::Turns), s("n", "STROKES A BAR", 2.0, 32.0, 2.0, Unit::Count), SHAPE, LEVEL, FADE];
static PUSH: [Spec; 7] = [
    s("len", "STROKE", 0.05, 1.0, 0.05, Unit::Turns),
    s("pairs", "PAIRS A BAR", 1.0, 8.0, 1.0, Unit::Count),
    s("gs", "GATE START", 0.0, 90.0, 5.0, Unit::Percent),
    s("gl", "GATE LENGTH", 10.0, 100.0, 5.0, Unit::Percent),
    FADE,
    SHAPE,
    LEVEL,
];
static BACKSPIN: [Spec; 11] = [
    s("back", "SPIN BACK", 0.25, 4.0, 0.05, Unit::Turns),
    s("stime", "SPIN TIME", 0.25, 3.0, 0.05, Unit::Beats),
    ch("sshape", "SPIN SHAPE", &SPIN_SHAPES),
    s("push", "PUSH BEFORE", 0.0, 1.5, 0.05, Unit::Turns),
    s("ptime", "PUSH TIME", 0.25, 2.0, 0.05, Unit::Beats),
    s("hold", "HOLD", 0.0, 2.0, 0.05, Unit::Beats),
    s("settle", "SETTLE", 0.0, 2.0, 0.05, Unit::Beats),
    s("close", "FADER CLOSE", -1.0, 1.0, 0.05, Unit::Beats),
    s("open", "FADER OPEN", -0.5, 1.5, 0.05, Unit::Beats),
    FADE,
    SHAPE,
];
static TEAR: [Spec; 8] = [
    s("a", "FIRST HALF", 0.05, 1.0, 0.05, Unit::Turns),
    s("b", "SECOND HALF", 0.1, 1.5, 0.05, Unit::Turns),
    s("cycles", "CYCLES A BAR", 1.0, 4.0, 1.0, Unit::Count),
    s("t1", "FIRST TIME", 5.0, 40.0, 2.5, Unit::Percent),
    s("pause", "PAUSE", 0.0, 30.0, 2.5, Unit::Percent),
    s("t2", "SECOND TIME", 5.0, 40.0, 2.5, Unit::Percent),
    SHAPE,
    LEVEL,
];
static SHAKE: [Spec; 9] = [
    s("len", "SHAKE SIZE", 0.01, 0.5, 0.01, Unit::Turns),
    s("rate", "SHAKES A BEAT", 1.0, 16.0, 1.0, Unit::Count),
    s("dur", "DURATION", 0.5, 4.0, 0.25, Unit::Beats),
    ch("gmode", "FADER", &["OPEN", "TAPS"]),
    s("tail", "OPEN AFTER", 0.0, 1.0, 0.05, Unit::Beats),
    s("tap", "TAP LENGTH", 10.0, 100.0, 5.0, Unit::Percent),
    FADE,
    SHAPE,
    LEVEL,
];
static DRAG: [Spec; 6] = [
    s("back", "PULL BACK", 0.05, 1.5, 0.05, Unit::Turns),
    s("time", "PULL TIME", 1.0, 3.75, 0.25, Unit::Beats),
    s("gend", "OPEN UNTIL", 1.0, 4.0, 0.05, Unit::Beats),
    FADE,
    SHAPE,
    LEVEL,
];
static HYDRO: [Spec; 6] = [
    s("len", "SHAKE SIZE", 0.02, 0.4, 0.01, Unit::Turns),
    s("rate", "SHAKES A BEAT", 2.0, 8.0, 1.0, Unit::Count),
    s("decay", "DIES OUT OVER", 4.0, 64.0, 1.0, Unit::Count),
    s("level", "FADER LEVEL", 10.0, 100.0, 5.0, Unit::Percent),
    FADE,
    SHAPE,
];
static STAB: [Spec; 8] = [
    s("creep", "CREEP", 0.05, 1.5, 0.05, Unit::Turns),
    s("ctime", "CREEP TIME", 1.0, 3.75, 0.25, Unit::Beats),
    ch("rhythm", "STAB RHYTHM", &STAB_RHYTHMS),
    s("len", "STAB LENGTH", 0.02, 0.5, 0.01, Unit::Beats),
    s("off", "STAB OFFSET", -0.25, 0.25, 0.01, Unit::Beats),
    FADE,
    SHAPE,
    LEVEL,
];
static TRANS: [Spec; 7] = [
    s("drift", "DRIFT", 0.05, 1.5, 0.05, Unit::Turns),
    s("rate", "CUTS A BEAT", 1.0, 8.0, 1.0, Unit::Count),
    s("open", "OPEN SHARE", 10.0, 90.0, 5.0, Unit::Percent),
    s("off", "CUT OFFSET", -50.0, 50.0, 5.0, Unit::Percent),
    FADE,
    SHAPE,
    LEVEL,
];
static FLARE: [Spec; 9] = [
    s("len", "STROKE", 0.05, 1.5, 0.05, Unit::Turns),
    s("pairs", "PAIRS A BAR", 1.0, 4.0, 1.0, Unit::Count),
    s("clicks", "CLICKS", 0.0, 4.0, 1.0, Unit::Count),
    s("shut", "CLICK SHUT", 0.02, 0.4, 0.01, Unit::Beats),
    s("space", "CLICK SPACING", 0.1, 0.6, 0.05, Unit::Beats),
    ch("which", "FLARES ON", &["PUSH", "PUSH AND PULL"]),
    FADE,
    SHAPE,
    LEVEL,
];
static CRAB: [Spec; 8] = [
    s("drift", "DRIFT", 0.05, 1.5, 0.05, Unit::Turns),
    s("groups", "GROUPS A BAR", 1.0, 8.0, 1.0, Unit::Count),
    s("taps", "TAPS A GROUP", 1.0, 8.0, 1.0, Unit::Count),
    s("space", "TAP SPACING", 0.03125, 0.5, 0.03125, Unit::Beats),
    s("len", "TAP LENGTH", 0.015625, 0.25, 0.015625, Unit::Beats),
    FADE,
    SHAPE,
    LEVEL,
];
static CHIRPFLARE: [Spec; 11] = [
    s("clen", "CHIRP STROKE", 0.05, 1.0, 0.05, Unit::Turns),
    s("chirps", "CHIRPS", 1.0, 3.0, 1.0, Unit::Count),
    s("gs", "CHIRP START", 0.0, 90.0, 5.0, Unit::Percent),
    s("gl", "CHIRP LENGTH", 10.0, 100.0, 5.0, Unit::Percent),
    s("cfade", "CHIRP FADE", 0.0, 0.2, 0.01, Unit::Beats),
    s("flen", "FLARE STROKE", 0.05, 1.5, 0.05, Unit::Turns),
    s("clicks", "CLICKS", 0.0, 4.0, 1.0, Unit::Count),
    s("shut", "CLICK SHUT", 0.02, 0.4, 0.01, Unit::Beats),
    s("space", "CLICK SPACING", 0.1, 0.6, 0.05, Unit::Beats),
    SHAPE,
    LEVEL,
];

impl Kind {
    pub const ALL: [Kind; 12] = [Kind::Baby, Kind::Push, Kind::Backspin, Kind::Tear, Kind::Shake, Kind::Drag, Kind::Hydro, Kind::Stab, Kind::Trans, Kind::Flare, Kind::Crab, Kind::ChirpFlare];

    /// The table of numbers this kind takes, in the order `generate` reads them.
    pub fn specs(self) -> &'static [Spec] {
        match self {
            Kind::Baby => &BABY,
            Kind::Push => &PUSH,
            Kind::Backspin => &BACKSPIN,
            Kind::Tear => &TEAR,
            Kind::Shake => &SHAKE,
            Kind::Drag => &DRAG,
            Kind::Hydro => &HYDRO,
            Kind::Stab => &STAB,
            Kind::Trans => &TRANS,
            Kind::Flare => &FLARE,
            Kind::Crab => &CRAB,
            Kind::ChirpFlare => &CHIRPFLARE,
        }
    }
}

/// What a library entry is made from: one kind, or two kinds one bar after the other (a fill).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Tech {
    pub a: Kind,
    pub b: Option<Kind>,
}

impl Tech {
    pub const fn one(a: Kind) -> Tech {
        Tech { a, b: None }
    }
    pub const fn fill(a: Kind, b: Kind) -> Tech {
        Tech { a, b: Some(b) }
    }
    pub fn count(&self) -> usize {
        self.a.specs().len() + self.b.map_or(0, |b| b.specs().len())
    }
    pub fn bars(&self) -> u8 {
        if self.b.is_some() {
            2
        } else {
            1
        }
    }
    /// Number `i` of the technique and which bar of a fill it belongs to (0: not a fill; 1 or 2).
    pub fn spec(&self, i: usize) -> Option<(&'static Spec, u8)> {
        let na = self.a.specs().len();
        if i < na {
            Some((&self.a.specs()[i], if self.b.is_some() { 1 } else { 0 }))
        } else {
            self.b.and_then(|b| b.specs().get(i - na)).map(|sp| (sp, 2))
        }
    }
    /// The words for number `i`: the fill's bar number before it.
    pub fn label(&self, i: usize) -> String {
        match self.spec(i) {
            Some((sp, 0)) => sp.label.to_string(),
            Some((sp, bar)) => format!("{bar} {}", sp.label),
            None => String::new(),
        }
    }

    /// The nodes and gates of the technique for `v` (brought inside every range first): sanitised, so they make a
    /// whole pattern of `bars()` bars. Pure.
    pub fn generate(&self, v: &[f32]) -> (Vec<Node>, Vec<Gate>) {
        let na = self.a.specs().len();
        let one = |k: Kind, v: &[f32]| -> Pattern {
            let c = clean(k, v);
            let (nodes, gates) = gen_kind(k, &c);
            let mut p = Pattern { name: "X".into(), sound: String::new(), bpm: 92, swing: 0, bars: 1, nodes, gates };
            p.sanitise();
            p
        };
        match self.b {
            None => {
                let p = one(self.a, v);
                (p.nodes, p.gates)
            }
            Some(bk) => {
                let a = one(self.a, &v[..na.min(v.len())]);
                let b = one(bk, v.get(na..).unwrap_or(&[]));
                let shift = a.len();
                let mut p = a;
                p.bars = 2;
                p.nodes.pop();
                p.nodes.extend(b.nodes.iter().map(|n| Node { t: n.t + shift, ..*n }));
                p.gates.extend(b.gates.iter().map(|g| Gate { t0: g.t0 + shift, t1: g.t1 + shift, ..*g }));
                p.sanitise();
                (p.nodes, p.gates)
            }
        }
    }

    /// `v` with every number inside its range (a missing one is the range's low end).
    pub fn clamp_all(&self, v: &[f32]) -> Vec<f32> {
        (0..self.count()).map(|i| self.spec(i).map_or(0.0, |(sp, _)| clamp_to(sp, v.get(i).copied().unwrap_or(sp.min)))).collect()
    }
}

/// `v` inside the range of `sp` (not a number: its low end).
pub fn clamp_to(sp: &Spec, v: f32) -> f32 {
    if v.is_finite() {
        v.clamp(sp.min, sp.max)
    } else {
        sp.min
    }
}

/// `v` on the grid of `sp`'s step, inside its range.
pub fn snap_to(sp: &Spec, v: f32) -> f32 {
    let v = clamp_to(sp, v);
    if sp.step > 0.0 {
        clamp_to(sp, sp.min + ((v - sp.min) / sp.step).round() * sp.step)
    } else {
        v
    }
}

/// `cur` moved `dir` (its sign) steps of `mult` times the step; a choice goes round.
pub fn nudge(sp: &Spec, cur: f32, dir: i32, mult: i32) -> f32 {
    let d = dir.signum();
    if d == 0 {
        return cur;
    }
    if sp.unit == Unit::Choice {
        let n = sp.choices.len().max(1) as i32;
        return ((cur.round() as i32 + d).rem_euclid(n)) as f32;
    }
    snap_to(sp, cur + d as f32 * mult.max(1) as f32 * sp.step)
}

/// Where `v` sits in the range, 0..1.
pub fn frac(sp: &Spec, v: f32) -> f32 {
    ((v - sp.min) / (sp.max - sp.min).max(1e-6)).clamp(0.0, 1.0)
}

/// The words for a value.
/// A number in as few characters as will do (the library's live numbers): `1.40 T`, `1.00 B`, `50%`, `8`.
pub fn short(sp: &Spec, v: f32) -> String {
    let near = |x: f32| (x - x.round()).abs() < 1e-3;
    let dec = if near(sp.step * 100.0) { 2 } else if near(sp.step * 1000.0) { 3 } else { 4 };
    match sp.unit {
        Unit::Turns => format!("{v:.2} T"),
        Unit::Beats => format!("{v:.dec$} B"),
        _ => show(sp, v),
    }
}

pub fn show(sp: &Spec, v: f32) -> String {
    let near = |x: f32| (x - x.round()).abs() < 1e-3;
    let dec = if near(sp.step * 100.0) { 2 } else if near(sp.step * 1000.0) { 3 } else { 4 };
    match sp.unit {
        Unit::Turns => format!("{v:.2} TURNS"),
        Unit::Beats => format!("{v:.dec$} BEATS"),
        Unit::Percent => {
            if (v - v.round()).abs() < 0.01 {
                format!("{}%", v.round() as i32)
            } else {
                format!("{v:.1}%")
            }
        }
        Unit::Count => format!("{}", v.round() as i32),
        Unit::Choice => sp.choices.get(v.round().max(0.0) as usize).copied().unwrap_or("").to_string(),
    }
}

fn clean(k: Kind, v: &[f32]) -> Vec<f32> {
    k.specs().iter().enumerate().map(|(i, sp)| clamp_to(sp, v.get(i).copied().unwrap_or(sp.min))).collect()
}

// ---------------------------------------------------------------------------------------------- the generators

fn nd(t: f32, p: f32, smooth: bool) -> Node {
    Node { t, p, smooth }
}
fn gt(t0: f32, t1: f32, level: f32, ramp: f32) -> Gate {
    Gate { t0, t1, level, attack: ramp, release: ramp }
}
fn even(x: f32) -> usize {
    ((x.round().max(2.0) as usize) / 2 * 2).max(2)
}

fn gen_kind(k: Kind, v: &[f32]) -> (Vec<Node>, Vec<Gate>) {
    match k {
        Kind::Baby => gen_baby(v),
        Kind::Push => gen_push(v),
        Kind::Backspin => gen_backspin(v),
        Kind::Tear => gen_tear(v),
        Kind::Shake => gen_shake(v),
        Kind::Drag => gen_drag(v),
        Kind::Hydro => gen_hydro(v),
        Kind::Stab => gen_stab(v),
        Kind::Trans => gen_trans(v),
        Kind::Flare => gen_flare(v),
        Kind::Crab => gen_crab(v),
        Kind::ChirpFlare => gen_chirpflare(v),
    }
}

/// Even strokes through the bar, the fader open all the way.
fn gen_baby(v: &[f32]) -> (Vec<Node>, Vec<Gate>) {
    let (len, n, smooth, level, fade) = (v[0], even(v[1]), v[2] < 0.5, v[3] / 100.0, v[4]);
    let step = BEATS_PER_BAR / n as f32;
    let mut nodes: Vec<Node> = (0..=n).map(|k| nd(k as f32 * step, if k % 2 == 0 { 0.0 } else { len }, smooth)).collect();
    nodes[n].t = BEATS_PER_BAR;
    (nodes, vec![gt(0.0, BEATS_PER_BAR, level, fade)])
}

/// A push and a pull, the fader open for a part of each push.
fn gen_push(v: &[f32]) -> (Vec<Node>, Vec<Gate>) {
    let (len, pairs, gs, gl, fade, smooth, level) = (v[0], v[1].round().max(1.0), v[2] / 100.0, v[3] / 100.0, v[4], v[5] < 0.5, v[6] / 100.0);
    let pair = BEATS_PER_BAR / pairs;
    let push = pair / 2.0;
    let (mut nodes, mut gates) = (Vec::new(), Vec::new());
    for k in 0..pairs as usize {
        let s0 = k as f32 * pair;
        nodes.push(nd(s0, 0.0, smooth));
        nodes.push(nd(s0 + push, len, smooth));
        let t0 = s0 + gs * push;
        gates.push(gt(t0, (t0 + gl * push).min(s0 + push), level, fade));
    }
    nodes.push(nd(BEATS_PER_BAR, 0.0, smooth));
    (nodes, gates)
}

/// A push, a hold, a spin back, a rest, then forward again; the fader shuts after the spin and opens as it returns.
fn gen_backspin(v: &[f32]) -> (Vec<Node>, Vec<Gate>) {
    let (back, stime, sshape, push, ptime, hold, settle, close, open, fade, smooth) = (v[0], v[1], v[2].round() as i32, v[3], v[4], v[5], v[6], v[7], v[8], v[9], v[10] < 0.5);
    // the four times add up to at most 3.75 beats: the way back to the start is never shorter than a sixteenth
    let room = BEATS_PER_BAR - 0.25;
    let sum = ptime + hold + stime + settle;
    let k = if sum > room { room / sum } else { 1.0 };
    let (ptime, hold, stime, settle) = (ptime * k, hold * k, stime * k, settle * k);
    let t1 = ptime;
    let t2 = t1 + hold;
    let t3 = t2 + stime;
    let t4 = t3 + settle;
    let mut nodes = vec![nd(0.0, 0.0, smooth), nd(t1, push, smooth)];
    if hold >= MIN_GAP {
        nodes.push(nd(t2, push, smooth));
    }
    let span = push + back;
    match sshape {
        0 => nodes.push(nd(t2 + 0.3 * stime, push - 0.8 * span, smooth)),
        2 => nodes.push(nd(t2 + 0.6 * stime, push - 0.2 * span, smooth)),
        _ => {}
    }
    nodes.push(nd(t3, -back, smooth));
    if settle >= MIN_GAP {
        nodes.push(nd(t4, -back, smooth));
    }
    nodes.push(nd(BEATS_PER_BAR, 0.0, smooth));
    let shut = (t3 + close).clamp(0.05, BEATS_PER_BAR);
    let mut gates = vec![gt(0.0, shut, 1.0, fade)];
    let reopen = (t4 + open).max(shut + 0.02);
    if reopen < BEATS_PER_BAR - MIN_GATE {
        gates.push(gt(reopen, BEATS_PER_BAR, 1.0, fade));
    }
    (nodes, gates)
}

/// Each cycle made in two halves with a stop between, the fader open.
fn gen_tear(v: &[f32]) -> (Vec<Node>, Vec<Gate>) {
    let (a, b, cycles, mut t1, mut pause, mut t2, smooth, level) = (v[0], v[1], v[2].round().max(1.0), v[3] / 100.0, v[4] / 100.0, v[5] / 100.0, v[6] < 0.5, v[7] / 100.0);
    let sum = t1 + pause + t2;
    if sum > 0.9 {
        let k = 0.9 / sum;
        (t1, pause, t2) = (t1 * k, pause * k, t2 * k);
    }
    let c = BEATS_PER_BAR / cycles;
    let mut nodes = Vec::new();
    for k in 0..cycles as usize {
        let s0 = k as f32 * c;
        nodes.push(nd(s0, 0.0, smooth));
        nodes.push(nd(s0 + t1 * c, a, smooth));
        if pause > 0.0 {
            nodes.push(nd(s0 + (t1 + pause) * c, a, smooth));
        }
        nodes.push(nd(s0 + (t1 + pause + t2) * c, b, smooth));
    }
    nodes.push(nd(BEATS_PER_BAR, 0.0, smooth));
    (nodes, vec![gt(0.0, BEATS_PER_BAR, level, 0.0)])
}

/// Tiny fast shakes for a while, the fader open or tapped on every shake.
fn gen_shake(v: &[f32]) -> (Vec<Node>, Vec<Gate>) {
    let (len, rate, dur, taps, tail, tap, fade, smooth, level) = (v[0], v[1].round().max(1.0), v[2], v[3] >= 0.5, v[4], v[5] / 100.0, v[6], v[7] < 0.5, v[8] / 100.0);
    let step = 1.0 / rate;
    let n = even(dur * rate);
    let mut nodes: Vec<Node> = (0..=n).map(|k| nd(k as f32 * step, if k % 2 == 0 { 0.0 } else { len }, smooth)).collect();
    let end = n as f32 * step;
    if end < BEATS_PER_BAR - MIN_GAP {
        nodes.push(nd(BEATS_PER_BAR, 0.0, smooth));
    } else {
        let l = nodes.len() - 1;
        nodes[l].t = BEATS_PER_BAR;
    }
    let gates = if taps {
        (0..n).map(|k| gt(k as f32 * step, k as f32 * step + tap * step, level, fade)).collect()
    } else {
        vec![gt(0.0, (end + tail).min(BEATS_PER_BAR), level, fade)]
    };
    (nodes, gates)
}

/// A slow pull back and a quick catch-up.
fn gen_drag(v: &[f32]) -> (Vec<Node>, Vec<Gate>) {
    let (back, time, gend, fade, smooth, level) = (v[0], v[1], v[2], v[3], v[4] < 0.5, v[5] / 100.0);
    let nodes = vec![nd(0.0, 0.0, smooth), nd(time, -back, smooth), nd(BEATS_PER_BAR, 0.0, smooth)];
    (nodes, vec![gt(0.0, gend, level, fade)])
}

/// Light shakes that die away, the fader part open.
fn gen_hydro(v: &[f32]) -> (Vec<Node>, Vec<Gate>) {
    let (len, rate, decay, level, fade, smooth) = (v[0], v[1].round().max(1.0), v[2], v[3] / 100.0, v[4], v[5] < 0.5);
    let step = 1.0 / rate;
    let n = (BEATS_PER_BAR * rate).round() as usize;
    let mut nodes = vec![nd(0.0, 0.0, smooth)];
    for k in 0..n {
        let p = if k % 2 == 0 { (len * (1.0 - k as f32 / decay)).max(0.0) } else { 0.0 };
        nodes.push(nd(step * 0.5 + k as f32 * step, p, smooth));
    }
    nodes.push(nd(BEATS_PER_BAR, 0.0, smooth));
    (nodes, vec![gt(0.0, BEATS_PER_BAR, level, fade)])
}

/// The record creeps on; the fader is hit to a rhythm.
fn gen_stab(v: &[f32]) -> (Vec<Node>, Vec<Gate>) {
    let (creep, ctime, rhythm, len, off, fade, smooth, level) = (v[0], v[1], v[2].round() as usize, v[3], v[4], v[5], v[6] < 0.5, v[7] / 100.0);
    let nodes = vec![nd(0.0, 0.0, smooth), nd(ctime, creep, smooth), nd(BEATS_PER_BAR, 0.0, smooth)];
    let starts: Vec<f32> = match rhythm {
        0 => vec![0.0, 1.0, 2.0, 2.5],
        1 => (0..7).map(|k| k as f32 * 0.5).collect(),
        2 => vec![0.0, 1.0, 2.0, 3.0],
        3 => vec![0.5, 1.5, 2.5, 3.5],
        4 => (0..16).map(|k| k as f32 * 0.25).collect(),
        _ => vec![0.0, 2.0],
    };
    let gates = starts.iter().map(|s0| gt(s0 + off, s0 + off + len, level, fade)).collect();
    (nodes, gates)
}

/// A slow record, the fader cut on and off.
fn gen_trans(v: &[f32]) -> (Vec<Node>, Vec<Gate>) {
    let (drift, rate, open, off, fade, smooth, level) = (v[0], v[1].round().max(1.0), v[2] / 100.0, v[3] / 100.0, v[4], v[5] < 0.5, v[6] / 100.0);
    let step = 1.0 / rate;
    let nodes = vec![nd(0.0, 0.0, smooth), nd(BEATS_PER_BAR / 2.0, drift, smooth), nd(BEATS_PER_BAR, 0.0, smooth)];
    let n = (BEATS_PER_BAR * rate).round() as usize;
    let gates = (0..n).map(|k| gt(k as f32 * step + off * step, k as f32 * step + off * step + open * step, level, fade)).collect();
    (nodes, gates)
}

/// The gates of one flared stroke from `a` to `b`: open all the way but for `clicks` short shuts about its middle.
fn flare_gates(out: &mut Vec<Gate>, a: f32, b: f32, clicks: usize, shut: f32, space: f32, level: f32, fade: f32) {
    let mid = (a + b) / 2.0;
    let mut cursor = a;
    for j in 0..clicks {
        let c = mid + (j as f32 - (clicks as f32 - 1.0) / 2.0) * space;
        let (s0, s1) = (c - shut / 2.0, c + shut / 2.0);
        if s0 <= cursor + MIN_GATE || s1 >= b - MIN_GATE {
            continue;
        }
        out.push(gt(cursor, s0, level, fade));
        cursor = s1;
    }
    out.push(gt(cursor, b, level, fade));
}

/// Pushes with the fader shut for a click or more inside each, and pulls with it shut (or flared too).
fn gen_flare(v: &[f32]) -> (Vec<Node>, Vec<Gate>) {
    let (len, pairs, clicks, shut, space, both, fade, smooth, level) = (v[0], v[1].round().max(1.0), v[2].round() as usize, v[3], v[4], v[5] >= 0.5, v[6], v[7] < 0.5, v[8] / 100.0);
    let d = BEATS_PER_BAR / (2.0 * pairs);
    let (mut nodes, mut gates) = (Vec::new(), Vec::new());
    for k in 0..pairs as usize {
        let s0 = k as f32 * 2.0 * d;
        nodes.push(nd(s0, 0.0, smooth));
        nodes.push(nd(s0 + d, len, smooth));
        flare_gates(&mut gates, s0, s0 + d, clicks, shut, space, level, fade);
        if both {
            flare_gates(&mut gates, s0 + d, s0 + 2.0 * d, clicks, shut, space, level, fade);
        }
    }
    nodes.push(nd(BEATS_PER_BAR, 0.0, smooth));
    (nodes, gates)
}

/// Quick fader taps in groups while the record creeps on.
fn gen_crab(v: &[f32]) -> (Vec<Node>, Vec<Gate>) {
    let (drift, groups, taps, space, len, fade, smooth, level) = (v[0], v[1].round().max(1.0), v[2].round() as usize, v[3], v[4], v[5], v[6] < 0.5, v[7] / 100.0);
    let nodes = vec![nd(0.0, 0.0, smooth), nd(BEATS_PER_BAR / 2.0, drift, smooth), nd(BEATS_PER_BAR, 0.0, smooth)];
    let gap = BEATS_PER_BAR / groups;
    let mut gates = Vec::new();
    for g in 0..groups as usize {
        for j in 0..taps {
            let t0 = g as f32 * gap + j as f32 * space;
            gates.push(gt(t0, t0 + len, level, fade));
        }
    }
    (nodes, gates)
}

/// Chirps, then a flare to finish the bar.
fn gen_chirpflare(v: &[f32]) -> (Vec<Node>, Vec<Gate>) {
    let (clen, chirps, gs, gl, cfade, flen, clicks, shut, space, smooth, level) = (v[0], v[1].round().max(1.0), v[2] / 100.0, v[3] / 100.0, v[4], v[5], v[6].round() as usize, v[7], v[8], v[9] < 0.5, v[10] / 100.0);
    let (mut nodes, mut gates) = (Vec::new(), Vec::new());
    for k in 0..chirps as usize {
        let s0 = k as f32;
        nodes.push(nd(s0, 0.0, smooth));
        nodes.push(nd(s0 + 0.5, clen, smooth));
        let t0 = s0 + gs * 0.5;
        gates.push(gt(t0, (t0 + gl * 0.5).min(s0 + 0.5), level, cfade));
    }
    let d = (BEATS_PER_BAR - chirps) / 2.0;
    nodes.push(nd(chirps, 0.0, smooth));
    nodes.push(nd(chirps + d, flen, smooth));
    nodes.push(nd(BEATS_PER_BAR, 0.0, smooth));
    flare_gates(&mut gates, chirps, chirps + d, clicks, shut, space, level, 0.0);
    (nodes, gates)
}

/// A technique attached to the pattern being worked on: which library entry, its numbers, and whether the pattern
/// has been edited by hand since (then the numbers no longer make it; REGENERATE brings the generated one back).
#[derive(Clone, PartialEq, Debug)]
pub struct TechState {
    pub entry: usize,
    pub vals: Vec<f32>,
    pub edited: bool,
}
