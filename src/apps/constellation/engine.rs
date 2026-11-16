//! CONSTELLATION's engine: a sky of three to seven stars, each a small voice group with its own pulse.
//!
//! Every star is its own pulse. It has a note set (three chord members it cycles through), a register, a rate and a
//! phase, so different sets of notes pulse at different rates and form a slowly changing chord cloud. Three layers:
//! an ANCHOR (slow, low, a pad-like pedal), CHORD stars (mid, plucked, the body of the harmony) and SPARKLE stars
//! (fast, high, glassy). Some stars are LINKED to a leader: `Together` fires with it, `Answer` half a pulse later.
//!
//! A slow harmonic layer moves the whole sky through a four-chord progression (the MOOD picks which one, MOTION says
//! how fast it moves). Every note is a note of the scale on the chord's own tones, voice-led: a star picks the nearest
//! octave of its next chord tone to the note it played before, inside its register. Nothing outside the scale is ever
//! played (TENSION only brings in the seventh, the ninth or a suspended fourth, all of them scale notes).
//!
//! Real time: everything is a fixed array; `render` allocates nothing and takes no lock. (The reverb is built in
//! `new`.) Every sample is finite and inside +-1 (the output goes through a soft limiter).

use super::super::szyk_kit::libm;
use super::super::szyk_kit::math::{clamp, mtof, sat, sin01};
use super::super::szyk_kit::Room;

pub const MAX_STARS: usize = 7;
/// Voices each star owns (a new pulse takes the oldest, so a pulse rings over the next).
pub const NV: usize = 3;
pub const MAX_EVENTS: usize = 96;
/// The middle of the registers, as a MIDI note.
pub const MID: f32 = 60.0;

pub struct ScaleDef {
    pub name: &'static str,
    pub n: usize,
    pub semis: [u8; 7],
}

pub static SCALES: [ScaleDef; 8] = [
    ScaleDef { name: "Major", n: 7, semis: [0, 2, 4, 5, 7, 9, 11] },
    ScaleDef { name: "Minor", n: 7, semis: [0, 2, 3, 5, 7, 8, 10] },
    ScaleDef { name: "Dorian", n: 7, semis: [0, 2, 3, 5, 7, 9, 10] },
    ScaleDef { name: "Lydian", n: 7, semis: [0, 2, 4, 6, 7, 9, 11] },
    ScaleDef { name: "Mixolydian", n: 7, semis: [0, 2, 4, 5, 7, 9, 10] },
    ScaleDef { name: "Phrygian", n: 7, semis: [0, 1, 3, 5, 7, 8, 10] },
    ScaleDef { name: "Major pent", n: 5, semis: [0, 2, 4, 7, 9, 0, 0] },
    ScaleDef { name: "Minor pent", n: 5, semis: [0, 3, 5, 7, 10, 0, 0] },
];
pub const KEY_NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
pub const SPICE_NAMES: [&str; 4] = ["Pure", "Sevenths", "Ninths", "Suspended"];

/// Semitones above the tonic of scale index `d` (index 0 is the tonic; counting up wraps into the next octave).
pub fn scale_semis(scale: usize, d: i32) -> i32 {
    let s = &SCALES[scale.min(SCALES.len() - 1)];
    let n = s.n as i32;
    12 * d.div_euclid(n) + s.semis[d.rem_euclid(n) as usize] as i32
}

/// The scale index a chord member sits at above the chord's root: 0 root, 1 third, 2 fifth, 3 seventh, 4 ninth,
/// 5 the suspended fourth. All of them are stacked from the scale's own notes.
fn member_offset(m: u8) -> i32 {
    match m {
        0 => 0,
        1 => 2,
        2 => 4,
        3 => 6,
        4 => 8,
        _ => 3,
    }
}

/// The four progressions (scale degrees 0-based on a seven-note scale), calm to restless. MOOD picks one.
pub const PROGS: [[u8; 4]; 4] = [[0, 3, 0, 4], [0, 4, 5, 3], [0, 5, 1, 4], [0, 2, 5, 3]];

