//! Keyboard: the whole keyboard in one app. The 16 pads play a scale (or the
//! chromatic keys), and everything a keyboard player reaches for sits on top:
//! chords, strum, a tempo-synced arpeggiator, hold, and a small synth of its
//! own. Better, it plays *any other app*: the "Plays" row sends every note,
//! chord and arpeggio over the note bus to whichever instrument you pick
//! (Plaits, Rings, Atlas, a MIDI Out port...), and the picked instrument's
//! own settings are listed right under it.
//!
//! The app is also an instrument itself (`notes_in`): a sequencer, Marbles
//! or a MIDI keyboard can feed it and come out the other side as chords or
//! arpeggios. It never feeds itself.
//!
//! Pads (bottom row first) play scale degrees 1-16 of the chosen key and
//! scale, or, on the Chromatic layout, semitones in rows a fourth apart.
//!   Chords    stacked in thirds of the scale (so a pad on the second degree
//!             of a major scale gives a minor chord, as it should), with
//!             inversions, open/wide voicings, an added bass note and strum.
//!   Arp       Up, Down, Up-Down, Down-Up, Converge, Diverge, Random, As
//!             played, or the whole Chord at once; 1-4 octaves; rate from
//!             1/4 to 1/32 including triplets; gate, swing, probability and
//!             an accent shape. It follows the device clock when that is
//!             running (steps land on the beat grid) and free-runs at the
//!             device tempo when it is not.
//!   Hold      keeps the notes after you let go; the next touch replaces them.
//!
//! The engine (`Engine`) is plain code with no threads or atomics, driven in
//! 16-frame slices from the audio thread so arpeggio steps are
//! sample-accurate; the tests below run it against a recording sink.
use crate::app::{App, Input, Setting};
use crate::audio::AudioProcessor;
use crate::clock::{Clock, Snap};
use crate::display::{FrameBuffer, HEIGHT, WIDTH};
use crate::led_output::PadColor;
use crate::app::music_scales;
use crate::note_bus::{NoteBus, NoteOut, NoteRoute};
use crate::paramlist::ParamList;
use crate::spleen_fonts::{SPLEEN_16X32, SPLEEN_6X12, SPLEEN_8X16};
use embedded_graphics::mono_font::MonoTextStyle;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{PrimitiveStyle, Rectangle};
use embedded_graphics::text::Text;
use std::f32::consts::TAU;
use std::sync::atomic::{AtomicI32, AtomicU64, AtomicU8, Ordering};
use std::sync::Arc;

// ---------------------------------------------------------------- parameters

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(usize)]
pub enum P {
    Layout, Key, Scale, Octave, Transpose, Velocity, Hold,
    Chord, Inversion, Voicing, Bass, Strum, StrumDir,
    Arp, Pattern, Rate, Octaves, Gate, Swing, Prob, Accent,
    Wave, Cutoff, Reso, Attack, Release, Level,
}
const NP: usize = 27;

#[derive(Clone, Copy)]
enum Fmt {
    Names(&'static [&'static str]),
    Scale,
    Plain,
    Signed,
    Percent,
    Ms10,
    Octaves,
}

struct Def {
    name: &'static str,
    min: i32,
    max: i32,
    default: i32,
    step: i32,
    fmt: Fmt,
}

const OFF_ON: &[&str] = &["Off", "On"];
const LAYOUTS: &[&str] = &["Scale", "Chromatic"];
const VELOCITIES: &[&str] = &["Pressure", "Soft", "Medium", "Hard"];
const CHORDS: &[&str] = &["Off", "Triad", "7th", "9th", "Sus2", "Sus4", "Add9", "Power", "Octaves", "Fourths"];
const VOICINGS: &[&str] = &["Close", "Open", "Wide"];
const STRUM_DIRS: &[&str] = &["Up", "Down", "Alternate"];
const PATTERNS: &[&str] = &["Up", "Down", "Up-Down", "Down-Up", "Converge", "Diverge", "Random", "As played", "Chord"];
const RATES: &[&str] = &["1/4", "1/8", "1/8T", "1/16", "1/16T", "1/32"];
const ACCENTS: &[&str] = &["Flat", "Downbeat", "Backbeat", "Ramp"];
const WAVES: &[&str] = &["Saw", "Square", "Triangle", "Sine"];

/// Beats per arp step for each of `RATES`.
const RATE_BEATS: [f64; 6] = [1.0, 0.5, 1.0 / 3.0, 0.25, 1.0 / 6.0, 0.125];

macro_rules! def {
    ($n:expr, $min:expr, $max:expr, $d:expr, $s:expr, $f:expr) => {
        Def { name: $n, min: $min, max: $max, default: $d, step: $s, fmt: $f }
    };
}

const DEFS: [Def; NP] = [
    def!("Layout", 0, 1, 0, 1, Fmt::Names(LAYOUTS)),
    def!("Key", 0, 11, 0, 1, Fmt::Names(&music_scales::ROOT_NAMES)),
    def!("Scale", 0, 15, 1, 1, Fmt::Scale),
    def!("Octave", -3, 3, 0, 1, Fmt::Signed),
    def!("Transpose", -12, 12, 0, 1, Fmt::Signed),
    def!("Velocity", 0, 3, 0, 1, Fmt::Names(VELOCITIES)),
    def!("Hold", 0, 1, 0, 1, Fmt::Names(OFF_ON)),
    def!("Chord", 0, 9, 0, 1, Fmt::Names(CHORDS)),
    def!("Inversion", 0, 3, 0, 1, Fmt::Plain),
    def!("Voicing", 0, 2, 0, 1, Fmt::Names(VOICINGS)),
    def!("Bass note", 0, 1, 0, 1, Fmt::Names(OFF_ON)),
    def!("Strum", 0, 20, 0, 1, Fmt::Ms10),
    def!("Strum dir", 0, 2, 0, 1, Fmt::Names(STRUM_DIRS)),
    def!("Arp", 0, 1, 0, 1, Fmt::Names(OFF_ON)),
    def!("Pattern", 0, 8, 0, 1, Fmt::Names(PATTERNS)),
    def!("Rate", 0, 5, 3, 1, Fmt::Names(RATES)),
    def!("Octaves", 1, 4, 1, 1, Fmt::Octaves),
    def!("Gate", 10, 100, 60, 5, Fmt::Percent),
    def!("Swing", 0, 50, 0, 5, Fmt::Percent),
    def!("Probability", 10, 100, 100, 10, Fmt::Percent),
    def!("Accent", 0, 3, 0, 1, Fmt::Names(ACCENTS)),
    def!("Wave", 0, 3, 0, 1, Fmt::Names(WAVES)),
    def!("Cutoff", 0, 100, 70, 2, Fmt::Plain),
    def!("Resonance", 0, 100, 20, 2, Fmt::Plain),
    def!("Attack", 0, 100, 2, 2, Fmt::Plain),
    def!("Release", 0, 100, 35, 2, Fmt::Plain),
    def!("Level", 0, 100, 70, 2, Fmt::Plain),
];

impl P {
    fn def(self) -> &'static Def {
        &DEFS[self as usize]
    }
    fn format(self, v: i32) -> String {
        match self.def().fmt {
            Fmt::Names(n) => n[(v.max(0) as usize).min(n.len() - 1)].to_string(),
            Fmt::Scale => music_scales::SCALE_TYPES[(v.max(0) as usize) % music_scales::SCALE_TYPES.len()].0.to_string(),
            Fmt::Plain => v.to_string(),
            Fmt::Signed => format!("{v:+}"),
            Fmt::Percent => format!("{v}%"),
            Fmt::Ms10 => if v == 0 { "Off".into() } else { format!("{} ms", v * 10) },
            Fmt::Octaves => if v == 1 { "1 octave".into() } else { format!("{v} octaves") },
        }
    }
}

/// The values the engine reads, as a plain snapshot.
#[derive(Clone)]
pub struct Params {
    v: [i32; NP],
}

impl Default for Params {
    fn default() -> Self {
        Params { v: std::array::from_fn(|i| DEFS[i].default) }
    }
}

impl Params {
    pub fn get(&self, p: P) -> i32 {
        self.v[p as usize]
    }
    #[cfg(test)]
    fn set(&mut self, p: P, v: i32) {
        self.v[p as usize] = v;
    }
}

// ------------------------------------------------------------------- music

/// Scale degree (any integer, octaves wrap) to semitones above the root.
fn deg_to_semi(iv: &[i32], degree: i32) -> i32 {
    let n = iv.len() as i32;
    iv[degree.rem_euclid(n) as usize] + 12 * degree.div_euclid(n)
}

/// A semitone offset to (the scale degree at or below it, semitones above that degree).
fn semi_to_deg(iv: &[i32], semi: i32) -> (i32, i32) {
    let pc = semi.rem_euclid(12);
    let mut idx = 0usize;
    for (i, v) in iv.iter().enumerate() {
        if *v <= pc {
            idx = i;
        }
    }
    (semi.div_euclid(12) * iv.len() as i32 + idx as i32, pc - iv[idx])
}

/// A small fixed-capacity set of notes: no allocation on the audio thread.
#[derive(Clone, Copy)]
pub struct Pool {
    n: [u8; 128],
    len: usize,
}

impl Pool {
    pub fn new() -> Self {
        Pool { n: [0; 128], len: 0 }
    }
    fn push(&mut self, note: i32) {
        if (0..=127).contains(&note) && self.len < 128 {
            self.n[self.len] = note as u8;
            self.len += 1;
        }
    }
    fn remove(&mut self, note: u8) {
        if let Some(i) = self.as_slice().iter().position(|n| *n == note) {
            for k in i + 1..self.len {
                self.n[k - 1] = self.n[k];
            }
            self.len -= 1;
        }
    }
    fn contains(&self, note: u8) -> bool {
        self.as_slice().contains(&note)
    }
    pub fn as_slice(&self) -> &[u8] {
        &self.n[..self.len]
    }
    fn sort(&mut self) {
        for i in 1..self.len {
            let mut j = i;
            while j > 0 && self.n[j - 1] > self.n[j] {
                self.n.swap(j - 1, j);
                j -= 1;
            }
        }
    }
    fn dedup_sorted(&mut self) {
        let mut w = 0;
        for r in 0..self.len {
            if w == 0 || self.n[w - 1] != self.n[r] {
                self.n[w] = self.n[r];
                w += 1;
            }
        }
        self.len = w;
    }
}

