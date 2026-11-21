//! The factory voices: a name, the generators of the lead and bass channels, a wavetable preset and the macro lines of
//! the two instruments. Each is a few numbers written by hand for this app; nothing is taken from anyone's patch or sample.
//!
//! Macro units: VOLUME 0 to 15 (4 bits), ARP in semitones, PITCH in sixteenths of a semitone, DUTY 0 to 3
//! (12.5, 25, 50 and 75 %). One step is one frame tick (60 a second at the default clock).

use super::macros::{Macro, NONE};
use super::model::{Instr, Kind, VoiceDef};

const N: u8 = NONE;
const E: Macro = Macro::EMPTY;

const fn m(v: &[i8], lp: u8, rl: u8) -> Macro {
    Macro::new(v, lp, rl)
}
const fn ins(vol: Macro, arp: Macro, pit: Macro, duty: Macro) -> Instr {
    Instr { m: [vol, arp, pit, duty] }
}

// ---- volume lines
/// A lead: a punch, then a held 12 that wobbles by one step between two frames, then a short fade on release.
const V_LEAD: Macro = m(&[15, 15, 14, 13, 12, 12, 9, 6, 3, 0], 4, 5);
/// A pad: swells up over a third of a second, holds, fades.
const V_PAD: Macro = m(&[2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 12, 10, 8, 6, 4, 2, 0], 11, 11);
const V_PLUCK: Macro = m(&[15, 13, 11, 9, 7, 6, 5, 4, 3, 2, 2, 1, 1, 0], N, N);
const V_BASS: Macro = m(&[15, 15, 14, 14, 13, 13, 12, 12, 9, 5, 2, 0], 6, 7);
const V_KICK: Macro = m(&[15, 14, 12, 10, 8, 6, 4, 2, 1, 0], N, N);
const V_SNARE: Macro = m(&[15, 12, 9, 7, 5, 3, 2, 1, 0], N, N);
const V_HAT: Macro = m(&[15, 13, 11, 8, 6, 4, 2, 1, 0], N, N);
const V_ZAP: Macro = m(&[15, 15, 14, 13, 12, 11, 10, 9, 8, 7, 6, 5, 4, 3, 2, 1, 0], N, N);
const V_COIN: Macro = m(&[14, 14, 14, 14, 14, 14, 14, 13, 12, 11, 10, 8, 6, 4, 2, 1, 0], N, N);
const V_ORGAN: Macro = m(&[14, 14, 13, 13, 6, 0], 2, 3);
const V_TREMOLO_PAD: Macro = m(&[3, 5, 7, 9, 11, 12, 11, 12, 11, 12, 11, 12, 10, 8, 6, 3, 1, 0], 6, 11);

// ---- arpeggio lines (semitones)
const A_MAJ: Macro = m(&[0, 4, 7], 0, N);
const A_MIN: Macro = m(&[0, 3, 7], 0, N);
const A_OCT: Macro = m(&[0, 12], 0, N);
const A_STACK: Macro = m(&[0, 7, 12, 7], 0, N);
const A_FALL: Macro = m(&[24, 17, 12, 8, 5, 3, 1, 0], N, N);
const A_TOM: Macro = m(&[12, 9, 7, 5, 3, 2, 1, 0], N, N);
const A_RISE: Macro = m(&[0, 2, 4, 5, 7, 9, 11, 12, 14, 16, 17, 19, 21, 23, 24], N, N);
const A_COIN: Macro = m(&[0, 0, 0, 0, 0, 0, 0, 5], N, N);
const A_LASER: Macro = m(&[24, 24, 23, 20, 17, 15, 13, 11, 9, 7, 6, 5, 4, 3, 2, 1, 0], N, N);
const A_SIREN: Macro = m(&[0, 2, 4, 6, 8, 10, 12, 10, 8, 6, 4, 2], 0, N);
const A_HISS: Macro = m(&[24], N, N);
const A_SNARE: Macro = m(&[16, 14, 12, 10, 9, 8, 8, 8], N, N);
const A_ENGINE: Macro = m(&[0, -2, 0, -3, -1, -4], 0, N);

// ---- pitch lines (sixteenths of a semitone)
const P_SCOOP: Macro = m(&[-14, -8, -4, -1, 0], N, N);
const P_WOBBLE: Macro = m(&[0, 3, 6, 8, 6, 3, 0, -3, -6, -8, -6, -3], 0, N);
const P_SHIVER: Macro = m(&[0, 2, 3, 2, 0, -2, -3, -2], 0, N);

// ---- duty lines
const D_SLOW: Macro = m(&[0, 0, 1, 1, 2, 2, 3, 3, 2, 2, 1, 1], 0, N);
const D_FAST: Macro = m(&[0, 1, 2, 3, 2, 1], 0, N);
const D_BITE: Macro = m(&[0, 0, 1, 1, 2], N, N);
const D_HALF: Macro = m(&[2], N, N);
const D_QUARTER: Macro = m(&[1], N, N);
const D_NARROW: Macro = m(&[0], N, N);

/// The bass instrument most voices share: a triangle with a firm hold and a short release.
const BASS_STD: Instr = ins(V_BASS, E, E, E);
const BASS_PLUCK: Instr = ins(V_PLUCK, E, P_SCOOP, E);

pub const COUNT: usize = 24;

const fn v(name: &'static str, group: &'static str, lead: [Kind; 2], bass: Kind, wave: u8, lead_i: Instr, bass_i: Instr, trim: f32) -> VoiceDef {
    VoiceDef { name, group, lead, bass, wave, instr: [lead_i, bass_i], trim }
}

use Kind::{Noise, Pulse, Tri, Wave};

