//! Tidepool's rules, with no sound and no screen: the pool, its creatures, the current, sync and merge, the predators,
//! the tide, the conductor, the loop memory and the progression. Everything is fixed arrays (nothing here allocates
//! after `Pool::new`, apart from the two screen-side helpers that say so), so the audio thread can step it, and
//! everything is seeded, so a fixed seed gives the same pool.
//!
//! The pool is the unit square, y down (the screen's way). Time is in beats; a bar is four beats.
//!
//! * A creature has a species (a voice colour and a register), a pulse (its own clock, in beats), and a short pattern of
//!   steps. Every step is a scale degree, never a pitch, so every note is a note of the key and scale: no wrong notes.
//! * The current is a vector field made from the stick (and the tide). It pushes every creature and every predator;
//!   heavier species move less. It is linear in the stick, so half the stick moves a creature half as far.
//! * Two creatures that touch are BONDED: their clocks pull together (a Kuramoto pull) and their drift fades, so they
//!   play on the same pulse. A pair that stays bonded for a whole bar MERGES into one creature of the lower pad: its
//!   pattern is the two parents' patterns end to end and every step is a chord, played by the rich voice.
//! * Levels unlock from real musical events (`Progress`), never from a score; nothing fails and nothing times out.

use crate::app::music_scales::SCALE_TYPES;
use serde::{Deserialize, Serialize};

/// Pad slots, and so the most creatures there can be.
pub const SLOTS: usize = 16;
/// The longest pattern (a merge of two long ones is cut to this).
pub const MAXLEN: usize = 16;
pub const BEATS_PER_BAR: f64 = 4.0;
/// Pool units per second the stick moves a mass-1 creature at full deflection.
pub const STICK_GAIN: f32 = 0.30;
/// Seconds the creatures take to follow the current.
pub const FOLLOW_S: f32 = 0.5;
/// A bond is kept until the distance is this many times the touching distance.
pub const BOND_KEEP: f32 = 1.3;
/// How far apart two clocks may be (in beats) and still count as phase-locked.
pub const LOCK_WITHIN: f64 = 0.06;
/// Levels, and the highest.
pub const MAX_LEVEL: u8 = 6;
/// Beats of one tide cycle (eight bars).
pub const TIDE_BEATS: f64 = 32.0;
/// The recorder's loop (sixteen bars) and its capacity.
pub const LOOP_BEATS: f64 = 64.0;
pub const REC_CAP: usize = 1024;
pub const NOTES_PER_EVENT: usize = 4;
pub const EVENT_CAP: usize = 96;
pub const ECHO_CAP: usize = 32;
/// Beats after a note that an ECHO predator repeats it.
pub const ECHO_AFTER: f64 = 0.75;

/// The eight scales: indexes into `music_scales::SCALE_TYPES` (Major, Minor, Dorian, Mixolydian, Major pentatonic, Minor
/// pentatonic, Lydian, Phrygian).
pub const SCALES: [usize; 8] = [1, 2, 3, 4, 6, 7, 9, 8];
/// Chord roots (scale degrees) the conductor walks through, one for each quarter of the pool.
pub const CHORDS: [i32; 4] = [0, 5, 3, 4];
/// Semitones the tide adds to the key at each cycle (home, a fourth, a fifth, home).
pub const TIDE_KEYS: [u8; 4] = [0, 5, 7, 0];

pub fn scale_name(i: usize) -> &'static str {
    match i.min(7) {
        0 => "MAJOR",
        1 => "MINOR",
        2 => "DORIAN",
        3 => "MIXOLYDIAN",
        4 => "MAJOR PENT",
        5 => "MINOR PENT",
        6 => "LYDIAN",
        _ => "PHRYGIAN",
    }
}

pub fn scale_intervals(i: usize) -> &'static [i32] {
    SCALE_TYPES[SCALES[i.min(7)]].1
}

/// The MIDI note of scale degree `deg` (0 = the key's root, counted up from C3 + the key; negative goes down). Always a
/// note of the scale.
pub fn degree_midi(key: u8, scale: usize, deg: i32) -> u8 {
    let iv = scale_intervals(scale);
    let n = iv.len() as i32;
    let oct = deg.div_euclid(n);
    let idx = deg.rem_euclid(n) as usize;
    let mut m = 48 + (key % 12) as i32 + 12 * oct + iv[idx];
    // out of range folds by whole octaves, so the note stays in the scale
    while m > 108 {
        m -= 12;
    }
    while m < 12 {
        m += 12;
    }
    m as u8
}

/// Whether MIDI note `m` is in `key` and `scale`.
pub fn in_key(m: u8, key: u8, scale: usize) -> bool {
    let pc = (m as i32 - key as i32).rem_euclid(12);
    scale_intervals(scale).contains(&pc)
}

// ------------------------------------------------------------------------------------------------ random

#[derive(Clone, Copy)]
pub struct Rng(pub u32);
impl Rng {
    pub fn new(seed: u32) -> Rng {
        Rng(seed.wrapping_mul(2_654_435_761).wrapping_add(0x9E37_79B9) | 1)
    }
    pub fn next_u32(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x
    }
    /// 0 up to (not including) 1.
    pub fn f(&mut self) -> f32 {
        (self.next_u32() >> 8) as f32 / 16_777_216.0
    }
    pub fn below(&mut self, n: u32) -> u32 {
        self.next_u32() % n.max(1)
    }
}

pub fn hash(a: u32, b: u32) -> u32 {
    let mut x = a.wrapping_mul(0x85EB_CA6B) ^ b.wrapping_mul(0xC2B2_AE35) ^ 0x27D4_EB2F;
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    x
}

// ------------------------------------------------------------------------------------------------ species

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Species {
    Pluck,
    Bell,
    Pad,
    Kick,
    Hat,
    Bass,
    Glass,
    Chirp,
}

pub const SPECIES: [Species; 8] = [Species::Pluck, Species::Bell, Species::Pad, Species::Kick, Species::Hat, Species::Bass, Species::Glass, Species::Chirp];