enum Shape {
    Degrees(&'static [i32]),
    Semis(&'static [i32]),
}

fn shape(chord: i32) -> Shape {
    match chord {
        1 => Shape::Degrees(&[0, 2, 4]),
        2 => Shape::Degrees(&[0, 2, 4, 6]),
        3 => Shape::Degrees(&[0, 2, 4, 6, 8]),
        4 => Shape::Degrees(&[0, 1, 4]),
        5 => Shape::Degrees(&[0, 3, 4]),
        6 => Shape::Degrees(&[0, 2, 4, 8]),
        7 => Shape::Semis(&[0, 7, 12]),
        8 => Shape::Semis(&[0, 12]),
        9 => Shape::Degrees(&[0, 3, 6]),
        _ => Shape::Semis(&[0]),
    }
}

/// The MIDI note a pad plays, before any chord is built on it.
pub fn pad_root(p: &Params, pad: usize) -> i32 {
    let rank = crate::pad_order::rank(pad) as i32;
    let (row, col) = (rank / 4, rank % 4); // row 0 = bottom row
    let s = if p.get(P::Layout) == 0 {
        let iv = music_scales::intervals(p.get(P::Scale) as usize);
        deg_to_semi(iv, row * 4 + col)
    } else {
        row * 5 + col
    };
    (48 + 12 * p.get(P::Octave) + p.get(P::Key) + p.get(P::Transpose) + s).clamp(0, 127)
}

/// The notes of the chord built on `root` (a MIDI note), lowest first. With
/// the chord off it is just `root`.
pub fn chord_notes(p: &Params, root: i32) -> Pool {
    let iv = music_scales::intervals(p.get(P::Scale) as usize);
    let (d, _off) = semi_to_deg(iv, root - p.get(P::Key));
    let mut tones = [0i32; 8];
    let mut n = 0;
    match shape(p.get(P::Chord)) {
        Shape::Degrees(ds) => {
            for k in ds {
                tones[n] = root + deg_to_semi(iv, d + k) - deg_to_semi(iv, d);
                n += 1;
            }
        }
        Shape::Semis(ss) => {
            for s in ss {
                tones[n] = root + s;
                n += 1;
            }
        }
    }
    let inv = if n > 1 { p.get(P::Inversion) as usize } else { 0 };
    for _ in 0..inv {
        let first = tones[0] + 12;
        for i in 1..n {
            tones[i - 1] = tones[i];
        }
        tones[n - 1] = first;
    }
    match p.get(P::Voicing) {
        1 if n >= 3 => tones[1] += 12,
        2 if n >= 3 => {
            tones[1] += 12;
            tones[2] += 12;
        }
        _ => {}
    }
    let mut pool = Pool::new();
    if p.get(P::Bass) == 1 && n > 1 {
        pool.push(root - 12);
    }
    for t in &tones[..n] {
        pool.push(*t);
    }
    pool.sort();
    pool.dedup_sorted();
    pool
}

/// Which of `len` notes the arp plays on step `step`.
pub fn pattern_index(pattern: i32, step: u64, len: usize, rng: &mut u32) -> usize {
    if len <= 1 {
        return 0;
    }
    let l = len as u64;
    let up_down = |s: u64| -> usize {
        let c = 2 * l - 2;
        let k = s % c;
        (if k < l { k } else { c - k }) as usize
    };
    let converge = |k: u64| -> usize {
        let k = k % l;
        (if k % 2 == 0 { k / 2 } else { l - 1 - k / 2 }) as usize
    };
    match pattern {
        1 => (l - 1 - step % l) as usize,
        2 => up_down(step),
        3 => len - 1 - up_down(step),
        4 => converge(step),
        5 => converge(l - 1 - step % l),
        6 => {
            *rng ^= *rng << 13;
            *rng ^= *rng >> 17;
            *rng ^= *rng << 5;
            (*rng as u64 % l) as usize
        }
        _ => (step % l) as usize, // Up, As played
    }
}

// ------------------------------------------------------------------ engine

/// Where the engine's notes go.
pub trait Sink {
    fn on(&mut self, note: u8, vel: u8);
    fn off(&mut self, note: u8);
}

/// What the engine reads each block.
pub struct EngineIn<'a> {
    pub p: &'a Params,
    /// Pad velocities, 0 = up.
    pub pads: &'a [u8; 16],
    /// Incoming MIDI keys by note number, 0 = up.
    pub midi: &'a [u8; 128],
    pub snap: Snap,
}

const SOURCES: usize = 16 + 128;
const MAX_PENDING: usize = 64;
/// The engine advances in slices this long.
pub const SLICE: usize = 16;

#[derive(Clone, Copy)]
struct Pending {
    note: u8,
    vel: u8,
    src: u16,
    delay: f32,
}

pub struct Engine {
    seq_counter: u32,
    seq: [u32; SOURCES],
    prev_phys: [bool; SOURCES],
    latched: [bool; SOURCES],
    held: [bool; SOURCES],
    vel: [u8; SOURCES],
    /// What each source's chord is sounding (non-arp), for exact releases.
    voiced: Vec<Pool>,
    pending: [Pending; MAX_PENDING],
    npending: usize,
    strum_alt: bool,
    // arp
    arp_was_on: bool,
    arp_active: bool,
    abeat: f64,
    arp_grid: i64,
    arp_step: u64,
    arp_off_at: f64,
    arp_sounding: Pool,
    epoch: u64,
    rng: u32,
}

impl Engine {
    pub fn new() -> Self {
        Engine {
            seq_counter: 0,
            seq: [0; SOURCES],
            prev_phys: [false; SOURCES],
            latched: [false; SOURCES],
            held: [false; SOURCES],
            vel: [0; SOURCES],
            voiced: vec![Pool::new(); SOURCES],
            pending: [Pending { note: 0, vel: 0, src: 0, delay: 0.0 }; MAX_PENDING],
            npending: 0,
            strum_alt: false,
            arp_was_on: false,
            arp_active: false,
            abeat: 0.0,
            arp_grid: 0,
            arp_step: 0,
            arp_off_at: f64::INFINITY,
            arp_sounding: Pool::new(),
            epoch: 0,
            rng: 0x2545_F491,
        }
    }

    fn root_of(&self, src: usize, p: &Params) -> i32 {
        if src < 16 {
            // The pad's chord is built on its own note.
            pad_root(p, src)
        } else {
            ((src - 16) as i32 + p.get(P::Transpose)).clamp(0, 127)
        }
    }

    fn release_arp(&mut self, sink: &mut dyn Sink) {
        let sounding = self.arp_sounding;
        for n in sounding.as_slice() {
            sink.off(*n);
        }
        self.arp_sounding = Pool::new();
        self.arp_off_at = f64::INFINITY;
    }

    fn release_source(&mut self, src: usize, sink: &mut dyn Sink) {
        // Strummed notes that have not started yet never sound, so they are
        // not released either.
        for r in 0..self.npending {
            if self.pending[r].src as usize == src {
                let note = self.pending[r].note;
                self.voiced[src].remove(note);
            }
        }
        let notes = self.voiced[src];
        for n in notes.as_slice() {
            sink.off(*n);
        }
        self.voiced[src] = Pool::new();
        let mut w = 0;
        for r in 0..self.npending {
            if self.pending[r].src as usize != src {
                self.pending[w] = self.pending[r];
                w += 1;
            }
        }
        self.npending = w;
    }

    fn trigger_source(&mut self, src: usize, p: &Params, sr: f32, sink: &mut dyn Sink) {
        let notes = chord_notes(p, self.root_of(src, p));
        let vel = self.vel[src].max(1);
        let strum = p.get(P::Strum);
        self.voiced[src] = notes;
        let n = notes.len;
        if strum == 0 || n < 2 {
            for k in 0..n {
                sink.on(notes.n[k], vel);
            }
            return;
        }
        let down = match p.get(P::StrumDir) {
            1 => true,
            2 => {
                self.strum_alt = !self.strum_alt;
                self.strum_alt
            }
            _ => false,
        };
        let gap = strum as f32 * 10.0 * 0.001 * sr;
        for k in 0..n {
            let order = if down { n - 1 - k } else { k };
            let delay = gap * k as f32;
            if delay <= 0.0 {
                sink.on(notes.n[order], vel);
            } else if self.npending < MAX_PENDING {
                self.pending[self.npending] = Pending { note: notes.n[order], vel, src: src as u16, delay };
                self.npending += 1;
            }
        }
    }

    /// Looks at what is held now: new presses and releases. Call once per block.
    pub fn sync(&mut self, inp: &EngineIn, sr: f32, sink: &mut dyn Sink) {
        let p = inp.p;
        let mut phys = [false; SOURCES];
        let mut pv = [0u8; SOURCES];
        for i in 0..16 {
            if inp.pads[i] > 0 {
                phys[i] = true;
                pv[i] = inp.pads[i];
            }
        }
        for n in 0..128 {
            if inp.midi[n] > 0 {
                phys[16 + n] = true;
                pv[16 + n] = inp.midi[n];
            }
        }
        let any_prev = self.prev_phys.iter().any(|b| *b);
        let mut any_rising = false;
        for i in 0..SOURCES {
            if phys[i] && !self.prev_phys[i] {
                any_rising = true;
                self.seq_counter += 1;
                self.seq[i] = self.seq_counter;
                self.vel[i] = pv[i];
            }
        }
        let hold = p.get(P::Hold) == 1;
        let mut effective = phys;
        if hold {
            // A new touch after everything was let go replaces what was held.
            if !any_prev && any_rising {
                self.latched = [false; SOURCES];
            }
            for i in 0..SOURCES {
                if phys[i] {
                    self.latched[i] = true;
                }
            }
            effective = self.latched;
        } else {
            self.latched = [false; SOURCES];
        }

        let arp = p.get(P::Arp) == 1;
        if arp != self.arp_was_on {
            if arp {
                // Chords stop; the arp takes over what is held.
                for i in 0..SOURCES {
                    if self.held[i] {
                        self.release_source(i, sink);
                    }
                }
                self.arp_active = false;
            } else {
                self.release_arp(sink);
                self.arp_active = false;
            }
            self.arp_was_on = arp;
        }
        if !arp {
            for i in 0..SOURCES {
                let (now, was) = (effective[i], self.held[i]);
                if now && !was {
                    self.trigger_source(i, p, sr, sink);
                } else if !now && was {
                    self.release_source(i, sink);
                }
            }
        }
        self.held = effective;
        self.prev_phys = phys;

        // Follow the device clock when it runs; otherwise free-run.
        if inp.snap.running {
            if inp.snap.epoch != self.epoch {
                self.epoch = inp.snap.epoch;
                self.arp_active = false;
            }
            self.abeat = inp.snap.beat;
        }
    }

    fn arp_pool(&self, p: &Params) -> Pool {
        let pattern = p.get(P::Pattern);
        let octaves = p.get(P::Octaves).clamp(1, 4);
        // Sources in play order.
        let mut order = [0usize; SOURCES];
        let mut count = 0;
        for i in 0..SOURCES {
            if self.held[i] {
                order[count] = i;
                count += 1;
            }
        }
        if pattern == 7 {
            order[..count].sort_by_key(|i| self.seq[*i]);
        }
        let mut base = Pool::new();
        for k in 0..count {
            let chord = chord_notes(p, self.root_of(order[k], p));
            for n in chord.as_slice() {
                if pattern == 7 {
                    if !base.contains(*n) {
                        base.push(*n as i32);
                    }
                } else {
                    base.push(*n as i32);
                }
            }
        }
        if pattern != 7 {
            base.sort();
            base.dedup_sorted();
        }
        let mut out = Pool::new();
        for o in 0..octaves {
            for n in base.as_slice() {
                out.push(*n as i32 + 12 * o);
            }
        }
        out
    }

