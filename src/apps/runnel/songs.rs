//! Runnel's starter songs. They are built by code (not stored as files) so they always match the model, and they use
//! every effect command at least once. Nothing here was heard by ear; the notes are written, not tuned.

use super::model::*;

pub struct Starter {
    pub name: &'static str,
    pub blurb: &'static str,
}

pub const STARTERS: [Starter; 4] = [
    Starter { name: "Coal Road", blurb: "A minor, 104. Chords arpeggiate, the hats chance in" },
    Starter { name: "Slow Tide", blurb: "D dusky, 78 and swung. Bass slides, the lead is late" },
    Starter { name: "Tin Garden", blurb: "C major, 118. Plucks that retrigger and a bouncing bass" },
    Starter { name: "Blank", blurb: "An empty song with instruments ready" },
];

/// Writes one step: row, track, note, slot, volume, effect, value.
fn put(p: &mut Project, pat: usize, row: usize, t: usize, note: u8, inst: u8, vol: u8, fx: u8, param: u8) {
    *p.step_mut(pat, row, t) = Step { note, inst, vol, fx, param };
}

fn set_inst(p: &mut Project, t: usize, slot: usize, kind: u8, patch: u8, vol: u8) {
    p.inst[t][slot] = Instrument { kind, patch, vol, tune: 0 };
}

/// The instrument slots every starter shares: two drum tracks, bass, keys, lead, two plucks and a pad.
fn standard_kit(p: &mut Project) {
    // track 1: the drum kit (kick, snare, closed hat, open hat, clap, low tom, rim, cymbal)
    for (s, v) in [0u8, 1, 7, 8, 6, 2, 5, 9].iter().enumerate() {
        set_inst(p, 0, s, KIND_DRUM, *v, 58);
    }
    // track 2: percussion (clap, cowbell, maracas, rim, tambourine, conga, clave, ride)
    for (s, v) in [6u8, 11, 13, 5, 15, 14, 12, 10].iter().enumerate() {
        set_inst(p, 1, s, KIND_DRUM, *v, 46);
    }
    set_inst(p, 2, 0, KIND_BASS, 0, 60);
    set_inst(p, 2, 1, KIND_BASS, 1, 56);
    set_inst(p, 2, 2, KIND_BASS, 2, 60);
    set_inst(p, 3, 0, KIND_KEYS, 0, 44);
    set_inst(p, 3, 1, KIND_KEYS, 1, 44);
    set_inst(p, 3, 2, KIND_KEYS, 2, 44);
    set_inst(p, 4, 0, KIND_LEAD, 0, 50);
    set_inst(p, 4, 1, KIND_LEAD, 1, 48);
    set_inst(p, 4, 2, KIND_LEAD, 2, 48);
    set_inst(p, 5, 0, KIND_PLUCK, 0, 52);
    set_inst(p, 5, 1, KIND_PLUCK, 1, 52);
    set_inst(p, 6, 0, KIND_PLUCK, 1, 46);
    set_inst(p, 6, 1, KIND_PLUCK, 2, 46);
    set_inst(p, 7, 0, KIND_KEYS, 3, 40);
    set_inst(p, 7, 1, KIND_KEYS, 0, 36);
    p.level = [0.85, 0.7, 0.85, 0.7, 0.62, 0.7, 0.55, 0.6];
    p.pan = [0.5, 0.58, 0.5, 0.4, 0.55, 0.3, 0.7, 0.5];
}

fn blank(p: &mut Project) {
    *p = Project::default();
    standard_kit(p);
    p.name = "Blank".into();
}

/// Replaces the project with starter `i` (the same index always gives the same song).
pub fn apply_starter(p: &mut Project, i: usize) {
    match i % STARTERS.len() {
        0 => coal_road(p),
        1 => slow_tide(p),
        2 => tin_garden(p),
        _ => blank(p),
    }
    p.sanitise();
}