impl Species {
    pub fn index(self) -> usize {
        self as usize
    }
    pub fn name(self) -> &'static str {
        ["PLUCK", "BELL", "PAD", "KICK", "HAT", "BASS", "GLASS", "CHIRP"][self.index()]
    }
    /// The level at which the species is available.
    pub fn unlock_level(self) -> u8 {
        [1, 1, 2, 2, 2, 4, 3, 3][self.index()]
    }
    /// Pulses per beat (a pad pulses once a bar).
    pub fn div(self) -> f32 {
        [2.0, 1.0, 0.25, 1.0, 4.0, 1.0, 2.0, 3.0][self.index()]
    }
    /// Octaves above the key's C3 the species plays in.
    pub fn octave(self) -> i32 {
        [1, 2, 0, -2, 2, -1, 2, 2][self.index()]
    }
    pub fn mass(self) -> f32 {
        [1.0, 0.8, 1.4, 1.6, 0.7, 1.8, 0.9, 0.6][self.index()]
    }
    pub fn gain(self) -> f32 {
        [0.9, 0.7, 0.8, 1.0, 0.45, 0.9, 0.55, 0.5][self.index()]
    }
    /// The pattern length a newly woken creature of this species gets at `level` (polymeter from level 4).
    pub fn pattern_len(self, level: u8, pad: usize) -> usize {
        if self == Species::Pad {
            return 2;
        }
        if level >= 4 {
            [3usize, 5, 6, 7, 4, 8][hash(pad as u32, self.index() as u32) as usize % 6]
        } else {
            4
        }
    }
}

/// The species a pad gets at `level` when nothing is picked: the available ones in turn along the pads.
pub fn auto_species(pad: usize, level: u8) -> Species {
    let avail = SPECIES.iter().filter(|s| s.unlock_level() <= level).count().max(1);
    let mut want = pad % avail;
    for s in SPECIES {
        if s.unlock_level() <= level {
            if want == 0 {
                return s;
            }
            want -= 1;
        }
    }
    Species::Pluck
}

/// What sounds an event: a species' own voice, or the rich voice of a merged creature.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Voice {
    #[default]
    Pluck,
    Bell,
    Pad,
    Kick,
    Hat,
    Bass,
    Glass,
    Chirp,
    Rich,
}
impl Voice {
    pub fn of(s: Species) -> Voice {
        [Voice::Pluck, Voice::Bell, Voice::Pad, Voice::Kick, Voice::Hat, Voice::Bass, Voice::Glass, Voice::Chirp][s.index()]
    }
}

// ------------------------------------------------------------------------------------------------ patterns

#[derive(Clone, Copy, Default)]
pub struct Step {
    pub on: bool,
    /// Scale degree from the key's root (before the species' octave, the chord and the predators).
    pub deg: i8,
    /// A note that is not a chord tone: it is kept only by a loose creature in a lively mood.
    pub colour: bool,
    /// 0 to 100: the step sounds when the mood's density is at least this.
    pub weight: u8,
    pub accent: bool,
}

#[derive(Clone, Copy)]
pub struct Pattern {
    pub len: u8,
    pub steps: [Step; MAXLEN],
}

impl Pattern {
    pub fn empty() -> Pattern {
        Pattern { len: 1, steps: [Step { on: false, deg: 0, colour: false, weight: 0, accent: false }; MAXLEN] }
    }

    /// A pattern for `species`, `len` steps long, from `rng`. Step 0 always sounds (the birth note).
    pub fn make(species: Species, len: usize, rng: &mut Rng) -> Pattern {
        let len = len.clamp(1, MAXLEN);
        let mut p = Pattern::empty();
        p.len = len as u8;
        const CHORD: [i8; 3] = [0, 2, 4];
        const COLOUR: [i8; 4] = [1, 3, 5, 6];
        for i in 0..len {
            let mut s = Step { on: false, deg: 0, colour: false, weight: 0, accent: i == 0 || i == len / 2 };
            let r = rng.f();
            match species {
                Species::Kick => {
                    s.on = i == 0 || i == len / 2 || (i % 2 == 0 && r < 0.3);
                    s.weight = if i == 0 || i == len / 2 { 0 } else { 60 };
                    s.deg = 0;
                }
                Species::Hat => {
                    s.on = true;
                    s.weight = if i % 2 == 0 { 20 } else { 45 + (r * 40.0) as u8 };
                    s.deg = CHORD[rng.below(3) as usize];
                }
                Species::Bass => {
                    s.on = i == 0 || i == len / 2 || r < 0.25;
                    s.weight = if i == 0 { 0 } else { 30 + (r * 40.0) as u8 };
                    s.deg = [0, 0, 4, 2][rng.below(4) as usize];
                }
                Species::Pad => {
                    s.on = true;
                    s.weight = 0;
                    s.deg = [0, 3, 4, 5][(i + rng.below(2) as usize) % 4];
                    s.accent = false;
                }
                _ => {
                    let density = match species {
                        Species::Pluck => 0.62,
                        Species::Bell => 0.45,
                        Species::Glass => 0.4,
                        _ => 0.5,
                    };
                    s.on = i == 0 || r < density;
                    s.weight = if i == 0 { 0 } else { (rng.f() * 80.0) as u8 };
                    if rng.f() < 0.28 {
                        s.colour = true;
                        s.deg = COLOUR[rng.below(4) as usize];
                    } else {
                        s.deg = CHORD[rng.below(3) as usize] + if rng.f() < 0.3 { 7 } else { 0 };
                    }
                }
            }
            p.steps[i] = s;
        }
        p.steps[0].on = true;
        p.steps[0].weight = 0;
        p.steps[0].colour = false;
        // the first step is always a chord tone: a colour note that landed here steps to the nearest one
        p.steps[0].deg = snap_to_chord(p.steps[0].deg as i32, 7) as i8;
        p
    }

    /// Two patterns end to end (cut at `MAXLEN`).
    pub fn joined(a: &Pattern, b: &Pattern) -> Pattern {
        let mut p = Pattern::empty();
        let n = (a.len as usize + b.len as usize).min(MAXLEN);
        p.len = n as u8;
        for i in 0..n {
            p.steps[i] = if i < a.len as usize { a.steps[i] } else { b.steps[i - a.len as usize] };
        }
        p
    }
}

