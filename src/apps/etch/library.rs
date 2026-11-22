//! Etch's library: 24 patterns for the techniques scratch DJs have common names for.
//!
//! **The library is original.** Techniques and their names belong to the DJ community. These patterns were written for
//! Etch from a general understanding of how each technique moves the record and the fader, in Etch's own format.
//! They are not transcriptions of anyone's notation or of any book (in particular not of the TTM booklet, whose
//! notation is (c) 2000 its authors), they do not claim to match any player's routine, and nothing here was traced
//! or copied. Each entry says `origin: original`.
//!
//! Every entry is a technique (`techniques::Kind`, or two of them for a fill) and the numbers it starts with. The
//! pattern is made from them by `techniques::Tech::generate`, which is pure: the defaults here make exactly the
//! patterns the library used to hold as text (a test keeps that text and compares), and any other numbers make
//! another pattern of the same technique. A pattern is two lanes: nodes (`t:p`, beats and turns) and gates. Every one
//! begins and ends at position 0, so it repeats without a jump, and every one is checked by a test.

use super::model::*;
use super::techniques::{Kind, Tech, TechState};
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
    /// The pattern the default numbers make.
    pub pattern: Pattern,
    pub tech: Tech,
    /// The numbers it starts with, in the order of `tech.spec(i)`.
    pub defaults: Vec<f32>,
}

impl Entry {
    /// The pattern for other numbers: `base`'s name, sound, tempo and swing, with this technique's nodes and gates.
    pub fn make(&self, base: &Pattern, vals: &[f32]) -> Pattern {
        let (nodes, gates) = self.tech.generate(vals);
        let mut p = Pattern { name: base.name.clone(), sound: base.sound.clone(), bpm: base.bpm, swing: base.swing, bars: self.tech.bars(), nodes, gates };
        p.sanitise();
        p
    }
}

/// The technique state of entry `idx` at its defaults.
pub fn fresh(idx: usize) -> TechState {
    TechState { entry: idx, vals: all()[idx].defaults.clone(), edited: false }
}

/// A technique state as one line of text: `NAME|P or E|numbers`.
pub fn state_to_text(t: &TechState) -> String {
    let nums: Vec<String> = t.vals.iter().map(|v| format!("{v:.5}")).collect();
    format!("{}|{}|{}", all().get(t.entry).map_or("", |e| e.name), if t.edited { "E" } else { "P" }, nums.join(","))
}

/// The state a line of text holds (`None` when it is not one, or names no entry).
pub fn state_from_text(s: &str) -> Option<TechState> {
    let f: Vec<&str> = s.split('|').collect();
    if f.len() != 3 {
        return None;
    }
    let entry = all().iter().position(|e| e.name == f[0])?;
    let mut vals: Vec<f32> = f[2].split(',').filter(|x| !x.is_empty()).map(|x| x.parse::<f32>()).collect::<Result<_, _>>().ok()?;
    let e = &all()[entry];
    if vals.len() != e.tech.count() {
        vals = e.defaults.clone();
    }
    Some(TechState { entry, vals: e.tech.clamp_all(&vals), edited: f[1] == "E" })
}

struct Spec {
    name: &'static str,
    category: usize,
    difficulty: u8,
    description: &'static str,
    sound: &'static str,
    tech: Tech,
    defaults: Vec<f32>,
}

fn build(s: Spec) -> Entry {
    assert_eq!(s.defaults.len(), s.tech.count(), "{}: a default for every number", s.name);
    let (nodes, gates) = s.tech.generate(&s.defaults);
    let mut p = Pattern { name: s.name.to_string(), sound: s.sound.to_string(), bpm: 92, swing: 0, bars: s.tech.bars(), nodes, gates };
    p.sanitise();
    Entry { name: s.name, category: s.category, difficulty: s.difficulty, description: s.description.to_string(), origin: ORIGIN, pattern: p, tech: s.tech, defaults: s.defaults }
}

/// A fill: two of the library's patterns, the second after the first, each with its own numbers.
fn fill(name: &'static str, desc: &'static str, a: &Entry, b: &Entry, difficulty: u8) -> Entry {
    let tech = Tech::fill(a.tech.a, b.tech.a);
    let mut defaults = a.defaults.clone();
    defaults.extend_from_slice(&b.defaults);
    build(Spec { name, category: 2, difficulty, description: desc, sound: Box::leak(a.pattern.sound.clone().into_boxed_str()), tech, defaults })
}

