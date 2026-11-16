//! Weave's data: plain values (no atomics, no locks), so a pattern can be edited, undone, saved, shared as a code and
//! tested with no audio. The engine reads a copy of it through `engine::Shared`.
//!
//! One idea, four depths, one grid:
//! * L1 TAP: a track is up to 32 `Step`s; a step is on or off. Notes are scale degrees, so nothing can be out of key.
//! * L2 SHAPE: a step also carries a character: ratchet, chance, condition, nudge and a degree offset.
//! * L3 RULES: a track has a stack of up to four `Rule`s, applied on top of the stored steps and never written back.
//! * L4 WIRE: up to four `Wire`s drive a value from a source (a hand, the wheel, an LFO, a jack, another track's
//!   activity).

use serde::{Deserialize, Serialize};

pub use crate::apps::cairn::model::{degree_semitones, in_key, scale_len, ROOT_NAMES, SCALES};

pub const TRACKS: usize = 6;
/// The longest a track can be, in sixteenths (two bars).
pub const MAXLEN: usize = 32;
pub const MAX_RULES: usize = 4;
pub const MAX_WIRES: usize = 4;
pub const SLOTS: usize = 8;
/// The most a step's degree offset can move a note.
pub const DEG_LIMIT: i32 = 8;

pub const TRACK_NAMES: [&str; TRACKS] = ["KICK", "SNARE", "HAT", "BASS", "CHORD", "LEAD"];
pub const TRACK_LONG: [&str; TRACKS] = ["Kick", "Snare", "Hat", "Bass", "Chord", "Lead"];
/// The colour each track keeps on every screen (0xRRGGBB).
pub const TRACK_RGB: [u32; TRACKS] = [0xE8734A, 0xE2B84A, 0x6CCB7A, 0x4AA8E8, 0xC77DE8, 0xE86FA0];
/// The MIDI note of degree 0 (before the key) on each track.
pub const TRACK_BASE: [i32; TRACKS] = [0, 0, 0, 36, 48, 60];
pub fn is_drum(track: usize) -> bool {
    track < 3
}

/// The Analog Drums voice of each sound of a drum track, and its name.
pub const DRUM_VOICES: [[usize; 4]; 3] = [[0, 2, 3, 14], [1, 6, 5, 12], [7, 8, 13, 15]];
pub const DRUM_SOUND_NAMES: [[&str; 4]; 3] = [["KICK", "LOW TOM", "TOM", "CONGA"], ["SNARE", "CLAP", "RIM", "CLAVE"], ["HAT", "OPEN HAT", "SHAKER", "TAMBO"]];
pub const SOUND_COUNT: usize = 4;
pub fn sound_name(track: usize, sound: u8) -> &'static str {
    let s = (sound as usize).min(SOUND_COUNT - 1);
    if is_drum(track) {
        DRUM_SOUND_NAMES[track.min(2)][s]
    } else {
        crate::apps::cairn::engine::SOUND_NAMES[(track.min(TRACKS - 1) - 3).min(2)][s]
    }
}

pub const LFO_RATES: [&str; 6] = ["4 BARS", "2 BARS", "1 BAR", "1/2 BAR", "1 BEAT", "1/2 BEAT"];
/// Length of one LFO cycle in beats.
pub const LFO_BEATS: [f32; 6] = [16.0, 8.0, 4.0, 2.0, 1.0, 0.5];
pub const SWINGS: [u8; 5] = [0, 10, 20, 30, 40];

// ---------------------------------------------------------------- the condition

/// When a step may sound, counted in the loops of its own track.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Cond {
    Always,
    /// Every Nth loop (2 to 8): loops 0, N, 2N, ...
    Every(u8),
    /// The first loop only.
    First,
    /// Every loop but the first.
    NotFirst,
}

pub const COND_COUNT: usize = 10;