/// The chord tone (degree 0, 2 or 4 of the scale, any octave) nearest to `deg`.
pub fn snap_to_chord(deg: i32, n: i32) -> i32 {
    let base = deg - deg.rem_euclid(n);
    let idx = deg.rem_euclid(n);
    let mut best = base;
    let mut dist = i32::MAX;
    for t in [0, 2, 4, n] {
        if (idx - t).abs() < dist {
            dist = (idx - t).abs();
            best = base + t;
        }
    }
    best
}

// ------------------------------------------------------------------------------------------------ creatures

#[derive(Clone, Copy)]
pub struct Creature {
    pub alive: bool,
    pub species: Species,
    /// 0 for a single creature; each merge makes it one bigger (to 3).
    pub size: u8,
    /// The second parent's species, for a merged creature (its colour on the screen).
    pub partner: Species,
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    /// The creature's own clock, in beats.
    pub t: f64,
    /// Steps fired by that clock (floor of `t * div`).
    pub fired: i64,
    /// How far this creature's pulse wanders from the beat when it is on its own (a fraction of the tempo).
    pub delta: f32,
    /// 0 on its own, 1 when it has been bonded for a while: how settled the pulse is.
    pub lock: f32,
    pub pat: Pattern,
    /// Steps played since it woke (the pattern position).
    pub idx: u32,
    /// Seconds since it last played (for the glow).
    pub since: f32,
    pub bond: u16,
}

impl Creature {
    pub const fn dead() -> Creature {
        Creature {
            alive: false,
            species: Species::Pluck,
            size: 0,
            partner: Species::Pluck,
            x: 0.5,
            y: 0.5,
            vx: 0.0,
            vy: 0.0,
            t: 0.0,
            fired: 0,
            delta: 0.0,
            lock: 0.0,
            pat: Pattern { len: 1, steps: [Step { on: false, deg: 0, colour: false, weight: 0, accent: false }; MAXLEN] },
            idx: 0,
            since: 9.0,
            bond: 0,
        }
    }
    pub fn radius(&self) -> f32 {
        0.06 + 0.012 * self.size as f32
    }
    pub fn mass(&self) -> f32 {
        self.species.mass() + 0.3 * self.size as f32
    }
    pub fn voice(&self) -> Voice {
        if self.size > 0 {
            Voice::Rich
        } else {
            Voice::of(self.species)
        }
    }
}

/// Where a pad's creature wakes: the middle of its cell of the pool (a spatial map: a pad is where it sits).
pub fn pad_home(pad: usize) -> (f32, f32) {
    let (col, row) = (pad % 4, pad / 4);
    ((col as f32 + 0.5) / 4.0, (row as f32 + 0.5) / 4.0)
}

/// The pad cell a point of the pool is in (for a touch).
pub fn pad_at(x: f32, y: f32) -> usize {
    let col = ((x * 4.0) as i32).clamp(0, 3) as usize;
    let row = ((y * 4.0) as i32).clamp(0, 3) as usize;
    row * 4 + col
}

// ------------------------------------------------------------------------------------------------ predators

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// Mutes what it eats.
    Hush,
    /// Moves what it eats up two scale degrees.
    Lift,
    /// Doubles the speed of what it eats.
    Rush,
    /// Echoes what it eats.
    Echo,
}
pub const KINDS: [Kind; 4] = [Kind::Hush, Kind::Lift, Kind::Rush, Kind::Echo];
impl Kind {
    pub fn index(self) -> usize {
        self as usize
    }
    pub fn name(self) -> &'static str {
        ["HUSH", "LIFT", "RUSH", "ECHO"][self.index()]
    }
    pub fn rule(self) -> &'static str {
        ["MUTES WHAT IT TOUCHES", "RAISES IT TWO STEPS OF THE SCALE", "DOUBLES ITS SPEED", "ECHOES EACH NOTE"][self.index()]
    }
}

#[derive(Clone, Copy)]
pub struct Predator {
    pub active: bool,
    pub kind: Kind,
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    /// Which creatures it is on now (a bit each), for the picture and the tests.
    pub on: u16,
}
pub const PRED_R: f32 = 0.085;

// ------------------------------------------------------------------------------------------------ events

#[derive(Clone, Copy, Default)]
pub struct NoteEvent {
    pub slot: u8,
    pub voice: Voice,
    pub size: u8,
    pub notes: [u8; NOTES_PER_EVENT],
    pub n: u8,
    pub vel: f32,
    pub dur_beats: f32,
    /// 0 (left) to 1 (right): where the creature is.
    pub pan: f32,
    /// 0 to 1: the mood's brightness.
    pub bright: f32,
    pub synced: bool,
    pub echo: bool,
    pub merge: bool,
    pub birth: bool,
    /// An answer from the undertow (the bass line) or a replay from the loop memory.
    pub answer: bool,
    pub replay: bool,
    /// The key and scale this note was made in (what `in_key` is asked against).
    pub key: u8,
    pub scale: u8,
    /// The root degree the notes were made from (after the chord and the predators), for the tests.
    pub deg: i32,
}

pub struct EventBuf {
    pub ev: [NoteEvent; EVENT_CAP],
    pub n: usize,
}
impl EventBuf {
    pub fn new() -> EventBuf {
        EventBuf { ev: [NoteEvent::default(); EVENT_CAP], n: 0 }
    }
    pub fn clear(&mut self) {
        self.n = 0;
    }
    pub fn push(&mut self, e: NoteEvent) {
        if self.n < EVENT_CAP {
            self.ev[self.n] = e;
            self.n += 1;
        }
    }
    pub fn as_slice(&self) -> &[NoteEvent] {
        &self.ev[..self.n]
    }
}
impl Default for EventBuf {
    fn default() -> Self {
        EventBuf::new()
    }
}

#[derive(Clone, Copy, Default)]
struct Delayed {
    live: bool,
    due: f64,
    ev: NoteEvent,
}

#[derive(Clone, Copy, Default)]
struct RecEv {
    at: f32,
    note: u8,
    vel: f32,
    key: u8,
    scale: u8,
    pan: f32,
}

// ------------------------------------------------------------------------------------------------ progress

