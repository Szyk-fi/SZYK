//! Chordsmith: a whole chord under one finger, played on any instrument.
//!
//! The bottom two rows of pads are the chords of the key: I ii iii IV
//! V vi vii° and the borrowed bVII rock players love. Hold modifier pads
//! on the top two rows while pressing one to change it:
//!   row 1: 7th, sus4, add9, flip (major <-> minor)
//!   row 2: 6th, power (root and fifth), bass on the fifth, wide voicing
//!
//! Each new chord is voice-led from the last: of every inversion in the
//! range, it picks the one whose notes move least, the way a pianist
//! would, so a progression sounds connected rather than jumping. A bass
//! note an octave or two below follows the root (or the fifth).
//!
//! Five ways to play it (left/right on Style): Pad (held), Strum (notes
//! spread a few milliseconds apart, low to high), Arp up, Arp up-down,
//! and Pulse (the chord repeated in eighth notes). The strums and
//! arpeggios are timed on the audio thread to the sample.
//!
//! "Plays" sends the notes to any instrument app (Plaits, Voltage,
//! Atlas, Timbre Map...) or Chordsmith's own sounds.

use crate::app::{App, Input, SlintExtra};
use crate::apps::kids_kit::{self as kit, Ev, Extra, Note, Size2, Sound, Tone};
use crate::display::FrameBuffer;
use crate::led_output::PadColor;
use crate::note_bus::{NoteBus, NoteOut, NoteRoute, INTERNAL};
use crate::util::AtomicF32;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

const NAME: &str = "Chordsmith";
const NUMERALS: [&str; 8] = ["I", "ii", "iii", "IV", "V", "vi", "vii°", "bVII"];
/// Chord types a row can latch: none, then one per modifier pad.
const TYPE_NAMES: [&str; 9] = ["triad", "7th", "sus4", "add9", "flip", "6th", "power", "5 bass", "wide"];
/// What the four progression slots hold at first: I vi IV V.
const DEFAULT_SLOTS: [(usize, usize); 4] = [(0, 0), (5, 0), (3, 0), (4, 0)];
const MOD_NAMES: [&str; 8] = ["7th", "sus4", "add9", "flip", "6th", "power", "5 bass", "wide"];
const STYLES: [&str; 5] = ["Pad", "Strum", "Arp up", "Arp up-down", "Pulse"];
const TONES: [Tone; 5] = [Tone::Pluck, Tone::Soft, Tone::Organ, Tone::Marimba, Tone::Glock];
/// Voicings sit in this range, around middle C.
const LOW: i32 = 52;
const HIGH: i32 = 79;

/// The chord a degree pad plays with the modifiers held: its root (MIDI
/// pitch class plus octave from C) and its intervals above the root.
pub fn build(key: i32, minor_key: bool, degree: usize, mods: [bool; 8]) -> (i32, Vec<i32>) {
    let scale: &[i32] = if minor_key { &kit::MINOR_SCALE } else { &kit::MAJOR };
    let (root, mut third, mut fifth) = if degree == 7 {
        // bVII: a major chord a whole tone below the tonic.
        (key + 10, 4, 7)
    } else {
        let r = kit::scale_note(0, scale, degree as i32);
        let t = kit::scale_note(0, scale, degree as i32 + 2) - r;
        let f = kit::scale_note(0, scale, degree as i32 + 4) - r;
        (key + r, t, f)
    };
    if mods[3] {
        third = if third == 4 { 3 } else { 4 };
        if fifth == 6 {
            fifth = 7;
        }
    }
    let mut iv = vec![0];
    if mods[5] {
        iv.push(7);
    } else {
        iv.push(if mods[1] { 5 } else { third });
        iv.push(fifth);
        if mods[0] {
            // The scale's own seventh (maj7 on I and IV, b7 on V).
            let seventh = if degree == 7 { 10 } else { kit::scale_note(0, scale, degree as i32 + 6) - kit::scale_note(0, scale, degree as i32) };
            iv.push(seventh.rem_euclid(12));
        }
        if mods[4] {
            iv.push(9);
        }
        if mods[2] {
            iv.push(14);
        }
    }
    (root.rem_euclid(12), iv)
}

/// The chord's name, e.g. "Am7", "Gsus4", "F(add9)".
pub fn name(root: i32, iv: &[i32], mods: [bool; 8]) -> String {
    let r = kit::note_name(root);
    if mods[5] {
        return format!("{r}5");
    }
    let third = iv.get(1).copied().unwrap_or(4);
    let fifth = iv.get(2).copied().unwrap_or(7);
    let mut s = match (third, fifth) {
        (5, _) => format!("{r}sus4"),
        (3, 6) => format!("{r}dim"),
        (3, _) => format!("{r}m"),
        _ => r.to_string(),
    };
    if let Some(&sev) = iv.iter().find(|&&i| i == 10 || i == 11) {
        s.push_str(if sev == 11 { "maj7" } else { "7" });
        if third == 3 && sev == 11 {
            s = s.replace("mmaj7", "m(maj7)");
        }
    }
    if iv.contains(&9) {
        s.push('6');
    }
    if iv.contains(&14) {
        s.push_str("(add9)");
    }
    s
}

/// Voice-leads `pcs` (pitch classes, root first) from `prev`: of all the
/// ways to place the notes in [LOW, HIGH], the one closest to the last
/// chord. With no last chord, root position from C4 up.
pub fn voice(pcs: &[i32], prev: &[i32], wide: bool) -> Vec<i32> {
    let n = pcs.len();
    if prev.is_empty() {
        let base = 60 + (pcs[0] - 60).rem_euclid(12) - if (pcs[0] - 60).rem_euclid(12) > 5 { 12 } else { 0 };
        let mut v = Vec::new();
        let mut last = base - 1;
        for &pc in pcs {
            let mut x = last + 1 + (pc - (last + 1)).rem_euclid(12);
            if v.is_empty() {
                x = base;
            }
            v.push(x);
            last = x;
        }
        return spread(v, wide);
    }
    // Every inversion, each at every octave that fits.
    let mut best: Option<(i32, Vec<i32>)> = None;
    for rot in 0..n {
        let order: Vec<i32> = (0..n).map(|k| pcs[(rot + k) % n]).collect();
        for start in LOW..=HIGH {
            if start.rem_euclid(12) != order[0].rem_euclid(12) {
                continue;
            }
            let mut v = vec![start];
            for &pc in &order[1..] {
                let last = *v.last().unwrap();
                v.push(last + 1 + (pc - (last + 1)).rem_euclid(12));
            }
            if *v.last().unwrap() > HIGH + 4 {
                continue;
            }
            let cost = movement(&v, prev);
            if best.as_ref().is_none_or(|b| cost < b.0) {
                best = Some((cost, v));
            }
        }
    }
    spread(best.map(|b| b.1).unwrap_or_default(), wide)
}

