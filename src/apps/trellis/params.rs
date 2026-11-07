//! The controls: one table, every value stored 0..1 (a stepped control is `index / (steps - 1)`), and the
//! factory sounds.
//!
//! The first sixteen are the Controls layer's pads (most important first) and 0-7 are the knobs' hero pairs.

pub const C_SOUND: usize = 0;
pub const C_CUTOFF: usize = 1;
pub const C_RES: usize = 2;
pub const C_ATTACK: usize = 3;
pub const C_RELEASE: usize = 4;
pub const C_PERF_MODE: usize = 5;
pub const C_PERF_AMT: usize = 6;
pub const C_FX_AMT: usize = 7;
pub const C_KEY: usize = 8;
pub const C_KEYLOCK: usize = 9;
pub const C_VOICING: usize = 10;
pub const C_BASS_LEVEL: usize = 11;
pub const C_BPM: usize = 12;
pub const C_LEVEL: usize = 13;
pub const C_LOOP: usize = 14;
pub const C_LOOP_SYNC: usize = 15;
pub const C_ENGINE: usize = 16;
pub const C_DECAY: usize = 17;
pub const C_SUSTAIN: usize = 18;
pub const C_ENV_AMT: usize = 19;
pub const C_TIMBRE: usize = 20;
pub const C_DETUNE: usize = 21;
pub const C_SUB: usize = 22;
pub const C_TEXTURE: usize = 23;
pub const C_LFO_RATE: usize = 24;
pub const C_VIBRATO: usize = 25;
pub const C_LFO_FILTER: usize = 26;
pub const C_FX_SEL: usize = 27;
/// The eight effect amounts, in `dsp::FX_NAMES` order.
pub const C_FX0: usize = 28;
pub const C_TRANSPOSE: usize = 36;
pub const C_BASS_VOICING: usize = 37;
pub const C_BASS_ON: usize = 38;
pub const C_BASS_MODE: usize = 39;
pub const C_BASS_SOUND: usize = 40;
pub const C_STYLE: usize = 41;
pub const C_EXT_ADD: usize = 42;
pub const C_SINGLE: usize = 43;
pub const C_TYPE_LATCH: usize = 44;
pub const C_EXT_LATCH: usize = 45;
pub const C_SCALE: usize = 46;
pub const C_STRUM_DIR: usize = 47;
pub const C_ARP_RATE: usize = 48;
pub const C_ARP_GATE: usize = 49;
pub const C_SWING: usize = 50;
pub const C_METRO: usize = 51;
pub const C_METRO_VOL: usize = 52;
pub const C_QUANT: usize = 53;
pub const C_VEL_SENSE: usize = 54;
pub const C_VIEW: usize = 55;
pub const C_LOCK_PERF: usize = 56;
pub const C_LOCK_FX: usize = 57;
pub const C_TRANSPORT: usize = 58;
pub const C_UNDO: usize = 59;
pub const C_ROUTE_CHORD: usize = 60;
pub const C_ROUTE_PERF: usize = 61;
pub const C_ROUTE_BASS: usize = 62;
pub const C_CLICK_SND: usize = 63;
pub const N: usize = 64;

pub struct Ctl {
    pub name: &'static str,
    /// 0 for a continuous control, else the number of positions.
    pub steps: usize,
    pub default: f32,
    /// Whether the control has a modulation input ("Trellis: <name>"). Actions and routes do not.
    pub cv: bool,
}

const fn c(name: &'static str, steps: usize, default: f32) -> Ctl {
    Ctl { name, steps, default, cv: true }
}

const fn act(name: &'static str, steps: usize) -> Ctl {
    Ctl { name, steps, default: 0.0, cv: false }
}

pub const NUM_SOUNDS: usize = 24;

