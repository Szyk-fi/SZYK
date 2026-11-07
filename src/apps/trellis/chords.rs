//! The chord engine: one key in, a voiced chord out. Pure functions, UI thread only.
//!
//! What it does:
//! - four triad families (major, minor, suspended, diminished) and four extensions (6th, minor 7th, major
//!   7th, 9th) that stack;
//! - three play styles. Simple keeps a triad plus at most one extension. Advanced stacks every extension.
//!   Free also lets extensions sound on their own and lets several triad families sound at once;
//! - a key lock: the pressed note snaps to the nearest note of the chosen scale (a tie goes down) and, with
//!   no triad family held, the chord is stacked from that scale (every other scale note), so the keyboard
//!   only ever plays chords that belong to the key;
//! - voicing: inversions by moving the lowest note up (or the highest down) an octave, and a separate bass
//!   register;
//! - names: a chord symbol worked out from the notes actually played, never from a lookup of the buttons.
use crate::app::music_scales;

pub const TYPE_NAMES: [&str; 4] = ["Maj", "Min", "Sus", "Dim"];
pub const EXT_NAMES: [&str; 4] = ["6", "m7", "M7", "9"];
pub const STYLE_NAMES: [&str; 3] = ["Simple", "Advanced", "Free"];
const TRIADS: [[i32; 3]; 4] = [[0, 4, 7], [0, 3, 7], [0, 5, 7], [0, 3, 6]];
const EXT_IV: [i32; 4] = [9, 10, 11, 14];
pub const NOTE_PC: [&str; 12] = ["C", "C#", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B"];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Style {
    Simple,
    Advanced,
    Free,
}

impl Style {
    pub fn from_index(i: usize) -> Style {
        [Style::Simple, Style::Advanced, Style::Free][i.min(2)]
    }
}

/// How the bass note is chosen for a chord.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BassMode {
    /// The chord's root.
    Root,
    /// The key that was pressed (differs from the root when the key lock moved it).
    Key,
    /// The root and the octave above it.
    Octaves,
    /// No bass under chords; the bass only plays the single notes.
    Solo,
}

impl BassMode {
    pub fn from_index(i: usize) -> BassMode {
        [BassMode::Root, BassMode::Key, BassMode::Octaves, BassMode::Solo][i.min(3)]
    }
}

/// Everything the builder needs besides the key itself.
#[derive(Clone, Copy, Debug)]
pub struct Ctx {
    /// Triad families held (bit 0 Maj .. 3 Dim) and the one pressed last.
    pub types: u8,
    pub last_type: Option<usize>,
    /// Extensions held (bit 0 "6", 1 "m7", 2 "M7", 3 "9").
    pub exts: u8,
    pub style: Style,
    pub key_lock: bool,
    pub key: i32,
    pub scale: usize,
    /// -3..=3 inversions.
    pub voicing: i32,
    /// -2..=2 octaves.
    pub bass_voicing: i32,
    pub transpose: i32,
    pub bass_mode: BassMode,
}

impl Default for Ctx {
    fn default() -> Self {
        Ctx { types: 0, last_type: None, exts: 0, style: Style::Advanced, key_lock: false, key: 0, scale: 1, voicing: 0, bass_voicing: 0, transpose: 0, bass_mode: BassMode::Root }
    }
}

/// A finished chord.
#[derive(Clone, Debug, PartialEq)]
pub struct Chord {
    /// MIDI notes, low to high (at most 8).
    pub notes: Vec<u8>,
    /// The bass notes (0 to 2).
    pub bass: Vec<u8>,
    pub root_pc: i32,
    pub name: String,
    /// Intervals above the root before voicing.
    pub intervals: Vec<i32>,
}

/// The scale notes (semitones above the tonic) of a scale index.
fn scale_of(scale: usize) -> &'static [i32] {
    // Index 0 is the chromatic scale: a key lock on it would lock nothing.
    music_scales::intervals(scale)
}

/// The scale step (0-based, within one octave) nearest to `pc` relative to `key`, and the pitch class it lands on.
pub fn snap(pc: i32, key: i32, scale: usize) -> (usize, i32) {
    let iv = scale_of(scale);
    let rel = (pc - key).rem_euclid(12);
    // (distance, candidate pitch, scale step)
    let mut best = (i32::MAX, 0i32, 0usize);
    for (i, &s) in iv.iter().enumerate() {
        // The octave above the tonic counts too, so B in C major pentatonic can land on C.
        for cand in [s, s + 12] {
            let d = (cand - rel).abs();
            if d < best.0 || (d == best.0 && cand < best.1) {
                best = (d, cand, i);
            }
        }
    }
    (best.2, (key + iv[best.2]).rem_euclid(12))
}

