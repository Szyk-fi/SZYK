//! Phrase's settings table, the pattern and its notes. A pattern is made from its settings (the seed is one of them), so
//! the settings are also the shareable "code" of a pattern. Nothing here touches audio or the screen.

pub use super::theory::*;
use crate::apps::voice_kit::{Def, Table};

pub const P_STYLE: usize = 0;
pub const P_LEN: usize = 1;
pub const P_METER: usize = 2;
pub const P_RES: usize = 3;
pub const P_SEED: usize = 4;
pub const P_SCALE: usize = 5;
pub const P_ROOT: usize = 6;
pub const P_KEY: usize = 7;
pub const P_OCT: usize = 8;
pub const P_RANGE: usize = 9;
pub const P_BPM: usize = 10;
pub const P_SYNC: usize = 11;
pub const P_DENS: usize = 12;
pub const P_SURP: usize = 13;
pub const P_REP: usize = 14;
pub const P_TENS: usize = 15;
pub const P_INTENT: usize = 16;
pub const P_HUMAN: usize = 17;
pub const P_SWING: usize = 18;
pub const P_GATE: usize = 19;
pub const P_DYN: usize = 20;
pub const P_RATCH: usize = 21;
pub const P_FILL: usize = 22;
pub const P_PHRASE: usize = 23;
pub const P_LEAD: usize = 24;
pub const P_CONTOUR: usize = 25;
pub const P_MARK: usize = 26;
pub const P_LEAP: usize = 27;
pub const P_ROT: usize = 28;
pub const P_RULE: usize = 29;
pub const P_POLY: usize = 30;
pub const P_PROG: usize = 31;
pub const P_HARM: usize = 32;
pub const P_ON0: usize = 33;
pub const P_ON1: usize = 34;
pub const P_ON2: usize = 35;
pub const P_ON3: usize = 36;
pub const P_BASS: usize = 37;
pub const P_COMP: usize = 38;
pub const P_KIT: usize = 39;
pub const P_LV0: usize = 40;
pub const P_LV1: usize = 41;
pub const P_LV2: usize = 42;
pub const P_LV3: usize = 43;
pub const P_LANE: usize = 44;
pub const P_VIEW: usize = 45;
pub const P_MODE: usize = 46;
pub const NP: usize = 47;

const fn d(label: &'static str, min: i32, max: i32, default: i32) -> Def {
    Def { label, min, max, default, step: 1, wrap: false }
}
const fn dw(label: &'static str, min: i32, max: i32, default: i32) -> Def {
    Def { label, min, max, default, step: 1, wrap: true }
}

pub static DEFS: [Def; NP] = [
    dw("Style", 0, 11, 9),
    dw("Length", 0, 10, 6),
    dw("Meter", 0, 11, 0),
    dw("Resolution", 0, 6, 2),
    d("Seed", 0, 9999, 1),
    dw("Scale", 0, 15, 7),
    dw("Root", 0, 11, 9),
    d("Song key", 0, 1, 0),
    d("Octave", 2, 6, 4),
    d("Range", 1, 4, 2),
    d("Tempo", 50, 220, 100),
    d("Transport", 0, 1, 0),
    d("Density", 0, 10, 5),
    d("Surprise", 0, 10, 3),
    d("Repeat", 0, 10, 6),
    dw("Tension", 0, 5, 3),
    d("Intent", 0, 10, 5),
    d("Humanize", 0, 10, 2),
    d("Swing", 0, 10, 0),
    d("Gate", 1, 10, 6),
    d("Dynamics", 0, 10, 6),
    d("Ratchets", 0, 10, 2),
    d("Fill", 0, 1, 1),
    dw("Phrase", 0, 5, 0),
    dw("Lead engine", 0, 7, 0),
    dw("Contour", 0, 5, 0),
    dw("Markov source", 0, 2, 0),
    d("Leap limit", 1, 7, 3),
    d("Euclid turn", 0, 15, 0),
    dw("Automaton", 0, 7, 0),
    dw("Polyrhythm", 0, 7, 0),
    dw("Progression", 0, 16, 1),
    dw("Chord rate", 0, 2, 1),
    d("Lead lane", 0, 1, 1),
    d("Bass lane", 0, 1, 1),
    d("Chords lane", 0, 1, 1),
    d("Drums lane", 0, 1, 1),
    dw("Bass type", 0, 6, 0),
    dw("Chord comp", 0, 7, 1),
    dw("Drum kit", 0, 11, 9),
    d("Lead level", 0, 10, 7),
    d("Bass level", 0, 10, 7),
    d("Chords level", 0, 10, 5),
    d("Drums level", 0, 10, 7),
    dw("Lane", 0, 3, 0),
    dw("View", 0, 5, 0),
    d("Mode", 0, 1, 0),
];