/// How far a voicing moves from the last: each note's distance to the
/// nearest note of the previous chord.
fn movement(v: &[i32], prev: &[i32]) -> i32 {
    v.iter().map(|&a| prev.iter().map(|&b| (a - b).abs()).min().unwrap_or(0)).sum::<i32>() + (v.len() as i32 - prev.len() as i32).abs() * 2
}

/// A wide voicing: every other note up an octave (drop-2 inverted).
fn spread(mut v: Vec<i32>, wide: bool) -> Vec<i32> {
    if wide && v.len() >= 3 {
        v[1] += 12;
        v.sort();
    }
    v
}

/// The chord being held, shared with the audio thread.
#[derive(Clone, Default)]
pub struct Held {
    pub notes: Vec<u8>,
    pub bass: Option<u8>,
    pub vel: u8,
    /// Bumped on every new chord, so the player knows to strike it.
    pub gen: u64,
    pub held: bool,
}

struct Shared {
    held: Mutex<Held>,
    style: AtomicUsize,
    tone: AtomicUsize,
    strum_ms: AtomicF32,
    tempo: AtomicF32,
    route: Arc<AtomicUsize>,
    played: AtomicU64,
    /// Notes the player has sounding or queued (so the app stays awake to release them).
    busy: AtomicUsize,
}

enum Out {
    On(u8, u8),
    Off(u8),
}

/// Plays the held chord, timed to the sample: strums, arpeggios, pulses.
struct Player {
    s: Arc<Shared>,
    notes: NoteOut,
    /// V/Oct Out, Gate Out, Trig Out: follows `notes`.
    cv: Option<crate::note_bus::NoteCv>,
    /// (samples from now, what to do)
    queue: Vec<(u32, Out)>,
    sounding: Vec<u8>,
    gen: u64,
    chord: Held,
    arp_i: usize,
    arp_dir: i32,
    until: u32,
    sr: f32,
}

impl Player {
    fn release_all(&mut self) {
        for n in std::mem::take(&mut self.sounding) {
            self.queue.push((0, Out::Off(n)));
        }
    }

    fn strike(&mut self, delay: u32) {
        let style = self.s.style.load(Ordering::Relaxed) % STYLES.len();
        let gap = (self.s.strum_ms.get() * 0.001 * self.sr) as u32;
        let mut all: Vec<u8> = self.chord.bass.into_iter().collect();
        all.extend(self.chord.notes.iter().copied());
        match style {
            0 | 4 => {
                for &n in &all {
                    self.queue.push((delay, Out::On(n, self.chord.vel)));
                }
            }
            1 => {
                for (k, &n) in all.iter().enumerate() {
                    self.queue.push((delay + k as u32 * gap, Out::On(n, self.chord.vel.saturating_sub(k as u8 * 4).max(20))));
                }
            }
            _ => {
                if let Some(b) = self.chord.bass {
                    self.queue.push((delay, Out::On(b, self.chord.vel)));
                }
            }
        }
    }

    fn eighth(&self) -> u32 {
        (60.0 / self.s.tempo.get().max(30.0) / 2.0 * self.sr) as u32
    }
}

impl Extra for Player {
    fn block(&mut self, frames: usize, sr: f32) {
        self.sr = sr;
        self.notes.advance(frames as u32);
        if let Some(cv) = self.cv.as_mut() {
            cv.process(frames, sr);
        }
        let Ok(h) = self.s.held.try_lock() else { return };
        if h.gen != self.gen {
            self.gen = h.gen;
            self.chord = h.clone();
            drop(h);
            self.release_all();
            self.queue.retain(|q| matches!(q.1, Out::Off(_)));
            self.arp_i = 0;
            self.arp_dir = 1;
            self.until = 0;
            if self.chord.held {
                self.strike(0);
                self.until = self.eighth();
            }
        } else if !h.held && self.chord.held {
            self.chord.held = false;
            drop(h);
            self.queue.retain(|q| matches!(q.1, Out::Off(_)));
            self.release_all();
        }
    }

    fn poll(&mut self, out: &mut Vec<Ev>) {
        // Arpeggios and pulses: one event an eighth note.
        let style = self.s.style.load(Ordering::Relaxed) % STYLES.len();
        if self.chord.held && style >= 2 && !self.chord.notes.is_empty() {
            if self.until == 0 {
                let notes = &self.chord.notes;
                if style == 4 {
                    let prev: Vec<u8> = self.sounding.iter().copied().filter(|n| notes.contains(n)).collect();
                    for n in prev {
                        self.queue.push((0, Out::Off(n)));
                    }
                    self.sounding.retain(|n| !notes.contains(n));
                    for &n in notes.clone().iter() {
                        self.queue.push((1, Out::On(n, self.chord.vel.saturating_sub(15))));
                    }
                } else {
                    let n = notes[self.arp_i.min(notes.len() - 1)];
                    let prev: Vec<u8> = self.sounding.iter().copied().filter(|x| notes.contains(x)).collect();
                    for p in prev {
                        self.queue.push((0, Out::Off(p)));
                    }
                    self.sounding.retain(|x| !notes.contains(x));
                    self.queue.push((1, Out::On(n, self.chord.vel)));
                    let len = notes.len() as i32;
                    if style == 2 {
                        self.arp_i = ((self.arp_i as i32 + 1) % len) as usize;
                    } else {
                        let next = self.arp_i as i32 + self.arp_dir;
                        if next < 0 || next >= len {
                            self.arp_dir = -self.arp_dir;
                        }
                        self.arp_i = (self.arp_i as i32 + self.arp_dir).clamp(0, len - 1) as usize;
                    }
                }
                self.until = self.eighth();
            } else {
                self.until -= 1;
            }
        }
        let internal = self.s.route.load(Ordering::Relaxed) == INTERNAL;
        self.s.busy.store(self.sounding.len() + self.queue.len(), Ordering::Relaxed);
        let tone = TONES[self.s.tone.load(Ordering::Relaxed) % TONES.len()];
        let mut k = 0;
        while k < self.queue.len() {
            if self.queue[k].0 == 0 {
                let (_, o) = self.queue.remove(k);
                match o {
                    Out::On(n, v) => {
                        if internal {
                            out.push(Ev::Note(Note::new(tone, n as f32).vel(v as f32 / 127.0).held(n as u32).pan((n as f32 - 64.0) / 30.0)));
                            self.notes.mirror_on(n, v);
                        } else {
                            self.notes.note_on(n, v);
                        }
                        self.sounding.push(n);
                        self.s.played.fetch_add(1, Ordering::Relaxed);
                    }
                    Out::Off(n) => {
                        out.push(Ev::Off(n as u32));
                        self.notes.note_off(n);
                    }
                }
            } else {
                self.queue[k].0 -= 1;
                k += 1;
            }
        }
    }