impl Cond {
    /// Position in the list the player steps through: ALWAYS, 1:2 .. 1:8, FIRST, NOT FIRST.
    pub fn code(self) -> u8 {
        match self {
            Cond::Always => 0,
            Cond::Every(n) => n.clamp(2, 8) - 1,
            Cond::First => 8,
            Cond::NotFirst => 9,
        }
    }
    pub fn from_code(c: u8) -> Cond {
        match c {
            0 => Cond::Always,
            1..=7 => Cond::Every(c + 1),
            8 => Cond::First,
            _ => Cond::NotFirst,
        }
    }
    pub fn stepped(self, d: i32) -> Cond {
        Cond::from_code((self.code() as i32 + d).clamp(0, COND_COUNT as i32 - 1) as u8)
    }
    pub fn label(self) -> String {
        match self {
            Cond::Always => "ALWAYS".into(),
            Cond::Every(n) => format!("1 IN {n}"),
            Cond::First => "FIRST".into(),
            Cond::NotFirst => "NOT 1ST".into(),
        }
    }
    pub fn short(self) -> String {
        match self {
            Cond::Always => String::new(),
            Cond::Every(n) => format!("/{n}"),
            Cond::First => "1ST".into(),
            Cond::NotFirst => "!1ST".into(),
        }
    }
    /// Whether the step may sound in loop `lp` (0 is the first).
    pub fn passes(self, lp: u64) -> bool {
        match self {
            Cond::Always => true,
            Cond::Every(n) => lp % n.max(1) as u64 == 0,
            Cond::First => lp == 0,
            Cond::NotFirst => lp != 0,
        }
    }
}

// ---------------------------------------------------------------- the step

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Step {
    pub on: bool,
    /// Scale degrees above (or below) the track's own degree 0. Drums ignore it.
    pub deg: i8,
    /// Hits in this step, 1 to 4.
    pub ratchet: u8,
    /// Percent, 0 to 100.
    pub chance: u8,
    pub cond: Cond,
    /// Micro-timing, in percent of a step: negative is early, positive late.
    pub nudge: i8,
}

impl Default for Step {
    fn default() -> Step {
        Step { on: false, deg: 0, ratchet: 1, chance: 100, cond: Cond::Always, nudge: 0 }
    }
}

impl Step {
    /// A step with any of its character set (the degree counts: a melody is a character).
    pub fn has_shape(&self) -> bool {
        self.deg != 0 || self.ratchet != 1 || self.chance != 100 || self.cond != Cond::Always || self.nudge != 0
    }
    /// Back to a plain step, still on or off as it was.
    pub fn plain(&self) -> Step {
        Step { on: self.on, ..Step::default() }
    }
    pub fn sanitise(&mut self) {
        self.deg = (self.deg as i32).clamp(-DEG_LIMIT, DEG_LIMIT) as i8;
        self.ratchet = self.ratchet.clamp(1, 4);
        self.chance = self.chance.min(100);
        self.cond = Cond::from_code(self.cond.code());
        self.nudge = (self.nudge as i32).clamp(-50, 50) as i8;
    }
    /// One 64-bit word, for the engine's atomics.
    pub fn pack(&self) -> u64 {
        (self.on as u64)
            | ((self.deg as i32 + 16) as u64 & 0x1F) << 1
            | ((self.ratchet - 1) as u64 & 3) << 6
            | (self.chance as u64 & 0x7F) << 8
            | (self.cond.code() as u64 & 0xF) << 15
            | ((self.nudge as i32 + 64) as u64 & 0x7F) << 19
    }
    pub fn unpack(x: u64) -> Step {
        let mut s = Step {
            on: x & 1 == 1,
            deg: ((x >> 1 & 0x1F) as i32 - 16) as i8,
            ratchet: (x >> 6 & 3) as u8 + 1,
            chance: (x >> 8 & 0x7F) as u8,
            cond: Cond::from_code((x >> 15 & 0xF) as u8),
            nudge: ((x >> 19 & 0x7F) as i32 - 64) as i8,
        };
        s.sanitise();
        s
    }
}