pub static VOICES: [VoiceDef; COUNT] = [
    v("Square Lead", "LEAD", [Pulse, Pulse], Tri, 1, ins(V_LEAD, E, E, D_HALF), BASS_STD, 0.91),
    v("Narrow Lead", "LEAD", [Pulse, Pulse], Tri, 1, ins(V_LEAD, E, E, D_NARROW), BASS_STD, 1.39),
    v("Duty Sweep", "LEAD", [Pulse, Pulse], Tri, 1, ins(V_LEAD, E, E, D_SLOW), BASS_STD, 1.07),
    v("Bite Lead", "LEAD", [Pulse, Pulse], Tri, 1, ins(V_LEAD, E, P_SCOOP, D_BITE), BASS_STD, 1.03),
    v("Saw Lead", "LEAD", [Wave, Pulse], Tri, 1, ins(V_LEAD, E, E, D_QUARTER), BASS_STD, 1.48),
    v("Triangle Bass", "BASS", [Tri, Tri], Tri, 3, ins(V_BASS, E, E, E), BASS_STD, 1.03),
    v("Pulse Bass", "BASS", [Pulse, Pulse], Tri, 3, ins(V_BASS, E, P_SCOOP, D_QUARTER), BASS_STD, 1.04),
    v("Wobble Bass", "BASS", [Wave, Wave], Tri, 5, ins(V_BASS, E, P_WOBBLE, E), BASS_STD, 1.77),
    v("Major Arp", "ARP", [Pulse, Pulse], Tri, 1, ins(V_LEAD, A_MAJ, E, D_HALF), BASS_STD, 0.92),
    v("Minor Arp", "ARP", [Pulse, Pulse], Tri, 1, ins(V_LEAD, A_MIN, E, D_QUARTER), BASS_STD, 1.06),
    v("Octave Jump", "ARP", [Pulse, Pulse], Tri, 1, ins(V_LEAD, A_OCT, E, D_FAST), BASS_STD, 0.99),
    v("Fifth Stack", "ARP", [Wave, Pulse], Tri, 6, ins(V_LEAD, A_STACK, E, D_HALF), BASS_STD, 1.48),
    v("Duty Pad", "PAD", [Pulse, Pulse], Tri, 1, ins(V_TREMOLO_PAD, E, P_SHIVER, D_SLOW), BASS_STD, 1.13),
    v("Glass Pad", "PAD", [Wave, Wave], Tri, 7, ins(V_PAD, E, P_SHIVER, E), BASS_STD, 1.55),
    v("Choir Pad", "PAD", [Wave, Wave], Tri, 9, ins(V_PAD, E, P_SHIVER, E), BASS_STD, 2.11),
    v("Organ", "PAD", [Wave, Wave], Tri, 5, ins(V_ORGAN, E, E, E), BASS_STD, 1.87),
    v("Hat Noise", "PERC", [Noise, Noise], Noise, 1, ins(V_HAT, A_HISS, E, E), ins(V_HAT, A_HISS, E, E), 2.20),
    v("Snare Noise", "PERC", [Noise, Noise], Noise, 1, ins(V_SNARE, A_SNARE, E, E), ins(V_SNARE, A_SNARE, E, E), 2.03),
    v("Kick Drop", "PERC", [Tri, Tri], Tri, 3, ins(V_KICK, A_FALL, E, E), ins(V_KICK, A_FALL, E, E), 1.26),
    v("Tom Pulse", "PERC", [Pulse, Pulse], Tri, 1, ins(V_KICK, A_TOM, E, D_HALF), BASS_PLUCK, 1.09),
    v("Laser", "SFX", [Pulse, Pulse], Tri, 1, ins(V_ZAP, A_LASER, E, D_QUARTER), BASS_STD, 1.08),
    v("Coin", "SFX", [Pulse, Pulse], Tri, 1, ins(V_COIN, A_COIN, E, D_HALF), BASS_STD, 0.88),
    v("Power Up", "SFX", [Pulse, Pulse], Tri, 1, ins(V_LEAD, A_RISE, E, D_FAST), BASS_STD, 0.99),
    v("Engine", "SFX", [Noise, Noise], Noise, 1, ins(m(&[11, 10, 11, 12, 11, 10], 0, N), A_ENGINE, P_WOBBLE, E), ins(V_BASS, A_ENGINE, E, E), 1.47),
];

/// The voice as the settings index it (out of range reads as the first).
pub fn voice(i: i32) -> &'static VoiceDef {
    &VOICES[(i.max(0) as usize).min(COUNT - 1)]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::apps::chipset::macros::{MACRO_MAX, MACRO_MIN, MACROS};

    #[test]
    fn every_voice_is_named_grouped_and_its_macros_stay_in_range() {
        let mut names = std::collections::HashSet::new();
        for vd in VOICES.iter() {
            assert!(names.insert(vd.name), "{} twice", vd.name);
            assert!(["LEAD", "BASS", "ARP", "PAD", "PERC", "SFX"].contains(&vd.group));
            assert!(vd.trim > 0.3 && vd.trim <= 4.0);
            for ins in vd.instr.iter() {
                for k in 0..MACROS {
                    let mut c = ins.m[k];
                    let before = c;
                    c.sanitise(k);
                    assert_eq!(before, c, "{} macro {k} is out of range or its markers are off", vd.name);
                    for x in &before.v[..before.len as usize] {
                        assert!((MACRO_MIN[k]..=MACRO_MAX[k]).contains(x));
                    }
                }
            }
        }
        for g in ["LEAD", "BASS", "ARP", "PAD", "PERC", "SFX"] {
            assert!(VOICES.iter().any(|v| v.group == g), "{g}");
        }
        assert!(COUNT >= 16);
    }
}