fn coal_road(p: &mut Project) {
    *p = Project::default();
    standard_kit(p);
    p.name = "Coal Road".into();
    p.bpm = 104.0;
    p.root = 9;
    p.scale = 1;
    p.kit = 3;
    p.space = 0.22;
    let (root, scale) = (p.root, p.scale);
    let n = |deg: i32, oct: u8| key_note(root, scale, oct, deg);
    let chords: [(i32, u8); 4] = [(0, 0x37), (5, 0x47), (2, 0x47), (6, 0x47)];
    for pat in 0..3usize {
        p.pattern_mut(pat).len = 32;
        for (c, (deg, arp)) in chords.iter().enumerate() {
            let b = c * 8;
            if pat < 2 || c < 2 {
                put(p, pat, b, 3, n(*deg, 4), 1, 0, FX_ARP, *arp);
            }
            if pat != 2 {
                put(p, pat, b, 2, n(*deg, 3), 1, 0, 0, 0);
                put(p, pat, b + 3, 2, n(*deg, 3), 0, 44, 0, 0);
                put(p, pat, b + 5, 2, n(*deg + 4, 3), 0, 40, FX_SLIDE, 0x04);
                put(p, pat, b + 7, 2, NOTE_OFF, 0, 0, 0, 0);
            }
        }
        // the pad holds the root of the first chord
        put(p, pat, 0, 7, n(0, 4), 1, 0, 0, 0);
        put(p, pat, 16, 7, n(2, 4), 0, 0, 0, 0);
        if pat == 2 {
            continue;
        }
        for bar in 0..2usize {
            let o = bar * 16;
            put(p, pat, o, 0, 60, 1, 0, 0, 0);
            put(p, pat, o + 10, 0, 60, 1, 50, 0, 0);
            put(p, pat, o + 8, 0, 60, 2, 0, 0, 0);
            put(p, pat, o + 8, 1, 60, 1, 40, 0, 0);
            for r in (0..16).step_by(2) {
                put(p, pat, o + r, 0, 60, 3, if r % 4 == 0 { 46 } else { 28 }, 0, 0);
            }
            put(p, pat, o + 6, 0, 60, 4, 36, 0, 0);
            for r in (1..16).step_by(2) {
                put(p, pat, o + r, 1, 60, 3, 24, FX_CHANCE, 0x90);
            }
            put(p, pat, o + 14, 1, 60, 4, 34, FX_DELAY, 0x03);
        }
        // a lead line: slides and cut notes
        let melody: [(usize, i32, u8, u8); 8] = [(0, 4, 0, 0), (3, 2, FX_SLIDE, 0x03), (6, 3, 0, 0), (8, 4, FX_CUT, 0x03), (12, 6, 0, 0), (16, 4, 0, 0), (19, 2, FX_SLIDE, 0x04), (22, 0, FX_CUT, 0x04)];
        if pat == 1 {
            for (r, d, fx, pr) in melody {
                put(p, pat, r, 4, n(d, 5), if r == 0 { 1 } else { 0 }, 0, fx, pr);
            }
            put(p, pat, 31, 4, NOTE_OFF, 0, 0, 0, 0);
            // the fill: a snare that retriggers and fades
            put(p, pat, 28, 0, 60, 2, 0, FX_RETRIG, 0x22);
            put(p, pat, 30, 0, 60, 2, 56, FX_RETRIG, 0x12);
        }
        // a plucked answer, now and then
        for (r, d) in [(2usize, 4i32), (10, 6), (18, 4), (26, 2)] {
            put(p, pat, r, 5, n(d, 5), if r == 2 { 1 } else { 0 }, 0, FX_CHANCE, 0xB0);
        }
        for r in [4usize, 12, 20, 28] {
            put(p, pat, r, 6, n((r / 4) as i32 % 5, 5), if r == 4 { 1 } else { 0 }, 0, FX_CHANCE, 0x70);
        }
    }
    p.order = vec![0, 0, 1, 0, 0, 1, 2, 1];
    p.song_mode = false;
    p.pat = 0;
}