/// The interval of scale step `step` (any integer) above the tonic.
fn step_iv(scale: usize, step: i32) -> i32 {
    let iv = scale_of(scale);
    let n = iv.len() as i32;
    iv[step.rem_euclid(n) as usize] + 12 * step.div_euclid(n)
}

/// The triad (or extension) intervals above the root of step `step`, stacked in scale thirds.
fn scale_stack(scale: usize, step: i32, count: i32) -> Vec<i32> {
    let root = step_iv(scale, step);
    (0..count).map(|k| step_iv(scale, step + 2 * k) - root).collect()
}

/// Works out the intervals above the root for the held buttons.
fn intervals(ctx: &Ctx, step: Option<i32>) -> Vec<i32> {
    let mut types = ctx.types & 0xF;
    if ctx.style != Style::Free && types.count_ones() > 1 {
        if let Some(l) = ctx.last_type {
            types = 1 << l;
        }
    }
    let mut exts = ctx.exts & 0xF;
    if ctx.style == Style::Simple && exts.count_ones() > 1 {
        // One extension, the most characteristic: 7ths before the 6th and 9th.
        exts = [1u8, 2, 0, 3].iter().find(|&&b| exts & (1 << b) != 0).map(|&b| 1 << b).unwrap_or(0);
    }
    let mut iv: Vec<i32> = Vec::new();
    match (types, step) {
        (0, Some(s)) if ctx.key_lock => {
            // Diatonic: the triad stacked from the scale itself.
            iv.extend(scale_stack(ctx.scale, s, 3));
            if exts & 1 != 0 {
                iv.push((step_iv(ctx.scale, s + 5) - step_iv(ctx.scale, s)).rem_euclid(12));
            }
            if exts & 2 != 0 {
                iv.push(10);
            }
            if exts & 4 != 0 {
                iv.push(11);
            }
            if exts & 8 != 0 {
                iv.push(step_iv(ctx.scale, s + 8) - step_iv(ctx.scale, s));
            }
        }
        (0, _) => {
            if ctx.style == Style::Free && exts != 0 {
                // Free: extensions on their own, over the bare root.
                iv.push(0);
            } else {
                iv.extend(TRIADS[0]);
            }
            push_exts(&mut iv, exts);
        }
        (t, _) => {
            for f in 0..4 {
                if t & (1 << f) != 0 {
                    iv.extend(TRIADS[f]);
                }
            }
            push_exts(&mut iv, exts);
        }
    }
    iv.sort_unstable();
    iv.dedup();
    iv.truncate(8);
    iv
}

fn push_exts(iv: &mut Vec<i32>, exts: u8) {
    for (b, &i) in EXT_IV.iter().enumerate() {
        if exts & (1 << b) != 0 {
            iv.push(i);
        }
    }
}

/// The chord for a pressed key. `pc` is its pitch class (0 = C); `step` is set when the key is a scale
/// degree pad (so the key lock needs no snapping).
pub fn build(ctx: &Ctx, pc: i32, step: Option<i32>) -> Chord {
    let pc = pc.rem_euclid(12);
    let (root_pc, step) = if ctx.key_lock {
        match step {
            Some(s) => ((ctx.key + step_iv(ctx.scale, s)).rem_euclid(12), Some(s)),
            None => {
                let (s, rpc) = snap(pc, ctx.key, ctx.scale);
                (rpc, Some(s as i32))
            }
        }
    } else {
        (pc, None)
    };
    let iv = intervals(ctx, step);
    // Roots sit around middle C so chords stay in one register whatever the key.
    let root = 55 + (root_pc - 55).rem_euclid(12);
    let mut notes: Vec<i32> = iv.iter().map(|i| root + i).collect();
    for _ in 0..ctx.voicing.max(0) {
        let lo = notes.remove(0);
        notes.push(lo + 12);
    }
    for _ in 0..(-ctx.voicing).max(0) {
        if let Some(hi) = notes.pop() {
            notes.insert(0, hi - 12);
        }
    }
    notes.sort_unstable();
    let bass_pc = match ctx.bass_mode {
        BassMode::Key => pc,
        _ => root_pc,
    };
    let bass_root = 36 + (bass_pc - 36).rem_euclid(12) + 12 * ctx.bass_voicing.clamp(-2, 2);
    let bass: Vec<i32> = match ctx.bass_mode {
        BassMode::Solo => Vec::new(),
        BassMode::Octaves => vec![bass_root, bass_root + 12],
        _ => vec![bass_root],
    };
    let t = ctx.transpose;
    let clampn = |n: i32| (n + t).clamp(0, 127) as u8;
    Chord {
        notes: notes.iter().map(|&n| clampn(n)).collect(),
        bass: bass.iter().map(|&n| (n + t).clamp(0, 127) as u8).collect(),
        root_pc: (root_pc + t).rem_euclid(12),
        name: name((root_pc + t).rem_euclid(12), &iv),
        intervals: iv,
    }
}