pub const STYLES: [&str; 12] = ["AMBIENT", "HOUSE", "TECHNO", "DNB", "HIPHOP", "TRAP", "FUNK", "DUB", "SYNTH", "POP", "WALTZ", "ACID"];
pub const TENSIONS: [&str; 6] = ["FLAT", "RISE", "FALL", "ARCH", "WAVE", "LATE"];
pub const LEADS: [&str; 8] = ["MOTIF", "CONTOUR", "MARKOV", "EUCLID", "AUTOMATON", "FRACTAL", "POLY", "ONE NOTE"];
pub const CONTOURS: [&str; 6] = ["ARCH", "WAVE", "RAMP UP", "RAMP DOWN", "SAW", "WALK"];
pub const MARKS: [&str; 3] = ["STYLE", "TAUGHT", "PATTERN"];
pub const BASSES: [&str; 7] = ["ROOT", "OCTAVE", "FIFTHS", "WALK", "FUNK", "SUB", "ACID"];
pub const COMPS: [&str; 8] = ["OFF", "WHOLE", "STABS", "OFFBEAT", "SYNC", "PAD", "ARP UP", "ARP UPDOWN"];
pub const PHRASES: [&str; 6] = ["AUTO", "CALL+RESP", "BUILD", "ARCH", "A A B A", "STRAIGHT"];
pub const HARMS: [&str; 3] = ["2 BARS", "1 BAR", "1/2 BAR"];
pub const VIEWS: [&str; 6] = ["TERRAIN", "SPIRAL", "STARS", "LAB", "FALL", "HEAT"];
pub const POLYS: [&[u32]; 8] = [&[3, 4], &[3, 4, 5], &[5, 7], &[2, 3, 5], &[4, 5, 6], &[3, 5], &[2, 3], &[5, 6, 7]];

/// The settings a style chip sets: scale, tempo, lead engine, bass, comp, kit, progression, density, swing, meter.
pub fn style_values(style: usize) -> [(usize, i32); 10] {
    // scale ids: 1 major, 2 minor, 3 dorian, 6 major pent, 7 minor pent, 8 phrygian
    let (scale, bpm, lead, bass, comp, kit, prog, dens, swing, meter) = match style % 12 {
        0 => (6, 70, 1, 5, 5, 11, 1, 3, 0, 0),
        1 => (3, 124, 3, 1, 3, 1, 3, 5, 0, 0),
        2 => (8, 132, 4, 0, 2, 2, 13, 5, 0, 0),
        3 => (2, 172, 2, 5, 5, 3, 3, 6, 0, 0),
        4 => (7, 88, 0, 4, 4, 4, 4, 5, 3, 0),
        5 => (2, 140, 1, 5, 6, 5, 3, 6, 0, 0),
        6 => (3, 104, 0, 4, 2, 6, 8, 6, 2, 0),
        7 => (7, 72, 2, 5, 3, 7, 5, 4, 0, 0),
        8 => (2, 100, 0, 1, 5, 8, 4, 5, 0, 0),
        9 => (1, 100, 0, 0, 4, 9, 1, 5, 0, 0),
        10 => (1, 96, 0, 0, 2, 10, 8, 4, 0, 1),
        _ => (8, 130, 5, 6, 0, 2, 13, 6, 0, 0),
    };
    [(P_SCALE, scale), (P_BPM, bpm), (P_LEAD, lead), (P_BASS, bass), (P_COMP, comp), (P_KIT, kit), (P_PROG, prog), (P_DENS, dens), (P_SWING, swing), (P_METER, meter)]
}

// ---------------------------------------------------------------------------------------------- the settings

/// All the settings as plain numbers: what the generator is given, what a preset names, what a code carries.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Spec {
    pub v: [i32; NP],
}

impl Default for Spec {
    fn default() -> Spec {
        Spec { v: std::array::from_fn(|i| DEFS[i].default) }
    }
}

