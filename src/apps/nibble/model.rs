//! Nibble's settings and the small rules around them: the list of settings and their words, the scale a pad plays,
//! the chord shapes of the fast-arpeggio trick, the wavetable presets, the channel roles of each voicing.
//! No sound and no picture in this file.

use super::macros::{Macro, MACROS};
use crate::app::music_scales;
use crate::apps::voice_kit::Def;

pub const P_VOICE: usize = 0;
pub const P_VOICING: usize = 1;
pub const P_KEYS: usize = 2;
pub const P_SCALE: usize = 3;
pub const P_ROOT: usize = 4;
pub const P_LOW: usize = 5;
pub const P_CHORD: usize = 6;
pub const P_ARPSPD: usize = 7;
pub const P_ARPORD: usize = 8;
pub const P_GLIDE: usize = 9;
pub const P_SPLIT: usize = 10;
pub const P_CLOCK: usize = 11;
pub const P_TUNING: usize = 12;
pub const P_DUTYSW: usize = 13;
pub const P_DECAY: usize = 14;
pub const P_LENGTH: usize = 15;
pub const P_VIB: usize = 16;
pub const P_VIBRATE: usize = 17;
pub const P_VIBDLY: usize = 18;
pub const P_TREM: usize = 19;
pub const P_SLIDE: usize = 20;
pub const P_NOISEMODE: usize = 21;
pub const P_NOISEPITCH: usize = 22;
pub const P_ALIAS: usize = 23;
pub const P_MIX: usize = 24;
pub const P_BITS: usize = 25;
pub const P_RATE: usize = 26;
pub const P_COLOUR: usize = 27;
pub const P_PAN: usize = 28;
pub const P_VEL: usize = 29;
pub const P_PRESS: usize = 30;
pub const P_BEND: usize = 31;
pub const P_ECHO: usize = 32;
pub const P_SPACE: usize = 33;
pub const P_WAVE: usize = 34;
pub const P_THEME: usize = 35;
pub const P_CRT: usize = 36;
pub const P_VIEW: usize = 37;
pub const NP: usize = 38;

pub const VOICINGS: [&str; 3] = ["3-CH", "4-CH", "8-CH"];
pub const KEYS: [&str; 3] = ["POLY", "ARP", "DRUMS"];
pub const ARP_ORDERS: [&str; 4] = ["UP", "DOWN", "PING", "RANDOM"];
pub const GLIDES_MS: [f32; 10] = [0.0, 20.0, 40.0, 70.0, 110.0, 160.0, 230.0, 330.0, 480.0, 700.0];
pub const CLOCKS: [(&str, f32); 4] = [("60 HZ", 60.0), ("50 HZ", 50.0), ("120 HZ", 120.0), ("240 HZ", 240.0)];
pub const TUNINGS: [&str; 2] = ["EXACT", "REGISTER"];
pub const DUTYSWEEPS: [&str; 4] = ["OFF", "SLOW", "MEDIUM", "FAST"];
/// Frames per step of the duty sweep.
pub const DUTYSWEEP_FRAMES: [u32; 4] = [0, 8, 4, 2];
pub const NOISEMODES: [&str; 2] = ["LONG", "SHORT"];
pub const ALIASES: [&str; 2] = ["CLEAN", "RAW"];
pub const MIXERS: [&str; 2] = ["LINEAR", "CONSOLE"];
pub const BITS: [u32; 9] = [16, 12, 10, 8, 6, 5, 4, 3, 2];
pub const RATES: [f32; 8] = [48_000.0, 32_000.0, 22_050.0, 16_000.0, 11_025.0, 8_000.0, 6_000.0, 4_000.0];
pub const COLOURS: [&str; 4] = ["CLEAN", "HANDHELD", "TV", "TINNY"];
pub const PANS: [&str; 3] = ["CENTRE", "SPREAD", "PING-PONG"];
pub const VELS: [&str; 3] = ["OFF", "SOFT", "FULL"];
pub const PRESSES: [&str; 4] = ["OFF", "VOLUME", "VIBRATO", "DUTY"];
pub const THEMES: [&str; 4] = ["GREEN", "AMBER", "SPRITE", "NEON"];
pub const CRTS: [&str; 3] = ["OFF", "LINES", "CRT"];
pub const VIEWS: [&str; 6] = ["STRIP", "PIXELS", "WAVE", "MACRO", "SPECTRUM", "SPRITE"];

