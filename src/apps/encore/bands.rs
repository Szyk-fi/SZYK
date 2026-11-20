//! The starter bands: a few short loops per lane in different styles, so the app opens with something to play over
//! (it stays silent until PLAY). They are written in sixteenth steps and scale degrees, and are turned into notes in
//! the key and scale chosen when they are loaded, so a band is always in key. Lane 1 is the drum kit, lane 2 the
//! bass, lane 3 the keys; lane 4 (the lead) is always left empty for the player.
//!
//! Nobody has judged these by ear: they are ordinary patterns of their styles, written as numbers.

use super::model::*;

/// (sixteenth step, length in sixteenths, scale degree or hit number, velocity).
pub type Step = (u16, u8, i8, u8);

pub struct Band {
    pub name: &'static str,
    /// Bars and steps of lanes 1 to 3.
    pub lanes: [(u8, &'static [Step]); 3],
}

const NONE: (u8, &[Step]) = (0, &[]);

// hits: 0 kick, 1 snare, 2 hat, 3 open hat, 4 clap, 5 tom, 6 rim, 7 crash
const HOUSE_D: &[Step] = &[(0, 1, 0, 118), (4, 1, 0, 112), (8, 1, 0, 116), (12, 1, 0, 112), (2, 1, 2, 70), (6, 1, 2, 84), (10, 1, 2, 70), (14, 1, 3, 80), (4, 1, 4, 96), (12, 1, 4, 100)];
const HOUSE_B: &[Step] = &[(2, 2, 0, 100), (6, 2, 0, 96), (10, 2, 0, 100), (14, 2, 0, 92), (18, 2, 0, 100), (22, 2, 0, 96), (26, 2, 2, 100), (30, 2, -1, 96)];
const HOUSE_K: &[Step] = &[(3, 2, 0, 84), (3, 2, 2, 80), (3, 2, 4, 80), (10, 2, 0, 80), (10, 2, 2, 76), (10, 2, 4, 76), (19, 2, -2, 84), (19, 2, 0, 80), (19, 2, 2, 80), (26, 2, -2, 80), (26, 2, 0, 76), (26, 2, 2, 76)];

const BAP_D: &[Step] = &[
    (0, 1, 0, 118), (7, 1, 0, 96), (10, 1, 0, 108), (4, 1, 1, 110), (12, 1, 1, 112), (16, 1, 0, 118), (22, 1, 0, 100), (26, 1, 0, 108), (20, 1, 1, 110), (28, 1, 1, 114),
    (0, 1, 2, 80), (2, 1, 2, 60), (4, 1, 2, 80), (6, 1, 2, 60), (8, 1, 2, 80), (10, 1, 2, 60), (12, 1, 2, 80), (14, 1, 2, 60), (16, 1, 2, 80), (18, 1, 2, 60), (20, 1, 2, 80), (22, 1, 2, 60), (24, 1, 2, 80), (26, 1, 2, 60), (28, 1, 2, 80), (30, 1, 3, 70),
];
const BAP_B: &[Step] = &[(0, 3, 0, 108), (7, 1, 0, 92), (10, 2, -3, 100), (16, 3, 0, 108), (22, 2, 2, 96), (26, 3, -1, 100)];
const BAP_K: &[Step] = &[(0, 6, 0, 76), (0, 6, 2, 72), (0, 6, 4, 72), (0, 6, 6, 68), (16, 6, -1, 76), (16, 6, 1, 72), (16, 6, 3, 72), (16, 6, 5, 68)];

const DUB_D: &[Step] = &[(8, 1, 0, 116), (8, 1, 6, 100), (2, 1, 2, 70), (6, 1, 2, 80), (10, 1, 2, 70), (14, 1, 2, 80), (24, 1, 0, 116), (24, 1, 6, 100), (18, 1, 2, 70), (22, 1, 2, 80), (26, 1, 2, 70), (30, 1, 3, 76)];
const DUB_B: &[Step] = &[(0, 2, 0, 108), (3, 1, 0, 92), (6, 2, 2, 100), (10, 3, 0, 104), (16, 4, -3, 108), (24, 2, -2, 100), (28, 3, -1, 100)];
const DUB_K: &[Step] = &[(4, 1, 0, 76), (4, 1, 2, 72), (4, 1, 4, 72), (12, 1, 0, 76), (12, 1, 2, 72), (12, 1, 4, 72), (20, 1, -3, 76), (20, 1, -1, 72), (20, 1, 1, 72), (28, 1, -3, 76), (28, 1, -1, 72), (28, 1, 1, 72)];

const AMB_B: &[Step] = &[(0, 30, 0, 90), (32, 30, -2, 88), (64, 30, -4, 90), (96, 30, -3, 88)];
const AMB_K: &[Step] = &[
    (0, 30, 0, 70), (0, 30, 2, 66), (0, 30, 4, 66), (32, 30, -2, 70), (32, 30, 0, 66), (32, 30, 2, 66), (64, 30, -4, 70), (64, 30, -2, 66), (64, 30, 0, 66), (96, 30, -3, 70), (96, 30, -1, 66), (96, 30, 1, 66),
];

const BRK_D: &[Step] = &[
    (0, 1, 0, 118), (10, 1, 0, 108), (4, 1, 1, 112), (12, 1, 1, 112), (16, 1, 0, 118), (19, 1, 0, 96), (26, 1, 0, 108), (20, 1, 1, 112), (28, 1, 1, 116), (31, 1, 1, 80),
    (0, 1, 2, 80), (2, 1, 2, 64), (4, 1, 2, 80), (6, 1, 2, 64), (8, 1, 2, 80), (10, 1, 2, 64), (12, 1, 2, 80), (14, 1, 3, 72), (16, 1, 2, 80), (18, 1, 2, 64), (20, 1, 2, 80), (22, 1, 2, 64), (24, 1, 2, 80), (26, 1, 2, 64), (28, 1, 2, 80), (30, 1, 2, 64),
];
const BRK_B: &[Step] = &[(0, 2, 0, 108), (3, 1, 0, 92), (6, 2, 3, 100), (10, 2, 2, 100), (16, 2, 0, 108), (22, 2, -1, 96), (26, 3, -2, 100)];

pub const BANDS: [Band; 6] = [
    Band { name: "EMPTY", lanes: [NONE, NONE, NONE] },
    Band { name: "HOUSE", lanes: [(1, HOUSE_D), (2, HOUSE_B), (2, HOUSE_K)] },
    Band { name: "BOOM BAP", lanes: [(2, BAP_D), (2, BAP_B), (2, BAP_K)] },
    Band { name: "DUB", lanes: [(2, DUB_D), (2, DUB_B), (2, DUB_K)] },
    Band { name: "AMBIENT", lanes: [NONE, (8, AMB_B), (8, AMB_K)] },
    Band { name: "BREAKS", lanes: [(2, BRK_D), (2, BRK_B), NONE] },
];

/// Lane `lane` of band `band` as a loop. `hits`: the lane's pads are hits (the step's number is then a hit, not a
/// degree). `tonic`: the note degree 0 is.
pub fn render(band: usize, lane: usize, hits: bool, tonic: i32, scale: usize) -> Loop {
    let mut lp = Loop::EMPTY;
    let b = &BANDS[band.min(BANDS.len() - 1)];
    let Some((bars, steps)) = b.lanes.get(lane) else { return lp };
    if *bars == 0 {
        return lp;
    }
    lp.bars = *bars;
    let ticks = lp.ticks();
    for (step, len, v, vel) in steps.iter() {
        let at = *step as i64 * (TPB / 4);
        if at >= ticks {
            continue;
        }
        let note = if hits { HIT_NOTES[(*v).clamp(0, 7) as usize] as i32 } else { tonic + degree_semis(scale, *v as i32) };
        lp.push(Note { at: at as u16, len: ((*len as i64 * (TPB / 4)) - 2).clamp(6, ticks - 3) as u16, note: note.clamp(0, 127) as u8, vel: *vel });
    }
    lp
}

/// A factory preset: a starter band with a tempo, a key and a mix. (name, category, character, purpose, settings as
/// (setting index, value)). `assets/presets/encore.json` is written from this table (see `tests::the_factory_bank`).
pub type Preset = (&'static str, &'static str, &'static str, &'static str, &'static [(usize, i32)]);
pub const CATEGORIES: [&str; 5] = ["Dance", "Beats", "Dub", "Ambient", "Empty"];
pub const PRESETS: [Preset; 6] = [
    ("First Night", "Dance", "driving", "Four on the floor in A minor at 122: kick, off-beat hats and clap, an off-beat bass, two chord stabs. The lead lane is yours.", &[(P_BAND, 1), (P_TEMPO, 122), (P_ROOT, 9), (P_SCALE, 2)]),
    ("Back Room", "Beats", "laid back", "A slow head-nod beat in D dorian at 88 with a walking bass and two long chords. Timing pull is low, so a loose take stays loose.", &[(P_BAND, 2), (P_TEMPO, 88), (P_ROOT, 2), (P_SCALE, 3), (P_PULL, 40), (P_REVSIZE, 40)]),
    ("One Drop", "Dub", "spacious", "A one-drop in G minor at 74: the kick on three, off-beat chords into a long dotted echo.", &[(P_BAND, 3), (P_TEMPO, 74), (P_ROOT, 7), (P_SCALE, 2), (P_ECHOTIME, 2), (P_ECHOFB, 60), (lp(2, L_ECHO), 45), (lp(0, L_SPACE), 20)]),
    ("Slow Glass", "Ambient", "calm", "No drums: eight bars of long bass notes and pad chords in C lydian at 68, in a large room.", &[(P_BAND, 4), (P_TEMPO, 68), (P_ROOT, 0), (P_SCALE, 9), (lp(2, L_VOICE), 4), (lp(2, L_SPACE), 60), (lp(3, L_VOICE), 4), (lp(3, L_ECHO), 40), (P_REVSIZE, 85), (lp(1, L_DUCK), 0)]),
    ("Broken Clock", "Beats", "busy", "A two-bar break in E minor pentatonic at 138 with a moving bass; the keys and lead lanes are empty.", &[(P_BAND, 5), (P_TEMPO, 138), (P_ROOT, 4), (P_SCALE, 7), (P_PULL, 80)]),
    ("Blank Stage", "Empty", "empty", "Four empty lanes at 110 in A minor: build the band yourself, one KEEP at a time.", &[(P_BAND, 0), (P_TEMPO, 110), (P_ROOT, 9), (P_SCALE, 2)]),
];