/// A chord symbol from the intervals above the root.
pub fn name(root_pc: i32, iv: &[i32]) -> String {
    let has = |i: i32| iv.contains(&i);
    let root = NOTE_PC[root_pc.rem_euclid(12) as usize];
    let (third_min, third_maj) = (has(3), has(4));
    let sus4 = has(5) && !third_min && !third_maj;
    let sus2 = has(2) && !third_min && !third_maj && !has(5);
    let dim5 = has(6) && !has(7);
    let aug5 = has(8) && !has(7) && !has(6);
    let mut s = String::from(root);
    let dim = third_min && dim5;
    let seventh = if has(11) {
        Some(11)
    } else if has(10) {
        Some(10)
    } else if dim && has(9) {
        Some(9)
    } else {
        None
    };
    let sixth = has(9) && !(dim && seventh == Some(9));
    let ninth = has(14) || has(13);
    if dim {
        match seventh {
            Some(9) => s.push_str("dim7"),
            Some(10) => s.push_str("m7b5"),
            Some(11) => s.push_str("dim(M7)"),
            _ => s.push_str("dim"),
        }
    } else {
        if third_min && !third_maj {
            s.push('m');
        }
        if aug5 {
            s.push_str("aug");
        }
        match seventh {
            Some(11) if third_min && !third_maj => s.push_str(if ninth { "(M9)" } else { "(M7)" }),
            Some(11) => s.push_str(if ninth { "maj9" } else { "maj7" }),
            Some(10) => s.push_str(if ninth { "9" } else { "7" }),
            _ => {}
        }
        if seventh.is_none() {
            if sixth && ninth {
                s.push_str("6/9");
            } else if sixth {
                s.push('6');
            } else if ninth {
                s.push_str("add9");
            }
        } else if sixth {
            s.push_str("(6)");
        }
        if third_min && third_maj {
            s.push_str("(#9)");
        }
    }
    if sus4 {
        s.push_str("sus4");
    } else if sus2 {
        s.push_str("sus2");
    } else if has(5) && (third_min || third_maj) {
        s.push_str("(add4)");
    }
    if iv.len() == 1 {
        s.push_str(" root");
    } else if !has(7) && !dim5 && !aug5 && !sus2 && !sus4 && (third_min || third_maj) && iv.len() == 2 {
        s.push_str("(no5)");
    }
    s
}

/// Note names of a voicing, for the "notes" view.
pub fn note_list(notes: &[u8]) -> String {
    notes.iter().map(|&n| NOTE_PC[(n % 12) as usize]).collect::<Vec<_>>().join(" ")
}

