//! Patterns and the song, as plain words of atomics so the screen can edit while the audio thread plays: one 32-bit
//! word per bass step, one 64-bit word per drum step (twelve voices, four bits each). The edit operations (shift,
//! transpose, randomise, mutate, copy, clear, undo) and the text form used by presets and saved patches are here too.

use crate::presets::Rng;
use std::sync::atomic::{AtomicI32, AtomicU32, AtomicU64, Ordering::Relaxed};

pub const N_BANK: usize = 8;
pub const N_SLOT: usize = 8;
pub const N_PAT: usize = N_BANK * N_SLOT;
pub const MAX_STEPS: usize = 32;
pub const PAGE: usize = 16;
pub use super::drums::NV;
pub const NOTE_LO: u8 = 24; // C1
pub const NOTE_HI: u8 = 84; // C6
pub const SONG_MAX: usize = 64;
pub const REPS_MAX: u8 = 16;
/// Parts: 0 = bass 1, 1 = bass 2, 2 = drums.
pub const PART_NAMES: [&str; 3] = ["BASS 1", "BASS 2", "DRUMS"];

/// "A1" .. "H8".
pub fn pat_name(i: usize) -> String {
    format!("{}{}", (b'A' + (i / N_SLOT).min(N_BANK - 1) as u8) as char, i % N_SLOT + 1)
}

const NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
/// MIDI 60 is C4.
pub fn note_name(n: u8) -> String {
    format!("{}{}", NAMES[(n % 12) as usize], n as i32 / 12 - 1)
}
pub fn parse_note(s: &str) -> Option<u8> {
    let b = s.as_bytes();
    let first = *b.first()?;
    let base = match first {
        b'C' => 0,
        b'D' => 2,
        b'E' => 4,
        b'F' => 5,
        b'G' => 7,
        b'A' => 9,
        b'B' => 11,
        _ => return None,
    };
    let (sharp, rest) = if b.get(1) == Some(&b'#') { (1, &s[2..]) } else { (0, &s[1..]) };
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit() || *c == '-').collect();
    let oct: i32 = digits.parse().ok()?;
    let m = (oct + 1) * 12 + base + sharp;
    (NOTE_LO as i32..=NOTE_HI as i32).contains(&m).then_some(m as u8)
}