impl Spec {
    pub fn g(&self, i: usize) -> i32 {
        self.v[i]
    }
    pub fn from_fn(f: impl Fn(usize) -> i32) -> Spec {
        Spec { v: std::array::from_fn(|i| f(i).clamp(DEFS[i].min, DEFS[i].max)) }
    }
    pub fn from_table(t: &Table<NP>) -> Spec {
        Spec::from_fn(|i| t.get(i))
    }
    pub fn with(mut self, i: usize, v: i32) -> Spec {
        self.v[i] = v.clamp(DEFS[i].min, DEFS[i].max);
        self
    }
    pub fn grid(&self) -> Grid {
        Grid::new(self.v[P_LEN] as usize, self.v[P_METER] as usize, self.v[P_RES] as usize)
    }
    pub fn on(&self, lane: usize) -> bool {
        self.v[P_ON0 + lane.min(3)] != 0
    }
    pub fn level(&self, lane: usize) -> f32 {
        self.v[P_LV0 + lane.min(3)] as f32 / 10.0
    }
    /// The song key (tonic, minor) if this pattern follows it: the scale becomes major or natural minor.
    pub fn with_song_key(mut self, key: Option<(i32, bool)>) -> Spec {
        if let (true, Some((tonic, minor))) = (self.v[P_KEY] != 0, key) {
            self.v[P_ROOT] = tonic.rem_euclid(12);
            self.v[P_SCALE] = if minor { 2 } else { 1 };
        }
        self
    }
    pub fn scale_name(&self) -> String {
        format!("{} {}", crate::app::music_scales::ROOT_NAMES[self.v[P_ROOT] as usize % 12], crate::app::music_scales::SCALE_TYPES[self.v[P_SCALE] as usize % 16].0.to_uppercase())
    }
    /// The settings as a short text anyone can paste: `FAB1-` and the values in base 36, dot-separated.
    pub fn to_code(&self) -> String {
        let one = |v: i32| {
            let mut n = v.unsigned_abs();
            let mut s = Vec::new();
            loop {
                s.push(std::char::from_digit(n % 36, 36).unwrap_or('0'));
                n /= 36;
                if n == 0 {
                    break;
                }
            }
            s.reverse();
            s.into_iter().collect::<String>()
        };
        format!("FAB1-{}", self.v.iter().map(|v| one(*v)).collect::<Vec<_>>().join("."))
    }
    /// The inverse of `to_code`. Anything that is not a code of this version is `None`; out-of-range numbers are clamped.
    pub fn from_code(s: &str) -> Option<Spec> {
        let body = s.trim().strip_prefix("FAB1-")?;
        let parts: Vec<&str> = body.split('.').collect();
        if parts.len() != NP {
            return None;
        }
        let mut v = [0i32; NP];
        for (i, p) in parts.iter().enumerate() {
            if p.is_empty() || p.len() > 6 {
                return None;
            }
            v[i] = i64::from_str_radix(&p.to_lowercase(), 36).ok()?.clamp(0, 1_000_000) as i32;
        }
        Some(Spec::from_fn(|i| v[i]))
    }
}

/// Effective values after the INTENT macro (CALM at 0, WILD at 10) has leaned on the settings.
#[derive(Clone, Copy, Debug)]
pub struct Eff {
    pub dens: f32,
    pub surp: f32,
    pub rep: f32,
    pub ratch: f32,
    pub leap: i32,
    pub human: f32,
    pub gate: f32,
    pub dynv: i32,
}

impl Eff {
    pub fn of(s: &Spec) -> Eff {
        let i = (s.v[P_INTENT] as f32 - 5.0) / 5.0;
        Eff {
            dens: (s.v[P_DENS] as f32 / 10.0 + i * 0.25).clamp(0.02, 1.0),
            surp: (s.v[P_SURP] as f32 / 10.0 + i * 0.35).clamp(0.0, 1.0),
            rep: (s.v[P_REP] as f32 / 10.0 - i * 0.15).clamp(0.0, 1.0),
            ratch: (s.v[P_RATCH] as f32 / 10.0 + i * 0.2).clamp(0.0, 1.0),
            leap: (s.v[P_LEAP] + (i * 2.0).round() as i32).clamp(1, 8),
            human: s.v[P_HUMAN] as f32 / 10.0,
            gate: s.v[P_GATE] as f32 / 10.0,
            dynv: 40 + s.v[P_DYN] * 7,
        }
    }
}

// ---------------------------------------------------------------------------------------------- notes and patterns

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Note {
    /// Start and length in ticks.
    pub t: u32,
    pub d: u32,
    pub p: u8,
    pub v: u8,
    pub lane: u8,
    /// Chance to play, 1 to 100.
    pub prob: u8,
}