/// The chord shapes of the fast-arpeggio trick: name, semitone offsets, how many.
pub const CHORDS: [(&str, [i8; 4], u8); 10] = [
    ("OFF", [0, 0, 0, 0], 1),
    ("MAJOR", [0, 4, 7, 0], 3),
    ("MINOR", [0, 3, 7, 0], 3),
    ("SUS4", [0, 5, 7, 0], 3),
    ("DOM7", [0, 4, 7, 10], 4),
    ("MIN7", [0, 3, 7, 10], 4),
    ("MAJ7", [0, 4, 7, 11], 4),
    ("DIM7", [0, 3, 6, 9], 4),
    ("POWER", [0, 7, 12, 0], 3),
    ("OCTAVE", [0, 12, 0, 0], 2),
];

pub const WAVE_NAMES: [&str; 17] = ["VOICE", "SAW", "SINE", "TRI", "NARROW", "ORGAN", "REED", "GLASS", "BUZZ", "VOX", "STRINGS", "METAL", "HALF", "SPIKE", "STAIR", "CRUNCH", "RAMP"];

const fn d(label: &'static str, min: i32, max: i32, default: i32, step: i32, wrap: bool) -> Def {
    Def { label, min, max, default, step, wrap }
}

/// The settings, in the order of the `P_` indices. The labels are what a patch file and the preset banks call them.
pub static DEFS: [Def; NP] = [
    d("Voice", 0, super::voices::COUNT as i32 - 1, 0, 1, true),
    d("Voicing", 0, 2, 1, 1, true),
    d("Keys", 0, 2, 0, 1, true),
    d("Scale", 0, SCALE_COUNT - 1, 7, 1, true),
    d("Root", 0, 11, 0, 1, true),
    d("Low note", 24, 72, 48, 1, false),
    d("Chord", 0, 9, 0, 1, true),
    d("Arp speed", 1, 8, 2, 1, false),
    d("Arp order", 0, 3, 0, 1, true),
    d("Glide", 0, 9, 0, 1, false),
    d("Bass split", 0, 30, 0, 1, false),
    d("Clock", 0, 3, 0, 1, true),
    d("Tuning", 0, 1, 0, 1, true),
    d("Duty sweep", 0, 3, 0, 1, true),
    d("Decay", 0, 15, 0, 1, false),
    d("Length", 0, 15, 0, 1, false),
    d("Vibrato", 0, 10, 0, 1, false),
    d("Vib speed", 0, 10, 5, 1, false),
    d("Vib delay", 0, 10, 3, 1, false),
    d("Tremolo", 0, 10, 0, 1, false),
    d("Slide", -12, 12, 0, 1, false),
    d("Noise mode", 0, 1, 0, 1, true),
    d("Noise pitch", 0, 16, 0, 1, false),
    d("Anti-alias", 0, 1, 0, 1, true),
    d("Mixer", 0, 1, 0, 1, true),
    d("Bit depth", 0, 8, 0, 1, false),
    d("Sample rate", 0, 7, 0, 1, false),
    d("Speaker", 0, 3, 0, 1, true),
    d("Pan", 0, 2, 1, 1, true),
    d("Velocity", 0, 2, 1, 1, true),
    d("Pressure", 0, 3, 1, 1, true),
    d("Bend range", 1, 12, 2, 1, false),
    d("Echo", 0, 10, 2, 1, false),
    d("Space", 0, 10, 2, 1, false),
    d("Wave", 0, 16, 0, 1, true),
    d("Theme", 0, 3, 0, 1, true),
    d("Look", 0, 2, 1, 1, true),
    d("View", 0, 5, 0, 1, true),
];

/// Scale 0 is "FREE" (every note); scale n is `music_scales::SCALE_TYPES[n - 1]`.
pub const SCALE_COUNT: i32 = 17;

pub fn scale_label(v: i32) -> String {
    if v <= 0 {
        "FREE".to_string()
    } else {
        music_scales::SCALE_TYPES[(v as usize - 1) % music_scales::SCALE_TYPES.len()].0.to_uppercase()
    }
}