    fn frame(&mut self, _sr: f32) -> (f32, f32) {
        (0.0, 0.0)
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Row {
    /// The chord of the key (I..bVII) that the pads would play.
    Chord,
    /// A chord type that stays on (7th, sus4...) so no pad needs holding.
    Type,
    /// One of four progression slots; each remembers a chord and type.
    Slot,
    Plays,
    Sound,
    Key,
    Mode,
    Style,
    Strum,
    Tempo,
    Bass,
    /// A setting of the instrument Plays points at, listed under Plays.
    InstSetting(usize),
}
const ROWS: [Row; 11] = [Row::Chord, Row::Type, Row::Slot, Row::Plays, Row::Sound, Row::Key, Row::Mode, Row::Style, Row::Strum, Row::Tempo, Row::Bass];

pub struct Chordsmith {
    sound: Sound,
    s: Arc<Shared>,
    route: NoteRoute,
    notes: Option<NoteOut>,
    cv_plan: Option<crate::note_bus::NoteCvPlan>,
    key: i32,
    minor: bool,
    bass: usize,
    row: usize,
    prev_pads: [bool; 16],
    touch_pads: [bool;16],
    voicing: Vec<i32>,
    pub current: Option<(usize, [bool; 8], String)>,
    /// The chord the Chord row points at (degree), and the latched type.
    sel: usize,
    latch: usize,
    /// Progression: (degree, type) per slot, and the slot in use.
    slots: [(usize, usize); 4],
    slot: usize,
    /// Ticks left of a short preview after a chord is changed with the D-pad.
    audition: u32,
}

impl Chordsmith {
    /// Gives it `V/Oct Out`, `Gate Out` and `Trig Out` (declared by `create`).
    pub fn with_cv(mut self, plan: crate::note_bus::NoteCvPlan) -> Chordsmith {
        self.cv_plan = Some(plan);
        self
    }

    pub fn new(sound: Sound, notes: Option<Arc<NoteBus>>) -> Chordsmith {
        let (route, out) = NoteRoute::new(notes, NAME, "chordsmith", true);
        let s = Arc::new(Shared { held: Mutex::new(Held::default()), style: AtomicUsize::new(1), tone: AtomicUsize::new(0), strum_ms: AtomicF32::new(22.0), tempo: AtomicF32::new(100.0), route: out.route_handle(), played: AtomicU64::new(0), busy: AtomicUsize::new(0) });
        sound.set_reverb(0.25);
        Chordsmith { sound, s, route, notes: Some(out), cv_plan: None, key: 0, minor: false, bass: 1, row: 0, prev_pads: [false; 16], touch_pads:[false;16], voicing: Vec::new(), current: None, sel: 0, latch: 0, slots: DEFAULT_SLOTS, slot: 0, audition: 0 }
    }

    /// Plays degree `d` with `mods`.
    pub fn press(&mut self, d: usize, mods: [bool; 8]) {
        let (root, iv) = build(self.key, self.minor, d, mods);
        let pcs: Vec<i32> = iv.iter().map(|i| root + i).collect();
        let v = voice(&pcs, &self.voicing, mods[7]);
        self.voicing = v.clone();
        let label = name(root, &iv, mods);
        let bass_pc = if mods[6] { root + 7 } else { root };
        let bass = match self.bass {
            0 => None,
            b => Some((36 + (bass_pc - 36).rem_euclid(12) + if b == 2 { -12 } else { 0 }).clamp(24, 60) as u8),
        };
        let mut h = self.s.held.lock().unwrap();
        h.notes = v.iter().map(|&n| n.clamp(0, 127) as u8).collect();
        h.bass = bass;
        h.vel = 100;
        h.gen += 1;
        h.held = true;
        drop(h);
        self.current = Some((d, mods, label));
    }

    pub fn release(&mut self) {
        self.s.held.lock().unwrap().held = false;
        self.current = None;
        self.audition = 0;
    }

    /// The modifiers the Type row keeps on.
    fn latch_mods(&self) -> [bool; 8] {
        std::array::from_fn(|i| self.latch == i + 1)
    }

    /// Pad modifiers held now, plus the latched type.
    fn effective(&self, held: [bool; 8]) -> [bool; 8] {
        let l = self.latch_mods();
        std::array::from_fn(|i| held[i] || l[i])
    }

    /// The name of the chord the Chord and Type rows point at.
    fn selected_name(&self) -> String {
        let m = self.latch_mods();
        let (r, iv) = build(self.key, self.minor, self.sel, m);
        name(r, &iv, m)
    }

    /// Remembers the Chord and Type rows in the current slot.
    fn store_slot(&mut self) {
        self.slots[self.slot] = (self.sel, self.latch);
    }

    /// Sounds the selected chord briefly, so a change can be heard.
    fn audition_now(&mut self) {
        let m = self.latch_mods();
        self.press(self.sel, m);
        self.audition = 20;
    }

    /// After a setting that shapes the chord changes: re-strike what is
    /// held, or preview the selected chord.
    fn retrigger(&mut self) {
        match self.current.clone() {
            Some((d, m, _)) => self.press(d, m),
            None => self.audition_now(),
        }
    }

    fn label(&self, r: Row) -> String {
        match r {
            Row::InstSetting(i) => format!("  {}", self.route.settings().get(i).map_or(String::new(), |x| x.label.clone())),
            Row::Chord => "Chord".into(),
            Row::Type => "Type".into(),
            Row::Slot => "Slot".into(),
            Row::Plays => "Plays".into(),
            Row::Sound => "Sound".into(),
            Row::Key => "Key".into(),
            Row::Mode => "Mode".into(),
            Row::Style => "Style".into(),
            Row::Strum => "Strum".into(),
            Row::Tempo => "Tempo".into(),
            Row::Bass => "Bass".into(),
        }
    }

    /// The menu: ROWS, with the settings of the instrument Plays points at
    /// listed right under Plays.
    fn rows(&self) -> Vec<Row> {
        let mut rows = Vec::new();
        for r in ROWS {
            rows.push(r);
            if r == Row::Plays {
                rows.extend((0..self.route.settings().len()).map(Row::InstSetting));
            }
        }
        rows
    }

    fn value(&self, r: Row) -> String {
        match r {
            Row::InstSetting(i) => self.route.settings().get(i).map_or(String::new(), |x| x.value.clone()),
            Row::Chord => format!("{} {}", self.numeral(self.sel), self.selected_name()),
            Row::Type => TYPE_NAMES[self.latch].into(),
            Row::Slot => format!("{} of {}", self.slot + 1, self.slots.len()),
            Row::Plays => self.route.label(),
            Row::Sound => TONES[self.s.tone.load(Ordering::Relaxed) % TONES.len()].name().into(),
            Row::Key => kit::note_name(self.key).into(),
            Row::Mode => if self.minor { "minor".into() } else { "major".into() },
            Row::Style => STYLES[self.s.style.load(Ordering::Relaxed) % STYLES.len()].into(),
            Row::Strum => format!("{:.0} ms", self.s.strum_ms.get()),
            Row::Tempo => format!("{:.0} bpm", self.s.tempo.get()),
            Row::Bass => ["off", "low", "lower"][self.bass].into(),
        }
    }

    fn numeral(&self, d: usize) -> String {
        if !self.minor {
            return NUMERALS[d].into();
        }
        ["i", "ii°", "III", "iv", "v", "VI", "VII", "bVII"][d].into()
    }
}

impl Chordsmith {
    /// One step of a row, by a knob or a dial.
    fn edit_row(&mut self, r: Row, delta: i32) {
        if delta == 0 {
            return;
        }
        let d = delta.signum();
        let bump = |a: &AtomicUsize, n: usize| a.store((a.load(Ordering::Relaxed) as i32 + d).rem_euclid(n as i32) as usize, Ordering::Relaxed);
        match r {
            Row::InstSetting(i) => self.route.adjust(i, d),
            Row::Chord => {
                self.sel = (self.sel as i32 + d).rem_euclid(8) as usize;
                self.store_slot();
                self.audition_now();
            }
            Row::Type => {
                self.latch = (self.latch as i32 + d).rem_euclid(TYPE_NAMES.len() as i32) as usize;
                self.store_slot();
                self.audition_now();
            }
            Row::Slot => {
                self.slot = (self.slot as i32 + d).rem_euclid(self.slots.len() as i32) as usize;
                (self.sel, self.latch) = self.slots[self.slot];
                self.audition_now();
            }
            Row::Plays => self.route.step(d),
            Row::Sound => {
                bump(&self.s.tone, TONES.len());
                self.retrigger();
            }
            Row::Key => {
                self.key = (self.key + d).rem_euclid(12);
                crate::song_key::adopt(self.key, self.minor);
                self.voicing.clear();
                self.retrigger();
            }
            Row::Mode => {
                self.minor = !self.minor;
                crate::song_key::adopt(self.key, self.minor);
                self.voicing.clear();
                self.retrigger();
            }
            Row::Style => {
                bump(&self.s.style, STYLES.len());
                self.retrigger();
            }
            Row::Strum => {
                self.s.strum_ms.set((self.s.strum_ms.get() + d as f32 * 4.0).clamp(4.0, 120.0));
                self.retrigger();
            }
            Row::Tempo => {
                self.s.tempo.set((self.s.tempo.get() + d as f32 * 2.0).clamp(40.0, 220.0));
                self.retrigger();
            }
            Row::Bass => {
                self.bass = (self.bass as i32 + d).rem_euclid(3) as usize;
                self.retrigger();
            }
        }
    }

    /// The four dials of the screen: what shapes how a chord is played.
    fn dial_rows() -> [Row; 4] {
        [Row::Style, Row::Strum, Row::Tempo, Row::Bass]
    }

    fn dial_norm(&self, r: Row) -> f32 {
        match r {
            Row::Style => self.s.style.load(Ordering::Relaxed) as f32 / (STYLES.len() - 1) as f32,
            Row::Strum => (self.s.strum_ms.get() - 4.0) / 116.0,
            Row::Tempo => (self.s.tempo.get() - 40.0) / 180.0,
            Row::Bass => self.bass as f32 / 2.0,
            _ => 0.0,
        }
    }
}

/// Pad index (row 0 top) -> degree, for the bottom two rows.
fn pad_degree(p: usize) -> Option<usize> {
    match p {
        8..=15 => Some(if p >= 12 { p - 12 } else { p - 4 }),
        _ => None,
    }
}

impl App for Chordsmith {
    fn wants_fullscreen(&self) -> bool {
        true
    }
    fn needs_background_audio(&self) -> bool {
        self.route.external() && (self.current.is_some() || self.s.busy.load(Ordering::Relaxed) > 0)
    }
    fn instrument_settings(&self) -> Vec<crate::app::Setting> {
        ROWS.iter().map(|r| crate::app::Setting { label: self.label(*r), value: self.value(*r) }).collect()
    }
    fn adjust_setting(&mut self, index: usize, delta: i32) {
        if let Some(r) = ROWS.get(index).copied() {
            self.edit_row(r, delta);
        }
    }
    fn slint_extra(&mut self) -> SlintExtra {
        // The Rove screen: the chord on a keyboard (its notes lit, the root in
        // the accent), the four dials that shape how it plays.
        let focus = self.rows().get(self.row).copied();
        let dials = Self::dial_rows()
            .iter()
            .map(|r| crate::app::PlayDial { label: self.label(*r), value: self.value(*r), norm: self.dial_norm(*r).clamp(0.0, 1.0), knob: if focus == Some(*r) { 2 } else { 0 } })
            .collect();
        let chord = self.current.as_ref().map(|c| c.2.clone());
        let shown = chord.clone().unwrap_or_else(|| self.selected_name());
        let root = self.current.as_ref().map(|c| build(self.key, self.minor, c.0, c.1).0);
        SlintExtra::Rove(crate::app::RoveExtra {
            graph: 39,
            curve: self.voicing.iter().map(|n| [*n as f32, 1.0]).collect(),
            curve_hi: [root.map(|r| r as f32).unwrap_or(-1.0), -1.0],
            kicker: format!("CHORD INSTRUMENT \u{B7} SLOT {}/{}", self.slot + 1, self.slots.len()),
            title: shown,
            layer: "CHORDS".into(),
            tag_left: format!("{} {}", kit::note_name(self.key), if self.minor { "MINOR" } else { "MAJOR" }).to_uppercase(),
            tag_right: format!("PLAYS {}", self.value(Row::Plays)).to_uppercase(),
            dials,
            footer: format!("{} \u{B7} {}", self.value(Row::Sound), self.value(Row::Style)),
            level: if self.current.is_some() { 1.0 } else { 0.0 },
            level_text: chord.map(|_| format!("{} NOTES", self.voicing.len())).unwrap_or_default(),
            ..Default::default()
        })
    }
    fn slint_selected(&self)->usize {self.row}
    fn slint_pointer_pick(&mut self,x:f32,y:f32){
        let p=y.round() as usize;
        if p<16 {if x==3002. {self.touch_pads[p]=true;}else if x==3003. {self.touch_pads[p]=false;}}
    }
    fn slint_rows(&self) -> Vec<(String, String, bool)> {
        self.rows().iter().map(|r| (self.label(*r), self.value(*r), false)).collect()
    }
    fn slint_row_shapes(&self) -> Vec<crate::app::RowShape> {
        use crate::app::RowShape;
        // Rows an instrument lists under Plays (InstSetting) are another app's: they take the ranges it published.
        let mut shapes: Vec<RowShape> = self.rows().iter().map(|r| match r {
            Row::Style | Row::Strum | Row::Tempo => RowShape::Slider(self.dial_norm(*r).clamp(0.0, 1.0)),
            Row::Bass => RowShape::choice(self.bass, 3),
            Row::Mode => RowShape::choice(self.minor as usize, 2),
            Row::Type => RowShape::choice(self.latch, TYPE_NAMES.len()),
            Row::Key => RowShape::choice(self.key as usize % 12, 12),
            Row::Sound => RowShape::choice(self.s.tone.load(Ordering::Relaxed) % TONES.len(), TONES.len()),
            _ => RowShape::from_text(&self.value(*r), false),
        }).collect();
        crate::app::place_route_shapes(&mut shapes, &self.slint_rows(), &self.route.labelled_shapes());
        shapes
    }
    fn on_enter(&mut self) {
        // Nothing carried over from the last visit: no stale pad edges, no held chord.
        self.touch_pads = [false; 16];
        self.prev_pads = [false; 16];
        self.release();
    }
    fn on_exit(&mut self) {
        self.touch_pads=[false;16];
        self.prev_pads = [false; 16];
        self.release();
    }
    fn grid_led_overlay(&self) -> [PadColor; 16] {
        std::array::from_fn(|p| match pad_degree(p) {
            Some(d) if self.current.as_ref().is_some_and(|c| c.0 == d) => PadColor::Red,
            Some(0) | Some(2) | Some(5) => PadColor::Green,
            Some(1) | Some(3) => PadColor::Blue,
            Some(_) => PadColor::Yellow,
            None => if self.prev_pads[p] { PadColor::Red } else { PadColor::Off },
        })
    }

    fn tick(&mut self, input: &Input) {
        // The song key is this app's key while it is on (changing Key or Mode here changes the song key).
        if let Some((key, minor)) = crate::song_key::follow() {
            if (self.key, self.minor) != (key, minor) {
                self.key = key;
                self.minor = minor;
                self.voicing.clear();
            }
        }
        let mut touched=input.clone();
        for i in 0..16 {touched.grid[i]|=self.touch_pads[i];}
        let input=&touched;
        let mods: [bool; 8] = self.effective(std::array::from_fn(|i| input.grid[i]));
        // The bottom row is degrees 1-4 (I..IV), the row above 5-8.
        let mut newest = None;
        for p in 8..16 {
            if input.grid[p] && !self.prev_pads[p] {
                newest = pad_degree(p);
            }
        }
        let pad_held = (8..16).any(|p| input.grid[p]);
        if let Some(d) = newest {
            self.sel = d;
            self.store_slot();
            self.audition = 0;
            self.press(d, mods);
        } else if let Some((d, m, _)) = self.current.clone() {
            let d_held = (8..16).any(|p| input.grid[p] && pad_degree(p) == Some(d));
            if d_held {
                // Changing modifiers while a chord is held changes the chord.
                if m != mods {
                    self.press(d, mods);
                }
            } else if let Some(o) = (8..16).rev().filter(|&p| input.grid[p]).find_map(pad_degree) {
                // The newest pad let go while an older one is still down: that one sounds.
                self.sel = o;
                self.store_slot();
                self.press(o, mods);
            }
        }
        if self.audition > 0 {
            self.audition -= 1;
            if self.audition == 0 && !pad_held {
                self.release();
            }
        } else if self.current.is_some() && !pad_held {
            self.release();
        }
        self.prev_pads = input.grid;
        if input.navigation_steps != 0 {
            self.row = (self.row as i32 + input.navigation_steps).clamp(0, self.rows().len() as i32 - 1) as usize;
        }
        if input.knob2 != 0 {
            let rows = self.rows();
            let r = rows[self.row.min(rows.len() - 1)];
            self.edit_row(r, input.knob2);
        }
    }

    fn draw(&mut self, fb: &mut FrameBuffer) {
        let bg = kit::rgb(20,24,38);
        let panel = kit::rgb(38,46,68);
        let dim = kit::rgb(166,184,207);
        let ink = kit::rgb(255,210,137);
        kit::clear(fb, bg);
        kit::rect(fb, 0, 0, 640, 30, panel);
        kit::text(fb, NAME, 12, 7, Size2::Medium, kit::WHITE, -1);
        kit::text(fb, &format!("{} {}", kit::note_name(self.key), if self.minor { "minor" } else { "major" }), 630, 9, Size2::Small, dim, 1);
        // Settings.
        let rows = self.rows();
        // Eight rows fit; scroll to keep the selected one in view.
        let first = self.row.saturating_sub(7).min(rows.len().saturating_sub(8));
        for (n, r) in rows.iter().enumerate().skip(first).take(8) {
            let i = n;
            let y = 38 + (n - first) as i32 * 28;
            let sel = i == self.row;
            kit::round_rect(fb, 8, y, 200, 25, 6, if sel { kit::blend(panel, ink, 0.16) } else { panel });
            if sel {kit::round_rect(fb,8,y+4,3,17,1,ink);}
            kit::text(fb, &self.label(*r), 16, y + 6, Size2::Small, if sel { kit::WHITE } else { dim }, -1);
            let v: String = self.value(*r).chars().take(16).collect();
            kit::text(fb, &v, 200, y + 6, Size2::Small, ink, 1);
        }
        // The chord.
        kit::round_rect(fb, 218, 38, 414, 110, 12, panel);
        match &self.current {
            Some((d, _, label)) => {
                kit::text(fb, label, 330, 54, Size2::Huge, kit::WHITE, 0);
                kit::text(fb, &self.numeral(*d), 540, 64, Size2::Large, ink, 0);
            }
            None => {
                kit::text(fb, &self.selected_name(), 330, 54, Size2::Huge, dim, 0);
                kit::text(fb, &self.numeral(self.sel), 540, 64, Size2::Large, dim, 0);
            }
        }
        // A keyboard with the voicing on it, C3 to C6.
        let (kx, ky) = (226, 156);
        let held = self.s.held.lock().unwrap().clone();
        let on = |n: i32| held.held && (held.notes.contains(&(n as u8)) || held.bass == Some(n as u8));
        let whites: Vec<i32> = (36..=84).filter(|n| ![1, 3, 6, 8, 10].contains(&(n % 12))).collect();
        let w = 398 / whites.len() as i32;
        for (k, &n) in whites.iter().enumerate() {
            kit::rect(fb, kx + k as i32 * w, ky, w - 1, 52, if on(n) { ink } else { kit::rgb(220, 220, 225) });
        }
        for (k, &n) in whites.iter().enumerate() {
            if [0, 2, 5, 7, 9].contains(&(n % 12)) && n < 84 {
                let b = n + 1;
                kit::rect(fb, kx + k as i32 * w + w * 2 / 3, ky, w * 2 / 3, 32, if on(b) { kit::rgb(200, 140, 60) } else { kit::rgb(30, 30, 36) });
            }
        }
        // The pads: modifiers above, chords below.
        for p in 0..16 {
            let x = 226 + (p as i32 % 4) * 100;
            let y = 218 + (p as i32 / 4) * 24;
            let (label, c) = match pad_degree(p) {
                Some(d) => {
                    let (root, iv) = build(self.key, self.minor, d, [false; 8]);
                    (format!("{} {}", self.numeral(d), name(root, &iv, [false; 8])), if self.current.as_ref().is_some_and(|c| c.0 == d) { ink } else { kit::blend(panel, kit::WHITE, 0.12) })
                }
                None => (MOD_NAMES[p].to_string(), if self.prev_pads[p] { kit::rgb(120, 170, 240) } else { panel }),
            };
            kit::round_rect(fb, x, y, 96, 21, 5, c);
            kit::text(fb, &label, x + 48, y + 4, Size2::Small, kit::WHITE, 0);
        }
        // The progression: four slots, the one in use lit.
        for (i, (d, l)) in self.slots.iter().enumerate() {
            let m = if *l > 0 { std::array::from_fn(|k| k + 1 == *l) } else { [false; 8] };
            let (r, iv) = build(self.key, self.minor, *d, m);
            let x = 226 + i as i32 * 100;
            kit::round_rect(fb, x, 124, 96, 17, 5, if i == self.slot { ink } else { panel });
            kit::text(fb, &format!("{} {}", i + 1, name(r, &iv, m)), x + 48, 127, Size2::Small, if i == self.slot { bg } else { dim }, 0);
        }
        kit::footer(fb, "Pads: play chords   up/down: Chord, Type, Slot, settings   left/right: change", panel, dim);
    }

    fn audio_processor(&mut self) -> Option<Box<dyn crate::audio::AudioProcessor>> {
        let notes = self.notes.take().unwrap_or_else(NoteOut::detached);
        let cv = self.cv_plan.as_ref().and_then(|plan| plan.follow(vec![notes.tap_handle()]));
        let player = Player { s: Arc::clone(&self.s), notes, cv, queue: Vec::with_capacity(32), sounding: Vec::with_capacity(16), gen: 0, chord: Held::default(), arp_i: 0, arp_dir: 1, until: 0, sr: 48_000.0 };
        Some(self.sound.processor(None, Some(Box::new(player))))
    }
}

pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    let modbus: Arc<crate::modbus::ModBus> = ctx.get();
    let mixer: Arc<crate::mixer_bus::MixerBus> = ctx.get();
    let bus: Arc<crate::audio_bus::AudioBus> = ctx.get();
    let plan = crate::note_bus::NoteCvPlan::declare(&modbus, "chordsmith", NAME);
    Box::new(Chordsmith::new(Sound::new(NAME, &modbus, &mixer, &bus), ctx.try_get()).with_cv(plan))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::apps::kids_kit::tests::{energy, render};

    fn named(d: usize, mods: [bool; 8]) -> String {
        let (r, iv) = build(0, false, d, mods);
        name(r, &iv, mods)
    }

    #[test]
    fn native_harmony_pads_play_release_and_preserve_row_selection() {
        let mut c=Chordsmith::new(Sound::detached(),None);
        let mut processor=c.audio_processor().unwrap();
        c.slint_pointer_pick(3002.,12.);c.tick(&Input::default());
        let SlintExtra::Rove(view)=c.slint_extra() else {panic!("the Rove screen")};
        assert_eq!(view.dials.len(),4);assert_eq!(view.graph,39);
        assert!(c.current.is_some());assert!(!view.curve.is_empty(),"the chord's notes are on the keys");
        assert!(energy(&render(&mut processor,20))>0.001);
        c.tick(&Input{navigation_steps:2,..Default::default()});assert_eq!(c.slint_selected(),2);
        c.slint_pointer_pick(3003.,12.);c.tick(&Input::default());assert!(c.current.is_none());
        c.slint_pointer_pick(3002.,12.);c.on_exit();c.tick(&Input::default());assert!(c.current.is_none());
    }

    #[test]
    fn the_degree_pads_name_the_chords_of_c_major() {
        let n: Vec<String> = (0..8).map(|d| named(d, [false; 8])).collect();
        assert_eq!(n, ["C", "Dm", "Em", "F", "G", "Am", "Bdim", "Bb"]);
        let mut m = [false; 8];
        m[0] = true;
        assert_eq!(named(4, m), "G7");
        assert_eq!(named(0, m), "Cmaj7");
        assert_eq!(named(5, m), "Am7");
        let mut sus = [false; 8];
        sus[1] = true;
        assert_eq!(named(4, sus), "Gsus4");
        let mut flip = [false; 8];
        flip[3] = true;
        assert_eq!(named(3, flip), "Fm", "the borrowed iv");
        let mut power = [false; 8];
        power[5] = true;
        assert_eq!(named(0, power), "C5");
        let (r, iv) = build(9, true, 0, [false; 8]);
        assert_eq!(name(r, &iv, [false; 8]), "Am", "A minor's i");
    }

    #[test]
    fn progressions_are_voice_led() {
        // C F G C: no voice should leap; a pianist moves at most a few
        // semitones per finger.
        let mut prev: Vec<i32> = Vec::new();
        for d in [0, 3, 4, 0, 5, 1, 4] {
            let (root, iv) = build(0, false, d, [false; 8]);
            let pcs: Vec<i32> = iv.iter().map(|i| root + i).collect();
            let v = voice(&pcs, &prev, false);
            assert!(v.iter().all(|&n| (LOW..=HIGH + 4).contains(&n)), "{v:?}");
            if !prev.is_empty() {
                assert!(movement(&v, &prev) <= 6, "{prev:?} -> {v:?}");
            }
            let mut pc: Vec<i32> = v.iter().map(|n| n % 12).collect();
            pc.sort();
            let mut want: Vec<i32> = pcs.iter().map(|n| n.rem_euclid(12)).collect();
            want.sort();
            assert_eq!(pc, want, "the right notes");
            prev = v;
        }
    }

    #[test]
    fn a_strum_starts_each_string_a_little_later() {
        let mut c = Chordsmith::new(Sound::detached(), None);
        c.sound.set_reverb(0.0);
        c.s.style.store(1, Ordering::Relaxed);
        c.s.strum_ms.set(40.0);
        let mut p = c.audio_processor().unwrap();
        c.press(0, [false; 8]);
        // 40 ms per string: after one block (10.7 ms) only the bass has
        // started.
        render(&mut p, 1);
        assert_eq!(c.s.played.load(Ordering::Relaxed), 1);
        render(&mut p, 20);
        assert_eq!(c.s.played.load(Ordering::Relaxed), 4, "bass + three notes");
        assert!(energy(&render(&mut p, 10)) > 1e-4);
        c.release();
        render(&mut p, 60);
        assert!(energy(&render(&mut p, 10)) < 1e-7, "released");
    }

    #[test]
    fn an_arpeggio_plays_one_note_an_eighth() {
        let mut c = Chordsmith::new(Sound::detached(), None);
        c.s.style.store(2, Ordering::Relaxed);
        c.s.tempo.set(120.0); // an eighth = 0.25 s = 12000 samples
        let mut p = c.audio_processor().unwrap();
        c.press(5, [false; 8]);
        render(&mut p, 1);
        let first = c.s.played.load(Ordering::Relaxed);
        render(&mut p, 94); // ~1 s: four more eighths
        let after = c.s.played.load(Ordering::Relaxed);
        assert!((4..=5).contains(&(after - first)), "{first} -> {after}");
    }

    #[test]
    fn it_plays_another_app() {
        let bus = Arc::new(NoteBus::new());
        let inbox = bus.register_instrument("plaits", "Plaits").unwrap();
        let mut c = Chordsmith::new(Sound::detached(), Some(Arc::clone(&bus)));
        while c.route.label() != "Plaits" {
            c.route.step(1);
        }
        c.s.style.store(0, Ordering::Relaxed);
        let mut p = c.audio_processor().unwrap();
        let pad = |i: usize| Input { grid: std::array::from_fn(|g| g == i), ..Default::default() };
        c.tick(&pad(12)); // I
        render(&mut p, 2);
        assert!(inbox.any_held());
        c.tick(&Input::default());
        render(&mut p, 2);
        assert!(!inbox.any_held(), "let go, notes off");
        let mut fb = FrameBuffer::new();
        c.draw(&mut fb);
    }

    fn patched() -> (Arc<NoteBus>, Arc<crate::note_bus::NoteInboxRef>, Chordsmith, Box<dyn crate::audio::AudioProcessor>) {
        let bus = Arc::new(NoteBus::new());
        let inbox = bus.register_instrument("plaits", "Plaits").unwrap();
        let mut c = Chordsmith::new(Sound::detached(), Some(Arc::clone(&bus)));
        while c.route.label() != "Plaits" {
            c.route.step(1);
        }
        c.s.style.store(0, Ordering::Relaxed);
        let p = c.audio_processor().unwrap();
        (bus, inbox, c, p)
    }

    fn held_notes(inbox: &crate::note_bus::NoteInboxRef) -> Vec<usize> {
        let mut v = crate::note_bus::NoteView::default();
        inbox.poll(&mut v);
        (0..128).filter(|&n| v.keys[n] != 0).collect()
    }

    fn pad(i: usize) -> Input {
        Input { grid: std::array::from_fn(|g| g == i), ..Default::default() }
    }

    fn right(n: i32) -> Input {
        Input { knob2: n, nav_x: n, ..Default::default() }
    }

    #[test]
    fn dpad_right_on_the_play_view_changes_the_chord_and_it_reaches_the_patched_instrument() {
        let (_bus, inbox, mut c, mut p) = patched();
        assert_eq!(c.slint_selected(), 0, "it opens on the Chord row");
        assert_eq!(c.value(Row::Chord), "I C");
        c.tick(&right(1));
        assert_eq!(c.value(Row::Chord), "ii Dm");
        render(&mut p, 2);
        let SlintExtra::Rove(v) = c.slint_extra() else { panic!() };
        assert_eq!(v.title.as_str(), "Dm", "the big name follows");
        let notes = held_notes(&inbox);
        for pc in [2, 5, 9] {
            assert!(notes.iter().any(|n| n % 12 == pc), "Dm tone {pc} in {notes:?}");
        }
        for _ in 0..25 {
            c.tick(&Input::default());
        }
        render(&mut p, 2);
        assert!(!inbox.any_held(), "the preview lets go by itself");
    }

    #[test]
    fn the_type_row_latches_a_modifier_and_pads_use_it() {
        let (_bus, inbox, mut c, mut p) = patched();
        c.tick(&Input { navigation_steps: 1, ..Default::default() });
        assert_eq!(c.slint_selected(), 1);
        c.tick(&right(1));
        assert_eq!(c.value(Row::Type), "7th");
        assert_eq!(c.value(Row::Chord), "I Cmaj7");
        for _ in 0..25 {
            c.tick(&Input::default());
        }
        c.tick(&pad(15)); // IV
        render(&mut p, 2);
        assert_eq!(c.current.as_ref().unwrap().2, "Fmaj7");
        assert_eq!(held_notes(&inbox).len(), 5, "bass and four notes");
    }

    #[test]
    fn the_slot_row_cycles_a_progression_and_pads_write_into_the_slot() {
        let (_bus, _inbox, mut c, _p) = patched();
        c.tick(&Input { navigation_steps: 2, ..Default::default() });
        assert_eq!(c.slint_selected(), 2);
        let mut seen = Vec::new();
        for _ in 0..4 {
            c.tick(&right(1));
            seen.push(c.selected_name());
        }
        assert_eq!(seen, ["Am", "F", "G", "C"], "I vi IV V, wrapping");
        c.tick(&right(-1)); // slot 4: V
        for _ in 0..25 {
            c.tick(&Input::default());
        }
        c.tick(&pad(13)); // II
        c.tick(&Input::default());
        c.tick(&right(1)); // away to slot 1
        c.tick(&right(-1)); // and back
        assert_eq!(c.selected_name(), "Dm", "the pad changed this slot");
    }

    #[test]
    fn changing_key_mode_or_bass_while_holding_a_chord_re_strikes_it_without_hanging_notes() {
        let (_bus, inbox, mut c, mut p) = patched();
        c.tick(&pad(12));
        render(&mut p, 2);
        let before = held_notes(&inbox);
        let key_row = c.rows().iter().position(|r| *r == Row::Key).unwrap();
        c.row = key_row;
        let hold = pad(12);
        c.tick(&Input { knob2: 1, nav_x: 1, ..hold.clone() });
        render(&mut p, 3);
        let mut view = crate::note_bus::NoteView::default();
        inbox.poll(&mut view);
        inbox.poll(&mut view); // the second look drops notes struck and released in between
        let after: Vec<usize> = (0..128).filter(|&n| view.keys[n] != 0).collect();
        assert_ne!(before, after, "the new key sounds");
        assert_eq!(c.current.as_ref().unwrap().2, "C#");
        assert_eq!(after.len(), before.len(), "the old chord was released: {before:?} -> {after:?}");
        c.tick(&Input::default());
        render(&mut p, 3);
        assert!(!inbox.any_held());
    }

    #[test]
    fn letting_go_of_the_newest_pad_plays_the_one_still_held() {
        let mut c = Chordsmith::new(Sound::detached(), None);
        c.tick(&pad(12));
        let mut both = pad(12);
        both.grid[13] = true;
        c.tick(&both);
        assert_eq!(c.current.as_ref().unwrap().0, 1);
        c.tick(&pad(12));
        assert_eq!(c.current.as_ref().unwrap().0, 0, "I again");
        c.tick(&Input::default());
        assert!(c.current.is_none());
    }

    #[test]
    fn a_held_midi_key_does_not_hang_a_chord() {
        let mut c = Chordsmith::new(Sound::detached(), None);
        c.tick(&pad(12));
        let mut i = Input::default();
        i.midi_keys.0[60] = 90;
        c.tick(&i);
        assert!(c.current.is_none());
    }

    #[test]
    fn leaving_the_app_releases_the_patched_instrument_and_the_app_stays_awake_until_it_has() {
        let (_bus, inbox, mut c, mut p) = patched();
        c.s.style.store(1, Ordering::Relaxed);
        c.s.strum_ms.set(120.0);
        c.tick(&pad(12));
        render(&mut p, 2);
        assert!(inbox.any_held());
        c.on_exit();
        assert!(c.needs_background_audio(), "the release has not been played yet");
        render(&mut p, 40);
        assert!(!inbox.any_held(), "no hung notes");
        assert!(!c.needs_background_audio());
        c.on_enter();
        assert!(c.current.is_none());
    }

    #[test]
    fn a_pad_held_across_leaving_does_not_leave_stale_edges() {
        let mut c = Chordsmith::new(Sound::detached(), None);
        c.tick(&pad(12));
        c.on_exit();
        c.on_enter();
        c.tick(&pad(12));
        assert!(c.current.is_some(), "the held pad is a fresh press on return");
    }

    #[test]
    fn every_row_changes_what_it_says_and_the_setting_list_matches_the_rows() {
        let (_bus, _inbox, mut c, _p) = patched();
        let settings = c.instrument_settings();
        assert_eq!(settings.len(), ROWS.len());
        for (i, r) in ROWS.iter().enumerate() {
            let before = c.value(*r);
            c.adjust_setting(i, 1);
            assert_ne!(c.value(*r), before, "{} is a dead row", c.label(*r));
            assert_eq!(c.instrument_settings()[i].value, c.value(*r));
        }
    }

    #[test]
    fn style_and_sound_rows_reach_the_note_output() {
        let (_bus, inbox, mut c, mut p) = patched();
        let sel = c.rows().iter().position(|r| *r == Row::Style).unwrap();
        c.row = sel;
        c.tick(&pad(12));
        render(&mut p, 2);
        let pad_notes = held_notes(&inbox).len();
        c.tick(&Input { knob2: -1, nav_x: -1, ..pad(12) }); // Pad -> Pulse (wraps)
        assert_eq!(c.value(Row::Style), "Pulse");
        render(&mut p, 3);
        assert_eq!(held_notes(&inbox).len(), pad_notes, "a changed style re-strikes the held chord");
    }
}