pub const CTLS: [Ctl; N] = [
    act("Sound", NUM_SOUNDS),
    c("Cutoff", 0, 0.7),
    c("Resonance", 0, 0.1),
    c("Attack", 0, 0.1),
    c("Release", 0, 0.35),
    c("Play Mode", 8, 0.0),
    c("Play Amount", 0, 0.3),
    act("Effect Amount", 0),
    c("Key", 12, 0.0),
    c("Key Lock", 2, 1.0),
    c("Voicing", 7, 0.5),
    c("Bass Level", 0, 0.6),
    c("Tempo", 0, 0.296),
    c("Volume", 0, 0.8),
    act("Loop", 5),
    c("Loop Length", 6, 0.0),
    c("Engine", 3, 0.0),
    c("Decay", 0, 0.4),
    c("Sustain", 0, 0.7),
    c("Filter Env", 0, 0.3),
    c("Timbre", 0, 0.3),
    c("Detune", 0, 0.3),
    c("Sub", 0, 0.2),
    c("Texture", 0, 0.1),
    c("LFO Rate", 0, 0.3),
    c("Vibrato", 0, 0.0),
    c("LFO Filter", 0, 0.0),
    c("Effect", 8, 0.0),
    c("Reverb", 0, 0.2),
    c("Delay", 0, 0.0),
    c("Chorus", 0, 0.0),
    c("Phaser", 0, 0.0),
    c("Flanger", 0, 0.0),
    c("Drive", 0, 0.0),
    c("Tremolo", 0, 0.0),
    c("Ensemble", 0, 0.0),
    c("Transpose", 25, 0.5),
    c("Bass Octave", 5, 0.5),
    c("Bass", 2, 1.0),
    c("Bass Mode", 4, 0.0),
    c("Bass Sound", 4, 0.0),
    c("Chord Style", 3, 1.0 / 2.0),
    c("Extra Notes", 2, 0.0),
    c("Single Notes", 3, 0.0),
    c("Triad Hold", 5, 0.0),
    c("Extension Hold", 16, 0.0),
    c("Scale", 16, 1.0 / 15.0),
    c("Strum Direction", 3, 0.0),
    c("Arp Rate", 8, 5.0 / 7.0),
    c("Arp Gate", 0, 0.5),
    c("Swing", 0, 0.0),
    c("Metronome", 2, 0.0),
    c("Click Level", 0, 0.5),
    c("Quantise", 7, 0.0),
    c("Velocity", 2, 1.0),
    c("View", 6, 0.6),
    c("Keep Play Mode", 2, 0.0),
    c("Keep Effects", 2, 0.0),
    c("Sync", 2, 0.0),
    act("Undo", 2),
    act("Chords To", 0),
    act("Play To", 0),
    act("Bass To", 0),
    act("Click Sound", 2),
];

pub fn step_norm(idx: usize, steps: usize) -> f32 {
    if steps < 2 {
        0.0
    } else {
        idx.min(steps - 1) as f32 / (steps - 1) as f32
    }
}

pub fn norm_step(v: f32, steps: usize) -> usize {
    if steps < 2 {
        0
    } else {
        (v.clamp(0.0, 1.0) * (steps - 1) as f32).round() as usize
    }
}

pub fn bpm_of(norm: f32) -> f32 {
    30.0 + 270.0 * norm.clamp(0.0, 1.0)
}

pub fn norm_of_bpm(bpm: f32) -> f32 {
    ((bpm - 30.0) / 270.0).clamp(0.0, 1.0)
}

/// The controls a sound change leaves alone: they belong to the player, not the patch. The play mode and the
/// effects are the player's too while they are kept (the Keep switches).
pub fn sound_keeps(i: usize, keep_perf: bool, keep_fx: bool) -> bool {
    match i {
        C_SOUND | C_LEVEL | C_KEY | C_KEYLOCK | C_SCALE | C_VOICING | C_BPM | C_TRANSPOSE | C_BASS_VOICING | C_BASS_ON | C_BASS_MODE | C_STYLE | C_EXT_ADD | C_SINGLE | C_TYPE_LATCH | C_EXT_LATCH | C_STRUM_DIR | C_ARP_RATE | C_ARP_GATE | C_SWING | C_METRO | C_METRO_VOL | C_CLICK_SND | C_QUANT | C_VEL_SENSE | C_VIEW | C_LOCK_PERF | C_LOCK_FX | C_TRANSPORT | C_LOOP_SYNC | C_LOOP | C_UNDO | C_FX_AMT | C_ROUTE_CHORD | C_ROUTE_PERF | C_ROUTE_BASS | C_FX_SEL => true,
        C_PERF_MODE | C_PERF_AMT => keep_perf,
        x if (C_FX0..C_FX0 + 8).contains(&x) => keep_fx,
        _ => false,
    }
}

type Sound = (&'static str, &'static [(usize, f32)]);