pub fn note_name(n: i32) -> String {
    const NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
    format!("{}{}", NAMES[n.rem_euclid(12) as usize], n.div_euclid(12) - 1)
}

/// The notes of a scale on a root, as a bit set over MIDI notes 0 to 127.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ScaleMask(pub u128);

impl ScaleMask {
    /// `scale` as the setting counts it (0 = free: every note).
    pub fn new(scale: i32, root: i32) -> ScaleMask {
        if scale <= 0 {
            return ScaleMask(u128::MAX);
        }
        let iv = music_scales::intervals(scale as usize - 1);
        let mut bits = 0u128;
        for n in 0..128 {
            if iv.contains(&((n as i32 - root).rem_euclid(12))) {
                bits |= 1u128 << n;
            }
        }
        ScaleMask(bits)
    }
    #[inline]
    pub fn has(&self, note: i32) -> bool {
        (0..128).contains(&note) && (self.0 >> note) & 1 == 1
    }
    /// The in-scale note nearest `x`; ties go up.
    pub fn nearest(&self, x: i32) -> i32 {
        let c = x.clamp(0, 127);
        for dist in 0..12 {
            if self.has(c + dist) {
                return c + dist;
            }
            if self.has(c - dist) {
                return c - dist;
            }
        }
        c
    }
    /// The in-scale note `steps` scale steps above `from` (negative: below).
    pub fn step(&self, from: i32, steps: i32) -> i32 {
        let mut n = if self.has(from) { from } else { self.nearest(from) };
        let dir = if steps >= 0 { 1 } else { -1 };
        let mut left = steps.abs();
        while left > 0 {
            let mut m = n + dir;
            while (0..128).contains(&m) && !self.has(m) {
                m += dir;
            }
            if !(0..128).contains(&m) {
                break;
            }
            n = m;
            left -= 1;
        }
        n
    }
}

/// What kind of generator a channel plays.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Pulse,
    Tri,
    Wave,
    Noise,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Pulse => "PULSE",
            Kind::Tri => "TRIANGLE",
            Kind::Wave => "WAVE",
            Kind::Noise => "NOISE",
        }
    }
}

/// What a channel is for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Role {
    Lead,
    Bass,
    Perc,
}

pub const MAX_CH: usize = 8;

/// The channels each voicing has, in order.
pub fn roles(voicing: i32) -> &'static [Role] {
    use Role::*;
    match voicing {
        0 => &[Lead, Lead, Bass],
        1 => &[Lead, Lead, Bass, Perc],
        _ => &[Lead, Lead, Lead, Lead, Bass, Bass, Perc, Perc],
    }
}

/// One instrument: the four macro lines of a channel role.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Instr {
    pub m: [Macro; MACROS],
}

/// How many instruments a voice has (LEAD and BASS).
pub const INSTRS: usize = 2;
pub const INSTR_NAMES: [&str; INSTRS] = ["LEAD", "BASS"];

/// A factory voice: its channel kinds, its wavetable and its two instruments.
#[derive(Clone, Copy)]
pub struct VoiceDef {
    pub name: &'static str,
    pub group: &'static str,
    /// The generator of the lead channels (even and odd lead channels alternate between the two).
    pub lead: [Kind; 2],
    pub bass: Kind,
    /// Wavetable preset (index into `WAVE_NAMES`, 1 and up).
    pub wave: u8,
    pub instr: [Instr; INSTRS],
    /// Level trim that matches the voice's loudness to the others.
    pub trim: f32,
}