/// What the player has done, counted from real events. `unlocked` only goes up.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Progress {
    pub unlocked: u8,
    pub merges: u32,
    /// Bars played from start to end with a bonded pair or a merged creature (a bond that became one voice).
    pub synced_bars: u32,
    /// The biggest merged creature made (a size of 2 is a triad, 3 a seventh).
    pub max_size: u8,
    /// Bit per predator kind that has touched a creature.
    pub pred_kinds: u8,
    pub pred_eats: u32,
    pub tide_cycles: u32,
    /// Bars with two creatures of different pattern lengths playing.
    pub poly_bars: u32,
    /// Bars that the conductor led.
    pub conducted_bars: u32,
    /// Laps of the loop memory.
    pub loops: u32,
}

/// One thing to try next, for the tide chart: what it is, how far along, and what is needed.
pub struct Goal {
    pub text: &'static str,
    pub have: u32,
    pub need: u32,
}

impl Progress {
    pub fn new() -> Progress {
        Progress { unlocked: 1, ..Progress::default() }
    }

    /// The goals that open the level after `level` (empty at the top). Screen side: allocates.
    pub fn goals(&self, level: u8) -> Vec<Goal> {
        let g = |text, have: u32, need: u32| Goal { text, have: have.min(need), need };
        match level {
            1 => vec![g("MERGE TWO CREATURES", self.merges, 1)],
            2 => vec![g("MERGE TWICE", self.merges, 2), g("HOLD 8 SYNCED BARS", self.synced_bars, 8)],
            3 => vec![g("MAKE A CHORD (SIZE 2)", self.max_size as u32, 2), g("TRY TWO PREDATORS", self.pred_kinds.count_ones(), 2)],
            4 => vec![g("8 BARS OF POLYMETER", self.poly_bars, 8), g("RIDE 2 TIDES", self.tide_cycles, 2)],
            5 => vec![g("MAKE A SEVENTH (SIZE 3)", self.max_size as u32, 3), g("16 BARS CONDUCTED", self.conducted_bars, 16)],
            _ => Vec::new(),
        }
    }

    fn met(&self, level: u8) -> bool {
        match level {
            1 => self.merges >= 1,
            2 => self.merges >= 2 && self.synced_bars >= 8,
            3 => self.max_size >= 2 && self.pred_kinds.count_ones() >= 2,
            4 => self.poly_bars >= 8 && self.tide_cycles >= 2,
            5 => self.max_size >= 3 && self.conducted_bars >= 16,
            _ => false,
        }
    }

    /// Raises `unlocked` as far as the events allow; returns true if it changed.
    pub fn check(&mut self) -> bool {
        let before = self.unlocked.max(1);
        let mut lv = before;
        while lv < MAX_LEVEL && self.met(lv) {
            lv += 1;
        }
        self.unlocked = lv;
        lv != before
    }

    /// A progress read from a file: clamped to what can be true.
    pub fn sanitised(mut self) -> Progress {
        self.unlocked = self.unlocked.clamp(1, MAX_LEVEL);
        self.max_size = self.max_size.min(3);
        self.pred_kinds &= 15;
        self
    }
}

pub const LEVEL_NAMES: [&str; 6] = ["SHALLOWS", "REEF", "TIDE", "UNDERTOW", "OPEN SEA", "DEEP SONG"];

/// What each level adds, in a few words (the tide chart and the docs).
pub const LEVEL_NEWS: [&str; 6] = [
    "PLUCK AND BELL. PADS WAKE, THE STICK PUSHES",
    "PAD, KICK AND HAT. A STEADIER PULSE GRID",
    "THE TIDE, AND PREDATORS. GLASS AND CHIRP",
    "BASS ANSWERS THE MELODY. POLYMETER",
    "THE TIDE CHANGES KEY. A CONDUCTOR",
    "THE POOL REMEMBERS AND LOOPS",
];

// ------------------------------------------------------------------------------------------------ the pool

/// What the player and the settings give the pool each step.
#[derive(Clone, Copy)]
pub struct Controls {
    pub bpm: f32,
    /// 0 to 11.
    pub key: u8,
    /// 0 to 7, an index of `SCALES`.
    pub scale: usize,
    /// 0 to 1: consonance, brightness and density together.
    pub mood: f32,
    /// The level in force (1 to 6).
    pub level: u8,
    /// Free play: everything is on and the saved level does not change.
    pub free: bool,
    /// Stick, x right and y up, each -1 to 1 (the jacks add to it).
    pub stick: [f32; 2],
    /// The species the next waking pad gets; none is the pads' own mix.
    pub species: Option<Species>,
}