    fn arp_start(&self, grid: i64, len: f64, swing: f64) -> f64 {
        grid as f64 * len + if grid.rem_euclid(2) == 1 { swing * len } else { 0.0 }
    }

    /// Advances `frames` frames: strum delays and the arpeggiator.
    pub fn advance(&mut self, inp: &EngineIn, frames: usize, sr: f32, sink: &mut dyn Sink) {
        let p = inp.p;
        // Strum notes coming due.
        let mut w = 0;
        for r in 0..self.npending {
            let mut e = self.pending[r];
            e.delay -= frames as f32;
            if e.delay <= 0.0 {
                sink.on(e.note, e.vel);
            } else {
                self.pending[w] = e;
                w += 1;
            }
        }
        self.npending = w;

        let dbeat = frames as f64 * inp.snap.bpm.max(1.0) as f64 / 60.0 / sr.max(1.0) as f64;
        if p.get(P::Arp) == 1 {
            let len = RATE_BEATS[(p.get(P::Rate) as usize).min(5)];
            let swing = p.get(P::Swing) as f64 / 100.0;
            if self.arp_sounding.len > 0 && self.abeat >= self.arp_off_at {
                self.release_arp(sink);
            }
            let any_held = self.held.iter().any(|h| *h);
            if !any_held {
                self.arp_active = false;
            } else {
                if !self.arp_active {
                    self.arp_active = true;
                    self.arp_step = 0;
                    if inp.snap.running {
                        self.arp_grid = (self.abeat / len).ceil() as i64;
                    } else {
                        self.abeat = 0.0;
                        self.arp_grid = 0;
                    }
                }
                // After a jump in the transport, find the grid again.
                if self.arp_start(self.arp_grid, len, swing) > self.abeat + 2.0 * len {
                    self.arp_grid = (self.abeat / len).ceil() as i64;
                }
                while self.abeat >= self.arp_start(self.arp_grid, len, swing) {
                    let start = self.arp_start(self.arp_grid, len, swing);
                    self.fire_step(p, start, len, sink);
                    self.arp_grid += 1;
                    self.arp_step += 1;
                    if self.arp_grid > 1 << 40 {
                        break;
                    }
                }
            }
        }
        self.abeat += dbeat;
    }

    fn fire_step(&mut self, p: &Params, start: f64, len: f64, sink: &mut dyn Sink) {
        self.release_arp(sink);
        // Probability: a skipped step is a rest.
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        if (self.rng % 100) as i32 >= p.get(P::Prob) {
            return;
        }
        let pool = self.arp_pool(p);
        if pool.len == 0 {
            return;
        }
        let base_vel = (0..SOURCES).filter(|i| self.held[*i]).map(|i| self.vel[i]).max().unwrap_or(100) as i32;
        let s = self.arp_step;
        let accent = match p.get(P::Accent) {
            1 => if s % 4 == 0 { 24 } else { -8 },
            2 => if s % 4 == 2 { 24 } else { -8 },
            3 => -((7 - (s % 8) as i32) * 4),
            _ => 0,
        };
        let vel = (base_vel + accent).clamp(1, 127) as u8;
        let mut out = Pool::new();
        if p.get(P::Pattern) == 8 {
            out = pool;
        } else {
            let i = pattern_index(p.get(P::Pattern), s, pool.len, &mut self.rng);
            out.push(pool.n[i] as i32);
        }
        for n in out.as_slice() {
            sink.on(*n, vel);
        }
        self.arp_sounding = out;
        self.arp_off_at = start + p.get(P::Gate) as f64 / 100.0 * len;
    }

    /// Releases everything this engine is holding.
    pub fn all_off(&mut self, sink: &mut dyn Sink) {
        for i in 0..SOURCES {
            self.release_source(i, sink);
        }
        self.release_arp(sink);
        self.latched = [false; SOURCES];
        self.held = [false; SOURCES];
        self.arp_active = false;
    }
}

impl Engine {
    /// Whether anything is held or sounding (keeps the processor awake).
    pub fn is_active(&self) -> bool {
        self.held.iter().any(|h| *h) || self.arp_sounding.len > 0 || self.npending > 0 || self.voiced.iter().any(|v| v.len > 0)
    }
}

// ------------------------------------------------------------ own sound

const VOICES: usize = 8;
const SUSTAIN: f32 = 0.8;

#[derive(Clone, Copy)]
struct Voice {
    note: i32,
    vel: f32,
    phase: f32,
    env: f32,
    /// 0 idle, 1 attack, 2 decay, 3 sustain, 4 release.
    stage: u8,
    ic1: f32,
    ic2: f32,
}

const IDLE: Voice = Voice { note: -1, vel: 0.0, phase: 0.0, env: 0.0, stage: 0, ic1: 0.0, ic2: 0.0 };

/// A small polyphonic subtractive voice: one band-limited oscillator
/// (PolyBLEP saw and square, naive triangle, sine), a TPT state-variable
/// low-pass, and an attack/decay/sustain/release envelope.
pub struct Voices {
    v: [Voice; VOICES],
}

fn poly_blep(t: f32, dt: f32) -> f32 {
    if t < dt {
        let x = t / dt;
        x + x - x * x - 1.0
    } else if t > 1.0 - dt {
        let x = (t - 1.0) / dt;
        x * x + x + x + 1.0
    } else {
        0.0
    }
}

impl Voices {
    pub fn new() -> Self {
        Voices { v: [IDLE; VOICES] }
    }

    pub fn on(&mut self, note: u8, vel: u8) {
        let slot = self
            .v
            .iter()
            .position(|v| v.stage == 0)
            .or_else(|| self.v.iter().position(|v| v.note == note as i32))
            .unwrap_or_else(|| (0..VOICES).min_by(|a, b| self.v[*a].env.partial_cmp(&self.v[*b].env).unwrap()).unwrap_or(0));
        self.v[slot] = Voice { note: note as i32, vel: vel as f32 / 127.0, phase: 0.0, env: if self.v[slot].stage == 0 { 0.0 } else { self.v[slot].env }, stage: 1, ic1: 0.0, ic2: 0.0 };
    }

    pub fn off(&mut self, note: u8) {
        for v in self.v.iter_mut() {
            if v.note == note as i32 && v.stage != 0 && v.stage != 4 {
                v.stage = 4;
            }
        }
    }

    pub fn all_off(&mut self) {
        for v in self.v.iter_mut() {
            if v.stage != 0 {
                v.stage = 4;
            }
        }
    }

    pub fn active(&self) -> bool {
        self.v.iter().any(|v| v.stage != 0)
    }

    /// Adds `out.len()` frames of mono sound.
    pub fn render(&mut self, out: &mut [f32], sr: f32, p: &Params) {
        let wave = p.get(P::Wave);
        let fc = (60.0 * (14_000.0f32 / 60.0).powf(p.get(P::Cutoff) as f32 / 100.0)).min(sr * 0.45);
        let g = (std::f32::consts::PI * fc / sr).tan();
        let k = 2.0 - 1.9 * (p.get(P::Reso) as f32 / 100.0);
        let a1 = 1.0 / (1.0 + g * (g + k));
        let a2 = g * a1;
        let a3 = g * a2;
        let attack = 0.001 * 2000f32.powf(p.get(P::Attack) as f32 / 100.0);
        let attack_inc = 1.0 / (attack * sr);
        let decay_dec = (1.0 - SUSTAIN) / (0.15 * sr);
        let release = 0.02 * 300f32.powf(p.get(P::Release) as f32 / 100.0);
        let release_coef = (-1.0 / (release * sr)).exp();
        let level = p.get(P::Level) as f32 / 100.0;
        let gain = level * level * 0.3;
        for v in self.v.iter_mut() {
            if v.stage == 0 {
                continue;
            }
            let freq = 440.0 * 2f32.powf((v.note as f32 - 69.0) / 12.0);
            let dt = (freq / sr).min(0.45);
            for s in out.iter_mut() {
                match v.stage {
                    1 => {
                        v.env += attack_inc;
                        if v.env >= 1.0 {
                            v.env = 1.0;
                            v.stage = 2;
                        }
                    }
                    2 => {
                        v.env -= decay_dec;
                        if v.env <= SUSTAIN {
                            v.env = SUSTAIN;
                            v.stage = 3;
                        }
                    }
                    4 => {
                        v.env *= release_coef;
                        if v.env < 1e-4 {
                            v.env = 0.0;
                            v.stage = 0;
                            v.note = -1;
                            break;
                        }
                    }
                    _ => {}
                }
                let t = v.phase;
                let x = match wave {
                    1 => (if t < 0.5 { 1.0 } else { -1.0 }) + poly_blep(t, dt) - poly_blep((t + 0.5).fract(), dt),
                    2 => 4.0 * (t - 0.5).abs() - 1.0,
                    3 => (t * TAU).sin(),
                    _ => 2.0 * t - 1.0 - poly_blep(t, dt),
                };
                v.phase += dt;
                if v.phase >= 1.0 {
                    v.phase -= 1.0;
                }
                // TPT state-variable filter, low-pass output.
                let v3 = x - v.ic2;
                let v1 = a1 * v.ic1 + a2 * v3;
                let v2 = v.ic2 + a2 * v.ic1 + a3 * v3;
                v.ic1 = 2.0 * v1 - v.ic1;
                v.ic2 = 2.0 * v2 - v.ic2;
                *s += v2 * v.env * (0.35 + 0.65 * v.vel) * gain;
            }
        }
    }
}

// ----------------------------------------------------------- shared state

pub struct Shared {
    vals: [AtomicI32; NP],
    pads: [AtomicU8; 16],
    midi: [AtomicU8; 128],
    /// Notes sounding, as a bitmask over MIDI notes (for the pad lights).
    sounding: [AtomicU64; 2],
    active: std::sync::atomic::AtomicBool,
}

impl Shared {
    fn new() -> Self {
        Shared {
            vals: std::array::from_fn(|i| AtomicI32::new(DEFS[i].default)),
            pads: std::array::from_fn(|_| AtomicU8::new(0)),
            midi: std::array::from_fn(|_| AtomicU8::new(0)),
            sounding: [AtomicU64::new(0), AtomicU64::new(0)],
            active: std::sync::atomic::AtomicBool::new(false),
        }
    }
    fn get(&self, p: P) -> i32 {
        self.vals[p as usize].load(Ordering::Relaxed)
    }
    fn set(&self, p: P, v: i32) {
        let d = p.def();
        self.vals[p as usize].store(v.clamp(d.min, d.max), Ordering::Relaxed);
    }
    fn params(&self) -> Params {
        Params { v: std::array::from_fn(|i| self.vals[i].load(Ordering::Relaxed)) }
    }
    fn is_sounding(&self, note: i32) -> bool {
        if !(0..128).contains(&note) {
            return false;
        }
        self.sounding[(note / 64) as usize].load(Ordering::Relaxed) >> (note % 64) & 1 == 1
    }
}

struct Out<'a> {
    notes: &'a mut NoteOut,
    voices: &'a mut Voices,
    internal: bool,
    sounding: &'a mut [u64; 2],
}