// ---------------------------------------------------------------- steps

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Kind {
    #[default]
    Rest,
    Note,
    /// holds the previous note's gate through this step without a new attack
    Tie,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct BassStep {
    pub kind: Kind,
    pub note: u8,
    pub accent: bool,
    /// glide into this note from the one before, with the gate held
    pub slide: bool,
}

impl BassStep {
    pub const REST: BassStep = BassStep { kind: Kind::Rest, note: 0, accent: false, slide: false };
    pub fn note(n: u8) -> BassStep {
        BassStep { kind: Kind::Note, note: n.clamp(NOTE_LO, NOTE_HI), accent: false, slide: false }
    }
    pub fn pack(self) -> u32 {
        match self.kind {
            Kind::Rest => 0,
            Kind::Tie => 1 << 10,
            Kind::Note => (self.note.min(127) as u32) | 1 << 7 | (self.accent as u32) << 8 | (self.slide as u32) << 9,
        }
    }
    pub fn unpack(w: u32) -> BassStep {
        if w & (1 << 7) != 0 {
            BassStep { kind: Kind::Note, note: (w & 127) as u8, accent: w & (1 << 8) != 0, slide: w & (1 << 9) != 0 }
        } else if w & (1 << 10) != 0 {
            BassStep { kind: Kind::Tie, note: 0, accent: false, slide: false }
        } else {
            BassStep::REST
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Hit {
    pub on: bool,
    pub accent: bool,
    pub flam: bool,
}
impl Hit {
    pub fn pack(self) -> u64 {
        if self.on {
            1 | (self.accent as u64) << 1 | (self.flam as u64) << 2
        } else {
            0
        }
    }
    pub fn unpack(w: u64) -> Hit {
        Hit { on: w & 1 != 0, accent: w & 2 != 0, flam: w & 4 != 0 }
    }
}
/// One drum step word -> the hit of voice `v`.
pub fn hit_of(word: u64, v: usize) -> Hit {
    Hit::unpack((word >> (4 * v)) & 15)
}

// ---------------------------------------------------------------- the store

pub struct PatStore {
    bass: Box<[AtomicU32]>,
    drum: Box<[AtomicU64]>,
    len: Box<[AtomicU32]>,
    xpose: Box<[AtomicI32]>,
}

#[derive(Clone, PartialEq, Debug)]
pub enum PatSnap {
    Bass { part: usize, pat: usize, steps: [u32; MAX_STEPS], len: u32, xpose: i32 },
    Drums { pat: usize, steps: [u64; MAX_STEPS], len: u32 },
}

impl PatStore {
    pub fn new() -> PatStore {
        PatStore {
            bass: (0..2 * N_PAT * MAX_STEPS).map(|_| AtomicU32::new(0)).collect(),
            drum: (0..N_PAT * MAX_STEPS).map(|_| AtomicU64::new(0)).collect(),
            len: (0..3 * N_PAT).map(|_| AtomicU32::new(16)).collect(),
            xpose: (0..2 * N_PAT).map(|_| AtomicI32::new(0)).collect(),
        }
    }
    #[inline]
    pub fn bass(&self, part: usize, pat: usize, step: usize) -> BassStep {
        BassStep::unpack(self.bass[((part & 1) * N_PAT + pat % N_PAT) * MAX_STEPS + step % MAX_STEPS].load(Relaxed))
    }
    pub fn set_bass(&self, part: usize, pat: usize, step: usize, s: BassStep) {
        self.bass[((part & 1) * N_PAT + pat % N_PAT) * MAX_STEPS + step % MAX_STEPS].store(s.pack(), Relaxed);
    }
    #[inline]
    pub fn drums_word(&self, pat: usize, step: usize) -> u64 {
        self.drum[(pat % N_PAT) * MAX_STEPS + step % MAX_STEPS].load(Relaxed)
    }
    pub fn set_drums_word(&self, pat: usize, step: usize, w: u64) {
        self.drum[(pat % N_PAT) * MAX_STEPS + step % MAX_STEPS].store(w & 0xFFFF_FFFF_FFFF, Relaxed);
    }
    pub fn hit(&self, pat: usize, step: usize, v: usize) -> Hit {
        hit_of(self.drums_word(pat, step), v)
    }
    pub fn set_hit(&self, pat: usize, step: usize, v: usize, h: Hit) {
        if v >= NV {
            return;
        }
        let w = self.drums_word(pat, step) & !(15u64 << (4 * v));
        self.set_drums_word(pat, step, w | h.pack() << (4 * v));
    }
    #[inline]
    pub fn len(&self, part: usize, pat: usize) -> usize {
        (self.len[(part % 3) * N_PAT + pat % N_PAT].load(Relaxed) as usize).clamp(1, MAX_STEPS)
    }
    pub fn set_len(&self, part: usize, pat: usize, n: usize) {
        self.len[(part % 3) * N_PAT + pat % N_PAT].store(n.clamp(1, MAX_STEPS) as u32, Relaxed);
    }
    #[inline]
    pub fn xpose(&self, part: usize, pat: usize) -> i32 {
        self.xpose[(part & 1) * N_PAT + pat % N_PAT].load(Relaxed)
    }
    pub fn set_xpose(&self, part: usize, pat: usize, semis: i32) {
        self.xpose[(part & 1) * N_PAT + pat % N_PAT].store(semis.clamp(-24, 24), Relaxed);
    }

    pub fn snap(&self, part: usize, pat: usize) -> PatSnap {
        if part < 2 {
            let mut steps = [0u32; MAX_STEPS];
            for (i, s) in steps.iter_mut().enumerate() {
                *s = self.bass(part, pat, i).pack();
            }
            PatSnap::Bass { part, pat, steps, len: self.len(part, pat) as u32, xpose: self.xpose(part, pat) }
        } else {
            let mut steps = [0u64; MAX_STEPS];
            for (i, s) in steps.iter_mut().enumerate() {
                *s = self.drums_word(pat, i);
            }
            PatSnap::Drums { pat, steps, len: self.len(2, pat) as u32 }
        }
    }
    pub fn restore(&self, s: &PatSnap) {
        match s {
            PatSnap::Bass { part, pat, steps, len, xpose } => {
                for (i, w) in steps.iter().enumerate() {
                    self.bass[((part & 1) * N_PAT + pat % N_PAT) * MAX_STEPS + i].store(*w, Relaxed);
                }
                self.set_len(*part, *pat, *len as usize);
                self.set_xpose(*part, *pat, *xpose);
            }
            PatSnap::Drums { pat, steps, len } => {
                for (i, w) in steps.iter().enumerate() {
                    self.set_drums_word(*pat, i, *w);
                }
                self.set_len(2, *pat, *len as usize);
            }
        }
    }
    pub fn is_empty(&self, part: usize, pat: usize) -> bool {
        (0..MAX_STEPS).all(|i| if part < 2 { self.bass(part, pat, i) == BassStep::REST } else { self.drums_word(pat, i) == 0 })
    }
    pub fn clear(&self, part: usize, pat: usize) {
        for i in 0..MAX_STEPS {
            if part < 2 {
                self.set_bass(part, pat, i, BassStep::REST);
            } else {
                self.set_drums_word(pat, i, 0);
            }
        }
        self.set_len(part, pat, 16);
        if part < 2 {
            self.set_xpose(part, pat, 0);
        }
    }
    pub fn clear_all(&self) {
        for p in 0..3 {
            for i in 0..N_PAT {
                self.clear(p, i);
            }
        }
    }
    /// Copies pattern `from` over pattern `to` within one part.
    pub fn copy(&self, part: usize, from: usize, to: usize) {
        let mut s = self.snap(part, from);
        match &mut s {
            PatSnap::Bass { pat, .. } | PatSnap::Drums { pat, .. } => *pat = to,
        }
        self.restore(&s);
    }
    /// Rotates the steps inside the pattern's length by `delta` (positive moves later).
    pub fn shift(&self, part: usize, pat: usize, delta: i32) {
        let n = self.len(part, pat) as i32;
        let d = delta.rem_euclid(n);
        if d == 0 {
            return;
        }
        let snap = self.snap(part, pat);
        for i in 0..n {
            let src = (i - d).rem_euclid(n) as usize;
            match &snap {
                PatSnap::Bass { steps, .. } => self.bass[((part & 1) * N_PAT + pat) * MAX_STEPS + i as usize].store(steps[src], Relaxed),
                PatSnap::Drums { steps, .. } => self.set_drums_word(pat, i as usize, steps[src]),
            }
        }
    }
    /// Moves every note of a bass pattern by `semis`, clamped to the playable range.
    pub fn transpose(&self, part: usize, pat: usize, semis: i32) {
        for i in 0..MAX_STEPS {
            let mut s = self.bass(part, pat, i);
            if s.kind == Kind::Note {
                s.note = (s.note as i32 + semis).clamp(NOTE_LO as i32, NOTE_HI as i32) as u8;
                self.set_bass(part, pat, i, s);
            }
        }
    }
    /// A fresh random bass line in a minor pentatonic around `root`.
    pub fn randomise_bass(&self, part: usize, pat: usize, seed: u64, root: u8) {
        let mut r = Rng(seed ^ 0xB455);
        const DEG: [i32; 9] = [0, 0, 0, 3, 5, 7, 7, 10, 12];
        let n = self.len(part, pat);
        let mut prev = false;
        for i in 0..MAX_STEPS {
            let mut s = BassStep::REST;
            if i < n {
                let u = r.unit();
                let on = if i % 4 == 0 { u < 0.85 } else if i % 2 == 0 { u < 0.6 } else { u < 0.4 };
                if on {
                    let deg = DEG[(r.next() % DEG.len() as u64) as usize];
                    let up = if r.unit() < 0.2 { 12 } else { 0 };
                    s = BassStep::note((root as i32 + deg + up).clamp(NOTE_LO as i32, NOTE_HI as i32) as u8);
                    s.accent = r.unit() < 0.28;
                    s.slide = prev && r.unit() < 0.22;
                } else if prev && r.unit() < 0.12 {
                    s.kind = Kind::Tie;
                }
                prev = s.kind != Kind::Rest;
            }
            self.set_bass(part, pat, i, s);
        }
    }
    /// A fresh random drum pattern: a kick that lands on the beat, a backbeat, hats and a few extras.
    pub fn randomise_drums(&self, pat: usize, seed: u64) {
        let mut r = Rng(seed ^ 0xD2D2);
        let n = self.len(2, pat);
        for i in 0..MAX_STEPS {
            let mut w = 0u64;
            if i < n {
                let on = |v: usize, accent: bool| Hit { on: true, accent, flam: false }.pack() << (4 * v);
                if i % 4 == 0 {
                    w |= on(0, i % 8 == 0);
                } else if r.unit() < 0.1 {
                    w |= on(0, false);
                }
                if i % 8 == 4 {
                    w |= on(1, true);
                    if r.unit() < 0.5 {
                        w |= on(3, false);
                    }
                } else if r.unit() < 0.06 {
                    w |= on(1, false);
                }
                if i % 2 == 0 {
                    w |= on(4, i % 4 == 2);
                } else if r.unit() < 0.18 {
                    w |= on(4, false);
                }
                if i % 8 == 6 {
                    w = (w & !(15u64 << 16)) | on(5, false);
                }
                if r.unit() < 0.07 {
                    w |= on(6 + (r.next() % 3) as usize, false);
                }
                if r.unit() < 0.05 {
                    w |= on(11, false);
                }
            }
            self.set_drums_word(pat, i, w);
        }
    }
    /// A few small changes: a note moved, an accent or a slide flipped, a hit added or taken away.
    pub fn mutate(&self, part: usize, pat: usize, seed: u64) {
        let mut r = Rng(seed ^ 0x3A7E);
        let n = self.len(part, pat);
        for _ in 0..3 {
            let i = (r.next() % n as u64) as usize;
            if part < 2 {
                let mut s = self.bass(part, pat, i);
                match r.next() % 5 {
                    0 if s.kind == Kind::Note => s.accent = !s.accent,
                    1 if s.kind == Kind::Note && i > 0 => s.slide = !s.slide,
                    2 if s.kind == Kind::Note => s.note = (s.note as i32 + [-12, -5, -2, 2, 5, 7, 12][(r.next() % 7) as usize]).clamp(NOTE_LO as i32, NOTE_HI as i32) as u8,
                    3 if s.kind == Kind::Note => s = BassStep::REST,
                    4 if s.kind == Kind::Rest => {
                        s = BassStep::note(self.bass(part, pat, (i + n - 1) % n).note.max(NOTE_LO + 12));
                    }
                    _ => {}
                }
                self.set_bass(part, pat, i, s);
            } else {
                let v = (r.next() % NV as u64) as usize;
                let mut h = self.hit(pat, i, v);
                match r.next() % 3 {
                    0 => h.on = !h.on,
                    1 if h.on => h.accent = !h.accent,
                    _ => h.flam = h.on && !h.flam,
                }
                if !h.on {
                    h.accent = false;
                    h.flam = false;
                }
                self.set_hit(pat, i, v, h);
            }
        }
    }
}

// ---------------------------------------------------------------- song

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Section {
    pub pats: [u8; 3],
    pub reps: u8,
    /// 0 = keep the current tempo
    pub tempo: u16,
}
impl Default for Section {
    fn default() -> Self {
        Section { pats: [0; 3], reps: 1, tempo: 0 }
    }
}
impl Section {
    fn pack(self) -> u64 {
        (self.pats[0] as u64 & 63) | (self.pats[1] as u64 & 63) << 6 | (self.pats[2] as u64 & 63) << 12 | (self.reps.clamp(1, REPS_MAX) as u64) << 18 | (self.tempo as u64 & 1023) << 24
    }
    fn unpack(w: u64) -> Section {
        Section { pats: [(w & 63) as u8, (w >> 6 & 63) as u8, (w >> 12 & 63) as u8], reps: ((w >> 18 & 31) as u8).clamp(1, REPS_MAX), tempo: (w >> 24 & 1023) as u16 }
    }
}

pub struct SongStore {
    sec: Box<[AtomicU64]>,
    len: AtomicU32,
    pub loop_on: AtomicU32,
    pub loop_a: AtomicU32,
    pub loop_b: AtomicU32,
}

impl SongStore {
    pub fn new() -> SongStore {
        SongStore { sec: (0..SONG_MAX).map(|_| AtomicU64::new(Section::default().pack())).collect(), len: AtomicU32::new(0), loop_on: AtomicU32::new(0), loop_a: AtomicU32::new(0), loop_b: AtomicU32::new(0) }
    }
    #[inline]
    pub fn len(&self) -> usize {
        (self.len.load(Relaxed) as usize).min(SONG_MAX)
    }
    pub fn set_len(&self, n: usize) {
        self.len.store(n.min(SONG_MAX) as u32, Relaxed);
    }
    #[inline]
    pub fn get(&self, i: usize) -> Section {
        Section::unpack(self.sec[i % SONG_MAX].load(Relaxed))
    }
    pub fn set(&self, i: usize, s: Section) {
        self.sec[i % SONG_MAX].store(s.pack(), Relaxed);
    }
    pub fn looping(&self) -> bool {
        self.loop_on.load(Relaxed) != 0
    }
    /// The loop range, clamped to the song and ordered.
    pub fn loop_range(&self) -> (usize, usize) {
        let n = self.len().max(1);
        let a = (self.loop_a.load(Relaxed) as usize).min(n - 1);
        let b = (self.loop_b.load(Relaxed) as usize).min(n - 1);
        (a.min(b), a.max(b))
    }
    /// Adds a section at the end (copying the last one's patterns). False when the song is full.
    pub fn push(&self, s: Section) -> bool {
        let n = self.len();
        if n >= SONG_MAX {
            return false;
        }
        self.set(n, s);
        self.set_len(n + 1);
        true
    }
    pub fn insert(&self, at: usize, s: Section) -> bool {
        let n = self.len();
        if n >= SONG_MAX || at > n {
            return false;
        }
        for i in (at..n).rev() {
            self.set(i + 1, self.get(i));
        }
        self.set(at, s);
        self.set_len(n + 1);
        true
    }
    pub fn remove(&self, at: usize) -> bool {
        let n = self.len();
        if at >= n {
            return false;
        }
        for i in at..n - 1 {
            self.set(i, self.get(i + 1));
        }
        self.set_len(n - 1);
        true
    }
    pub fn clear(&self) {
        self.set_len(0);
        self.loop_on.store(0, Relaxed);
        self.loop_a.store(0, Relaxed);
        self.loop_b.store(0, Relaxed);
        for i in 0..SONG_MAX {
            self.set(i, Section::default());
        }
    }
    /// The longest of the three patterns of a section, in steps, times its repeats.
    pub fn section_steps(&self, pats: &PatStore, i: usize) -> usize {
        let s = self.get(i);
        let one = (0..3).map(|p| pats.len(p, s.pats[p] as usize)).max().unwrap_or(16);
        one * s.reps.max(1) as usize
    }
}

// ---------------------------------------------------------------- text form

/// All patterns that hold anything, then the song. One line per pattern; see `parse_into`.
pub fn to_text(pats: &PatStore, song: &SongStore) -> String {
    let mut o = String::from("ACID1\n");
    for part in 0..2 {
        for pat in 0..N_PAT {
            if pats.is_empty(part, pat) && pats.len(part, pat) == 16 && pats.xpose(part, pat) == 0 {
                continue;
            }
            o.push_str(&format!("B {part} {pat} {} {}", pats.len(part, pat), pats.xpose(part, pat)));
            for i in 0..pats.len(part, pat) {
                let s = pats.bass(part, pat, i);
                o.push(' ');
                match s.kind {
                    Kind::Rest => o.push('-'),
                    Kind::Tie => o.push('~'),
                    Kind::Note => {
                        o.push_str(&note_name(s.note));
                        if s.accent {
                            o.push('a');
                        }
                        if s.slide {
                            o.push('s');
                        }
                    }
                }
            }
            o.push('\n');
        }
    }
    for pat in 0..N_PAT {
        if pats.is_empty(2, pat) && pats.len(2, pat) == 16 {
            continue;
        }
        let n = pats.len(2, pat);
        o.push_str(&format!("D {pat} {n}"));
        for v in 0..NV {
            if (0..n).any(|i| pats.hit(pat, i, v).on) {
                o.push_str(&format!(" {v}="));
                for i in 0..n {
                    let h = pats.hit(pat, i, v);
                    o.push(match (h.on, h.accent, h.flam) {
                        (false, _, _) => '.',
                        (true, false, false) => 'x',
                        (true, true, false) => 'X',
                        (true, false, true) => 'f',
                        (true, true, true) => 'F',
                    });
                }
            }
        }
        o.push('\n');
    }
    o.push_str(&format!("S {} {} {} {}\n", song.len(), song.loop_on.load(Relaxed), song.loop_a.load(Relaxed), song.loop_b.load(Relaxed)));
    for i in 0..song.len() {
        let s = song.get(i);
        o.push_str(&format!("E {i} {} {} {} {} {}\n", s.pats[0], s.pats[1], s.pats[2], s.reps, s.tempo));
    }
    o
}

fn num<T: std::str::FromStr>(s: Option<&str>, what: &str) -> Result<T, String> {
    s.ok_or_else(|| format!("missing {what}"))?.parse::<T>().map_err(|_| format!("bad {what}"))
}

/// Replaces every pattern and the song with what `text` says. On an error nothing is half-applied: the stores
/// are cleared first and filled as lines parse, and a bad line returns its message after clearing again.
pub fn parse_into(text: &str, pats: &PatStore, song: &SongStore) -> Result<(), String> {
    let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#'));
    if lines.next() != Some("ACID1") {
        return Err("not an Acid Lab pattern text".into());
    }
    // parse into scratch stores first, then copy over, so a bad file changes nothing
    let (tp, ts) = (PatStore::new(), SongStore::new());
    for line in lines {
        let mut w = line.split_whitespace();
        match w.next() {
            Some("B") => {
                let part: usize = num(w.next(), "part")?;
                let pat: usize = num(w.next(), "pattern")?;
                let len: usize = num(w.next(), "length")?;
                let xp: i32 = num(w.next(), "transpose")?;
                if part > 1 || pat >= N_PAT || !(1..=MAX_STEPS).contains(&len) {
                    return Err(format!("bass pattern out of range: {line}"));
                }
                tp.set_len(part, pat, len);
                tp.set_xpose(part, pat, xp);
                let toks: Vec<&str> = w.collect();
                if toks.len() != len {
                    return Err(format!("bass pattern {pat} has {} steps, wants {len}", toks.len()));
                }
                for (i, t) in toks.iter().enumerate() {
                    let s = match *t {
                        "-" => BassStep::REST,
                        "~" => BassStep { kind: Kind::Tie, ..BassStep::REST },
                        t => {
                            let body: String = t.chars().filter(|c| *c != 'a' && *c != 's').collect();
                            let note = parse_note(&body).ok_or_else(|| format!("bad note {t}"))?;
                            // flags are the trailing letters only ('a' and 's' never occur in a note name, but A and C do)
                            BassStep { kind: Kind::Note, note, accent: t.ends_with("a") || t.ends_with("as") || t.ends_with("sa"), slide: t.ends_with('s') || t.ends_with("sa") }
                        }
                    };
                    tp.set_bass(part, pat, i, s);
                }
            }
            Some("D") => {
                let pat: usize = num(w.next(), "pattern")?;
                let len: usize = num(w.next(), "length")?;
                if pat >= N_PAT || !(1..=MAX_STEPS).contains(&len) {
                    return Err(format!("drum pattern out of range: {line}"));
                }
                tp.set_len(2, pat, len);
                for row in w {
                    let (v, cells) = row.split_once('=').ok_or_else(|| format!("bad drum row {row}"))?;
                    let v: usize = v.parse().map_err(|_| format!("bad voice {v}"))?;
                    if v >= NV || cells.chars().count() != len {
                        return Err(format!("bad drum row {row}"));
                    }
                    for (i, c) in cells.chars().enumerate() {
                        let h = match c {
                            '.' => Hit::default(),
                            'x' => Hit { on: true, accent: false, flam: false },
                            'X' => Hit { on: true, accent: true, flam: false },
                            'f' => Hit { on: true, accent: false, flam: true },
                            'F' => Hit { on: true, accent: true, flam: true },
                            _ => return Err(format!("bad drum cell {c}")),
                        };
                        tp.set_hit(pat, i, v, h);
                    }
                }
            }
            Some("S") => {
                let n: usize = num(w.next(), "song length")?;
                if n > SONG_MAX {
                    return Err("song too long".into());
                }
                ts.set_len(n);
                ts.loop_on.store(num::<u32>(w.next(), "loop flag")?.min(1), Relaxed);
                ts.loop_a.store(num::<u32>(w.next(), "loop start")?, Relaxed);
                ts.loop_b.store(num::<u32>(w.next(), "loop end")?, Relaxed);
            }
            Some("E") => {
                let i: usize = num(w.next(), "section")?;
                let a: u8 = num(w.next(), "pattern")?;
                let b: u8 = num(w.next(), "pattern")?;
                let c: u8 = num(w.next(), "pattern")?;
                let reps: u8 = num(w.next(), "repeats")?;
                let tempo: u16 = num(w.next(), "tempo")?;
                if i >= SONG_MAX || a as usize >= N_PAT || b as usize >= N_PAT || c as usize >= N_PAT {
                    return Err(format!("section out of range: {line}"));
                }
                ts.set(i, Section { pats: [a, b, c], reps: reps.clamp(1, REPS_MAX), tempo: tempo.min(1023) });
            }
            Some(other) => return Err(format!("unknown line {other}")),
            None => {}
        }
    }
    for part in 0..3 {
        for pat in 0..N_PAT {
            pats.restore(&tp.snap(part, pat));
        }
    }
    song.clear();
    song.set_len(ts.len());
    song.loop_on.store(ts.loop_on.load(Relaxed), Relaxed);
    song.loop_a.store(ts.loop_a.load(Relaxed), Relaxed);
    song.loop_b.store(ts.loop_b.load(Relaxed), Relaxed);
    for i in 0..SONG_MAX {
        song.set(i, ts.get(i));
    }
    Ok(())
}