// ---------------------------------------------------------------- the rules

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum RuleKind {
    /// A: hits, B: rotate.
    Euclid,
    Reverse,
    Mirror,
    /// A: steps to rotate right (negative: left).
    Shift,
    /// A: every Nth step (2 to 8) is silenced.
    Skip,
    /// A: how much (0 to 16), B: the seed (0 to 255).
    Mutate,
    /// A: thin (negative) or fatten (positive), -8 to 8.
    Density,
}

pub const RULE_KINDS: [RuleKind; 7] = [RuleKind::Euclid, RuleKind::Reverse, RuleKind::Mirror, RuleKind::Shift, RuleKind::Skip, RuleKind::Mutate, RuleKind::Density];

impl RuleKind {
    pub fn code(self) -> u8 {
        RULE_KINDS.iter().position(|k| *k == self).unwrap_or(0) as u8
    }
    pub fn from_code(c: u8) -> RuleKind {
        RULE_KINDS[(c as usize).min(RULE_KINDS.len() - 1)]
    }
    pub fn name(self) -> &'static str {
        match self {
            RuleKind::Euclid => "EUCLID",
            RuleKind::Reverse => "REVERSE",
            RuleKind::Mirror => "MIRROR",
            RuleKind::Shift => "SHIFT",
            RuleKind::Skip => "SKIP",
            RuleKind::Mutate => "MUTATE",
            RuleKind::Density => "DENSITY",
        }
    }
    /// What A means for this kind (empty: nothing).
    pub fn a_name(self) -> &'static str {
        match self {
            RuleKind::Euclid => "HITS",
            RuleKind::Shift => "BY",
            RuleKind::Skip => "EVERY",
            RuleKind::Mutate => "AMOUNT",
            RuleKind::Density => "THIN/FAT",
            _ => "",
        }
    }
    pub fn b_name(self) -> &'static str {
        match self {
            RuleKind::Euclid => "ROTATE",
            RuleKind::Mutate => "SEED",
            _ => "",
        }
    }
    /// The range of A: (lowest, highest, default).
    pub fn a_range(self) -> (i32, i32, i32) {
        match self {
            RuleKind::Euclid => (0, 32, 5),
            RuleKind::Shift => (-16, 16, 1),
            RuleKind::Skip => (2, 8, 4),
            RuleKind::Mutate => (0, 16, 4),
            RuleKind::Density => (-8, 8, -2),
            _ => (0, 0, 0),
        }
    }
    pub fn b_range(self) -> (i32, i32) {
        match self {
            RuleKind::Euclid => (0, 31),
            RuleKind::Mutate => (0, 255),
            _ => (0, 0),
        }
    }
    /// How far a wire can move A either way.
    pub fn wire_span(self) -> i32 {
        match self {
            RuleKind::Euclid => 16,
            RuleKind::Shift => 8,
            RuleKind::Skip => 6,
            RuleKind::Mutate => 16,
            RuleKind::Density => 8,
            _ => 0,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Rule {
    pub kind: RuleKind,
    pub a: i8,
    pub b: u8,
    /// False: bypassed. The rule stays in the stack and does nothing.
    pub active: bool,
}

impl Rule {
    pub fn new(kind: RuleKind) -> Rule {
        Rule { kind, a: kind.a_range().2 as i8, b: 0, active: true }
    }
    pub fn sanitise(&mut self) {
        let (lo, hi, _) = self.kind.a_range();
        self.a = (self.a as i32).clamp(lo, hi) as i8;
        let (blo, bhi) = self.kind.b_range();
        self.b = (self.b as i32).clamp(blo, bhi) as u8;
    }
    pub fn describe(&self) -> String {
        let n = self.kind.name();
        let s = match self.kind {
            RuleKind::Euclid => format!("{n} {} +{}", self.a, self.b),
            RuleKind::Shift | RuleKind::Density => format!("{n} {:+}", self.a),
            RuleKind::Skip => format!("{n} 1/{}", self.a),
            RuleKind::Mutate => format!("{n} {} #{}", self.a, self.b),
            _ => n.to_string(),
        };
        if self.active { s } else { format!("({s})") }
    }
    pub fn pack(&self) -> u32 {
        1 | (self.kind.code() as u32) << 1 | ((self.a as i32 + 32) as u32 & 0x7F) << 4 | (self.b as u32) << 11 | (self.active as u32) << 19
    }
    pub fn unpack(x: u32) -> Option<Rule> {
        if x & 1 == 0 {
            return None;
        }
        let mut r = Rule { kind: RuleKind::from_code((x >> 1 & 7) as u8), a: ((x >> 4 & 0x7F) as i32 - 32) as i8, b: (x >> 11 & 0xFF) as u8, active: x >> 19 & 1 == 1 };
        r.sanitise();
        Some(r)
    }
}

// ---------------------------------------------------------------- the wires

pub const SRC_COUNT: usize = 6 + TRACKS;
pub const DST_COUNT: usize = 1 + 4 * TRACKS;

pub fn src_name(src: u8) -> String {
    match src as usize {
        0 => "HAND L".into(),
        1 => "HAND R".into(),
        2 => "WHEEL".into(),
        3 => "LFO".into(),
        4 => "JACK A".into(),
        5 => "JACK B".into(),
        n => format!("FOLLOW {}", TRACK_NAMES[(n - 6).min(TRACKS - 1)]),
    }
}

/// What a wire can drive: the swing, and four things of each track.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Dst {
    Swing,
    Level(usize),
    /// The amount (A) of the track's first rule that has one.
    RuleAmount(usize),
    /// Added to the chance of every step of the track.
    Chance(usize),
    /// Scale degrees added to every note of the track.
    Shift(usize),
}

impl Dst {
    pub fn from_code(c: u8) -> Dst {
        let c = (c as usize).min(DST_COUNT - 1);
        if c == 0 {
            return Dst::Swing;
        }
        let (kind, t) = ((c - 1) / TRACKS, (c - 1) % TRACKS);
        match kind {
            0 => Dst::Level(t),
            1 => Dst::RuleAmount(t),
            2 => Dst::Chance(t),
            _ => Dst::Shift(t),
        }
    }
    pub fn code(self) -> u8 {
        (match self {
            Dst::Swing => 0,
            Dst::Level(t) => 1 + t,
            Dst::RuleAmount(t) => 1 + TRACKS + t,
            Dst::Chance(t) => 1 + 2 * TRACKS + t,
            Dst::Shift(t) => 1 + 3 * TRACKS + t,
        }) as u8
    }
    pub fn name(self) -> String {
        match self {
            Dst::Swing => "SWING".into(),
            Dst::Level(t) => format!("LEVEL {}", TRACK_NAMES[t]),
            Dst::RuleAmount(t) => format!("RULE {}", TRACK_NAMES[t]),
            Dst::Chance(t) => format!("CHANCE {}", TRACK_NAMES[t]),
            Dst::Shift(t) => format!("NOTES {}", TRACK_NAMES[t]),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Wire {
    pub src: u8,
    pub dst: u8,
    /// Percent, -100 to 100: how far the source (0 to 1) moves the value.
    pub amt: i8,
}

impl Wire {
    pub fn new() -> Wire {
        Wire { src: 0, dst: 1, amt: 50 }
    }
    pub fn sanitise(&mut self) {
        self.src = self.src.min(SRC_COUNT as u8 - 1);
        self.dst = self.dst.min(DST_COUNT as u8 - 1);
        self.amt = (self.amt as i32).clamp(-100, 100) as i8;
    }
    pub fn describe(&self) -> String {
        format!("{} > {} {:+}", src_name(self.src), Dst::from_code(self.dst).name(), self.amt)
    }
}

// ---------------------------------------------------------------- the track and the project

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Track {
    /// 1 to 32. Steps past it are kept, so making a track longer again brings them back.
    pub len: u8,
    pub steps: Vec<Step>,
    pub rules: Vec<Rule>,
    pub sound: u8,
    /// 0 to 100.
    pub level: u8,
    /// -8 (left) to 8 (right).
    pub pan: i8,
    pub mute: bool,
    pub solo: bool,
}

impl Default for Track {
    fn default() -> Track {
        Track { len: 16, steps: vec![Step::default(); MAXLEN], rules: Vec::new(), sound: 0, level: 80, pan: 0, mute: false, solo: false }
    }
}

impl Track {
    pub fn hits(&self) -> usize {
        self.steps.iter().take(self.len as usize).filter(|s| s.on).count()
    }
    pub fn shaped(&self) -> usize {
        self.steps.iter().take(self.len as usize).filter(|s| s.on && s.has_shape()).count()
    }
    pub fn sanitise(&mut self) {
        self.len = self.len.clamp(1, MAXLEN as u8);
        self.steps.resize(MAXLEN, Step::default());
        for s in self.steps.iter_mut() {
            s.sanitise();
        }
        self.rules.truncate(MAX_RULES);
        for r in self.rules.iter_mut() {
            r.sanitise();
        }
        self.sound = self.sound.min(SOUND_COUNT as u8 - 1);
        self.level = self.level.min(100);
        self.pan = (self.pan as i32).clamp(-8, 8) as i8;
    }
    /// The track as a seed code keeps it: nothing past the length.
    pub fn canonical(&self) -> Track {
        let mut t = self.clone();
        t.sanitise();
        for i in t.len as usize..MAXLEN {
            t.steps[i] = Step::default();
        }
        t
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Project {
    pub root: u8,
    pub scale: u8,
    /// 40 to 220.
    pub bpm: u8,
    /// Percent of a step the odd steps are late (0, 10 .. 40).
    pub swing: u8,
    pub kit: u8,
    /// An index into `LFO_RATES`.
    pub lfo: u8,
    pub tracks: Vec<Track>,
    pub wires: Vec<Wire>,
}

impl Default for Project {
    /// A pattern that is music at once: a small groove in A, ready for PLAY. It does not start by itself.
    fn default() -> Project {
        let mut p = Project { root: 9, scale: 1, bpm: 100, swing: 0, kit: 3, lfo: 2, tracks: vec![Track::default(); TRACKS], wires: Vec::new() };
        let on = |t: &mut Track, steps: &[usize]| {
            for &i in steps {
                t.steps[i].on = true;
            }
        };
        on(&mut p.tracks[0], &[0, 10]);
        on(&mut p.tracks[1], &[4, 12]);
        on(&mut p.tracks[2], &[2, 6, 10, 14]);
        on(&mut p.tracks[3], &[0, 3, 8, 10]);
        for (i, d) in [(0usize, 0i8), (3, 0), (8, -2), (10, 0)] {
            p.tracks[3].steps[i].deg = d;
        }
        on(&mut p.tracks[4], &[0, 8]);
        p.tracks[4].steps[8].deg = 3;
        on(&mut p.tracks[5], &[2, 5, 9, 13]);
        for (i, d) in [(2usize, 2i8), (5, 4), (9, 3), (13, 2)] {
            p.tracks[5].steps[i].deg = d;
        }
        p.tracks[2].level = 55;
        p.tracks[4].level = 60;
        p.tracks[5].level = 65;
        p.tracks[3].pan = -2;
        p.tracks[4].pan = 2;
        p.tracks[5].pan = 3;
        p.tracks[2].pan = 3;
        p
    }
}

impl Project {
    pub fn key_name(&self) -> String {
        format!("{} {}", ROOT_NAMES[self.root as usize % 12], SCALES[(self.scale as usize).min(SCALES.len() - 1)].0)
    }
    pub fn sanitise(&mut self) {
        self.root %= 12;
        self.scale = self.scale.min(SCALES.len() as u8 - 1);
        self.bpm = self.bpm.clamp(40, 220);
        self.swing = self.swing.min(50);
        self.kit = self.kit.min(5);
        self.lfo = self.lfo.min(LFO_RATES.len() as u8 - 1);
        self.tracks.resize_with(TRACKS, Track::default);
        for t in self.tracks.iter_mut() {
            t.sanitise();
        }
        self.wires.truncate(MAX_WIRES);
        for w in self.wires.iter_mut() {
            w.sanitise();
        }
    }
    /// The project as a seed code keeps it: sanitised, and nothing past each track's length.
    pub fn canonical(&self) -> Project {
        let mut p = self.clone();
        p.sanitise();
        p.tracks = p.tracks.iter().map(|t| t.canonical()).collect();
        p
    }
    pub fn hits(&self) -> usize {
        self.tracks.iter().map(|t| t.hits()).sum()
    }
    /// Steps after which every track is back at its start together (capped at 512).
    pub fn cycle_steps(&self) -> usize {
        let mut l = 1usize;
        for t in &self.tracks {
            let n = t.len.max(1) as usize;
            l = l / gcd(l, n) * n;
            if l >= 512 {
                return 512;
            }
        }
        l
    }
    /// Which layers the pattern uses: TAP, SHAPE, RULES, WIRE.
    pub fn layers_used(&self) -> [bool; 4] {
        [self.hits() > 0, self.tracks.iter().any(|t| t.shaped() > 0), self.tracks.iter().any(|t| !t.rules.is_empty()), !self.wires.is_empty()]
    }
}

pub fn gcd(a: usize, b: usize) -> usize {
    if b == 0 { a } else { gcd(b, a % b) }
}

// ---------------------------------------------------------------- notes

/// The scale degrees a step of a track sounds, given the step's offset and a wire's shift: one for BASS and LEAD, a
/// triad (degree, +2, +4 of the scale) for CHORD. Returns how many.
pub fn degrees_of(track: usize, deg: i32, out: &mut [i32; 3]) -> usize {
    if track == 4 {
        *out = [deg, deg + 2, deg + 4];
        3
    } else {
        *out = [deg, 0, 0];
        1
    }
}

/// The MIDI note of a degree on a melodic track.
pub fn midi_of(track: usize, root: u8, scale: u8, deg: i32) -> i32 {
    TRACK_BASE[track.min(TRACKS - 1)] + root as i32 % 12 + degree_semitones(scale, deg)
}

/// A step's offset the first time it is switched on: a small pleasant line, so the first taps are already a tune.
pub fn motif_degree(track: usize, step: usize) -> i8 {
    const LEAD: [i8; 8] = [0, 2, 4, 2, 3, 2, 4, 5];
    const BASS: [i8; 8] = [0, 0, -2, 0, -3, 0, -2, 1];
    const CHORD: [i8; 8] = [0, 0, 3, 0, 4, 0, 3, 0];
    match track {
        3 => BASS[step % 8],
        4 => CHORD[step % 8],
        5 => LEAD[step % 8],
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_step_packs_and_unpacks_exactly_for_every_value() {
        for deg in -DEG_LIMIT..=DEG_LIMIT {
            for ratchet in 1..=4u8 {
                for chance in [0u8, 1, 50, 99, 100] {
                    for code in 0..COND_COUNT as u8 {
                        for nudge in [-50i8, -1, 0, 1, 50] {
                            let s = Step { on: deg % 2 == 0, deg: deg as i8, ratchet, chance, cond: Cond::from_code(code), nudge };
                            assert_eq!(Step::unpack(s.pack()), s);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_rule_packs_and_unpacks_and_an_empty_slot_is_none() {
        assert_eq!(Rule::unpack(0), None);
        for k in RULE_KINDS {
            let (lo, hi, _) = k.a_range();
            for a in [lo, hi, (lo + hi) / 2] {
                for b in [0u8, 7, 31] {
                    let mut r = Rule { kind: k, a: a as i8, b, active: b % 2 == 0 };
                    r.sanitise();
                    assert_eq!(Rule::unpack(r.pack()), Some(r));
                }
            }
        }
    }

    #[test]
    fn conditions_pass_in_the_loops_they_say() {
        assert!((0..9).all(|l| Cond::Always.passes(l)));
        assert_eq!((0..9).filter(|l| Cond::Every(3).passes(*l)).collect::<Vec<_>>(), vec![0, 3, 6]);
        assert_eq!((0..9).filter(|l| Cond::First.passes(*l)).collect::<Vec<_>>(), vec![0]);
        assert_eq!((0..9).filter(|l| Cond::NotFirst.passes(*l)).count(), 8);
        for c in 0..COND_COUNT as u8 {
            assert_eq!(Cond::from_code(c).code(), c);
        }
    }

    #[test]
    fn every_degree_of_every_scale_key_and_track_is_in_key() {
        for sc in 0..SCALES.len() as u8 {
            for root in 0..12u8 {
                for track in 3..TRACKS {
                    // a step offset (-8..8) plus a wire's shift (-8..8), and a chord's third and fifth
                    for d in -2 * DEG_LIMIT..=2 * DEG_LIMIT {
                        let mut ds = [0; 3];
                        let n = degrees_of(track, d, &mut ds);
                        for deg in &ds[..n] {
                            let m = midi_of(track, root, sc, *deg);
                            assert!(in_key(root, sc, m), "scale {sc} root {root} track {track} degree {deg} -> {m}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn the_default_project_is_music_and_valid() {
        let p = Project::default();
        let mut q = p.clone();
        q.sanitise();
        assert_eq!(p, q);
        assert!(p.hits() >= 12);
        assert_eq!(p.layers_used(), [true, true, false, false], "the default uses TAP, and a few degrees are shaped");
        assert_eq!(p.cycle_steps(), 16);
    }

    #[test]
    fn the_cycle_of_lengths_three_and_five_is_fifteen() {
        let mut p = Project::default();
        p.tracks[0].len = 3;
        p.tracks[1].len = 5;
        for t in 2..TRACKS {
            p.tracks[t].len = 1;
        }
        assert_eq!(p.cycle_steps(), 15);
    }

    #[test]
    fn a_project_survives_json_and_sanitise_repairs_junk() {
        let mut p = Project::default();
        p.tracks[5].rules.push(Rule::new(RuleKind::Euclid));
        p.wires.push(Wire::new());
        let back: Project = serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
        assert_eq!(back, p);
        let mut bad = p.clone();
        bad.root = 200;
        bad.scale = 99;
        bad.bpm = 3;
        bad.tracks[0].len = 99;
        bad.tracks[1].steps.truncate(2);
        bad.tracks[2].rules = vec![Rule::new(RuleKind::Skip); 9];
        bad.wires = vec![Wire { src: 99, dst: 99, amt: 120 }; 9];
        bad.sanitise();
        assert!(bad.root < 12 && bad.scale < 6 && bad.bpm == 40 && bad.tracks[0].len == 32);
        assert_eq!(bad.tracks[1].steps.len(), MAXLEN);
        assert_eq!(bad.tracks[2].rules.len(), MAX_RULES);
        assert!(bad.wires.len() == MAX_WIRES && bad.wires.iter().all(|w| w.amt == 100 && (w.src as usize) < SRC_COUNT));
    }

    #[test]
    fn wire_destinations_round_trip() {
        for c in 0..DST_COUNT as u8 {
            assert_eq!(Dst::from_code(c).code(), c);
        }
    }
}