const REV: usize = C_FX0;
const DEL: usize = C_FX0 + 1;
const CHO: usize = C_FX0 + 2;
const PHA: usize = C_FX0 + 3;
const FLA: usize = C_FX0 + 4;
const DRV: usize = C_FX0 + 5;
const TRM: usize = C_FX0 + 6;
const ENS: usize = C_FX0 + 7;
const E_AN: f32 = 0.0;
const E_FM: f32 = 0.5;
const E_RD: f32 = 1.0;
const PAD: f32 = 0.0;
const STRUM: f32 = 1.0 / 7.0;
const SLOP: f32 = 3.0 / 7.0;
const ARP: f32 = 4.0 / 7.0;
const PATT: f32 = 6.0 / 7.0;
const HARP: f32 = 1.0;

/// Original factory sounds. Anything not listed is the control's default.
pub const SOUNDS: [Sound; NUM_SOUNDS] = [
    ("Velvet Pad", &[(C_ENGINE, E_AN), (C_CUTOFF, 0.55), (C_ATTACK, 0.45), (C_RELEASE, 0.6), (C_TIMBRE, 0.2), (C_DETUNE, 0.5), (C_SUB, 0.2), (CHO, 0.4), (REV, 0.35)]),
    ("Glass Choir", &[(C_ENGINE, E_AN), (C_CUTOFF, 0.65), (C_RES, 0.2), (C_ATTACK, 0.5), (C_RELEASE, 0.7), (C_TIMBRE, 0.8), (C_DETUNE, 0.35), (C_SUB, 0.0), (ENS, 0.5), (REV, 0.5)]),
    ("Slow Tide", &[(C_ENGINE, E_AN), (C_CUTOFF, 0.35), (C_RES, 0.3), (C_ENV_AMT, 0.5), (C_ATTACK, 0.6), (C_DECAY, 0.7), (C_SUSTAIN, 0.5), (C_RELEASE, 0.7), (C_LFO_FILTER, 0.3), (C_LFO_RATE, 0.1), (PHA, 0.4), (REV, 0.45)]),
    ("Copper Strings", &[(C_ENGINE, E_AN), (C_CUTOFF, 0.6), (C_ATTACK, 0.35), (C_RELEASE, 0.45), (C_TIMBRE, 0.0), (C_DETUNE, 0.7), (C_VIBRATO, 0.2), (C_LFO_RATE, 0.45), (ENS, 0.7), (REV, 0.3)]),
    ("Soft Brass", &[(C_ENGINE, E_AN), (C_CUTOFF, 0.4), (C_RES, 0.15), (C_ENV_AMT, 0.55), (C_ATTACK, 0.3), (C_DECAY, 0.45), (C_SUSTAIN, 0.65), (C_RELEASE, 0.25), (C_TIMBRE, 0.1), (C_DETUNE, 0.25), (CHO, 0.25), (REV, 0.2)]),
    ("Lantern Keys", &[(C_ENGINE, E_AN), (C_CUTOFF, 0.5), (C_ENV_AMT, 0.5), (C_ATTACK, 0.0), (C_DECAY, 0.4), (C_SUSTAIN, 0.2), (C_RELEASE, 0.35), (C_TIMBRE, 0.7), (C_SUB, 0.3), (CHO, 0.3), (DEL, 0.25), (REV, 0.3)]),
    ("Night Drive", &[(C_ENGINE, E_AN), (C_CUTOFF, 0.45), (C_RES, 0.25), (C_ENV_AMT, 0.35), (C_ATTACK, 0.05), (C_SUSTAIN, 0.8), (C_RELEASE, 0.4), (C_DETUNE, 0.6), (C_SUB, 0.4), (CHO, 0.35), (DEL, 0.3), (REV, 0.3), (C_PERF_MODE, ARP), (C_PERF_AMT, 0.1)]),
    ("Warm Fifths", &[(C_ENGINE, E_AN), (C_CUTOFF, 0.3), (C_RES, 0.1), (C_ATTACK, 0.2), (C_RELEASE, 0.5), (C_TIMBRE, 0.5), (C_SUB, 0.5), (DRV, 0.15), (REV, 0.25)]),
    ("Dust Organ", &[(C_ENGINE, E_AN), (C_CUTOFF, 0.8), (C_ATTACK, 0.0), (C_SUSTAIN, 1.0), (C_RELEASE, 0.1), (C_TIMBRE, 1.0), (C_DETUNE, 0.1), (C_SUB, 0.8), (C_TEXTURE, 0.12), (TRM, 0.3), (DRV, 0.2), (REV, 0.2)]),
    ("Tide Pluck", &[(C_ENGINE, E_AN), (C_CUTOFF, 0.28), (C_RES, 0.3), (C_ENV_AMT, 0.65), (C_ATTACK, 0.0), (C_DECAY, 0.3), (C_SUSTAIN, 0.0), (C_RELEASE, 0.3), (C_TIMBRE, 0.3), (DEL, 0.4), (REV, 0.25), (C_PERF_MODE, STRUM), (C_PERF_AMT, 0.25)]),
    ("Crystal Bells", &[(C_ENGINE, E_FM), (C_CUTOFF, 0.9), (C_ATTACK, 0.0), (C_DECAY, 0.6), (C_SUSTAIN, 0.0), (C_RELEASE, 0.55), (C_TIMBRE, 0.75), (C_TEXTURE, 0.5), (C_DETUNE, 0.3), (C_SUB, 0.0), (REV, 0.5), (DEL, 0.2)]),
    ("Glasswork", &[(C_ENGINE, E_FM), (C_CUTOFF, 0.8), (C_ATTACK, 0.15), (C_DECAY, 0.5), (C_SUSTAIN, 0.6), (C_RELEASE, 0.5), (C_TIMBRE, 0.45), (C_TEXTURE, 0.35), (C_DETUNE, 0.5), (CHO, 0.35), (REV, 0.4)]),
    ("Rubber Tine", &[(C_ENGINE, E_FM), (C_CUTOFF, 0.75), (C_ATTACK, 0.0), (C_DECAY, 0.45), (C_SUSTAIN, 0.15), (C_RELEASE, 0.3), (C_TIMBRE, 0.2), (C_TEXTURE, 0.55), (C_DETUNE, 0.1), (C_SUB, 0.3), (CHO, 0.3), (TRM, 0.2), (REV, 0.25)]),
    ("Neon Marimba", &[(C_ENGINE, E_FM), (C_CUTOFF, 0.7), (C_ATTACK, 0.0), (C_DECAY, 0.25), (C_SUSTAIN, 0.0), (C_RELEASE, 0.2), (C_TIMBRE, 0.55), (C_TEXTURE, 0.4), (DEL, 0.35), (REV, 0.25), (C_PERF_MODE, PATT), (C_PERF_AMT, 0.43)]),
    ("Hollow Vox", &[(C_ENGINE, E_FM), (C_CUTOFF, 0.55), (C_RES, 0.15), (C_ATTACK, 0.4), (C_DECAY, 0.6), (C_SUSTAIN, 0.7), (C_RELEASE, 0.55), (C_TIMBRE, 0.1), (C_TEXTURE, 0.3), (C_DETUNE, 0.6), (ENS, 0.5), (REV, 0.45)]),
    ("Frost Pad", &[(C_ENGINE, E_FM), (C_CUTOFF, 0.6), (C_ATTACK, 0.55), (C_DECAY, 0.7), (C_SUSTAIN, 0.8), (C_RELEASE, 0.7), (C_TIMBRE, 0.35), (C_TEXTURE, 0.25), (C_DETUNE, 0.7), (C_VIBRATO, 0.15), (PHA, 0.35), (REV, 0.55)]),
    ("Spark Bell", &[(C_ENGINE, E_FM), (C_CUTOFF, 0.95), (C_ATTACK, 0.0), (C_DECAY, 0.35), (C_SUSTAIN, 0.0), (C_RELEASE, 0.4), (C_TIMBRE, 0.9), (C_TEXTURE, 0.7), (DEL, 0.45), (REV, 0.4), (C_PERF_MODE, HARP), (C_PERF_AMT, 0.2)]),
    ("Deep Lake", &[(C_ENGINE, E_FM), (C_CUTOFF, 0.4), (C_RES, 0.2), (C_ATTACK, 0.35), (C_DECAY, 0.8), (C_SUSTAIN, 0.6), (C_RELEASE, 0.75), (C_TIMBRE, 0.0), (C_TEXTURE, 0.6), (C_SUB, 0.5), (FLA, 0.3), (REV, 0.6)]),
    ("Reed Room", &[(C_ENGINE, E_RD), (C_CUTOFF, 0.7), (C_ATTACK, 0.0), (C_DECAY, 0.5), (C_SUSTAIN, 0.3), (C_RELEASE, 0.3), (C_TIMBRE, 0.5), (C_DETUNE, 0.4), (C_TEXTURE, 0.3), (TRM, 0.25), (CHO, 0.2), (REV, 0.25)]),
    ("Tine Room", &[(C_ENGINE, E_RD), (C_CUTOFF, 0.8), (C_ATTACK, 0.0), (C_DECAY, 0.55), (C_SUSTAIN, 0.2), (C_RELEASE, 0.35), (C_TIMBRE, 0.25), (C_DETUNE, 0.7), (C_TEXTURE, 0.35), (CHO, 0.35), (REV, 0.3)]),
    ("Dusty Reed", &[(C_ENGINE, E_RD), (C_CUTOFF, 0.55), (C_RES, 0.1), (C_ATTACK, 0.0), (C_DECAY, 0.45), (C_SUSTAIN, 0.25), (C_RELEASE, 0.3), (C_TIMBRE, 0.7), (C_DETUNE, 0.55), (C_TEXTURE, 0.55), (DRV, 0.25), (PHA, 0.2), (REV, 0.2)]),
    ("Open Reed", &[(C_ENGINE, E_RD), (C_CUTOFF, 0.9), (C_ATTACK, 0.0), (C_DECAY, 0.6), (C_SUSTAIN, 0.35), (C_RELEASE, 0.4), (C_TIMBRE, 0.4), (C_DETUNE, 0.3), (C_TEXTURE, 0.2), (ENS, 0.25), (REV, 0.35), (C_PERF_MODE, SLOP), (C_PERF_AMT, 0.35)]),
    ("Velvet Reed", &[(C_ENGINE, E_RD), (C_CUTOFF, 0.5), (C_ATTACK, 0.02), (C_DECAY, 0.55), (C_SUSTAIN, 0.4), (C_RELEASE, 0.45), (C_TIMBRE, 0.15), (C_DETUNE, 0.2), (C_TEXTURE, 0.15), (C_SUB, 0.4), (CHO, 0.4), (REV, 0.4)]),
    ("Amber Reed", &[(C_ENGINE, E_RD), (C_CUTOFF, 0.65), (C_ATTACK, 0.0), (C_DECAY, 0.6), (C_SUSTAIN, 0.3), (C_RELEASE, 0.35), (C_TIMBRE, 0.6), (C_DETUNE, 0.85), (C_TEXTURE, 0.4), (DRV, 0.35), (TRM, 0.4), (DEL, 0.2), (REV, 0.25)]),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_is_consistent() {
        assert_eq!(CTLS.len(), N);
        assert_eq!(CTLS[C_SOUND].steps, NUM_SOUNDS);
        assert_eq!(CTLS[C_FX0 + 7].name, "Ensemble");
        assert_eq!(CTLS[C_FX0].name, "Reverb");
        let mut names: Vec<&str> = CTLS.iter().map(|c| c.name).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), N, "every control has its own name (the modulation inputs are named by it)");
        for (i, c) in CTLS.iter().enumerate() {
            assert!((0.0..=1.0).contains(&c.default), "{}", c.name);
            if c.steps > 1 {
                // A stepped default sits exactly on a step.
                let s = norm_step(c.default, c.steps);
                assert!((step_norm(s, c.steps) - c.default).abs() < 1e-3, "{} default {} is not a step of {}", c.name, c.default, c.steps);
            }
            let _ = i;
        }
        assert!((bpm_of(CTLS[C_BPM].default) - 110.0).abs() < 0.5);
    }

    #[test]
    fn every_factory_sound_names_real_controls_in_range() {
        let mut names = std::collections::BTreeSet::new();
        for (name, list) in SOUNDS.iter() {
            assert!(names.insert(*name), "{name} twice");
            for &(i, v) in list.iter() {
                assert!(i < N, "{name}");
                assert!((0.0..=1.0).contains(&v), "{name}: {} = {v}", CTLS[i].name);
                assert!(!sound_keeps(i, false, false) || i == C_PERF_MODE || i == C_PERF_AMT, "{name} sets {}, which a sound leaves to the player", CTLS[i].name);
            }
        }
        assert_eq!(names.len(), NUM_SOUNDS);
    }

    #[test]
    fn the_sounds_cover_all_three_engines() {
        let mut seen = [0; 3];
        for (_, list) in SOUNDS.iter() {
            let e = list.iter().find(|(i, _)| *i == C_ENGINE).map(|(_, v)| norm_step(*v, 3)).unwrap_or(0);
            seen[e] += 1;
        }
        assert!(seen.iter().all(|&n| n >= 5), "{seen:?}");
    }
}