/// The chord a scale-degree pad plays with no triad family held: used to label pads.
pub fn degree_name(ctx: &Ctx, step: i32) -> String {
    build(ctx, 0, Some(step)).name
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx() -> Ctx {
        Ctx::default()
    }

    #[test]
    fn triads_and_their_names() {
        let mut c = ctx();
        assert_eq!(build(&c, 0, None).name, "C");
        c.types = 1 << 1;
        assert_eq!(build(&c, 9, None).name, "Am");
        c.types = 1 << 2;
        assert_eq!(build(&c, 7, None).name, "Gsus4");
        c.types = 1 << 3;
        assert_eq!(build(&c, 11, None).name, "Bdim");
    }

    #[test]
    fn extensions_stack_into_the_symbol_that_names_the_notes() {
        let mut c = ctx();
        c.exts = 1 << 1;
        assert_eq!(build(&c, 0, None).name, "C7", "major plus a minor 7th is a dominant");
        c.exts = 1 << 2;
        assert_eq!(build(&c, 0, None).name, "Cmaj7");
        c.exts = 1;
        assert_eq!(build(&c, 0, None).name, "C6");
        c.exts = 1 << 3;
        assert_eq!(build(&c, 0, None).name, "Cadd9");
        c.exts = (1 << 3) | (1 << 1);
        assert_eq!(build(&c, 0, None).name, "C9");
        c.exts = (1 << 3) | (1 << 2);
        assert_eq!(build(&c, 0, None).name, "Cmaj9");
        c.types = 1 << 1;
        c.exts = 1 << 1;
        assert_eq!(build(&c, 2, None).name, "Dm7");
        c.types = 1 << 3;
        assert_eq!(build(&c, 11, None).name, "Bm7b5");
        c.exts = 1;
        assert_eq!(build(&c, 11, None).name, "Bdim7");
    }

    #[test]
    fn simple_keeps_one_extension_and_free_allows_none_and_unions() {
        let mut c = ctx();
        c.style = Style::Simple;
        c.exts = 0b1111;
        let ch = build(&c, 0, None);
        assert_eq!(ch.notes.len(), 4, "a triad and one extension: {:?}", ch);
        c.style = Style::Advanced;
        assert_eq!(build(&c, 0, None).notes.len(), 7);
        c.style = Style::Free;
        c.types = 0;
        c.exts = 1 << 2;
        let ch = build(&c, 0, None);
        assert_eq!(ch.intervals, vec![0, 11], "free: an extension alone over the root");
        c.exts = 0;
        c.types = 0b0011;
        assert_eq!(build(&c, 0, None).intervals, vec![0, 3, 4, 7], "free: major and minor at once");
        c.style = Style::Advanced;
        c.last_type = Some(1);
        assert_eq!(build(&c, 0, None).intervals, vec![0, 3, 7], "not free: the last pressed family wins");
    }

    #[test]
    fn the_key_lock_builds_the_chords_of_the_scale() {
        let mut c = ctx();
        c.key_lock = true;
        let names: Vec<String> = (0..8).map(|s| degree_name(&c, s)).collect();
        assert_eq!(names, ["C", "Dm", "Em", "F", "G", "Am", "Bdim", "C"]);
        c.key = 9;
        c.scale = 2; // A minor
        assert_eq!(degree_name(&c, 0), "Am");
        assert_eq!(degree_name(&c, 2), "C");
        c.exts = 1 << 2;
        assert_eq!(degree_name(&c, 0), "Am(M7)");
        // A held triad family overrides the lock.
        c.exts = 0;
        c.types = 1;
        assert_eq!(degree_name(&c, 0), "A");
    }

    #[test]
    fn out_of_scale_keys_snap_to_the_nearest_scale_note_and_ties_go_down() {
        let c = Ctx { key_lock: true, ..ctx() };
        assert_eq!(build(&c, 1, None).root_pc, 0, "C# between C and D ties down to C");
        assert_eq!(build(&c, 6, None).root_pc, 5, "F# between F and G ties down to F");
        assert_eq!(build(&c, 4, None).name, "Em");
        let pent = Ctx { key_lock: true, scale: 6, ..ctx() }; // major pentatonic
        assert_eq!(snap(5, 0, 6).1, 4, "F lands on E, a tie going down");
        assert!(build(&pent, 11, None).root_pc == 0 || build(&pent, 11, None).root_pc == 9);
    }

    #[test]
    fn voicing_inverts_and_the_bass_follows_its_own_register() {
        let mut c = ctx();
        let root = build(&c, 0, None);
        c.voicing = 1;
        let first = build(&c, 0, None);
        assert_eq!(first.notes[0], root.notes[1], "the lowest note went up");
        assert_eq!(first.notes[2], root.notes[0] + 12);
        c.voicing = -1;
        let down = build(&c, 0, None);
        assert_eq!(down.notes[0], root.notes[2] - 12);
        c.voicing = 3;
        let full = build(&c, 0, None);
        assert_eq!(full.notes.iter().map(|n| n % 12).collect::<std::collections::BTreeSet<_>>(), root.notes.iter().map(|n| n % 12).collect(), "same notes, a full turn");
        let mut b = ctx();
        let low = build(&b, 9, None).bass[0];
        b.bass_voicing = 1;
        assert_eq!(build(&b, 9, None).bass[0], low + 12);
        b.bass_mode = BassMode::Octaves;
        assert_eq!(build(&b, 9, None).bass.len(), 2);
        b.bass_mode = BassMode::Solo;
        assert!(build(&b, 9, None).bass.is_empty());
    }

    #[test]
    fn transpose_moves_everything_and_clamps() {
        let mut c = ctx();
        let a = build(&c, 0, None);
        c.transpose = 2;
        let b = build(&c, 0, None);
        assert_eq!(b.notes[0], a.notes[0] + 2);
        assert_eq!(b.name, "D");
        c.transpose = 12;
        c.voicing = 0;
        assert!(build(&c, 11, None).notes.iter().all(|&n| n <= 127));
    }

    #[test]
    fn a_chord_never_exceeds_eight_notes_and_is_sorted() {
        let c = Ctx { types: 0b1111, exts: 0b1111, style: Style::Free, ..ctx() };
        let ch = build(&c, 3, None);
        assert!(ch.notes.len() <= 8);
        assert!(ch.notes.windows(2).all(|w| w[0] <= w[1]));
    }
}