impl Sink for Out<'_> {
    fn on(&mut self, note: u8, vel: u8) {
        if self.internal {
            self.voices.on(note, vel);
        } else {
            self.notes.note_on(note, vel);
        }
        self.sounding[(note / 64) as usize] |= 1 << (note % 64);
    }
    fn off(&mut self, note: u8) {
        if self.internal {
            self.voices.off(note);
        } else {
            self.notes.note_off(note);
        }
        self.sounding[(note / 64) as usize] &= !(1 << (note % 64));
    }
}

struct Processor {
    shared: Arc<Shared>,
    clock: Arc<Clock>,
    notes: NoteOut,
    engine: Box<Engine>,
    voices: Voices,
    was_internal: bool,
}

impl AudioProcessor for Processor {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        let ch = channels.max(1);
        let frames = buffer.len() / ch;
        let p = self.shared.params();
        let mut pads = [0u8; 16];
        for (i, v) in pads.iter_mut().enumerate() {
            *v = self.shared.pads[i].load(Ordering::Relaxed);
        }
        let mut midi = [0u8; 128];
        for (i, v) in midi.iter_mut().enumerate() {
            *v = self.shared.midi[i].load(Ordering::Relaxed);
        }
        let inp = EngineIn { p: &p, pads: &pads, midi: &midi, snap: self.clock.snap() };
        let internal = self.notes.internal();
        let mut sounding = [self.shared.sounding[0].load(Ordering::Relaxed), self.shared.sounding[1].load(Ordering::Relaxed)];
        let Processor { engine, notes, voices, was_internal, shared, .. } = self;
        if internal != *was_internal {
            // The route moved: let go of whatever the old one was playing.
            voices.all_off();
            *was_internal = internal;
        }
        {
            let mut sink = Out { notes, voices, internal, sounding: &mut sounding };
            engine.sync(&inp, sample_rate, &mut sink);
        }
        let mut mono = [0.0f32; SLICE];
        let mut done = 0;
        while done < frames {
            let n = (frames - done).min(SLICE);
            {
                let mut sink = Out { notes, voices, internal, sounding: &mut sounding };
                engine.advance(&inp, n, sample_rate, &mut sink);
            }
            mono[..n].fill(0.0);
            if voices.active() {
                voices.render(&mut mono[..n], sample_rate, &p);
            }
            for i in 0..n {
                for c in 0..ch {
                    buffer[(done + i) * ch + c] = mono[i];
                }
            }
            done += n;
        }
        notes.advance(frames as u32);
        shared.sounding[0].store(sounding[0], Ordering::Relaxed);
        shared.sounding[1].store(sounding[1], Ordering::Relaxed);
        shared.active.store(engine.is_active() || voices.active(), Ordering::Relaxed);
    }
}

// --------------------------------------------------------------------- app

#[derive(Clone, Copy, PartialEq, Debug)]
enum Row {
    Plays,
    Inst(usize),
    Group(&'static str),
    Param(P),
}

const GROUPS: [(&str, &[P]); 4] = [
    ("KEYS", &[P::Layout, P::Key, P::Scale, P::Octave, P::Transpose, P::Velocity, P::Hold]),
    ("CHORDS", &[P::Chord, P::Inversion, P::Voicing, P::Bass, P::Strum, P::StrumDir]),
    ("ARP", &[P::Arp, P::Pattern, P::Rate, P::Octaves, P::Gate, P::Swing, P::Prob, P::Accent]),
    ("SOUND", &[P::Wave, P::Cutoff, P::Reso, P::Attack, P::Release, P::Level]),
];

pub struct KeyboardApp {
    song: crate::song_key::Link,
    shared: Arc<Shared>,
    route: NoteRoute,
    notes: Option<NoteOut>,
    clock: Arc<Clock>,
    list: ParamList,
    nav_speed: Arc<crate::util::AtomicF32>,
    /// R1 toggles between the keybed screen (play view) and the settings list (menu).
    menu: bool,
    /// The key under a finger on the screen's keybed (a MIDI note), if any.
    touch: Option<u8>,
}

fn pad_velocity(mode: i32, pressure: f32) -> u8 {
    match mode {
        1 => 50,
        2 => 90,
        3 => 120,
        _ => (28.0 + pressure.clamp(0.0, 1.0) * 99.0).round() as u8,
    }
}

impl KeyboardApp {
    pub fn new(bus: Option<Arc<NoteBus>>, clock: Arc<Clock>, nav_speed: Arc<crate::util::AtomicF32>) -> Self {
        let (route, notes) = NoteRoute::new(bus, "Keyboard", "keyboard", true);
        KeyboardApp { song: crate::song_key::Link::new(), shared: Arc::new(Shared::new()), route, notes: Some(notes), clock, list: ParamList::new(), nav_speed, menu: false, touch: None }
    }

    fn rows(&self) -> Vec<Row> {
        let mut rows = vec![Row::Plays];
        rows.extend((0..self.route.settings().len()).map(Row::Inst));
        for (name, params) in GROUPS {
            rows.push(Row::Group(name));
            rows.extend(params.iter().map(|p| Row::Param(*p)));
        }
        rows
    }

    fn edit(&mut self, row: Row, delta: i32) {
        if delta == 0 {
            return;
        }
        match row {
            Row::Plays => self.route.step(delta.signum()),
            Row::Inst(i) => self.route.adjust(i, delta),
            Row::Param(p) => {
                let d = p.def();
                let step = if matches!(d.fmt, Fmt::Names(_) | Fmt::Scale) { 1 } else { d.step };
                let cur = self.shared.get(p);
                let next = cur + delta * step;
                let wrap = matches!(d.fmt, Fmt::Names(_) | Fmt::Scale) && d.max - d.min < 16;
                let v = if wrap { (next - d.min).rem_euclid(d.max - d.min + 1) + d.min } else { next };
                self.shared.set(p, v);
            }
            Row::Group(_) => {}
        }
    }

    fn reset(&mut self, row: Row) {
        match row {
            Row::Plays => self.route.reset(),
            Row::Param(p) => self.shared.set(p, p.def().default),
            _ => {}
        }
    }

    /// The play view as cells of a 784 x 360 panel, so the shell can draw it in the app's own flavour (the hardware-synth
    /// family's keybed, `HwKeysPanel`). Roles ride in `align` of a rect cell: 20 a white key, 21 a black key; its fill
    /// opacity is the key's state (0.1 idle, 0.4 a scale tone, 0.7 a note a pad plays, 1.0 sounding).
    fn frame(&self) -> crate::app::DawExtra {
        use crate::app::{DawCell, Paint};
        const W: f32 = 784.0;
        const H: f32 = 360.0;
        let ink = Paint { k: 1, rgb: 0, a: 1.0 };
        let dim = Paint { k: 1, rgb: 0, a: 0.62 };
        let accent = Paint { k: 4, rgb: 0x7a5516, a: 1.0 }; // brass, darkened to read on the ivory case
        let mut cells: Vec<DawCell> = Vec::new();
        let text = |cells: &mut Vec<DawCell>, x: f32, y: f32, w: f32, t: String, size: f32, c: Paint, align: u8| {
            cells.push(DawCell { x, y, w, h: size + 8.0, fill: Paint::default(), line: Paint::default(), text: t, ink: c, size, align, radius: 0.0 });
        };
        let p = self.shared.params();
        text(&mut cells, 16.0, 6.0, 240.0, "KEYBOARD".into(), 22.0, ink, 0);
        let head = format!("{} {}   plays {}", music_scales::ROOT_NAMES[p.get(P::Key) as usize % 12], P::Scale.format(p.get(P::Scale)), self.route.label());
        text(&mut cells, 260.0, 12.0, 508.0, head, 14.0, dim, 2);
        let mut flags = String::new();
        if p.get(P::Chord) != 0 { flags += &format!("chord {}   ", P::Chord.format(p.get(P::Chord))); }
        if p.get(P::Arp) == 1 { flags += &format!("arp {} {}   ", P::Pattern.format(p.get(P::Pattern)), P::Rate.format(p.get(P::Rate))); }
        if p.get(P::Hold) == 1 { flags += "hold   "; }
        if flags.is_empty() { flags = "single notes".into(); }
        text(&mut cells, 16.0, 38.0, 752.0, flags.trim_end().to_string(), 13.0, accent, 0);
        // The keybed: from the C under the lowest pad note over as many octaves as the pads span (1 to 4).
        let notes: Vec<i32> = (0..16).map(|pad| self.pad_note(pad)).collect();
        let lo = notes.iter().copied().min().unwrap_or(48).div_euclid(12) * 12;
        let top = notes.iter().copied().max().unwrap_or(60);
        let octs = (((top - lo) / 12) + 1).clamp(1, 4);
        let whites = (octs * 7) as usize;
        let (x0, y0, kh, kb) = (20.0f32, 74.0f32, 172.0f32, 108.0f32);
        let kw = 744.0 / whites as f32;
        let iv = music_scales::intervals(p.get(P::Scale) as usize);
        let state = |n: i32| -> f32 {
            if self.shared.is_sounding(n) || (0..16).any(|pad| self.shared.pads[pad].load(Ordering::Relaxed) > 0 && self.pad_note(pad) == n) { 1.0 }
            else if notes.contains(&n) { 0.7 }
            else if iv.contains(&(n - p.get(P::Key)).rem_euclid(12)) { 0.4 }
            else { 0.1 }
        };
        const WHITE: [i32; 7] = [0, 2, 4, 5, 7, 9, 11];
        let dark = Paint { k: 4, rgb: 0x2a1f14, a: 1.0 };
        let light = Paint { k: 4, rgb: 0xe8dcc0, a: 1.0 };
        let mut labels: Vec<DawCell> = Vec::new();
        for i in 0..whites {
            let n = lo + (i / 7) as i32 * 12 + WHITE[i % 7];
            let x = x0 + i as f32 * kw;
            cells.push(DawCell { x, y: y0, w: kw - 1.5, h: kh, fill: Paint { k: 2, rgb: 0, a: state(n) }, line: Paint::default(), text: String::new(), ink: Paint::default(), size: 0.0, align: 20, radius: 3.0 });
            if notes.contains(&n) {
                labels.push(DawCell { x, y: y0 + kh - 26.0, w: kw - 1.5, h: 20.0, fill: Paint::default(), line: Paint::default(), text: note_name(n), ink: dark, size: 11.0, align: 1, radius: 0.0 });
            }
        }
        for i in 0..whites {
            let Some(semi) = [Some(1), Some(3), None, Some(6), Some(8), Some(10), None][i % 7] else { continue };
            if i + 1 >= whites && i % 7 == 6 { continue; }
            let n = lo + (i / 7) as i32 * 12 + semi;
            let bw = kw * 0.58;
            let x = x0 + (i as f32 + 1.0) * kw - bw / 2.0 - 0.75;
            cells.push(DawCell { x, y: y0, w: bw, h: kb, fill: Paint { k: 2, rgb: 0, a: state(n) }, line: Paint::default(), text: String::new(), ink: Paint::default(), size: 0.0, align: 21, radius: 2.0 });
            if notes.contains(&n) {
                labels.push(DawCell { x: x - 4.0, y: y0 + kb - 20.0, w: bw + 8.0, h: 16.0, fill: Paint::default(), line: Paint::default(), text: note_name(n), ink: light, size: 9.0, align: 1, radius: 0.0 });
            }
        }
        cells.extend(labels);
        // The settings that matter while playing, as four plates; the selected row below them.
        let plates = [
            ("CHORD", P::Chord.format(p.get(P::Chord))),
            ("ARP", if p.get(P::Arp) == 1 { format!("{} {}", P::Pattern.format(p.get(P::Pattern)), P::Rate.format(p.get(P::Rate))) } else { "off".into() }),
            ("STRUM", P::Strum.format(p.get(P::Strum))),
            ("OCTAVE", P::Octave.format(p.get(P::Octave))),
        ];
        for (k, (label, value)) in plates.into_iter().enumerate() {
            let x = 20.0 + k as f32 * 189.0;
            cells.push(DawCell { x, y: 258.0, w: 177.0, h: 54.0, fill: Paint { k: 3, rgb: 0, a: 0.55 }, line: Paint { k: 1, rgb: 0, a: 0.25 }, text: String::new(), ink: Paint::default(), size: 0.0, align: 22, radius: 4.0 });
            text(&mut cells, x + 10.0, 262.0, 157.0, label.into(), 10.0, Paint { k: 4, rgb: 0xb9a98a, a: 1.0 }, 0);
            text(&mut cells, x + 10.0, 278.0, 157.0, value, 18.0, Paint { k: 4, rgb: 0xf4ead2, a: 1.0 }, 0);
        }
        let rows = self.slint_rows();
        if let Some((name, value, _)) = rows.get(self.list.selected) {
            text(&mut cells, 20.0, 324.0, 400.0, format!("{}   {}", name.trim(), value), 14.0, accent, 0);
        }
        text(&mut cells, 380.0, 326.0, 388.0, "PADS PLAY  /  \u{2191}\u{2193} ROW  /  \u{25C0}\u{25B6} VALUE  /  R1 MENU".into(), 11.0, dim, 2);
        crate::app::DawExtra { cells, w: W, h: H }
    }