pub fn prog_tier(mood: f32) -> usize {
    ((clamp(mood, 0.0, 1.0) * 4.0) as usize).min(3)
}

/// The progression in the scale's own degrees (a five-note scale squeezes the seven degrees onto its five).
pub fn prog_degrees(scale: usize, mood: f32) -> [i32; 4] {
    let n = SCALES[scale.min(SCALES.len() - 1)].n as i32;
    let p = PROGS[prog_tier(mood)];
    std::array::from_fn(|i| (p[i] as i32 * n + 3) / 7)
}

/// Root letter and quality of the chord on scale degree `deg` ("Dm", "G", "Bdim").
pub fn chord_label(key: usize, scale: usize, deg: i32) -> String {
    let root = scale_semis(scale, deg);
    let third = scale_semis(scale, deg + 2) - root;
    let fifth = scale_semis(scale, deg + 4) - root;
    let q = match (third, fifth) {
        (3, 6) => "dim",
        (3, _) => "m",
        (4, 8) => "aug",
        _ => "",
    };
    format!("{}{}", KEY_NAMES[(key + root.rem_euclid(12) as usize) % 12], q)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Role {
    Anchor,
    Chord,
    Sparkle,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Link {
    None,
    Together,
    Answer,
}

#[derive(Clone, Copy, Debug)]
pub struct StarDef {
    pub role: Role,
    /// The three chord members the star cycles through.
    pub members: [u8; 3],
    /// Register centre in semitones from `MID` at the widest spread, and half its width.
    pub centre: i8,
    pub half: u8,
    /// Beats between pulses at the full polyrhythm.
    pub period: f32,
    pub phase: f32,
    pub x: f32,
    pub y: f32,
    pub pan: f32,
    /// A star this one follows (an earlier star), or -1; `link` says how.
    pub from: i8,
    pub link: Link,
}

#[allow(clippy::too_many_arguments)]
const fn st(role: Role, members: [u8; 3], centre: i8, half: u8, period: f32, phase: f32, x: f32, y: f32, pan: f32, from: i8, link: Link) -> StarDef {
    StarDef { role, members, centre, half, period, phase, x, y, pan, from, link }
}

const NONE: StarDef = st(Role::Sparkle, [0, 0, 0], 0, 6, 1.0, 0.0, 0.5, 0.5, 0.0, -1, Link::None);

pub struct SkyDef {
    pub name: &'static str,
    pub n: usize,
    pub stars: [StarDef; MAX_STARS],
}

pub static SKYS: [SkyDef; 6] = [
    SkyDef {
        name: "Trine",
        n: 3,
        stars: [
            st(Role::Anchor, [0, 0, 2], -24, 7, 4.0, 0.0, 0.56, 0.64, -0.2, -1, Link::None),
            st(Role::Chord, [1, 2, 0], -4, 9, 1.5, 0.3, 0.82, 0.42, 0.3, -1, Link::None),
            st(Role::Sparkle, [2, 0, 1], 17, 9, 0.75, 0.55, 0.64, 0.17, 0.1, -1, Link::None),
            NONE,
            NONE,
            NONE,
            NONE,
        ],
    },
    SkyDef {
        name: "Kite",
        n: 4,
        stars: [
            st(Role::Anchor, [0, 0, 2], -24, 7, 4.0, 0.0, 0.50, 0.68, -0.2, -1, Link::None),
            st(Role::Chord, [1, 2, 0], -6, 9, 3.0, 0.2, 0.80, 0.55, 0.35, -1, Link::None),
            st(Role::Chord, [2, 0, 1], 2, 9, 2.0, 0.6, 0.62, 0.34, -0.3, -1, Link::None),
            st(Role::Sparkle, [2, 0, 1], 17, 9, 0.75, 0.45, 0.90, 0.20, 0.2, -1, Link::None),
            NONE,
            NONE,
            NONE,
        ],
    },
    SkyDef {
        name: "Lyre",
        n: 5,
        stars: [
            st(Role::Anchor, [0, 0, 2], -24, 7, 4.0, 0.0, 0.46, 0.70, -0.3, -1, Link::None),
            st(Role::Chord, [1, 2, 0], -5, 9, 3.0, 0.15, 0.70, 0.60, 0.25, -1, Link::None),
            st(Role::Chord, [2, 1, 0], 3, 9, 2.0, 0.5, 0.58, 0.38, -0.25, -1, Link::None),
            st(Role::Sparkle, [0, 2, 1], 16, 9, 0.75, 0.3, 0.84, 0.26, 0.4, -1, Link::None),
            st(Role::Sparkle, [2, 0, 1], 22, 7, 0.75, 0.3, 0.94, 0.14, 0.15, 3, Link::Together),
            NONE,
            NONE,
        ],
    },
    SkyDef {
        name: "Crane",
        n: 5,
        stars: [
            st(Role::Anchor, [0, 2, 0], -26, 7, 6.0, 0.0, 0.44, 0.58, -0.2, -1, Link::None),
            st(Role::Chord, [1, 0, 2], -3, 9, 2.5, 0.35, 0.66, 0.70, 0.3, -1, Link::None),
            st(Role::Chord, [2, 1, 0], 5, 9, 2.5, 0.35, 0.78, 0.44, -0.3, 1, Link::Answer),
            st(Role::Sparkle, [1, 2, 0], 15, 9, 1.0, 0.1, 0.90, 0.62, 0.35, -1, Link::None),
            st(Role::Sparkle, [0, 1, 2], 21, 8, 0.6667, 0.7, 0.60, 0.16, 0.0, -1, Link::None),
            NONE,
            NONE,
        ],
    },
    SkyDef {
        name: "Crown",
        n: 6,
        stars: [
            st(Role::Anchor, [0, 0, 2], -24, 7, 4.0, 0.0, 0.52, 0.72, -0.15, -1, Link::None),
            st(Role::Chord, [1, 2, 0], -7, 9, 3.0, 0.1, 0.78, 0.62, 0.3, -1, Link::None),
            st(Role::Chord, [2, 0, 1], -1, 9, 2.0, 0.4, 0.46, 0.40, -0.35, -1, Link::None),
            st(Role::Chord, [0, 1, 2], 6, 9, 2.0, 0.4, 0.66, 0.30, 0.1, 2, Link::Answer),
            st(Role::Sparkle, [2, 0, 1], 16, 9, 0.75, 0.2, 0.92, 0.38, 0.4, -1, Link::None),
            st(Role::Sparkle, [0, 1, 2], 22, 8, 0.5, 0.65, 0.82, 0.14, -0.1, -1, Link::None),
            NONE,
        ],
    },
    SkyDef {
        name: "Harbour",
        n: 7,
        stars: [
            st(Role::Anchor, [0, 0, 2], -26, 7, 4.0, 0.0, 0.46, 0.74, -0.25, -1, Link::None),
            st(Role::Anchor, [2, 2, 0], -17, 7, 6.0, 0.5, 0.60, 0.66, 0.25, -1, Link::None),
            st(Role::Chord, [1, 2, 0], -5, 9, 3.0, 0.1, 0.80, 0.56, 0.3, -1, Link::None),
            st(Role::Chord, [2, 0, 1], 1, 9, 2.0, 0.35, 0.56, 0.44, -0.3, -1, Link::None),
            st(Role::Chord, [0, 1, 2], 8, 9, 2.0, 0.35, 0.70, 0.30, 0.0, 3, Link::Together),
            st(Role::Sparkle, [2, 0, 1], 17, 9, 0.75, 0.2, 0.92, 0.40, 0.4, -1, Link::None),
            st(Role::Sparkle, [0, 1, 2], 23, 7, 0.5, 0.6, 0.84, 0.14, -0.15, 5, Link::Answer),
        ],
    },
];

/// The sky's own name (also what the SKY row shows).
pub fn sky_name(i: usize) -> &'static str {
    SKYS[i.min(SKYS.len() - 1)].name
}

/// The settings the engine plays from.
#[derive(Clone, Copy, Debug)]
pub struct Dials {
    pub sky: u8,
    /// The tonic's pitch class, 0 = C.
    pub key: u8,
    /// Whole octaves the V/Oct jack moves the sky up or down (the rest of the jack's semitones move the key).
    pub octave: i8,
    pub scale: u8,
    pub mood: f32,
    pub pulse: f32,
    pub density: f32,
    pub motion: f32,
    pub tone: f32,
    pub spice: u8,
    /// Follow the device clock (tempo, and its beat position while it runs) instead of the PULSE tempo.
    pub clock_sync: bool,
    pub ext_bpm: f32,
    pub ext_beat: f64,
    pub ext_running: bool,
    pub level: f32,
}

impl Default for Dials {
    fn default() -> Self {
        Self { sky: 1, key: 0, octave: 0, scale: 2, mood: 0.4, pulse: 0.45, density: 0.7, motion: 0.35, tone: 0.5, spice: 1, clock_sync: false, ext_bpm: 120.0, ext_beat: 0.0, ext_running: false, level: 1.0 }
    }
}

pub fn bpm_of(pulse: f32) -> f32 {
    52.0 + 88.0 * clamp(pulse, 0.0, 1.0)
}

/// How far the stars' beat lengths are pulled apart: the exponent applied to each star's period.
pub fn spread_of(pulse: f32) -> f32 {
    0.55 + 0.45 * clamp(pulse, 0.0, 1.0)
}

pub fn period_eff(period: f32, spread: f32) -> f32 {
    libm::powf(period, spread)
}

/// How many stars play: one at the lowest DENSITY, all of them at the highest.
pub fn active_count(n: usize, density: f32) -> usize {
    (1 + (clamp(density, 0.0, 1.0) * (n as f32 - 1.0) + 0.5) as usize).min(n)
}

/// Beats a chord lasts; infinite when MOTION is off (the sky stays on its first chord).
pub fn chord_len_beats(motion: f32) -> f64 {
    if motion < 0.02 {
        f64::INFINITY
    } else {
        let m = clamp(motion, 0.0, 1.0);
        3.0 + 21.0 * ((1.0 - m) * (1.0 - m)) as f64
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Event {
    pub star: u8,
    pub note: u8,
    pub vel: u8,
    /// Samples the note is held.
    pub gate: u32,
    /// Frame in the block it started on.
    pub at: u32,
}

/// What the screen draws, written by `render`.
#[derive(Clone, Copy, Debug)]
pub struct View {
    pub pulse: [f32; MAX_STARS],
    pub note: [u8; MAX_STARS],
    pub fired: [u32; MAX_STARS],
    pub n: usize,
    pub n_active: usize,
    pub chord_deg: i32,
    pub prog_pos: usize,
    pub prog: [i32; 4],
    pub beat_phase: f32,
    pub on: bool,
}

#[derive(Clone, Copy, Default)]
struct Voice {
    active: bool,
    rising: bool,
    released: bool,
    ph: f32,
    ph2: f32,
    inc: f32,
    ratio2: f32,
    env: f32,
    att: f32,
    dec: f32,
    amp: f32,
    a2: f32,
    a3: f32,
    ai: f32,
    left: i32,
    gl: f32,
    gr: f32,
}

/// Per-block settings worked out once.
#[derive(Clone, Copy)]
struct Ctx {
    n: usize,
    n_act: usize,
    tonic: i32,
    scale: usize,
    spread: f32,
    gate_p: f32,
    tension: f32,
    spice: u8,
    tone: f32,
    bright: f32,
    bpm: f32,
    sky: usize,
}

fn h01(a: u32, b: u32, seed: u32) -> f32 {
    let mut x = a.wrapping_mul(0x9E37_79B1) ^ b.wrapping_mul(0x85EB_CA6B) ^ seed.wrapping_mul(0xC2B2_AE35);
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    x = x.wrapping_mul(0x297A_2D39);
    x ^= x >> 15;
    (x >> 8) as f32 / 16_777_216.0
}

pub struct Sky {
    sr: f32,
    pub d: Dials,
    /// False when the notes go to another instrument: the sky still moves and sends, it makes no sound of its own.
    pub play_internal: bool,
    on: bool,
    beat: f64,
    last_idx: [i64; MAX_STARS],
    pending: [i32; MAX_STARS],
    forced: [bool; MAX_STARS],
    cyc: [u32; MAX_STARS],
    count: [u32; MAX_STARS],
    last_note: [i32; MAX_STARS],
    prog_pos: usize,
    chord_deg: i32,
    chord_acc: f64,
    voices: [[Voice; NV]; MAX_STARS],
    next_v: [usize; MAX_STARS],
    room: Room,
    pub events: [Event; MAX_EVENTS],
    pub n_events: usize,
    pub view: View,
    seed: u32,
    cur_frame: u32,
}

impl Sky {
    pub fn new(sr: f32, seed: u32) -> Self {
        let mut room = Room::new(sr);
        room.set_tail(2.4);
        Self {
            sr,
            d: Dials::default(),
            play_internal: true,
            on: false,
            beat: 0.0,
            last_idx: [i64::MIN; MAX_STARS],
            pending: [0; MAX_STARS],
            forced: [false; MAX_STARS],
            cyc: [0; MAX_STARS],
            count: [0; MAX_STARS],
            last_note: [0; MAX_STARS],
            prog_pos: 0,
            chord_deg: 0,
            chord_acc: 0.0,
            voices: [[Voice::default(); NV]; MAX_STARS],
            next_v: [0; MAX_STARS],
            room,
            events: [Event::default(); MAX_EVENTS],
            n_events: 0,
            view: View { pulse: [0.0; MAX_STARS], note: [0; MAX_STARS], fired: [0; MAX_STARS], n: 4, n_active: 1, chord_deg: 0, prog_pos: 0, prog: [0; 4], beat_phase: 0.0, on: false },
            seed,
            cur_frame: 0,
        }
    }

    pub fn set_rate(&mut self, sr: f32) {
        self.sr = sr;
        self.room.set_rate(sr);
        self.room.set_tail(2.4);
    }

    pub fn is_on(&self) -> bool {
        self.on
    }

    /// Nothing sounding and nothing playing: a block can be skipped.
    pub fn is_idle(&self) -> bool {
        !self.on && self.voices.iter().all(|g| g.iter().all(|v| !v.active))
    }

    pub fn chord_deg(&self) -> i32 {
        self.chord_deg
    }

    fn ctx(&self) -> Ctx {
        let d = &self.d;
        let sky = (d.sky as usize).min(SKYS.len() - 1);
        let n = SKYS[sky].n;
        let mood = clamp(d.mood, 0.0, 1.0);
        let bpm = if d.clock_sync { clamp(d.ext_bpm, 30.0, 300.0) } else { bpm_of(d.pulse) };
        Ctx {
            n,
            n_act: active_count(n, d.density),
            tonic: (d.key % 12) as i32,
            scale: (d.scale as usize).min(SCALES.len() - 1),
            spread: spread_of(d.pulse),
            gate_p: 0.5 + 0.5 * clamp(d.density, 0.0, 1.0),
            tension: if d.spice == 0 { 0.0 } else { 0.9 * mood },
            spice: d.spice,
            tone: clamp(d.tone, 0.0, 1.0),
            bright: clamp(0.6 * d.tone + 0.4 * mood, 0.0, 1.0),
            bpm,
            sky,
        }
    }

    /// Raise the sky: every playing star strums in, one after the other, then each goes on at its own rate.
    pub fn start(&mut self) {
        if self.on {
            return;
        }
        let c = self.ctx();
        self.on = true;
        self.prog_pos = 0;
        self.chord_acc = 0.0;
        self.chord_deg = prog_degrees(c.scale, self.d.mood)[0];
        for i in 0..MAX_STARS {
            self.pending[i] = (i as f32 * 0.06 * self.sr) as i32 + 1;
            self.forced[i] = false;
            self.last_idx[i] = i64::MIN;
        }
    }

    /// Stop making new notes; what rings dies away in a fraction of a second.
    pub fn stop(&mut self) {
        self.on = false;
        self.pending = [0; MAX_STARS];
    }

    /// Jump the harmony to the chord on scale degree `deg` now; the progression carries on from where it was.
    pub fn jump_root(&mut self, deg: i32) {
        let n = SCALES[(self.d.scale as usize).min(SCALES.len() - 1)].n as i32;
        self.chord_deg = deg.rem_euclid(n);
        self.chord_acc = 0.0;
        let sky = &SKYS[(self.d.sky as usize).min(SKYS.len() - 1)];
        for i in 0..sky.n {
            if sky.stars[i].role == Role::Anchor {
                self.pending[i] = (0.02 * self.sr) as i32 + 1;
                self.forced[i] = true;
            }
        }
    }

    /// Pluck star `i` now, whatever its pulse and DENSITY say.
    pub fn pluck(&mut self, i: usize) {
        if i < MAX_STARS {
            self.pending[i] = 1;
            self.forced[i] = true;
        }
    }

    /// The scale degree nearest to MIDI note `note` in the current key and scale (a played note names the chord).
    pub fn degree_of(&self, note: u8) -> i32 {
        let scale = (self.d.scale as usize).min(SCALES.len() - 1);
        let pc = (note as i32 - (self.d.key % 12) as i32).rem_euclid(12);
        let mut best = (0, 99);
        for d in 0..SCALES[scale].n as i32 {
            let s = scale_semis(scale, d);
            let dist = (s - pc).abs().min(12 - (s - pc).abs());
            if dist < best.1 {
                best = (d, dist);
            }
        }
        best.0
    }

    fn push_event(&mut self, star: usize, note: i32, vel: f32, gate: u32) {
        if self.n_events < MAX_EVENTS {
            self.events[self.n_events] = Event { star: star as u8, note: note.clamp(0, 127) as u8, vel: (vel * 127.0).clamp(1.0, 127.0) as u8, gate, at: self.cur_frame };
            self.n_events += 1;
        }
    }

    /// One pulse of star `i`. Returns whether it sounded.
    fn fire(&mut self, i: usize, manual: bool, c: &Ctx) -> bool {
        let sky = &SKYS[c.sky];
        let def = &sky.stars[i];
        let k = self.count[i];
        self.count[i] = k.wrapping_add(1);
        let pass = manual || def.role == Role::Anchor || h01(i as u32 + 1, k, self.seed) < c.gate_p;
        if !pass {
            return false;
        }
        let cyc = self.cyc[i];
        self.cyc[i] = cyc.wrapping_add(1);
        let mut m = def.members[(cyc % 3) as usize];
        if def.role != Role::Anchor {
            let u = h01(i as u32 + 101, k, self.seed);
            match c.spice {
                1 if u < c.tension && m != 0 => m = 3,
                2 if u < c.tension && m != 0 => m = 4,
                3 if m == 1 && u < 0.45 + 0.5 * c.tension => m = 5,
                _ => {}
            }
        }
        // The chord tone, then the nearest octave of it to the last note, inside the register.
        let f = 0.35 + 0.65 * clamp(self.d.mood, 0.0, 1.0);
        let centre = MID + def.centre as f32 * f;
        let half = (def.half as f32 * f).max(6.0);
        let (lo, hi) = ((centre - half).round() as i32, (centre + half).round() as i32);
        let base = c.tonic + scale_semis(c.scale, self.chord_deg + member_offset(m));
        let target = if self.last_note[i] > 0 { self.last_note[i] } else { centre.round() as i32 };
        let mut note = base - 12 * (((base - target) as f32 / 12.0).round() as i32);
        while note > hi {
            note -= 12;
        }
        while note < lo {
            note += 12;
        }
        let note = note.clamp(0, 127);
        self.last_note[i] = note;
        let note = (note + 12 * self.d.octave as i32).clamp(0, 127);
        let vel = 0.55 + 0.45 * h01(i as u32 + 201, k, self.seed);
        let beat_samples = self.sr * 60.0 / c.bpm;
        let gate = ((period_eff(def.period, c.spread) * 0.8 * beat_samples) as u32).max(1);
        // Notes sent out are shorter than the voices ring, so a gate on the CV outputs has gaps between the stars.
        let out_gate = ((gate as f32 * match def.role {
            Role::Anchor => 1.0,
            Role::Chord => 0.55,
            Role::Sparkle => 0.45,
        }) as u32)
            .max(1);
        self.push_event(i, note, vel, out_gate);
        self.view.pulse[i] = 1.0;
        self.view.note[i] = note as u8;
        self.view.fired[i] = self.view.fired[i].wrapping_add(1);
        if self.play_internal {
            self.voice_on(i, note, vel, gate, c);
        }
        // The stars that follow this one.
        for j in i + 1..c.n {
            let fj = &sky.stars[j];
            if fj.from as i32 == i as i32 && j < c.n_act {
                match fj.link {
                    Link::Together => {
                        self.fire(j, false, c);
                    }
                    Link::Answer => {
                        let half_period = 0.5 * period_eff(def.period, c.spread) * beat_samples;
                        self.pending[j] = half_period as i32 + 1;
                        self.forced[j] = false;
                    }
                    Link::None => {}
                }
            }
        }
        true
    }

    fn voice_on(&mut self, i: usize, note: i32, vel: f32, gate: u32, c: &Ctx) {
        let sky = &SKYS[c.sky];
        let def = &sky.stars[i];
        let (att_s, t60, gain, a2, a3, ai, ratio2) = match def.role {
            Role::Anchor => (0.12, 3.4 - 1.4 * c.tone, 0.50, 0.20 + 0.25 * c.bright, 0.05 * c.bright, 0.0, 1.0),
            Role::Chord => (0.014 - 0.008 * c.tone, 1.9 - 0.9 * c.tone, 0.40, 0.10 + 0.40 * c.bright, 0.05 + 0.25 * c.bright, 0.02 * c.tone, 4.07),
            Role::Sparkle => (0.003, 1.2 - 0.6 * c.tone, 0.26, 0.05 + 0.25 * c.bright, 0.0, 0.10 + 0.35 * c.tone, 2.76),
        };
        let k = self.next_v[i];
        self.next_v[i] = (k + 1) % NV;
        let pan = def.pan;
        self.voices[i][k] = Voice {
            active: true,
            rising: true,
            released: false,
            ph: 0.0,
            ph2: 0.0,
            inc: mtof(note as f32) / self.sr,
            ratio2,
            env: 0.0,
            att: 1.0 / (att_s * self.sr),
            dec: libm::expf(-6.907_755 / (t60 * self.sr)),
            amp: gain * vel,
            a2,
            a3,
            ai,
            left: gate as i32,
            gl: 0.5 - 0.4 * pan,
            gr: 0.5 + 0.4 * pan,
        };
    }

    fn advance_chord(&mut self, prog: &[i32; 4]) {
        self.prog_pos = (self.prog_pos + 1) % 4;
        self.chord_deg = prog[self.prog_pos];
    }

    /// Interleaved, `out.len()` a multiple of `channels`.
    pub fn render(&mut self, out: &mut [f32], channels: usize) {
        let ch = channels.max(1);
        let frames = out.len() / ch;
        self.n_events = 0;
        let c = self.ctx();
        let sky = &SKYS[c.sky];
        let bps = c.bpm as f64 / 60.0 / self.sr as f64;
        if self.d.clock_sync && self.d.ext_running && self.on {
            self.beat = self.d.ext_beat;
        }
        let mut inv = [0.0f64; MAX_STARS];
        for (i, v) in inv.iter_mut().enumerate().take(c.n) {
            *v = 1.0 / period_eff(sky.stars[i].period, c.spread) as f64;
        }
        let prog = prog_degrees(c.scale, self.d.mood);
        let chord_len = chord_len_beats(self.d.motion);
        let level = clamp(self.d.level, 0.0, 1.5);
        let rate_kill = if self.on { 1.0 } else { 0.9997 };
        if !self.play_internal {
            for g in self.voices.iter_mut() {
                for v in g.iter_mut() {
                    v.active = false;
                }
            }
        }
        for f in 0..frames {
            self.cur_frame = f as u32;
            if self.on {
                self.beat += bps;
                if chord_len.is_finite() {
                    self.chord_acc += bps;
                    if self.chord_acc >= chord_len {
                        self.chord_acc -= chord_len;
                        self.advance_chord(&prog);
                        for i in 0..c.n_act {
                            if sky.stars[i].role == Role::Anchor {
                                self.fire(i, true, &c);
                            }
                        }
                    }
                }
                for i in 0..c.n {
                    if sky.stars[i].from >= 0 {
                        continue;
                    }
                    let pos = self.beat * inv[i] + sky.stars[i].phase as f64;
                    let idx = pos.floor() as i64;
                    if idx != self.last_idx[i] {
                        let step = self.last_idx[i] != i64::MIN && idx == self.last_idx[i] + 1;
                        self.last_idx[i] = idx;
                        if step && i < c.n_act && self.pending[i] == 0 {
                            self.fire(i, false, &c);
                        }
                    }
                }
                for j in 0..c.n {
                    if self.pending[j] > 0 {
                        self.pending[j] -= 1;
                        if self.pending[j] == 0 {
                            let manual = self.forced[j];
                            self.forced[j] = false;
                            if manual || j < c.n_act {
                                self.fire(j, manual, &c);
                            }
                        }
                    }
                }
            }
            if !self.play_internal {
                // Another app plays the notes: the sky moves and sends, this output stays silent.
                let o = f * ch;
                out[o..o + ch].fill(0.0);
                continue;
            }
            // The voices.
            let (mut l, mut r) = (0.0f32, 0.0f32);
            for g in self.voices.iter_mut() {
                for v in g.iter_mut() {
                    if !v.active {
                        continue;
                    }
                    if v.rising {
                        v.env += v.att;
                        if v.env >= 1.0 {
                            v.env = 1.0;
                            v.rising = false;
                        }
                    } else {
                        v.env *= v.dec * rate_kill;
                        if v.env < 1.0e-4 {
                            v.active = false;
                            continue;
                        }
                    }
                    if !v.released {
                        v.left -= 1;
                        if v.left <= 0 {
                            v.released = true;
                            v.dec = v.dec * v.dec * v.dec;
                        }
                    }
                    let s = sin01(v.ph) + v.a2 * sin01(v.ph * 2.0) + v.a3 * sin01(v.ph * 3.0) + v.ai * sin01(v.ph2);
                    v.ph += v.inc;
                    if v.ph >= 1.0 {
                        v.ph -= 1.0;
                    }
                    v.ph2 += v.inc * v.ratio2;
                    if v.ph2 >= 1.0 {
                        v.ph2 -= v.ph2.floor();
                    }
                    let o = s * v.env * v.amp;
                    l += o * v.gl * 2.0;
                    r += o * v.gr * 2.0;
                }
            }
            let (rl, rr) = self.room.step(l * 0.5, r * 0.5);
            let (ol, or) = (sat((l + 0.30 * rl) * 0.55 * level), sat((r + 0.30 * rr) * 0.55 * level));
            let o = f * ch;
            if ch == 1 {
                out[o] = 0.5 * (ol + or);
            } else {
                out[o] = ol;
                out[o + 1] = or;
                for k in 2..ch {
                    out[o + k] = 0.0;
                }
            }
        }
        // What the screen shows.
        let decay = libm::expf(-(frames as f32) / (self.sr * 0.35));
        for p in self.view.pulse.iter_mut() {
            *p *= decay;
        }
        self.view.n = c.n;
        self.view.n_active = c.n_act;
        self.view.chord_deg = self.chord_deg;
        self.view.prog_pos = self.prog_pos;
        self.view.prog = prog;
        self.view.beat_phase = (self.beat - self.beat.floor()) as f32;
        self.view.on = self.on;
    }
}