impl Note {
    pub fn new(lane: usize, t: u32, d: u32, p: i32, v: i32) -> Note {
        Note { t, d: d.max(1), p: p.clamp(0, 127) as u8, v: v.clamp(1, 127) as u8, lane: lane.min(3) as u8, prob: 100 }
    }
    pub fn end(&self) -> u32 {
        self.t + self.d
    }
    /// The note in one word for the audio thread's banks. Start and length are 16 bits each: the longest pattern is 16 bars of 7/4, 10752 ticks.
    pub fn pack(&self) -> u64 {
        (self.t.min(65535) as u64) | ((self.d.min(65535) as u64) << 16) | ((self.p as u64) << 32) | ((self.v as u64) << 40) | ((self.prob as u64) << 48) | ((self.lane as u64) << 56)
    }
    pub fn unpack(w: u64) -> Note {
        Note { t: (w & 0xFFFF) as u32, d: ((w >> 16) & 0xFFFF) as u32, p: ((w >> 32) & 0xFF) as u8, v: ((w >> 40) & 0xFF) as u8, prob: ((w >> 48) & 0xFF) as u8, lane: ((w >> 56) & 0xFF) as u8 }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Pattern {
    pub len: u32,
    pub bar: u32,
    pub step: u32,
    pub notes: Vec<Note>,
}

impl Pattern {
    pub fn empty(g: &Grid) -> Pattern {
        Pattern { len: g.len, bar: g.bar, step: g.step, notes: Vec::new() }
    }
    pub fn sort(&mut self) {
        self.notes.sort_by_key(|n| (n.t, n.lane, n.p, n.d));
    }
    pub fn bars(&self) -> u32 {
        (self.len / self.bar.max(1)).max(1)
    }
    pub fn count(&self, lane: usize) -> usize {
        self.notes.iter().filter(|n| n.lane as usize == lane).count()
    }
    pub fn clear_lane(&mut self, lane: usize) {
        self.notes.retain(|n| n.lane as usize != lane);
    }
    pub fn lane_notes(&self, lane: usize) -> Vec<Note> {
        self.notes.iter().filter(|n| n.lane as usize == lane).copied().collect()
    }
    /// Notes of `lane` starting in `[a, b)`.
    pub fn in_range(&self, lane: usize, a: u32, b: u32) -> Vec<Note> {
        self.notes.iter().filter(|n| n.lane as usize == lane && n.t >= a && n.t < b).copied().collect()
    }
    /// Lets nothing hang out of the loop or overlap itself: sorts, clips each note to the end of the pattern and to the next
    /// onset of the same pitch in its lane, drops duplicates and anything starting outside, and keeps at most `MAX_NOTES`
    /// (the quietest go first). `mono`: a lane also ends each note where the next one of that lane begins.
    pub fn tidy(&mut self, mono: [bool; LANES]) {
        let len = self.len.max(1);
        self.notes.retain(|n| n.t < len && n.p < 128);
        for n in self.notes.iter_mut() {
            n.d = n.d.max(1).min(len - n.t);
            n.v = n.v.clamp(1, 127);
            n.prob = n.prob.clamp(1, 100);
            n.lane = n.lane.min(3);
        }
        self.sort();
        self.notes.dedup_by(|b, a| a.t == b.t && a.lane == b.lane && a.p == b.p);
        // same pitch in a lane may not overlap itself
        for l in 0..LANES {
            let idx: Vec<usize> = (0..self.notes.len()).filter(|i| self.notes[*i].lane as usize == l).collect();
            if mono[l] {
                for w in 0..idx.len() {
                    let t0 = self.notes[idx[w]].t;
                    // the next onset strictly after this one
                    if let Some(j) = idx[w + 1..].iter().find(|j| self.notes[**j].t > t0) {
                        let nt = self.notes[*j].t;
                        let a = &mut self.notes[idx[w]];
                        a.d = a.d.min(nt - a.t).max(1);
                    }
                }
            } else {
                for w in 0..idx.len() {
                    let (t0, p0) = (self.notes[idx[w]].t, self.notes[idx[w]].p);
                    if let Some(j) = idx[w + 1..].iter().find(|j| self.notes[**j].p == p0 && self.notes[**j].t > t0) {
                        let nt = self.notes[*j].t;
                        let a = &mut self.notes[idx[w]];
                        a.d = a.d.min(nt - a.t).max(1);
                    }
                }
            }
        }
        if self.notes.len() > MAX_NOTES {
            let mut vs: Vec<u8> = self.notes.iter().map(|n| n.v).collect();
            vs.sort_unstable();
            let cut = vs[self.notes.len() - MAX_NOTES];
            let mut over = self.notes.len() - MAX_NOTES;
            self.notes.retain(|n| {
                if over > 0 && n.v <= cut {
                    over -= 1;
                    false
                } else {
                    true
                }
            });
        }
    }
    /// Checks every promise `tidy` makes. `Ok` for a pattern that is safe to play.
    pub fn validate(&self) -> Result<(), String> {
        if self.len == 0 || self.bar == 0 || self.step == 0 {
            return Err("zero length".into());
        }
        if self.notes.len() > MAX_NOTES {
            return Err(format!("{} notes", self.notes.len()));
        }
        for n in &self.notes {
            if n.d == 0 || n.t >= self.len || n.t + n.d > self.len {
                return Err(format!("note outside the loop: {n:?}"));
            }
            if n.p > 127 || n.v == 0 || n.v > 127 || n.prob == 0 || n.prob > 100 || n.lane >= 4 {
                return Err(format!("note out of range: {n:?}"));
            }
        }
        for (i, a) in self.notes.iter().enumerate() {
            for b in &self.notes[i + 1..] {
                if a.lane == b.lane && a.p == b.p && a.t < b.end() && b.t < a.end() {
                    return Err(format!("overlap: {a:?} {b:?}"));
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_in_range_and_labels_unique() {
        let s = Spec::default();
        for i in 0..NP {
            assert!(s.v[i] >= DEFS[i].min && s.v[i] <= DEFS[i].max, "{}", DEFS[i].label);
            for j in 0..i {
                assert_ne!(DEFS[i].label, DEFS[j].label);
            }
        }
        assert_eq!(DEFS[P_SEED].label, "Seed");
        assert_eq!(DEFS[P_MODE].label, "Mode");
    }

    #[test]
    fn code_round_trips_and_refuses_garbage() {
        let s = Spec::default().with(P_SEED, 4242).with(P_LEN, 10).with(P_METER, 9).with(P_BPM, 173);
        let c = s.to_code();
        assert!(c.starts_with("FAB1-"));
        assert_eq!(Spec::from_code(&c), Some(s.clone()));
        assert_eq!(Spec::from_code(&format!("  {c}  ")), Some(s));
        for bad in ["", "FAB1-", "FAB1-1.2.3", "hello", "FAB2-0", &"FAB1-".repeat(3), "FAB1-zzzzzzzzzzzzz.1", "\u{0}\u{1}"] {
            assert_eq!(Spec::from_code(bad), None, "{bad}");
        }
        let wild = format!("FAB1-{}", vec!["zzzz"; NP].join("."));
        let w = Spec::from_code(&wild).unwrap();
        for i in 0..NP {
            assert!(w.v[i] <= DEFS[i].max);
        }
    }

    #[test]
    fn note_packs_and_unpacks() {
        let n = Note { t: 10751, d: 9999, p: 127, v: 127, lane: 3, prob: 37 };
        assert_eq!(Note::unpack(n.pack()), n);
    }

    #[test]
    fn tidy_clips_overlaps_and_drops_strays() {
        let g = Grid::new(3, 0, 2);
        let mut p = Pattern::empty(&g);
        p.notes = vec![Note::new(0, 0, 500, 60, 90), Note::new(0, 100, 50, 62, 90), Note::new(0, 100, 50, 62, 90), Note::new(0, 9999, 10, 64, 90), Note::new(2, 0, 400, 48, 70), Note::new(2, 0, 400, 52, 70), Note::new(2, 24, 100, 48, 70)];
        p.tidy([true, true, false, false]);
        p.validate().unwrap();
        assert_eq!(p.count(0), 2, "the stray and the duplicate are gone");
        assert_eq!(p.notes[0].d, 100, "mono: ends where the next note starts");
        assert_eq!(p.count(2), 3);
        let c = p.lane_notes(2);
        assert_eq!(c.iter().find(|n| n.p == 48 && n.t == 0).unwrap().d, 24, "same pitch may not overlap itself");
        assert_eq!(c.iter().find(|n| n.p == 52).unwrap().d, 384, "other pitches ring on");
    }

    #[test]
    fn tidy_caps_the_note_count_quietest_first() {
        let g = Grid::new(10, 0, 3);
        let mut p = Pattern::empty(&g);
        for i in 0..(MAX_NOTES as u32 + 500) {
            p.notes.push(Note::new(3, i, 1, 40 + (i % 5) as i32, 20 + (i % 100) as i32));
        }
        p.tidy([false; 4]);
        assert!(p.notes.len() <= MAX_NOTES);
        p.validate().unwrap();
        assert!(p.notes.iter().all(|n| n.v >= 30), "the quiet ones went first");
    }

    #[test]
    fn style_chips_name_real_settings() {
        for s in 0..12 {
            for (i, v) in style_values(s) {
                assert!(v >= DEFS[i].min && v <= DEFS[i].max, "style {s} {} = {v}", DEFS[i].label);
            }
        }
    }
}