impl Default for Controls {
    fn default() -> Controls {
        Controls { bpm: 100.0, key: 0, scale: 0, mood: 0.5, level: 1, free: false, stick: [0.0; 2], species: None }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Wake {
    Woke,
    Pinged,
}

/// What a predator is doing to a creature this step.
#[derive(Clone, Copy, Default)]
struct Effects {
    mute: bool,
    lift: bool,
    rush: bool,
    echo: bool,
}

pub struct Pool {
    pub c: [Creature; SLOTS],
    pub preds: [Predator; 4],
    pub seed: u32,
    pub beat: f64,
    pub time: f32,
    rng: Rng,
    wakes: u32,
    /// Beats each pair has been bonded, indexed [low][high].
    touch: [[f64; SLOTS]; SLOTS],
    eff: [Effects; SLOTS],
    eaten_before: [u16; 4],
    echo_q: [Delayed; ECHO_CAP],
    pub progress: Progress,
    /// The key and scale notes are being made in now (the tide moves the key at level 5).
    pub key_now: u8,
    pub scale_now: usize,
    pub level_now: u8,
    pub tide_phase: f64,
    pub tide_vec: [f32; 2],
    /// The current as the creatures feel it (stick plus tide), for the picture.
    pub current: [f32; 2],
    pub cond: [f32; 2],
    cond_off: [f32; 2],
    pub cond_angle: f32,
    pub chord_root: i32,
    bar_acc: f64,
    bond_beats: f64,
    last_mel: Option<i32>,
    bass_due: f64,
    rec: [RecEv; REC_CAP],
    rec_n: usize,
    pub loop_beat: f64,
    pub laps: u32,
    pub unlocked_now: bool,
    /// Total notes the creatures have played (not echoes or replays), for the tests.
    pub notes_played: u64,
}

fn wrap1(x: f64) -> f64 {
    x - x.round()
}

impl Pool {
    pub fn new(seed: u32) -> Pool {
        let blank = Predator { active: false, kind: Kind::Hush, x: 0.5, y: 0.5, vx: 0.0, vy: 0.0, on: 0 };
        let mut preds = [blank; 4];
        for (i, p) in preds.iter_mut().enumerate() {
            p.kind = KINDS[i];
        }
        Pool {
            c: [Creature::dead(); SLOTS],
            preds,
            seed,
            beat: 0.0,
            time: 0.0,
            rng: Rng::new(seed),
            wakes: 0,
            touch: [[0.0; SLOTS]; SLOTS],
            eff: [Effects::default(); SLOTS],
            eaten_before: [0; 4],
            echo_q: [Delayed::default(); ECHO_CAP],
            progress: Progress::new(),
            key_now: 0,
            scale_now: 0,
            level_now: 1,
            tide_phase: 0.0,
            tide_vec: [0.0; 2],
            current: [0.0; 2],
            cond: [0.5, 0.5],
            cond_off: [0.0; 2],
            cond_angle: 0.0,
            chord_root: 0,
            bar_acc: 0.0,
            bond_beats: 0.0,
            last_mel: None,
            bass_due: 0.0,
            rec: [RecEv::default(); REC_CAP],
            rec_n: 0,
            loop_beat: 0.0,
            laps: 0,
            unlocked_now: false,
            notes_played: 0,
        }
    }

    pub fn awake(&self) -> usize {
        self.c.iter().filter(|c| c.alive).count()
    }

    pub fn any_awake(&self) -> bool {
        self.c.iter().any(|c| c.alive)
    }

    /// Everything goes to sleep (STOP). The progress and the loop memory stay.
    pub fn sleep_all(&mut self) {
        for c in self.c.iter_mut() {
            *c = Creature::dead();
        }
        for p in self.preds.iter_mut() {
            p.active = false;
            p.on = 0;
        }
        self.touch = [[0.0; SLOTS]; SLOTS];
        self.eff = [Effects::default(); SLOTS];
        for e in self.echo_q.iter_mut() {
            e.live = false;
        }
    }

    pub fn sleep(&mut self, pad: usize) {
        let pad = pad.min(SLOTS - 1);
        self.c[pad] = Creature::dead();
        self.drop_bonds_of(pad);
    }

    fn drop_bonds_of(&mut self, i: usize) {
        for j in 0..SLOTS {
            self.c[j].bond &= !(1 << i);
            self.touch[i.min(j)][i.max(j)] = 0.0;
        }
        self.c[i].bond = 0;
    }

    /// The species a pad would get now.
    pub fn species_for(&self, pad: usize, ctl: &Controls) -> Species {
        match ctl.species {
            Some(s) if s.unlock_level() <= ctl.level => s,
            _ => auto_species(pad, ctl.level),
        }
    }

    /// A pad press: wakes the creature of that pad, or, if it is awake, makes it play its next sounding step now.
    pub fn wake(&mut self, pad: usize, ctl: &Controls, out: &mut EventBuf) -> Wake {
        let pad = pad.min(SLOTS - 1);
        self.refresh_key(ctl);
        if self.c[pad].alive {
            self.c[pad].since = 0.0;
            self.fire(pad, ctl, out, true);
            return Wake::Pinged;
        }
        let species = self.species_for(pad, ctl);
        let n = self.wakes;
        self.wakes += 1;
        let mut r = Rng::new(hash(self.seed, hash(pad as u32, n)));
        let (x, y) = pad_home(pad);
        let len = species.pattern_len(ctl.level, pad);
        let pat = Pattern::make(species, len, &mut r);
        let delta = (r.f() * 2.0 - 1.0) * 0.06;
        self.drop_bonds_of(pad);
        self.c[pad] = Creature {
            alive: true,
            species,
            size: 0,
            partner: species,
            x,
            y,
            vx: 0.0,
            vy: 0.0,
            t: self.beat,
            fired: (self.beat * species.div() as f64).floor() as i64,
            delta: if delta.abs() < 0.02 { 0.02f32.copysign(delta) } else { delta },
            lock: 0.0,
            pat,
            idx: 0,
            since: 0.0,
            bond: 0,
        };
        self.fire(pad, ctl, out, true);
        Wake::Woke
    }

    /// Calls the next predator into the pool (the fifth call sends them all home). Needs level 3 or more.
    pub fn summon(&mut self, ctl: &Controls) -> Option<Kind> {
        if ctl.level < 3 {
            return None;
        }
        match self.preds.iter().position(|p| !p.active) {
            Some(k) => {
                let a = self.rng.f() * std::f32::consts::TAU;
                let p = &mut self.preds[k];
                p.active = true;
                p.x = 0.5 + 0.18 * a.cos();
                p.y = 0.5 + 0.18 * a.sin();
                p.vx = 0.0;
                p.vy = 0.0;
                Some(p.kind)
            }
            None => {
                for p in self.preds.iter_mut() {
                    p.active = false;
                    p.on = 0;
                }
                None
            }
        }
    }

    fn refresh_key(&mut self, ctl: &Controls) {
        let off = if ctl.level >= 5 { TIDE_KEYS[(self.progress.tide_cycles % 4) as usize] } else { 0 };
        self.key_now = (ctl.key + off) % 12;
        self.scale_now = ctl.scale.min(7);
        self.level_now = ctl.level.clamp(1, MAX_LEVEL);
    }

    fn density(mood: f32) -> f32 {
        0.3 + 0.7 * mood.clamp(0.0, 1.0)
    }

    /// The current at a point, linear in `c` (so twice the stick is twice the push).
    pub fn field(c: [f32; 2], x: f32, y: f32, t: f32) -> [f32; 2] {
        let a = 1.0 + 0.2 * (std::f32::consts::TAU * (y + t * 0.05)).sin();
        let b = 0.2 * (std::f32::consts::TAU * (x + t * 0.04)).sin();
        [c[0] * a - c[1] * b, c[1] * a + c[0] * b]
    }

    #[allow(clippy::too_many_arguments)]
    fn move_body(x: &mut f32, y: &mut f32, vx: &mut f32, vy: &mut f32, mass: f32, cur: [f32; 2], dt: f32, time: f32) {
        let f = Pool::field(cur, *x, *y, time);
        let (tx, ty) = (f[0] * STICK_GAIN / mass, f[1] * STICK_GAIN / mass);
        let k = 1.0 - (-dt / FOLLOW_S).exp();
        *vx += (tx - *vx) * k;
        *vy += (ty - *vy) * k;
        *x += *vx * dt;
        *y += *vy * dt;
        let (lo, hi) = (0.04, 0.96);
        if *x < lo {
            *x = lo;
            *vx = vx.abs() * 0.3;
        }
        if *x > hi {
            *x = hi;
            *vx = -vx.abs() * 0.3;
        }
        if *y < lo {
            *y = lo;
            *vy = vy.abs() * 0.3;
        }
        if *y > hi {
            *y = hi;
            *vy = -vy.abs() * 0.3;
        }
    }

    /// One control step of `dt` seconds. Notes go to `out`.
    pub fn step(&mut self, dt: f32, ctl: &Controls, out: &mut EventBuf) {
        let dt = dt.clamp(0.0, 0.1);
        let bpm = ctl.bpm.clamp(40.0, 220.0);
        let bps = bpm as f64 / 60.0;
        let dbeats = dt as f64 * bps;
        let level = ctl.level.clamp(1, MAX_LEVEL);
        self.time += dt;
        self.beat += dbeats;
        self.unlocked_now = false;

        // the tide (level 3 and up) and the key it carries (level 5 and up)
        self.tide_vec = [0.0; 2];
        if level >= 3 {
            self.tide_phase += dbeats;
            if self.tide_phase >= TIDE_BEATS {
                self.tide_phase -= TIDE_BEATS;
                if self.any_awake() {
                    self.progress.tide_cycles += 1;
                }
            }
            let s = (std::f64::consts::PI * self.tide_phase / TIDE_BEATS).sin().powi(2) as f32;
            let ang = self.progress.tide_cycles as f32 * 2.1 + 0.6;
            self.tide_vec = [0.6 * s * ang.cos(), 0.6 * s * ang.sin()];
        }
        self.refresh_key(ctl);
        // the current: the stick (up is up on screen, so y is flipped) and the tide
        let cur = [(ctl.stick[0].clamp(-1.0, 1.0) + self.tide_vec[0]).clamp(-1.6, 1.6), (-ctl.stick[1].clamp(-1.0, 1.0) + self.tide_vec[1]).clamp(-1.6, 1.6)];
        self.current = cur;

        // the conductor (level 5 and up): it circles, the current can push it into another quarter
        if level >= 5 {
            self.cond_angle += (std::f64::consts::TAU * dbeats / 32.0) as f32;
            if self.cond_angle > std::f32::consts::TAU {
                self.cond_angle -= std::f32::consts::TAU;
            }
            self.cond_off[0] += cur[0] * 0.25 * dt;
            self.cond_off[1] += cur[1] * 0.25 * dt;
            for o in self.cond_off.iter_mut() {
                *o = (*o * (1.0 - 0.12 * dt)).clamp(-0.45, 0.45);
            }
            self.cond = [(0.5 + 0.25 * self.cond_angle.cos() + self.cond_off[0]).clamp(0.05, 0.95), (0.5 + 0.25 * self.cond_angle.sin() + self.cond_off[1]).clamp(0.05, 0.95)];
            let (dx, dy) = (self.cond[0] - 0.5, self.cond[1] - 0.5);
            let q = if dx >= 0.0 && dy < 0.0 {
                0
            } else if dx >= 0.0 {
                1
            } else if dy >= 0.0 {
                2
            } else {
                3
            };
            self.chord_root = CHORDS[q];
        } else {
            self.chord_root = 0;
        }

        // movement: the current, and a faint pull of each creature towards its nearest neighbour
        let time = self.time;
        for i in 0..SLOTS {
            if !self.c[i].alive {
                continue;
            }
            let (mut ax, mut ay) = (0.0f32, 0.0f32);
            let mut best = 0.3f32;
            for j in 0..SLOTS {
                if j != i && self.c[j].alive {
                    let (dx, dy) = (self.c[j].x - self.c[i].x, self.c[j].y - self.c[i].y);
                    let d = (dx * dx + dy * dy).sqrt();
                    if d < best && d > 1e-4 {
                        best = d;
                        let pull = 0.03 * (1.0 - d / 0.3);
                        ax = dx / d * pull;
                        ay = dy / d * pull;
                    }
                }
            }
            let c = &mut self.c[i];
            let m = c.mass();
            Pool::move_body(&mut c.x, &mut c.y, &mut c.vx, &mut c.vy, m, cur, dt, time);
            c.x = (c.x + ax * dt).clamp(0.04, 0.96);
            c.y = (c.y + ay * dt).clamp(0.04, 0.96);
            c.since += dt;
        }
        for p in self.preds.iter_mut().filter(|p| p.active) {
            Pool::move_body(&mut p.x, &mut p.y, &mut p.vx, &mut p.vy, 0.6, cur, dt, time);
        }

        // predators: what each one is on this step
        self.eff = [Effects::default(); SLOTS];
        for k in 0..4 {
            let p = self.preds[k];
            let mut on = 0u16;
            if p.active && level >= 3 {
                for i in 0..SLOTS {
                    if !self.c[i].alive {
                        continue;
                    }
                    let (dx, dy) = (self.c[i].x - p.x, self.c[i].y - p.y);
                    if (dx * dx + dy * dy).sqrt() < PRED_R + self.c[i].radius() {
                        on |= 1 << i;
                        let e = &mut self.eff[i];
                        match p.kind {
                            Kind::Hush => e.mute = true,
                            Kind::Lift => e.lift = true,
                            Kind::Rush => e.rush = true,
                            Kind::Echo => e.echo = true,
                        }
                    }
                }
            }
            let fresh = on & !self.eaten_before[k];
            if fresh != 0 {
                self.progress.pred_eats += fresh.count_ones();
                self.progress.pred_kinds |= 1 << k;
            }
            self.eaten_before[k] = on;
            self.preds[k].on = on;
        }

        // bonds: touching creatures sync; a pair bonded for a whole bar merges
        let mut any_bond = false;
        for i in 0..SLOTS {
            for j in (i + 1)..SLOTS {
                if !(self.c[i].alive && self.c[j].alive) {
                    continue;
                }
                let (dx, dy) = (self.c[j].x - self.c[i].x, self.c[j].y - self.c[i].y);
                let d = (dx * dx + dy * dy).sqrt();
                let touching = self.c[i].radius() + self.c[j].radius();
                let was = self.c[i].bond >> j & 1 == 1;
                let now = if was { d < touching * BOND_KEEP } else { d < touching };
                if now {
                    self.c[i].bond |= 1 << j;
                    self.c[j].bond |= 1 << i;
                    self.touch[i][j] += dbeats;
                    any_bond = true;
                    // pull the two clocks together
                    let delta = wrap1(self.c[j].t - self.c[i].t);
                    let g = (3.0 * dbeats).min(1.0);
                    self.c[i].t += 0.5 * g * delta;
                    self.c[j].t -= 0.5 * g * delta;
                } else {
                    self.c[i].bond &= !(1 << j);
                    self.c[j].bond &= !(1 << i);
                    self.touch[i][j] = 0.0;
                }
            }
        }
        for c in self.c.iter_mut().filter(|c| c.alive) {
            let target = if c.bond != 0 { 1.0 } else { 0.0 };
            let rate = if c.bond != 0 { 0.5 } else { 0.1 };
            c.lock += (target - c.lock) * (rate * dbeats as f32).min(1.0);
            if c.size > 0 {
                c.lock = 1.0;
            }
        }
        // a bar counts as synced when a bonded pair, or a merged creature (a bond that has become one voice), played it all
        if any_bond || self.c.iter().any(|c| c.alive && c.size > 0) {
            self.bond_beats += dbeats;
        }
        'merge: for i in 0..SLOTS {
            for j in (i + 1)..SLOTS {
                if self.c[i].alive && self.c[j].alive && self.touch[i][j] >= BEATS_PER_BAR && wrap1(self.c[j].t - self.c[i].t).abs() < LOCK_WITHIN {
                    self.merge(i, j, ctl, out);
                    break 'merge;
                }
            }
        }

        // pulses
        let drift_scale = if level >= 2 { 0.35 } else { 1.0 };
        for i in 0..SLOTS {
            if !self.c[i].alive {
                continue;
            }
            let eff = self.eff[i];
            let c = &mut self.c[i];
            let rate = bps * (1.0 + (c.delta * (1.0 - c.lock) * drift_scale) as f64) * if eff.rush { 2.0 } else { 1.0 };
            c.t += rate * dt as f64;
            let target = (c.t * c.species.div() as f64).floor() as i64;
            if target > c.fired {
                c.fired = target;
                self.fire(i, ctl, out, false);
            }
        }

        // echoes that have come due
        for k in 0..ECHO_CAP {
            if self.echo_q[k].live && self.echo_q[k].due <= self.beat {
                self.echo_q[k].live = false;
                let e = self.echo_q[k].ev;
                out.push(e);
            }
        }

        // the undertow answers the melody (level 4 and up)
        if level >= 4 {
            if self.bass_due <= self.beat {
                self.bass_due = (self.beat / 2.0).floor() * 2.0 + 3.5;
                if let Some(d) = self.last_mel.take() {
                    let n = scale_intervals(self.scale_now).len() as i32;
                    let deg = snap_to_chord(d.rem_euclid(n), n) + self.chord_root - 2 * n;
                    let mut e = NoteEvent { slot: 0, voice: Voice::Bass, size: 0, n: 1, vel: 0.6, dur_beats: 1.0, pan: 0.5, bright: ctl.mood, answer: true, key: self.key_now, scale: self.scale_now as u8, deg, ..NoteEvent::default() };
                    e.notes[0] = degree_midi(self.key_now, self.scale_now, deg);
                    out.push(e);
                }
            }
        } else {
            self.last_mel = None;
        }

        // the loop memory (level 6): it plays back what the pool played, a little fainter each lap
        if level >= 6 {
            let prev = self.loop_beat;
            self.loop_beat += dbeats;
            if self.loop_beat >= LOOP_BEATS {
                self.loop_beat -= LOOP_BEATS;
                self.laps += 1;
                self.progress.loops += 1;
                let mut keep = 0;
                for r in 0..self.rec_n {
                    let mut e = self.rec[r];
                    e.vel *= 0.75;
                    if e.vel >= 0.12 {
                        self.rec[keep] = e;
                        keep += 1;
                    }
                }
                self.rec_n = keep;
                for r in 0..self.rec_n {
                    if self.rec[r].at as f64 <= self.loop_beat {
                        self.replay(r, out);
                    }
                }
            } else {
                for r in 0..self.rec_n {
                    let at = self.rec[r].at as f64;
                    if at > prev && at <= self.loop_beat {
                        self.replay(r, out);
                    }
                }
            }
        }

        // the bar: what was achieved in it
        self.bar_acc += dbeats;
        if self.bar_acc >= BEATS_PER_BAR {
            self.bar_acc -= BEATS_PER_BAR;
            if self.bond_beats >= BEATS_PER_BAR * 0.9 {
                self.progress.synced_bars += 1;
            }
            self.bond_beats = 0.0;
            let mut lens = [0u8; 17];
            for c in self.c.iter().filter(|c| c.alive) {
                lens[c.pat.len as usize] += 1;
            }
            if level >= 4 && lens.iter().filter(|n| **n > 0).count() >= 2 {
                self.progress.poly_bars += 1;
            }
            if level >= 5 && self.any_awake() {
                self.progress.conducted_bars += 1;
            }
        }
        if !ctl.free && self.progress.check() {
            self.unlocked_now = true;
        }
    }

    fn replay(&mut self, r: usize, out: &mut EventBuf) {
        let e = self.rec[r];
        let mut ev = NoteEvent { slot: 0, voice: Voice::Glass, n: 1, vel: e.vel * 0.55, dur_beats: 1.0, pan: e.pan, bright: 0.5, replay: true, key: e.key, scale: e.scale, ..NoteEvent::default() };
        ev.notes[0] = e.note;
        out.push(ev);
    }

    fn merge(&mut self, i: usize, j: usize, ctl: &Controls, out: &mut EventBuf) {
        let (a, b) = (self.c[i], self.c[j]);
        let size = (a.size.max(b.size) + 1).min(3);
        let mut m = a;
        m.size = size;
        m.partner = b.species;
        m.pat = Pattern::joined(&a.pat, &b.pat);
        m.x = (a.x + b.x) / 2.0;
        m.y = (a.y + b.y) / 2.0;
        m.vx = (a.vx + b.vx) / 2.0;
        m.vy = (a.vy + b.vy) / 2.0;
        m.t = (a.t + b.t) / 2.0;
        m.fired = (m.t * m.species.div() as f64).floor() as i64;
        m.lock = 1.0;
        m.delta = 0.0;
        m.idx = 0;
        m.since = 0.0;
        m.bond = 0;
        self.drop_bonds_of(i);
        self.drop_bonds_of(j);
        self.c[i] = m;
        self.c[j] = Creature::dead();
        self.progress.merges += 1;
        self.progress.max_size = self.progress.max_size.max(size);
        // the merge sounds: the new chord, once, from the root
        self.chord_event(i, 0, ctl, out, 0.85, true, false);
    }

    /// The notes of a creature's step with degree `deg` (already shifted): one note, or a chord for a pad or a merged one.
    #[allow(clippy::too_many_arguments)]
    fn chord_event(&mut self, i: usize, deg: i32, ctl: &Controls, out: &mut EventBuf, vel: f32, merge: bool, birth: bool) {
        let c = self.c[i];
        let n = scale_intervals(self.scale_now).len() as i32;
        let base = deg + c.species.octave() * n + self.chord_root;
        let count = if c.size > 0 { c.size as usize + 1 } else if c.species == Species::Pad { 3 } else { 1 };
        let mut e = NoteEvent {
            slot: i as u8,
            voice: c.voice(),
            size: c.size,
            n: count as u8,
            vel,
            dur_beats: (1.0 / c.species.div()).clamp(0.25, 4.0) * if c.size > 0 || c.species == Species::Pad { 1.0 } else { 0.9 },
            pan: c.x,
            bright: ctl.mood,
            synced: c.bond != 0 || c.size > 0,
            merge,
            birth,
            key: self.key_now,
            scale: self.scale_now as u8,
            deg: base,
            ..NoteEvent::default()
        };
        for k in 0..count {
            e.notes[k] = degree_midi(self.key_now, self.scale_now, base + 2 * k as i32);
        }
        out.push(e);
    }

    /// Plays creature `i`'s next step. A forced one (a wake or a ping) looks on to the next step that sounds.
    fn fire(&mut self, i: usize, ctl: &Controls, out: &mut EventBuf, forced: bool) {
        let tries = if forced { self.c[i].pat.len.max(1) as usize } else { 1 };
        for _ in 0..tries {
            let c = self.c[i];
            let len = c.pat.len.max(1) as usize;
            let step = c.pat.steps[c.idx as usize % len];
            self.c[i].idx = c.idx.wrapping_add(1);
            if !step.on {
                continue;
            }
            if !forced && step.weight as f32 / 100.0 > Pool::density(ctl.mood) {
                return;
            }
            let eff = self.eff[i];
            if eff.mute && !forced {
                return;
            }
            let n = scale_intervals(self.scale_now).len() as i32;
            let mut deg = step.deg as i32;
            // a colour note stays only for a loose creature in a lively mood: bonded creatures resolve to chord tones
            if step.colour && (1.0 - c.lock) * ctl.mood <= 0.3 {
                deg = snap_to_chord(deg, n);
            }
            if eff.lift {
                deg += 2;
            }
            let looseness = 0.55 + 0.45 * c.lock;
            let vel = ((0.55 + if step.accent { 0.2 } else { 0.0 }) * c.species.gain() * looseness).clamp(0.0, 1.0);
            let before = out.n;
            self.chord_event(i, deg, ctl, out, vel, false, forced && c.idx == 0);
            if out.n > before {
                let e = out.ev[out.n - 1];
                if eff.echo && !forced {
                    let mut q = e;
                    q.vel *= 0.5;
                    q.echo = true;
                    if let Some(slot) = self.echo_q.iter_mut().find(|q| !q.live) {
                        *slot = Delayed { live: true, due: self.beat + ECHO_AFTER, ev: q };
                    }
                }
                self.notes_played += 1;
                self.c[i].since = 0.0;
                if c.species != Species::Kick && c.species != Species::Hat {
                    self.last_mel = Some(e.deg);
                }
                if self.level_now >= 6 && self.rec_n < REC_CAP && !forced {
                    self.rec[self.rec_n] = RecEv { at: self.loop_beat as f32, note: e.notes[0], vel: e.vel, key: e.key, scale: e.scale, pan: e.pan };
                    self.rec_n += 1;
                }
            }
            return;
        }
    }

    /// Notes waiting in the loop memory.
    pub fn memory(&self) -> usize {
        self.rec_n
    }

    /// Which quarter the conductor is in (0 to 3), for the picture.
    pub fn quarter(&self) -> usize {
        CHORDS.iter().position(|c| *c == self.chord_root).unwrap_or(0)
    }

    /// The pairs that are bonded now. Screen and test side: allocates.
    pub fn bonds(&self) -> Vec<(usize, usize)> {
        let mut v = Vec::new();
        for i in 0..SLOTS {
            for j in (i + 1)..SLOTS {
                if self.c[i].bond >> j & 1 == 1 {
                    v.push((i, j));
                }
            }
        }
        v
    }

    /// How close two creatures' clocks are, in beats (0 is exactly together).
    pub fn clock_gap(&self, i: usize, j: usize) -> f64 {
        wrap1(self.c[j].t - self.c[i].t).abs()
    }

    /// Beats a pair has been bonded.
    pub fn bonded_beats(&self, i: usize, j: usize) -> f64 {
        self.touch[i.min(j)][i.max(j)]
    }
}