/// A wavetable preset as 32 4-bit steps. `i` is an index of `WAVE_NAMES` (0 is read as SAW). Runs on the screen thread.
pub fn wave_preset(i: usize) -> [u8; 32] {
    use std::f32::consts::TAU;
    let mut f = [0.0f32; 32];
    let harm = |h: &[(f32, f32)], x: f32| h.iter().map(|(n, a)| a * (TAU * n * x).sin()).sum::<f32>();
    let mut lfsr = 0xACE1u16;
    for (k, s) in f.iter_mut().enumerate() {
        let x = k as f32 / 32.0;
        *s = match i {
            2 => (TAU * x).sin(),
            3 => 1.0 - 4.0 * (x - 0.5).abs(),
            4 => if k < 4 { 1.0 } else { -1.0 },
            5 => harm(&[(1.0, 1.0), (2.0, 0.7), (3.0, 0.5), (4.0, 0.35)], x),
            6 => harm(&[(1.0, 1.0), (3.0, 0.6), (5.0, 0.45), (7.0, 0.2)], x),
            7 => harm(&[(1.0, 1.0), (5.0, 0.55), (7.0, 0.4), (11.0, 0.3)], x),
            8 => harm(&[(1.0, 0.7), (8.0, 0.8), (9.0, 0.3)], x),
            9 => harm(&[(1.0, 1.0), (2.0, 0.2), (3.0, 0.9), (4.0, 0.3), (5.0, 0.6), (6.0, 0.1)], x),
            10 => (1..=8).map(|n| (TAU * n as f32 * x).sin() / n as f32).sum::<f32>(),
            11 => harm(&[(1.0, 0.8), (2.0, 0.4), (7.0, 0.7), (9.0, 0.6)], x),
            12 => (TAU * x * 0.5).sin().abs() * 2.0 - 1.0,
            13 => 2.0 * (-(k as f32) / 3.0).exp() - 1.0,
            14 => ((k / 8) as f32 / 3.0) * 2.0 - 1.0,
            15 => {
                lfsr = super::chip::lfsr_step(lfsr, false);
                ((lfsr & 15) as f32 / 15.0) * 2.0 - 1.0
            }
            16 => 2.0 * x - 1.0,
            _ => 1.0 - 2.0 * x,
        };
    }
    let (lo, hi) = f.iter().fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
    let span = (hi - lo).max(1e-6);
    std::array::from_fn(|k| (((f[k] - lo) / span) * 15.0).round().clamp(0.0, 15.0) as u8)
}

/// The note the BASS SPLIT setting names (0 = off).
pub fn split_note(v: i32) -> Option<u8> {
    if v <= 0 {
        None
    } else {
        Some((35 + v).clamp(0, 127) as u8)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_setting_has_a_label_a_sane_range_and_a_default_in_it() {
        let mut seen = std::collections::HashSet::new();
        for (i, def) in DEFS.iter().enumerate() {
            assert!(seen.insert(def.label), "{} twice", def.label);
            assert!(def.min < def.max, "{}", def.label);
            assert!((def.min..=def.max).contains(&def.default), "{} default {}", def.label, def.default);
            assert!(def.step >= 1, "{i}");
        }
        assert_eq!(DEFS.len(), NP);
    }

    #[test]
    fn the_wave_presets_are_real_four_bit_tables_and_differ() {
        let mut all = Vec::new();
        for i in 1..WAVE_NAMES.len() {
            let w = wave_preset(i);
            assert!(w.iter().all(|v| *v <= 15));
            assert_eq!(*w.iter().min().unwrap(), 0, "{} uses the bottom", WAVE_NAMES[i]);
            assert_eq!(*w.iter().max().unwrap(), 15, "{} uses the top", WAVE_NAMES[i]);
            all.push(w);
        }
        let n = all.len();
        all.sort();
        all.dedup();
        assert_eq!(all.len(), n, "sixteen different waves");
    }

    #[test]
    fn a_scale_mask_finds_and_steps_notes() {
        let m = ScaleMask::new(7, 0);
        assert!(m.has(60) && !m.has(61));
        let n = m.nearest(61);
        assert!(m.has(n));
        let up = m.step(60, 3);
        assert!(up > 60 && m.has(up));
        assert!(ScaleMask::new(0, 0).has(61), "free means every note");
    }

    #[test]
    fn each_voicing_has_the_channels_it_names() {
        assert_eq!(roles(0).len(), 3);
        assert_eq!(roles(1).len(), 4);
        assert_eq!(roles(2).len(), 8);
        for v in 0..3 {
            assert!(roles(v).len() <= MAX_CH);
            assert!(roles(v).contains(&Role::Lead));
        }
    }

    #[test]
    fn the_chord_shapes_start_on_the_root_and_count_right() {
        for (name, notes, n) in CHORDS {
            assert!((1..=4).contains(&n), "{name}");
            assert_eq!(notes[0], 0, "{name}");
            for i in 1..n as usize {
                assert!(notes[i] > notes[i - 1], "{name} rises");
            }
        }
    }
}