/// The library, in the order the list shows it (BASIC, then FADER, then COMBO).
pub fn all() -> &'static [Entry] {
    static L: OnceLock<Vec<Entry>> = OnceLock::new();
    L.get_or_init(|| {
        let sp = |name, category, difficulty, description, sound, kind: Kind, defaults: &[f32]| Spec { name, category, difficulty, description, sound, tech: Tech::one(kind), defaults: defaults.to_vec() };
        let mut v: Vec<Entry> = Vec::new();
        // ---- BASIC
        v.push(build(sp("BABY", 0, 1, "Even pushes and pulls, a stroke a beat, the fader left open.", "AH", Kind::Baby, &[0.3, 4.0, 0.0, 100.0, 0.0])));
        v.push(build(sp("BABY 16THS", 0, 2, "Short quick strokes, four to a beat, the fader left open.", "AH", Kind::Baby, &[0.12, 16.0, 0.0, 100.0, 0.0])));
        v.push(build(sp("FORWARD", 0, 2, "Open on the push, shut on the pull: sound on the push only.", "AH", Kind::Push, &[0.3, 4.0, 0.0, 100.0, 0.02, 0.0, 100.0])));
        v.push(build(sp("BACKSPIN-FORWARD", 0, 3, "A push, a spin back of a turn and a half, then forward.", "AH", Kind::Backspin, &[1.4, 1.0, 1.0, 0.25, 1.0, 0.5, 0.7, 0.1, 0.1, 0.03, 0.0])));
        v.push(build(sp("TEAR", 0, 2, "Each stroke made in two halves with a stop between.", "AH", Kind::Tear, &[0.2, 0.4, 2.0, 25.0, 12.5, 25.0, 0.0, 100.0])));
        v.push(build(sp("SCRIBBLE", 0, 3, "Tiny fast shakes, thirty-two to a bar, fader open.", "AH", Kind::Shake, &[0.05, 8.0, 3.0, 0.0, 0.25, 50.0, 0.01, 0.0, 100.0])));
        v.push(build(sp("DRAG", 0, 2, "A slow pull back over three beats, then a quick catch-up.", "AH", Kind::Drag, &[0.35, 3.0, 3.9, 0.0, 0.0, 100.0])));
        v.push(build(sp("HYDROPLANE", 0, 3, "Light fast shakes that die away, fader half open.", "AH", Kind::Hydro, &[0.08, 4.0, 18.0, 50.0, 0.05, 0.0])));
        // ---- FADER
        v.push(build(sp("CHIRP", 1, 2, "A push, the fader opened for a short burst at its top.", "AH", Kind::Push, &[0.3, 4.0, 60.0, 40.0, 0.02, 0.0, 100.0])));
        v.push(build(sp("STAB", 1, 2, "The record creeps on; the fader is hit on the beat.", "STAB", Kind::Stab, &[0.55, 3.0, 0.0, 0.18, 0.0, 0.0, 0.0, 100.0])));
        v.push(build(sp("STAB 8THS", 1, 3, "The same creep with a stab on every eighth note.", "STAB", Kind::Stab, &[0.65, 3.5, 1.0, 0.18, 0.0, 0.0, 0.0, 100.0])));
        v.push(build(sp("TRANSFORMER", 1, 3, "Slow record, the fader cut on and off every eighth.", "AH", Kind::Trans, &[0.5, 2.0, 50.0, 0.0, 0.0, 0.0, 100.0])));
        v.push(build(sp("FLARE 1-CLICK", 1, 4, "The fader shuts once mid-push, so a push sounds twice.", "AH", Kind::Flare, &[0.4, 2.0, 1.0, 0.1, 0.3, 0.0, 0.0, 0.0, 100.0])));
        v.push(build(sp("FLARE 2-CLICK", 1, 5, "The fader shuts twice a push: three sounds a push.", "AH", Kind::Flare, &[0.4, 2.0, 2.0, 0.1, 0.3, 0.0, 0.0, 0.0, 100.0])));
        v.push(build(sp("TWIDDLE", 1, 4, "A small fast shake with a quick fader tap on each stroke.", "AH", Kind::Shake, &[0.06, 8.0, 2.0, 1.0, 0.25, 50.0, 0.0, 0.0, 100.0])));
        v.push(build(sp("CRAB", 1, 5, "Four quick fader taps a beat while the record creeps on.", "AH", Kind::Crab, &[0.5, 4.0, 4.0, 0.125, 0.0625, 0.0, 0.0, 100.0])));
        // ---- COMBO
        v.push(build(sp("ORBIT", 2, 4, "A flare on the push and another on the pull.", "AH", Kind::Flare, &[0.4, 2.0, 1.0, 0.1, 0.3, 1.0, 0.0, 0.0, 100.0])));
        v.push(build(sp("CHIRP-FLARE", 2, 4, "Two chirps, then a one-click flare: half a bar of each.", "AH", Kind::ChirpFlare, &[0.3, 2.0, 60.0, 40.0, 0.02, 0.4, 1.0, 0.1, 0.3, 0.0, 100.0])));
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