fn slow_tide(p: &mut Project) {
    *p = Project::default();
    standard_kit(p);
    p.name = "Slow Tide".into();
    p.bpm = 78.0;
    p.swing = 0.2;
    p.root = 2;
    p.scale = 2;
    p.kit = 0;
    p.space = 0.4;
    let (root, scale) = (p.root, p.scale);
    let n = |deg: i32, oct: u8| key_note(root, scale, oct, deg);
    for pat in 0..2usize {
        p.pattern_mut(pat).len = 32;
        for (c, deg) in [0i32, 3, 4, 0].iter().enumerate() {
            let b = c * 8;
            put(p, pat, b, 2, n(*deg, 3), 1, 0, 0, 0);
            put(p, pat, b + 4, 2, n(*deg + 2, 3), 0, 0, FX_SLIDE, 0x0A);
            put(p, pat, b + 7, 2, NOTE_OFF, 0, 0, 0, 0);
            put(p, pat, b, 3, n(*deg, 4), 1, 0, FX_ARP, 0x47);
            put(p, pat, b, 7, n(*deg + 2, 4), 1, 0, 0, 0);
        }
        for o in [0usize, 16] {
            put(p, pat, o, 0, 60, 1, 0, 0, 0);
            put(p, pat, o + 12, 0, 60, 1, 46, 0, 0);
            put(p, pat, o + 8, 0, 60, 2, 0, 0, 0);
            for r in (0..16).step_by(4) {
                put(p, pat, o + r, 0, 60, 3, 30, 0, 0);
            }
            put(p, pat, o + 15, 1, 60, 4, 30, FX_CHANCE, 0x80);
        }
        if pat == 1 {
            for (r, d, dl) in [(2usize, 4i32, 0x02u8), (6, 6, 0x03), (10, 4, 0x02), (14, 2, 0x04), (18, 4, 0x03), (22, 3, 0x02), (26, 2, 0x04), (30, 0, 0x03)] {
                put(p, pat, r, 4, n(d, 5), if r == 2 { 1 } else { 0 }, 0, FX_DELAY, dl);
            }
        }
    }
    p.order = vec![0, 0, 1, 1, 0];
    p.pat = 0;
}

fn tin_garden(p: &mut Project) {
    *p = Project::default();
    standard_kit(p);
    p.name = "Tin Garden".into();
    p.bpm = 118.0;
    p.root = 0;
    p.scale = 0;
    p.kit = 4;
    p.space = 0.18;
    let (root, scale) = (p.root, p.scale);
    let n = |deg: i32, oct: u8| key_note(root, scale, oct, deg);
    p.pattern_mut(0).len = 16;
    p.pattern_mut(1).len = 16;
    for pat in 0..2usize {
        for r in [0usize, 4, 8, 12] {
            put(p, pat, r, 0, 60, 1, 0, 0, 0);
        }
        put(p, pat, 4, 0, 60, 2, 0, 0, 0);
        put(p, pat, 12, 0, 60, 2, 0, 0, 0);
        for r in (2..16).step_by(4) {
            put(p, pat, r, 0, 60, 3, 36, FX_RETRIG, 0x23);
        }
        for (r, d) in [(0usize, 0i32), (2, 0), (4, 4), (6, 0), (8, 3), (10, 3), (12, 4), (14, 2)] {
            put(p, pat, r, 2, n(d, 3), if r == 0 { 3 } else { 0 }, 0, 0, 0);
        }
        for (r, d) in [(1usize, 4i32), (3, 2), (5, 4), (7, 6), (9, 4), (11, 2), (13, 4), (15, 7)] {
            put(p, pat, r, 5, n(d, 5), if r == 1 { 1 } else { 0 }, 0, FX_CHANCE, if pat == 0 { 0xC0 } else { 0xFF });
        }
        put(p, pat, 0, 3, n(0, 4), 1, 0, FX_ARP, 0x47);
        put(p, pat, 8, 3, n(3, 4), 0, 0, FX_ARP, 0x47);
    }
    for r in [3usize, 11] {
        put(p, 1, r, 1, 60, 2, 40, FX_DELAY, 0x02);
    }
    p.order = vec![0, 0, 1, 0, 1, 1];
    p.pat = 0;
}