    /// The key of the on-screen keybed under a point of the 784 x 360 panel (the same geometry `frame` draws), black keys first.
    fn key_at(&self, x: f32, y: f32) -> Option<u8> {
        let notes: Vec<i32> = (0..16).map(|pad| self.pad_note(pad)).collect();
        let lo = notes.iter().copied().min().unwrap_or(48).div_euclid(12) * 12;
        let top = notes.iter().copied().max().unwrap_or(60);
        let whites = ((((top - lo) / 12) + 1).clamp(1, 4) * 7) as usize;
        let (x0, y0, kh, kb) = (20.0f32, 74.0f32, 172.0f32, 108.0f32);
        let kw = 744.0 / whites as f32;
        if x < x0 || y < y0 || y > y0 + kh || x > x0 + 744.0 { return None; }
        if y <= y0 + kb {
            let bw = kw * 0.58;
            for i in 0..whites {
                let Some(semi) = [Some(1), Some(3), None, Some(6), Some(8), Some(10), None][i % 7] else { continue };
                if i + 1 >= whites && i % 7 == 6 { continue; }
                let bx = x0 + (i as f32 + 1.0) * kw - bw / 2.0 - 0.75;
                if x >= bx && x <= bx + bw {
                    return u8::try_from(lo + (i / 7) as i32 * 12 + semi).ok().filter(|n| *n < 128);
                }
            }
        }
        const WHITE: [i32; 7] = [0, 2, 4, 5, 7, 9, 11];
        let i = (((x - x0) / kw) as usize).min(whites - 1);
        u8::try_from(lo + (i / 7) as i32 * 12 + WHITE[i % 7]).ok().filter(|n| *n < 128)
    }

    /// The MIDI note a pad plays right now (for lights and the screen).
    fn pad_note(&self, pad: usize) -> i32 {
        pad_root(&self.shared.params(), pad)
    }
}

const NOTE_NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];

pub fn note_name(note: i32) -> String {
    format!("{}{}", NOTE_NAMES[note.rem_euclid(12) as usize], note.div_euclid(12) - 1)
}

impl App for KeyboardApp {
    fn needs_background_audio(&self) -> bool {
        self.shared.active.load(Ordering::Relaxed)
    }

    fn running(&self) -> Option<bool> {
        Some(self.shared.get(P::Arp) == 1)
    }

    fn toggle_running(&mut self) {
        let on = self.shared.get(P::Arp);
        self.shared.set(P::Arp, 1 - on);
    }

    fn transport_action(&self) -> Option<&'static str> {
        Some(if self.shared.get(P::Arp) == 1 { "ARP OFF" } else { "ARP ON" })
    }

    fn hint(&self) -> String {
        if self.menu { "PADS PLAY \u{B7} \u{2191}\u{2193} ROW \u{B7} \u{25C0}\u{25B6} VALUE \u{B7} R1 PLAY VIEW".into() }
        else { "PADS PLAY \u{B7} \u{2191}\u{2193} ROW \u{B7} \u{25C0}\u{25B6} VALUE \u{B7} R1 MENU".into() }
    }

    fn play_surface(&self) -> bool {
        true
    }

    /// A finger on the screen's keybed plays that key (through the same engine as a MIDI key); (-1, -1) lets go.
    /// The point is in the 784 x 360 panel units `frame` draws in.
    fn slint_pointer_pick(&mut self, x: f32, y: f32) {
        self.touch = if self.menu { None } else { self.key_at(x, y) };
    }

    fn wants_fullscreen(&self) -> bool {
        !self.menu
    }

    fn slint_extra(&mut self) -> crate::app::SlintExtra {
        if self.menu { crate::app::SlintExtra::None } else { crate::app::SlintExtra::Daw(self.frame()) }
    }

    fn on_exit(&mut self) {
        // Let go of the pads (held notes under Hold stay until replaced).
        for p in self.shared.pads.iter() {
            p.store(0, Ordering::Relaxed);
        }
    }

    fn tick(&mut self, input: &Input) {
        // Key and Scale are the song key while it is on (and changing them here changes the song key).
        let own = self.shared.params();
        if let Some((key, scale)) = self.song.sync(own.get(P::Key), own.get(P::Scale)) {
            self.shared.set(P::Key, key);
            self.shared.set(P::Scale, scale);
        }
        if input.shoulder_press[1] {
            self.menu = !self.menu;
        }
        let mode = self.shared.get(P::Velocity);
        for i in 0..16 {
            let v = if input.grid[i] { pad_velocity(mode, input.pad_pressure[i]) } else { 0 };
            self.shared.pads[i].store(v, Ordering::Relaxed);
        }
        for n in 0..128 {
            let v = input.midi_keys.0[n];
            let v = if v > 0 && mode != 0 { pad_velocity(mode, 0.0) } else { v };
            let v = if self.touch == Some(n as u8) { v.max(pad_velocity(mode, 0.6)) } else { v };
            self.shared.midi[n].store(v, Ordering::Relaxed);
        }

        let rows = self.rows();
        self.list.navigate_input(input, rows.len(), self.nav_speed.get() as i32);
        let dir = if input.navigation_steps < 0 || input.knob1 < 0 { -1 } else { 1 };
        let mut guard = 0;
        while matches!(rows.get(self.list.selected), Some(Row::Group(_))) && guard < rows.len() {
            self.list.selected = (self.list.selected as i32 + dir).rem_euclid(rows.len() as i32) as usize;
            guard += 1;
        }
        self.list.selected = self.list.selected.min(rows.len().saturating_sub(1));
        if let Some(row) = rows.get(self.list.selected).copied() {
            self.edit(row, input.knob2);
            if input.knob2_press {
                self.reset(row);
            }
        }
    }

    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        Some(Box::new(Processor {
            shared: Arc::clone(&self.shared),
            clock: Arc::clone(&self.clock),
            notes: self.notes.take().unwrap_or_else(NoteOut::detached),
            engine: Box::new(Engine::new()),
            voices: Voices::new(),
            was_internal: true,
        }))
    }

    fn slint_row_shapes(&self) -> Vec<crate::app::RowShape> {
        use crate::app::RowShape as S;
        // Every parameter has its own range (`Def`): a name or scale is a pick among max - min + 1 items, a short
        // stepped number is a pick too, anything wider a slider.
        let mut shapes: Vec<S> = self.rows().into_iter().map(|r| match r {
            Row::Group(_) => S::Group,
            Row::Plays | Row::Inst(_) => S::Plain,
            Row::Param(p) => {
                let (d, v) = (p.def(), self.shared.get(p));
                let stepped = !matches!(d.fmt, Fmt::Names(_) | Fmt::Scale);
                let step = if stepped { d.step.max(1) } else { 1 };
                let items = ((d.max - d.min) / step + 1).max(0) as usize;
                if items >= 2 && items <= if stepped { 12 } else { 24 } { S::choice(((v - d.min) / step).max(0) as usize, items) } else { S::slider(v as f32, d.min as f32, d.max as f32) }
            }
        }).collect();
        crate::app::place_route_shapes(&mut shapes, &self.slint_rows(), &self.route.labelled_shapes());
        shapes
    }

    fn slint_rows(&self) -> Vec<(String, String, bool)> {
        let settings = self.route.settings();
        self.rows()
            .into_iter()
            .map(|r| match r {
                Row::Plays => ("Plays".to_string(), self.route.label(), false),
                // Indented, so it reads as belonging to the instrument above it.
                Row::Inst(i) => settings.get(i).map(|s| (format!("  {}", s.label), s.value.clone(), false)).unwrap_or_default(),
                Row::Group(g) => (g.to_string(), String::new(), true),
                Row::Param(p) => (p.def().name.to_string(), p.format(self.shared.get(p)), false),
            })
            .collect()
    }

    fn slint_selected(&self) -> usize {
        self.list.selected
    }

    /// Another source can dial this app in from its own "Plays" row.
    fn adjust_setting(&mut self, index: usize, delta: i32) {
        let rows = self.rows();
        let leaf: Vec<Row> = rows.into_iter().filter(|r| !matches!(r, Row::Group(_))).collect();
        if let Some(row) = leaf.get(index).copied() {
            self.edit(row, delta);
        }
    }

    fn instrument_settings(&self) -> Vec<Setting> {
        self.slint_rows().into_iter().filter(|(_, _, g)| !g).map(|(label, value, _)| Setting { label, value }).collect()
    }

    fn grid_led_overlay(&self) -> [PadColor; 16] {
        let p = self.shared.params();
        let iv = music_scales::intervals(p.get(P::Scale) as usize);
        std::array::from_fn(|pad| {
            let note = pad_root(&p, pad);
            if self.shared.pads[pad].load(Ordering::Relaxed) > 0 || self.shared.is_sounding(note) {
                PadColor::Red
            } else {
                let rel = (note - p.get(P::Key)).rem_euclid(12);
                if rel == 0 {
                    PadColor::Green
                } else if iv.contains(&rel) {
                    PadColor::Blue
                } else {
                    PadColor::Off
                }
            }
        })
    }

    fn draw(&mut self, fb: &mut FrameBuffer) {
        const BG: Rgb565 = Rgb565::new(1, 2, 2);
        const INK: Rgb565 = Rgb565::new(29, 58, 29);
        const DIM: Rgb565 = Rgb565::new(14, 28, 14);
        const ACCENT: Rgb565 = Rgb565::new(31, 22, 4);
        const CELL: Rgb565 = Rgb565::new(3, 6, 4);
        Rectangle::new(Point::new(0, 0), Size::new(WIDTH as u32, HEIGHT as u32)).into_styled(PrimitiveStyle::with_fill(BG)).draw(fb).ok();
        Text::new("Keyboard", Point::new(20, 30), MonoTextStyle::new(&SPLEEN_16X32, INK)).draw(fb).ok();
        let p = self.shared.params();
        let line = format!("{} {}   plays {}", music_scales::ROOT_NAMES[p.get(P::Key) as usize % 12], P::Scale.format(p.get(P::Scale)), self.route.label());
        Text::new(&line, Point::new(20, 54), MonoTextStyle::new(&SPLEEN_8X16, DIM)).draw(fb).ok();
        let mut flags = String::new();
        if p.get(P::Chord) != 0 {
            flags += &format!("chord {}  ", P::Chord.format(p.get(P::Chord)));
        }
        if p.get(P::Arp) == 1 {
            flags += &format!("arp {} {}  ", P::Pattern.format(p.get(P::Pattern)), P::Rate.format(p.get(P::Rate)));
        }
        if p.get(P::Hold) == 1 {
            flags += "hold";
        }
        Text::new(&flags, Point::new(20, 74), MonoTextStyle::new(&SPLEEN_8X16, ACCENT)).draw(fb).ok();
        let size = 64i32;
        let (x0, y0) = (20, 100);
        for pad in 0..16usize {
            let (col, row) = ((pad % 4) as i32, (pad / 4) as i32);
            let lit = self.shared.pads[pad].load(Ordering::Relaxed) > 0 || self.shared.is_sounding(self.pad_note(pad));
            let origin = Point::new(x0 + col * (size + 6), y0 + row * (size + 6));
            Rectangle::new(origin, Size::new(size as u32, size as u32)).into_styled(PrimitiveStyle::with_fill(if lit { ACCENT } else { CELL })).draw(fb).ok();
            let ink = if lit { BG } else { INK };
            Text::new(&note_name(self.pad_note(pad)), Point::new(origin.x + 8, origin.y + 36), MonoTextStyle::new(&SPLEEN_8X16, ink)).draw(fb).ok();
        }
        Text::new("Pads play. Up/down row, left/right value, F3 arp.", Point::new(20, 100 + 4 * (size + 6) + 14), MonoTextStyle::new(&SPLEEN_6X12, DIM)).draw(fb).ok();
    }
}

pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn crate::app::App> {
    Box::new(KeyboardApp::new(ctx.try_get(), Clock::shared(), ctx.named("nav_speed")))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;

    fn snap(bpm: f32) -> Snap {
        Snap { beat: 0.0, bpm, running: false, epoch: 0 }
    }

    #[derive(Default)]
    struct Rec {
        frame: usize,
        ev: Vec<(usize, bool, u8)>,
    }
    impl Sink for Rec {
        fn on(&mut self, note: u8, _vel: u8) {
            self.ev.push((self.frame, true, note));
        }
        fn off(&mut self, note: u8) {
            self.ev.push((self.frame, false, note));
        }
    }

    /// Runs the engine for `frames` frames in 512-frame blocks, as the audio thread would.
    fn run(e: &mut Engine, p: &Params, pads: &[u8; 16], midi: &[u8; 128], bpm: f32, frames: usize, rec: &mut Rec) {
        let mut done = 0;
        while done < frames {
            let block = (frames - done).min(512);
            let inp = EngineIn { p, pads, midi, snap: snap(bpm) };
            e.sync(&inp, SR, rec);
            let mut b = 0;
            while b < block {
                let n = (block - b).min(SLICE);
                e.advance(&inp, n, SR, rec);
                rec.frame += n;
                b += n;
            }
            done += block;
        }
    }

    fn pads(held: &[usize]) -> [u8; 16] {
        let mut a = [0u8; 16];
        for i in held {
            a[*i] = 100;
        }
        a
    }

    fn ons(rec: &Rec) -> Vec<(usize, u8)> {
        rec.ev.iter().filter(|e| e.1).map(|e| (e.0, e.2)).collect()
    }

    #[test]
    fn pads_play_the_scale_from_the_bottom_row_up() {
        let p = Params::default(); // C major, octave 0 = C3
        assert_eq!(pad_root(&p, 12), 48);
        assert_eq!(pad_root(&p, 13), 50);
        assert_eq!(pad_root(&p, 15), 53);
        assert_eq!(pad_root(&p, 8), 55);
        assert_eq!(pad_root(&p, 0), 69); // 13th degree
        let mut q = p.clone();
        q.set(P::Layout, 1);
        assert_eq!(pad_root(&q, 13), 49, "chromatic: one semitone per pad");
        assert_eq!(pad_root(&q, 8), 53, "rows a fourth apart");
        q.set(P::Key, 2);
        q.set(P::Octave, 1);
        assert_eq!(pad_root(&q, 12), 48 + 12 + 2);
    }

    #[test]
    fn chords_are_stacked_in_thirds_of_the_scale() {
        let mut p = Params::default();
        p.set(P::Chord, 1);
        assert_eq!(chord_notes(&p, 60).as_slice(), &[60, 64, 67], "I is major");
        assert_eq!(chord_notes(&p, 62).as_slice(), &[62, 65, 69], "ii is minor");
        assert_eq!(chord_notes(&p, 71).as_slice(), &[71, 74, 77], "vii is diminished");
        p.set(P::Chord, 2);
        assert_eq!(chord_notes(&p, 62).as_slice(), &[62, 65, 69, 72]);
        p.set(P::Chord, 4);
        assert_eq!(chord_notes(&p, 60).as_slice(), &[60, 62, 67], "sus2");
        p.set(P::Chord, 5);
        assert_eq!(chord_notes(&p, 60).as_slice(), &[60, 65, 67], "sus4");
        p.set(P::Chord, 7);
        assert_eq!(chord_notes(&p, 60).as_slice(), &[60, 67, 72], "power chord with the octave");
        p.set(P::Chord, 1);
        p.set(P::Inversion, 1);
        assert_eq!(chord_notes(&p, 60).as_slice(), &[64, 67, 72]);
        p.set(P::Inversion, 0);
        p.set(P::Voicing, 1);
        assert_eq!(chord_notes(&p, 60).as_slice(), &[60, 67, 76], "open voicing lifts the middle note");
        p.set(P::Voicing, 0);
        p.set(P::Bass, 1);
        assert_eq!(chord_notes(&p, 60).as_slice(), &[48, 60, 64, 67], "bass note an octave below");
        // A minor scale gives a minor tonic chord.
        let mut m = Params::default();
        m.set(P::Scale, 2);
        m.set(P::Chord, 1);
        assert_eq!(chord_notes(&m, 60).as_slice(), &[60, 63, 67]);
        // A key shifts everything.
        m.set(P::Key, 2);
        assert_eq!(chord_notes(&m, 62).as_slice(), &[62, 65, 69]);
    }

    #[test]
    fn every_arp_pattern_walks_the_notes_the_way_it_is_named() {
        let mut rng = 1u32;
        let seq = |pat: i32, rng: &mut u32| (0..8).map(|s| pattern_index(pat, s, 4, rng)).collect::<Vec<_>>();
        assert_eq!(seq(0, &mut rng), [0, 1, 2, 3, 0, 1, 2, 3]);
        assert_eq!(seq(1, &mut rng), [3, 2, 1, 0, 3, 2, 1, 0]);
        assert_eq!(seq(2, &mut rng), [0, 1, 2, 3, 2, 1, 0, 1], "up-down does not repeat its ends");
        assert_eq!(seq(3, &mut rng), [3, 2, 1, 0, 1, 2, 3, 2]);
        assert_eq!(seq(4, &mut rng), [0, 3, 1, 2, 0, 3, 1, 2], "converge: outside in");
        assert_eq!(seq(5, &mut rng), [2, 1, 3, 0, 2, 1, 3, 0], "diverge: middle out");
        let random = seq(6, &mut rng);
        assert!(random.iter().all(|i| *i < 4));
        assert!(random.windows(2).any(|w| w[0] != w[1]), "random actually moves");
        assert_eq!(pattern_index(2, 5, 1, &mut rng), 0, "one note: always that note");
    }

    #[test]
    fn the_arp_plays_sixteenths_at_the_device_tempo_with_a_gate() {
        let mut p = Params::default();
        p.set(P::Arp, 1);
        p.set(P::Rate, 3); // 1/16
        let mut e = Engine::new();
        let mut rec = Rec::default();
        // C, E, G: pads 12, 14, 8.
        run(&mut e, &p, &pads(&[12, 14, 8]), &[0; 128], 120.0, SR as usize, &mut rec);
        let on = ons(&rec);
        let notes: Vec<u8> = on.iter().map(|o| o.1).collect();
        assert_eq!(on.len(), 8, "eight sixteenths in a second at 120 bpm: {on:?}");
        assert_eq!(notes, [48, 52, 55, 48, 52, 55, 48, 52]);
        assert!(on[0].0 <= SLICE, "the first step plays at once");
        for (i, o) in on.iter().enumerate() {
            let expect = i * 6000;
            assert!(o.0.abs_diff(expect) <= SLICE, "step {i} at {} not {expect}", o.0);
        }
        // Gate 60% of 6000 frames: the first note ends near 3600.
        let first_off = rec.ev.iter().find(|e| !e.1).unwrap();
        assert!(first_off.0.abs_diff(3600) <= SLICE, "gate ended at {}", first_off.0);
        assert_eq!(first_off.2, 48);
    }

    #[test]
    fn tempo_changes_the_arp_speed() {
        let mut p = Params::default();
        p.set(P::Arp, 1);
        p.set(P::Rate, 1); // 1/8
        let count = |bpm: f32| {
            let mut e = Engine::new();
            let mut rec = Rec::default();
            run(&mut e, &p, &pads(&[12]), &[0; 128], bpm, SR as usize, &mut rec);
            ons(&rec).len()
        };
        assert_eq!(count(60.0), 2);
        assert_eq!(count(120.0), 4);
        assert_eq!(count(240.0), 8);
    }

    #[test]
    fn octaves_extend_the_arp_range_and_chords_arpeggiate() {
        let mut p = Params::default();
        p.set(P::Arp, 1);
        p.set(P::Octaves, 2);
        p.set(P::Chord, 1);
        let mut e = Engine::new();
        let mut rec = Rec::default();
        run(&mut e, &p, &pads(&[12]), &[0; 128], 120.0, SR as usize, &mut rec);
        let notes: Vec<u8> = ons(&rec).iter().map(|o| o.1).collect();
        assert_eq!(notes, [48, 52, 55, 60, 64, 67, 48, 52], "a triad over two octaves, then round again");
    }

    #[test]
    fn the_chord_pattern_plays_every_note_together() {
        let mut p = Params::default();
        p.set(P::Arp, 1);
        p.set(P::Pattern, 8);
        p.set(P::Chord, 1);
        let mut e = Engine::new();
        let mut rec = Rec::default();
        run(&mut e, &p, &pads(&[12]), &[0; 128], 120.0, 64, &mut rec);
        let first: Vec<u8> = ons(&rec).iter().filter(|o| o.0 == 0).map(|o| o.1).collect();
        assert_eq!(first, [48, 52, 55]);
    }

    #[test]
    fn as_played_keeps_the_order_the_pads_were_pressed() {
        let mut p = Params::default();
        p.set(P::Arp, 1);
        p.set(P::Pattern, 7);
        let mut e = Engine::new();
        let mut rec = Rec::default();
        // Press G (pad 8), then C (pad 12), then E (pad 14), one block apart.
        run(&mut e, &p, &pads(&[8]), &[0; 128], 120.0, 512, &mut rec);
        run(&mut e, &p, &pads(&[8, 12]), &[0; 128], 120.0, 512, &mut rec);
        run(&mut e, &p, &pads(&[8, 12, 14]), &[0; 128], 120.0, 6000 * 3, &mut rec);
        let notes: Vec<u8> = ons(&rec).iter().map(|o| o.1).collect();
        let tail = &notes[notes.len() - 3..];
        assert!(tail == [55, 48, 52] || tail == [48, 52, 55] || tail == [52, 55, 48], "cycles in press order: {notes:?}");
        assert!(notes.windows(3).any(|w| w == [55, 48, 52]), "G then C then E: {notes:?}");
    }

    #[test]
    fn swing_delays_every_second_step() {
        let mut p = Params::default();
        p.set(P::Arp, 1);
        p.set(P::Swing, 50);
        let mut e = Engine::new();
        let mut rec = Rec::default();
        run(&mut e, &p, &pads(&[12]), &[0; 128], 120.0, 6000 * 4, &mut rec);
        let on = ons(&rec);
        // 1/16 at 120 bpm is 6000 frames; the second step is pushed half a step late.
        assert!(on[1].0.abs_diff(6000 + 3000) <= SLICE, "swung step at {}", on[1].0);
        assert!(on[2].0.abs_diff(12000) <= SLICE, "even steps stay on the grid");
    }

    #[test]
    fn probability_zero_ish_skips_steps() {
        let mut p = Params::default();
        p.set(P::Arp, 1);
        p.set(P::Prob, 10);
        let mut e = Engine::new();
        let mut rec = Rec::default();
        run(&mut e, &p, &pads(&[12]), &[0; 128], 240.0, SR as usize * 4, &mut rec);
        let n = ons(&rec).len();
        assert!(n < 64, "10% of 128 steps should be well under half: {n}");
        assert!(n > 0, "but not none");
    }

    #[test]
    fn releasing_the_pads_ends_the_arp() {
        let mut p = Params::default();
        p.set(P::Arp, 1);
        let mut e = Engine::new();
        let mut rec = Rec::default();
        run(&mut e, &p, &pads(&[12]), &[0; 128], 120.0, 6000, &mut rec);
        run(&mut e, &p, &pads(&[]), &[0; 128], 120.0, 6000 * 2, &mut rec);
        let after: usize = ons(&rec).iter().filter(|o| o.0 >= 6016).count();
        assert_eq!(after, 0, "no notes after release");
        let ons_n = rec.ev.iter().filter(|e| e.1).count();
        let offs_n = rec.ev.iter().filter(|e| !e.1).count();
        assert_eq!(ons_n, offs_n, "every note that started also ended");
    }

    #[test]
    fn a_chord_plays_on_one_pad_and_ends_with_it() {
        let mut p = Params::default();
        p.set(P::Chord, 1);
        let mut e = Engine::new();
        let mut rec = Rec::default();
        run(&mut e, &p, &pads(&[12]), &[0; 128], 120.0, 512, &mut rec);
        assert_eq!(ons(&rec).iter().map(|o| o.1).collect::<Vec<_>>(), [48, 52, 55]);
        // Changing the scale while held must not strand the notes.
        p.set(P::Scale, 2);
        run(&mut e, &p, &pads(&[]), &[0; 128], 120.0, 512, &mut rec);
        let mut off: Vec<u8> = rec.ev.iter().filter(|e| !e.1).map(|e| e.2).collect();
        off.sort();
        assert_eq!(off, [48, 52, 55], "released exactly what was started");
    }

    #[test]
    fn strum_spreads_a_chord_in_time_and_can_go_down() {
        let mut p = Params::default();
        p.set(P::Chord, 1);
        p.set(P::Strum, 5); // 50 ms
        let mut e = Engine::new();
        let mut rec = Rec::default();
        run(&mut e, &p, &pads(&[12]), &[0; 128], 120.0, 8000, &mut rec);
        let on = ons(&rec);
        assert_eq!(on.iter().map(|o| o.1).collect::<Vec<_>>(), [48, 52, 55]);
        assert!(on[0].0 <= SLICE);
        assert!(on[1].0.abs_diff(2400) <= SLICE);
        assert!(on[2].0.abs_diff(4800) <= SLICE);
        p.set(P::StrumDir, 1);
        let mut e = Engine::new();
        let mut rec = Rec::default();
        run(&mut e, &p, &pads(&[12]), &[0; 128], 120.0, 8000, &mut rec);
        assert_eq!(ons(&rec).iter().map(|o| o.1).collect::<Vec<_>>(), [55, 52, 48], "down strum starts at the top");
    }

    #[test]
    fn a_pad_let_go_mid_strum_does_not_leave_late_notes() {
        let mut p = Params::default();
        p.set(P::Chord, 1);
        p.set(P::Strum, 10);
        let mut e = Engine::new();
        let mut rec = Rec::default();
        run(&mut e, &p, &pads(&[12]), &[0; 128], 120.0, 512, &mut rec);
        run(&mut e, &p, &pads(&[]), &[0; 128], 120.0, 48_000, &mut rec);
        let started = rec.ev.iter().filter(|e| e.1).count();
        let ended = rec.ev.iter().filter(|e| !e.1).count();
        assert_eq!(ended, started + 0, "{:?}", rec.ev);
        assert!(started < 3, "the last strummed notes were cancelled: {started}");
    }

    #[test]
    fn hold_keeps_the_notes_until_the_next_touch_replaces_them() {
        let mut p = Params::default();
        p.set(P::Hold, 1);
        let mut e = Engine::new();
        let mut rec = Rec::default();
        run(&mut e, &p, &pads(&[12]), &[0; 128], 120.0, 512, &mut rec);
        run(&mut e, &p, &pads(&[]), &[0; 128], 120.0, 4096, &mut rec);
        assert_eq!(rec.ev.iter().filter(|e| !e.1).count(), 0, "still sounding after letting go");
        run(&mut e, &p, &pads(&[14]), &[0; 128], 120.0, 512, &mut rec);
        let offs: Vec<u8> = rec.ev.iter().filter(|e| !e.1).map(|e| e.2).collect();
        assert_eq!(offs, [48], "the new touch replaces the old note");
        // Both pads together while held build a bigger chord.
        let mut e = Engine::new();
        let mut rec = Rec::default();
        run(&mut e, &p, &pads(&[12, 14]), &[0; 128], 120.0, 512, &mut rec);
        run(&mut e, &p, &pads(&[]), &[0; 128], 120.0, 512, &mut rec);
        assert_eq!(rec.ev.iter().filter(|e| !e.1).count(), 0);
        // Turning hold off lets go.
        p.set(P::Hold, 0);
        run(&mut e, &p, &pads(&[]), &[0; 128], 120.0, 512, &mut rec);
        assert_eq!(rec.ev.iter().filter(|e| !e.1).count(), 2);
    }

    #[test]
    fn a_midi_keyboard_goes_through_the_chords_and_the_arp_too() {
        let mut p = Params::default();
        p.set(P::Chord, 1);
        let mut midi = [0u8; 128];
        midi[60] = 90;
        let mut e = Engine::new();
        let mut rec = Rec::default();
        run(&mut e, &p, &pads(&[]), &midi, 120.0, 512, &mut rec);
        assert_eq!(ons(&rec).iter().map(|o| o.1).collect::<Vec<_>>(), [60, 64, 67]);
        p.set(P::Transpose, 2);
        let mut e = Engine::new();
        let mut rec = Rec::default();
        p.set(P::Chord, 0);
        run(&mut e, &p, &pads(&[]), &midi, 120.0, 512, &mut rec);
        assert_eq!(ons(&rec).iter().map(|o| o.1).collect::<Vec<_>>(), [62], "transpose applies to incoming notes");
    }

    #[test]
    fn switching_the_arp_on_and_off_never_strands_a_note() {
        let mut p = Params::default();
        let mut e = Engine::new();
        let mut rec = Rec::default();
        run(&mut e, &p, &pads(&[12]), &[0; 128], 120.0, 512, &mut rec);
        p.set(P::Arp, 1);
        run(&mut e, &p, &pads(&[12]), &[0; 128], 120.0, 6000, &mut rec);
        p.set(P::Arp, 0);
        run(&mut e, &p, &pads(&[12]), &[0; 128], 120.0, 6000, &mut rec);
        run(&mut e, &p, &pads(&[]), &[0; 128], 120.0, 6000, &mut rec);
        let mut sounding = std::collections::HashMap::<u8, i32>::new();
        for ev in &rec.ev {
            *sounding.entry(ev.2).or_default() += if ev.1 { 1 } else { -1 };
        }
        assert!(sounding.values().all(|v| *v == 0), "unbalanced notes: {sounding:?}");
    }

    #[test]
    fn the_arp_follows_the_device_clock_when_it_runs() {
        let mut p = Params::default();
        p.set(P::Arp, 1);
        let mut e = Engine::new();
        let mut rec = Rec::default();
        // Transport running, part way through a sixteenth (beat 0.1): the first
        // step waits for the next grid point at beat 0.25.
        let s = Snap { beat: 0.1, bpm: 120.0, running: true, epoch: 1 };
        let pd = pads(&[12]);
        let inp = EngineIn { p: &p, pads: &pd, midi: &[0; 128], snap: s };
        e.sync(&inp, SR, &mut rec);
        let mut frame = 0;
        while frame < 9000 {
            e.advance(&inp, SLICE, SR, &mut rec);
            frame += SLICE;
            rec.frame = frame;
        }
        let on = ons(&rec);
        assert!(!on.is_empty());
        // 0.15 beat at 120 bpm is 3600 frames.
        assert!(on[0].0.abs_diff(3600) <= 2 * SLICE, "first step at {}", on[0].0);
    }

    #[test]
    fn all_off_lets_go_of_everything() {
        let mut p = Params::default();
        p.set(P::Hold, 1);
        p.set(P::Chord, 1);
        let mut e = Engine::new();
        let mut rec = Rec::default();
        run(&mut e, &p, &pads(&[12, 14]), &[0; 128], 120.0, 512, &mut rec);
        let started = rec.ev.iter().filter(|e| e.1).count();
        assert!(e.is_active());
        e.all_off(&mut rec);
        assert_eq!(rec.ev.iter().filter(|e| !e.1).count(), started);
        assert!(!e.is_active());
    }

    #[test]
    fn the_own_sound_makes_audio_and_dies_away_after_release() {
        let p = Params::default();
        let mut v = Voices::new();
        v.on(60, 100);
        v.on(64, 100);
        let mut buf = vec![0.0f32; 4800];
        v.render(&mut buf, SR, &p);
        let peak = buf.iter().fold(0.0f32, |a, b| a.max(b.abs()));
        assert!(peak > 0.02 && peak < 1.0, "audible and not clipping: {peak}");
        assert!(buf.iter().all(|s| s.is_finite()));
        v.off(60);
        v.off(64);
        for _ in 0..40 {
            let mut b = vec![0.0f32; 4800];
            v.render(&mut b, SR, &p);
        }
        assert!(!v.active(), "voices free themselves after the release");
    }

    #[test]
    fn every_wave_is_bounded_across_the_keyboard() {
        for wave in 0..4 {
            let mut p = Params::default();
            p.set(P::Wave, wave);
            p.set(P::Reso, 90);
            for note in [24u8, 60, 96, 120] {
                let mut v = Voices::new();
                v.on(note, 127);
                let mut buf = vec![0.0f32; 9600];
                v.render(&mut buf, SR, &p);
                assert!(buf.iter().all(|s| s.is_finite() && s.abs() < 2.0), "wave {wave} note {note}");
            }
        }
    }

    fn app(bus: Option<Arc<NoteBus>>) -> KeyboardApp {
        KeyboardApp::new(bus, Arc::new(Clock::new()), Arc::new(crate::util::AtomicF32::new(1.0)))
    }

    #[test]
    fn touching_a_key_on_the_screen_plays_it_and_letting_go_stops_it() {
        let mut a = app(None);
        // a point low on a white key, and one high on a black key, both inside the keybed (784 x 360 units)
        let white = a.key_at(30.0, 230.0).expect("a white key");
        let black = (20..764).filter_map(|x| a.key_at(x as f32, 100.0)).find(|n| matches!(n % 12, 1 | 3 | 6 | 8 | 10)).expect("a black key near the top of the keybed");
        assert!(matches!(white % 12, 0 | 2 | 4 | 5 | 7 | 9 | 11), "white {white}");
        assert!(matches!(black % 12, 1 | 3 | 6 | 8 | 10), "black {black}");
        assert!(a.key_at(30.0, 20.0).is_none() && a.key_at(5.0, 230.0).is_none(), "outside the keybed is no key");
        a.slint_pointer_pick(30.0, 230.0);
        a.tick(&Input::default());
        assert!(a.shared.midi[white as usize].load(Ordering::Relaxed) > 0, "the touched key sounds");
        a.slint_pointer_pick(-1.0, -1.0);
        a.tick(&Input::default());
        assert_eq!(a.shared.midi[white as usize].load(Ordering::Relaxed), 0, "letting go releases it");
    }

    fn pad_input(pad: usize) -> Input {
        Input { grid: std::array::from_fn(|i| i == pad), pad_pressure: std::array::from_fn(|i| if i == pad { 0.6 } else { 0.0 }), ..Default::default() }
    }

    fn blocks(proc: &mut Box<dyn AudioProcessor>, n: usize) -> Vec<f32> {
        let mut all = Vec::new();
        for _ in 0..n {
            let mut b = vec![0.0f32; 512 * 2];
            proc.process(&mut b, 2, SR);
            all.extend(b);
        }
        all
    }

    #[test]
    fn on_its_own_sound_a_pad_makes_noise_and_letting_go_goes_quiet() {
        let mut a = app(None);
        let mut proc = a.audio_processor().unwrap();
        a.tick(&pad_input(12));
        let on = blocks(&mut proc, 20);
        assert!(on.iter().any(|s| s.abs() > 0.01), "a held pad sounds");
        a.tick(&Input::default());
        blocks(&mut proc, 400);
        let off = blocks(&mut proc, 4);
        assert!(off.iter().all(|s| s.abs() < 0.001), "and stops");
    }

    #[test]
    fn plays_any_other_instrument_over_the_note_bus() {
        let bus = Arc::new(NoteBus::new());
        let slot = bus.declare_instrument("plaits", "Plaits").unwrap();
        let mut a = app(Some(Arc::clone(&bus)));
        a.route.set(slot);
        let mut proc = a.audio_processor().unwrap();
        a.tick(&pad_input(12));
        let silent = blocks(&mut proc, 4);
        assert!(silent.iter().all(|s| *s == 0.0), "the keyboard's own sound stays out of the way");
        let inbox = bus.inbox(slot).unwrap();
        assert!(inbox.any_held(), "Plaits was handed the note");
        let mut view = crate::note_bus::NoteView::default();
        inbox.poll(&mut view);
        assert!(view.keys[48] > 0, "C3 as a held key, like a MIDI keyboard");
        a.tick(&Input::default());
        blocks(&mut proc, 2);
        assert!(!inbox.any_held(), "released with the pad");
    }

    #[test]
    fn chords_and_the_arp_reach_the_linked_instrument_too() {
        let bus = Arc::new(NoteBus::new());
        let slot = bus.declare_instrument("plaits", "Plaits").unwrap();
        let mut a = app(Some(Arc::clone(&bus)));
        a.route.set(slot);
        a.shared.set(P::Chord, 1);
        let mut proc = a.audio_processor().unwrap();
        a.tick(&pad_input(12));
        blocks(&mut proc, 2);
        let mut view = crate::note_bus::NoteView::default();
        bus.inbox(slot).unwrap().poll(&mut view);
        assert!(view.keys[48] > 0 && view.keys[52] > 0 && view.keys[55] > 0, "the whole triad arrived");
    }

    #[test]
    fn moving_the_link_releases_the_old_instruments_notes() {
        let bus = Arc::new(NoteBus::new());
        let one = bus.declare_instrument("plaits", "Plaits").unwrap();
        let two = bus.declare_instrument("rings", "Rings").unwrap();
        let mut a = app(Some(Arc::clone(&bus)));
        a.route.set(one);
        let mut proc = a.audio_processor().unwrap();
        a.tick(&pad_input(12));
        blocks(&mut proc, 2);
        assert!(bus.inbox(one).unwrap().any_held());
        a.route.set(two);
        blocks(&mut proc, 2);
        assert!(!bus.inbox(one).unwrap().any_held(), "nothing left hanging on the old instrument");
    }

    #[test]
    fn the_menu_edits_values_and_lists_the_linked_instruments_row() {
        let mut a = app(None);
        let rows = a.slint_rows();
        assert_eq!(rows[0].0, "Plays");
        assert_eq!(rows[0].1, "Own sound");
        assert!(rows.iter().any(|r| r.2 && r.0 == "ARP"));
        // Select Scale by walking down, then step it.
        let scale_row = rows.iter().position(|r| r.0 == "Scale").unwrap();
        let _ = scale_row;
        for _ in 0..40 {
            if a.slint_rows()[a.slint_selected()].0 == "Scale" {
                break;
            }
            a.tick(&Input { navigation_steps: 1, ..Default::default() });
        }
        assert_eq!(a.slint_rows()[a.slint_selected()].0, "Scale");
        a.tick(&Input { knob2: 1, ..Default::default() });
        assert_eq!(a.shared.get(P::Scale), 2);
        a.tick(&Input { knob2_press: true, ..Default::default() });
        assert_eq!(a.shared.get(P::Scale), 1, "select resets to the default");
        // Group headers are skipped by the cursor.
        let sel = a.slint_selected();
        a.tick(&Input { navigation_steps: -1, ..Default::default() });
        assert!(a.slint_selected() < sel);
        assert!(!a.slint_rows()[a.slint_selected()].2, "never rests on a header");
    }

    #[test]
    fn f3_toggles_the_arp_and_the_pad_lights_show_the_scale() {
        let mut a = app(None);
        assert_eq!(a.running(), Some(false));
        a.toggle_running();
        assert_eq!(a.running(), Some(true));
        assert_eq!(a.transport_action(), Some("ARP OFF"));
        let lights = a.grid_led_overlay();
        assert_eq!(lights[12], PadColor::Green, "the root pad");
        assert_eq!(lights[13], PadColor::Blue, "a scale tone");
        a.tick(&pad_input(13));
        assert_eq!(a.grid_led_overlay()[13], PadColor::Red, "a held pad");
    }

    #[test]
    fn the_app_keeps_itself_awake_only_while_it_has_something_to_play() {
        let mut a = app(None);
        let mut proc = a.audio_processor().unwrap();
        assert!(!a.needs_background_audio());
        a.shared.set(P::Hold, 1);
        a.tick(&pad_input(12));
        blocks(&mut proc, 2);
        a.on_exit();
        blocks(&mut proc, 2);
        assert!(a.needs_background_audio(), "held notes keep sounding after leaving the screen");
        a.shared.set(P::Hold, 0);
        blocks(&mut proc, 400);
        assert!(!a.needs_background_audio());
    }
}
