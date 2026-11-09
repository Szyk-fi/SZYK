//! EMCEE's flow engine: syllable-level rhythm patterns for sixteen rap styles, made by a pure function of
//! (style, controls, seed). No audio-thread allocation (the pattern is a fixed array filled in place), no global
//! state, and the same inputs always give the same bytes, so the screen and the audio thread each build their own copy
//! and agree.
//!
//! Time is in *ticks*: 24 per quarter note (a 16th is 6 ticks, a triplet 8th 8, a triplet 16th 4, a 32nd 3), 96 per
//! bar. A syllable sits on a tick plus a fine offset (1/8 tick) that carries swing, pocket and human drift.
//!
//! Every random draw is a stateless hash of (stream seed, slot key, purpose), so `Variation` can say, slot by slot,
//! whether a later cycle repeats the first one's choice or draws its own: 0 repeats exactly, 1 never does.
//!
//! The styles are generic rhythmic archetypes written from how flows are described (where phrases start, how
//! syllables cluster, what is stressed). Nothing here copies a particular artist, verse or recording.
#![allow(dead_code)]

pub const TPB: u32 = 24;
pub const BAR: u32 = 96;
pub const MAX_BARS: usize = 8;
pub const MAXS: usize = 512;

pub const F_PHRASE: u8 = 1; // first syllable of a phrase
pub const F_BREATH: u8 = 2; // a breath is taken just before it
pub const F_END: u8 = 4; // last syllable of a phrase
pub const F_ADLIB: u8 = 8; // an ad-lib shout, not part of the verse
pub const F_WORD: u8 = 16; // starts a word

/// One syllable of a flow.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Syl {
    pub tick: u16,
    /// Fine timing in 1/8 ticks (swing, pocket, drift).
    pub off: i8,
    /// Length in ticks.
    pub len: u16,
    /// 1..127
    pub vel: u8,
    pub accent: bool,
    pub flags: u8,
    /// Contour in semitones around the voice's centre.
    pub pitch: i8,
    pub vowel: u8,
    pub vowel2: u8,
    pub onset: u8,
    pub coda: u8,
}

impl Syl {
    pub const ZERO: Syl = Syl { tick: 0, off: 0, len: 0, vel: 0, accent: false, flags: 0, pitch: 0, vowel: 0, vowel2: 0, onset: 0, coda: 0 };
    /// Start time in ticks, fine offset included.
    pub fn start(&self) -> f32 {
        self.tick as f32 + self.off as f32 / 8.0
    }
    pub fn has(&self, f: u8) -> bool {
        self.flags & f != 0
    }
}

pub struct Pattern {
    pub n: usize,
    pub bars: usize,
    pub syl: [Syl; MAXS],
}

impl Pattern {
    pub const fn new() -> Pattern {
        Pattern { n: 0, bars: 2, syl: [Syl::ZERO; MAXS] }
    }
    pub fn list(&self) -> &[Syl] {
        &self.syl[..self.n]
    }
    pub fn loop_ticks(&self) -> u32 {
        self.bars as u32 * BAR
    }
}

impl Default for Pattern {
    fn default() -> Self {
        Pattern::new()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GenParams {
    pub style: usize,
    pub density: f32,
    pub swing: f32,
    pub pocket: f32,
    pub accent: f32,
    pub variation: f32,
    pub breath: f32,
    pub adlib: f32,
    pub seed: u32,
    pub bars: usize,
    /// Presses of MUTATE: each one re-rolls about a third of the slots.
    pub mutate: u32,
}

impl GenParams {
    pub fn default_for(style: usize) -> GenParams {
        GenParams { style, density: 0.5, swing: 0.5, pocket: 0.5, accent: 0.6, variation: 0.3, breath: 0.5, adlib: 0.5, seed: 1, bars: 4, mutate: 0 }
    }
}

// ---- consonants and vowels (the voice owns what they sound like) ----
pub const C_NONE: u8 = 0;
pub const C_P: u8 = 1;
pub const C_T: u8 = 2;
pub const C_K: u8 = 3;
pub const C_B: u8 = 4;
pub const C_D: u8 = 5;
pub const C_G: u8 = 6;
pub const C_S: u8 = 7;
pub const C_SH: u8 = 8;
pub const C_F: u8 = 9;
pub const C_Z: u8 = 10;
pub const C_M: u8 = 11;
pub const C_N: u8 = 12;
pub const C_L: u8 = 13;
pub const C_R: u8 = 14;
pub const C_W: u8 = 15;
pub const C_Y: u8 = 16;
pub const C_H: u8 = 17;
pub const C_V: u8 = 18;
pub const N_CONS: usize = 19;

pub const V_AH: u8 = 0;
pub const V_EH: u8 = 1;
pub const V_EE: u8 = 2;
pub const V_OH: u8 = 3;
pub const V_OO: u8 = 4;
pub const V_AE: u8 = 5;
pub const V_UH: u8 = 6;
pub const V_ER: u8 = 7;
pub const V_IH: u8 = 8;
pub const V_AW: u8 = 9;
pub const N_VOWELS: usize = 10;

pub struct Style {
    pub name: &'static str,
    pub tag: &'static str,
    pub about: &'static str,
    /// (unit in ticks, weight): the slot size is picked per beat from these.
    pub grid: &'static [(u8, u8)],
    pub dens: f32,
    pub swing: f32,
    pub pocket: f32,
    /// How readily one syllable follows another (words, runs).
    pub cluster: f32,
    pub legato: f32,
    /// Length of the last syllable of a phrase, ticks.
    pub tail: u8,
    /// Bars the phrase layout repeats over (1 or 2).
    pub cycle: u8,
    /// (start tick, length in ticks) of each phrase in the cycle.
    pub phrases: &'static [(u16, u16)],
    /// Phrases are laid out by the seed instead of fixed.
    pub free: bool,
    /// Strictly machine-like: fixed level, arpeggiated pitch, cycling vowels.
    pub robot: bool,
    /// Odd phrases answer the even ones: calls are sparse and loud, answers dense.
    pub call_resp: bool,
    /// Ticks in the bar that carry stress.
    pub stress: &'static [u16],
    pub vowels: &'static [u8],
    pub onsets: &'static [u8],
    pub codas: &'static [u8],
    pub coda_p: f32,
    /// How often a phrase reuses one small vowel set (assonance).
    pub assonance: f32,
    /// Pitch movement of the speaking contour, semitones.
    pub contour: f32,
    /// Fall across a phrase, semitones.
    pub decl: f32,
    pub breath: f32,
    pub adlib: f32,
    /// A tempo the style sits well at (shown on the picker; the clock decides the real one).
    pub bpm: u16,
}

const NONE: &[(u16, u16)] = &[];

pub const STYLES: [Style; 16] = [
    Style {
        name: "BOOM BAP",
        tag: "steady, behind the beat",
        about: "Four-bar-minded pockets: 16ths and 8ths, phrases that stop before the bar does, stress on 2 and 4.",
        grid: &[(6, 3), (12, 2)],
        dens: 0.62, swing: 0.30, pocket: 0.35, cluster: 0.45, legato: 0.80, tail: 10, cycle: 2,
        phrases: &[(0, 84), (96 + 6, 84)],
        free: false, robot: false, call_resp: false,
        stress: &[24, 72],
        vowels: &[V_AH, V_EH, V_OH, V_AW, V_UH],
        onsets: &[C_T, C_K, C_B, C_D, C_S, C_N, C_M, C_L, C_R],
        codas: &[C_T, C_K, C_N, C_D, C_S], coda_p: 0.40, assonance: 0.45,
        contour: 2.5, decl: 2.0, breath: 0.5, adlib: 0.25, bpm: 90,
    },
    Style {
        name: "OLD SCHOOL",
        tag: "chanted, square, on the grid",
        about: "Couplet chant: eighths and sixteenths locked square to the kick, two phrases a bar, little swing.",
        grid: &[(12, 3), (6, 2)],
        dens: 0.55, swing: 0.05, pocket: 0.0, cluster: 0.35, legato: 0.70, tail: 8, cycle: 1,
        phrases: &[(0, 44), (48, 44)],
        free: false, robot: false, call_resp: false,
        stress: &[0, 24, 48, 72],
        vowels: &[V_AH, V_OH, V_EH, V_EE, V_AE],
        onsets: &[C_T, C_K, C_D, C_B, C_S, C_N, C_L, C_G],
        codas: &[C_T, C_K, C_D], coda_p: 0.30, assonance: 0.55,
        contour: 1.5, decl: 1.0, breath: 0.3, adlib: 0.30, bpm: 100,
    },
    Style {
        name: "WEST BOUNCE",
        tag: "swung, relaxed, melodic",
        about: "A whole bar per phrase, heavy swing on the sixteenths, easy rolling contour with a lazy fall.",
        grid: &[(6, 3), (12, 2)],
        dens: 0.50, swing: 0.55, pocket: 0.55, cluster: 0.50, legato: 0.90, tail: 14, cycle: 1,
        phrases: &[(0, 90)],
        free: false, robot: false, call_resp: false,
        stress: &[0, 48],
        vowels: &[V_AH, V_OH, V_OO, V_AW, V_UH],
        onsets: &[C_G, C_D, C_L, C_N, C_W, C_Y, C_M, C_B],
        codas: &[C_N, C_M, C_G], coda_p: 0.25, assonance: 0.50,
        contour: 3.0, decl: 3.0, breath: 0.4, adlib: 0.35, bpm: 94,
    },
    Style {
        name: "CALL & RESPONSE",
        tag: "shout, then answer",
        about: "Southern pattern: a sparse, loud call on one bar, a dense answer on the next, ad-libs filling the gaps.",
        grid: &[(12, 3), (24, 2), (6, 1)],
        dens: 0.50, swing: 0.10, pocket: 0.20, cluster: 0.40, legato: 0.85, tail: 16, cycle: 2,
        phrases: &[(0, 60), (96 + 12, 78)],
        free: false, robot: false, call_resp: true,
        stress: &[0, 24, 48, 72],
        vowels: &[V_OH, V_AH, V_AW, V_UH],
        onsets: &[C_G, C_B, C_D, C_H, C_Y, C_W],
        codas: &[C_T, C_K], coda_p: 0.25, assonance: 0.60,
        contour: 2.0, decl: 1.0, breath: 0.4, adlib: 0.60, bpm: 76,
    },
    Style {
        name: "CRUNK CHANT",
        tag: "stadium shouts on the beat",
        about: "Big gang-chant hits on the quarter and eighth, short phrases, accents everywhere.",
        grid: &[(24, 3), (12, 2)],
        dens: 0.45, swing: 0.0, pocket: 0.0, cluster: 0.20, legato: 0.60, tail: 14, cycle: 1,
        phrases: &[(0, 36), (48, 36)],
        free: false, robot: false, call_resp: false,
        stress: &[0, 24, 48, 72],
        vowels: &[V_AH, V_OH, V_AW, V_EH],
        onsets: &[C_G, C_B, C_K, C_Y, C_H, C_D],
        codas: &[C_T, C_K], coda_p: 0.50, assonance: 0.70,
        contour: 1.0, decl: 0.5, breath: 0.3, adlib: 0.55, bpm: 74,
    },
    Style {
        name: "TRAP TRIPLET",
        tag: "triplet rolls and holes",
        about: "Triplet eighths with sixteenth-triplet rolls, runs that start and stop on a dime, sparse breathing space.",
        grid: &[(8, 4), (4, 1), (12, 1)],
        dens: 0.60, swing: 0.0, pocket: 0.15, cluster: 0.60, legato: 0.60, tail: 12, cycle: 1,
        phrases: &[(0, 90)],
        free: false, robot: false, call_resp: false,
        stress: &[0, 24, 48],
        vowels: &[V_AH, V_UH, V_EH, V_OH],
        onsets: &[C_T, C_K, C_G, C_D, C_B, C_S, C_N, C_Z],
        codas: &[C_T, C_S, C_K], coda_p: 0.30, assonance: 0.50,
        contour: 2.0, decl: 1.5, breath: 0.2, adlib: 0.50, bpm: 140,
    },
    Style {
        name: "DOUBLE TIME",
        tag: "straight sixteenths, driving",
        about: "A flat-out run of sixteenths through most of the bar, locked, with a short breath at the end.",
        grid: &[(6, 5), (3, 1)],
        dens: 0.75, swing: 0.05, pocket: 0.05, cluster: 0.70, legato: 0.65, tail: 6, cycle: 1,
        phrases: &[(0, 90)],
        free: false, robot: false, call_resp: false,
        stress: &[0, 24, 48, 72],
        vowels: &[V_AH, V_EH, V_IH, V_AE, V_OH],
        onsets: &[C_T, C_K, C_D, C_B, C_S, C_N, C_R, C_L],
        codas: &[C_T, C_K, C_S, C_D], coda_p: 0.35, assonance: 0.45,
        contour: 1.8, decl: 1.5, breath: 0.5, adlib: 0.20, bpm: 85,
    },
    Style {
        name: "CHOPPER",
        tag: "machine-gun bursts",
        about: "Thirty-second and triplet bursts with sudden gaps; very high syllable counts, hard consonants.",
        grid: &[(6, 2), (4, 2), (3, 2)],
        dens: 0.85, swing: 0.0, pocket: 0.0, cluster: 0.85, legato: 0.55, tail: 5, cycle: 1,
        phrases: &[(0, 92)],
        free: false, robot: false, call_resp: false,
        stress: &[0, 24, 48, 72],
        vowels: &[V_AH, V_EH, V_IH, V_AE, V_UH],
        onsets: &[C_T, C_K, C_D, C_B, C_P, C_G, C_S],
        codas: &[C_T, C_K, C_D, C_P], coda_p: 0.50, assonance: 0.60,
        contour: 1.5, decl: 1.0, breath: 0.6, adlib: 0.15, bpm: 98,
    },
    Style {
        name: "SING-RAP",
        tag: "held notes, wide melody",
        about: "Sparse long syllables on eighths, big pitch steps, held tails: the flow leans toward song.",
        grid: &[(12, 3), (6, 2), (8, 1)],
        dens: 0.42, swing: 0.20, pocket: 0.25, cluster: 0.35, legato: 1.0, tail: 28, cycle: 2,
        phrases: &[(0, 66), (96, 78)],
        free: false, robot: false, call_resp: false,
        stress: &[0, 48],
        vowels: &[V_AH, V_EH, V_OH, V_OO, V_EE],
        onsets: &[C_L, C_N, C_M, C_W, C_Y, C_D, C_B],
        codas: &[C_N, C_M], coda_p: 0.15, assonance: 0.60,
        contour: 6.0, decl: 0.0, breath: 0.6, adlib: 0.30, bpm: 100,
    },
    Style {
        name: "MUMBLE DRAG",
        tag: "slurred, far behind",
        about: "Soft-edged syllables, low contour, everything dragged behind the beat so the words blur into the groove.",
        grid: &[(12, 3), (8, 2), (6, 1)],
        dens: 0.38, swing: 0.40, pocket: 0.85, cluster: 0.55, legato: 0.95, tail: 18, cycle: 2,
        phrases: &[(6, 70), (96 + 12, 72)],
        free: false, robot: false, call_resp: false,
        stress: &[0, 48],
        vowels: &[V_UH, V_ER, V_AH, V_IH, V_OH],
        onsets: &[C_M, C_N, C_L, C_W, C_D, C_B, C_Y],
        codas: &[C_N, C_M], coda_p: 0.15, assonance: 0.55,
        contour: 1.2, decl: 2.0, breath: 0.4, adlib: 0.40, bpm: 130,
    },
    Style {
        name: "DRILL",
        tag: "sliding, dark, off-beat stress",
        about: "Stress lands off the beat, triplet slides inside straight bars, cold flat delivery with clipped endings.",
        grid: &[(12, 3), (8, 1), (6, 2)],
        dens: 0.50, swing: 0.15, pocket: 0.10, cluster: 0.50, legato: 0.70, tail: 10, cycle: 1,
        phrases: &[(0, 54), (60, 34)],
        free: false, robot: false, call_resp: false,
        stress: &[36, 60, 84],
        vowels: &[V_AH, V_AW, V_UH, V_EH],
        onsets: &[C_K, C_T, C_G, C_D, C_B, C_N],
        codas: &[C_T, C_K, C_N], coda_p: 0.35, assonance: 0.50,
        contour: 1.2, decl: 1.0, breath: 0.3, adlib: 0.35, bpm: 142,
    },
    Style {
        name: "GRIME 140",
        tag: "hard, clipped, relentless",
        about: "Staccato eighths and sixteenths with hammered downbeats; short hard syllables, no breathing room.",
        grid: &[(12, 3), (6, 3)],
        dens: 0.70, swing: 0.0, pocket: 0.0, cluster: 0.55, legato: 0.50, tail: 6, cycle: 1,
        phrases: &[(0, 90)],
        free: false, robot: false, call_resp: false,
        stress: &[0, 12, 48, 60],
        vowels: &[V_EH, V_AH, V_IH, V_AW, V_AE],
        onsets: &[C_T, C_K, C_D, C_G, C_B, C_S, C_SH],
        codas: &[C_T, C_K, C_S, C_D], coda_p: 0.50, assonance: 0.45,
        contour: 2.5, decl: 1.0, breath: 0.2, adlib: 0.30, bpm: 140,
    },
    Style {
        name: "MULTISYLLABIC",
        tag: "dense rhyme chains",
        about: "Long unbroken word runs where the same vowels recur through the phrase, steady pace, rare silences.",
        grid: &[(6, 4), (12, 1), (4, 1)],
        dens: 0.80, swing: 0.10, pocket: 0.15, cluster: 0.80, legato: 0.85, tail: 8, cycle: 1,
        phrases: &[(0, 94)],
        free: false, robot: false, call_resp: false,
        stress: &[0, 24, 48, 72],
        vowels: &[V_AH, V_EH, V_IH, V_OH, V_AE, V_UH],
        onsets: &[C_T, C_K, C_D, C_B, C_S, C_N, C_L, C_R, C_M, C_F],
        codas: &[C_T, C_K, C_N, C_S, C_D, C_M], coda_p: 0.40, assonance: 0.90,
        contour: 2.0, decl: 1.0, breath: 0.4, adlib: 0.10, bpm: 88,
    },
    Style {
        name: "FREESTYLE",
        tag: "ragged phrases, real breaths",
        about: "Phrase lengths and gaps change from the seed; breaths are audible and ad-libs fill the pauses.",
        grid: &[(6, 3), (12, 2), (8, 1)],
        dens: 0.60, swing: 0.25, pocket: 0.25, cluster: 0.55, legato: 0.80, tail: 12, cycle: 2,
        phrases: NONE,
        free: true, robot: false, call_resp: false,
        stress: &[0, 24, 48, 72],
        vowels: &[V_AH, V_EH, V_OH, V_UH, V_AW, V_IH],
        onsets: &[C_T, C_K, C_B, C_D, C_S, C_N, C_M, C_L, C_R, C_G],
        codas: &[C_T, C_K, C_N, C_S], coda_p: 0.35, assonance: 0.40,
        contour: 3.0, decl: 2.5, breath: 1.0, adlib: 0.40, bpm: 92,
    },
    Style {
        name: "ROBOT FLOW",
        tag: "quantised machine speech",
        about: "Every syllable exactly on a sixteenth at one level, looping arpeggio pitch and cycling vowels.",
        grid: &[(6, 1)],
        dens: 0.70, swing: 0.0, pocket: 0.0, cluster: 0.0, legato: 0.50, tail: 5, cycle: 1,
        phrases: &[(0, 96)],
        free: false, robot: true, call_resp: false,
        stress: &[0, 48],
        vowels: &[V_AH, V_EH, V_EE, V_OH, V_OO],
        onsets: &[C_T, C_K, C_D, C_Z, C_N],
        codas: &[], coda_p: 0.0, assonance: 0.0,
        contour: 0.0, decl: 0.0, breath: 0.0, adlib: 0.0, bpm: 120,
    },
    Style {
        name: "ABSTRACT POLY",
        tag: "odd grids, wide leaps",
        about: "Syllables on 5, 7, 9, 10 and 15 tick grids that cross the beat, jumping pitch: rhythm as texture.",
        grid: &[(5, 2), (7, 2), (9, 2), (10, 2), (15, 1)],
        dens: 0.45, swing: 0.0, pocket: 0.0, cluster: 0.35, legato: 0.75, tail: 12, cycle: 2,
        phrases: NONE,
        free: true, robot: false, call_resp: false,
        stress: &[0],
        vowels: &[V_AH, V_EH, V_EE, V_OH, V_OO, V_AE, V_UH, V_ER, V_IH, V_AW],
        onsets: &[C_T, C_K, C_P, C_F, C_S, C_SH, C_M, C_N, C_L, C_R, C_Y, C_V],
        codas: &[C_T, C_S, C_K], coda_p: 0.25, assonance: 0.15,
        contour: 8.0, decl: 0.0, breath: 0.2, adlib: 0.20, bpm: 110,
    },
];

pub const N_STYLES: usize = STYLES.len();

// ---- hashing ----
#[inline]
pub fn mix32(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^ (x >> 16)
}

/// 0..1 from (stream, a, b).
#[inline]
pub fn rnd(seed: u32, a: u32, b: u32) -> f32 {
    let h = mix32(seed ^ mix32(a.wrapping_mul(0x9E37_79B1) ^ mix32(b.wrapping_add(0x85EB_CA6B))));
    (h >> 8) as f32 / 16_777_216.0
}

fn pick<T: Copy>(list: &[T], r: f32) -> Option<T> {
    if list.is_empty() {
        None
    } else {
        Some(list[((r * list.len() as f32) as usize).min(list.len() - 1)])
    }
}

fn pick_weighted(grid: &[(u8, u8)], r: f32) -> u32 {
    let total: f32 = grid.iter().map(|g| g.1 as f32).sum();
    let mut x = r * total;
    for g in grid {
        x -= g.1 as f32;
        if x < 0.0 {
            return g.0 as u32;
        }
    }
    grid[grid.len() - 1].0 as u32
}

/// How strongly a tick of the bar carries the metre: 1 on the downbeat down to 0.22 off the grid.
fn strength(t: u32) -> f32 {
    let b = t % BAR;
    if b == 0 {
        1.0
    } else if b % 48 == 0 {
        0.8
    } else if b % 24 == 0 {
        0.72
    } else if b % 12 == 0 {
        0.5
    } else if b % 8 == 0 {
        0.42
    } else if b % 6 == 0 {
        0.36
    } else {
        0.22
    }
}

/// Fills `out` with the flow for `p`. Same `p`, same result.
pub fn generate(p: &GenParams, out: &mut Pattern) {
    let st = &STYLES[p.style.min(N_STYLES - 1)];
    let bars = p.bars.clamp(1, MAX_BARS);
    out.n = 0;
    out.bars = bars;
    let loop_ticks = bars as u32 * BAR;
    let base = mix32(p.seed.wrapping_mul(0x9E37_79B1) ^ (p.style as u32 + 1).wrapping_mul(0x0123_4567));
    let cyc = (st.cycle as u32).max(1) * BAR;
    let cycles = (loop_ticks + cyc - 1) / cyc;
    let dens = (st.dens * (0.35 + 1.3 * p.density.clamp(0.0, 1.0))).clamp(0.02, 1.0);
    let swing = (st.swing + (p.swing - 0.5)).clamp(0.0, 1.0);
    let pocket = (st.pocket + (p.pocket - 0.5) * 2.0).clamp(-1.0, 1.0);
    let var = p.variation.clamp(0.0, 1.0);
    let acc_amt = p.accent.clamp(0.0, 1.0);
    let mut last_end: i32 = -1000; // end of the last verse syllable, absolute ticks

    for c in 0..cycles {
        let c0 = c * cyc;
        // The stream a slot draws from: cycle 1 always the base; later cycles repeat it or not, slot by slot.
        let cs = |key: u32| -> u32 {
            let mut s = if c == 0 || rnd(base, c.wrapping_mul(7919).wrapping_add(key), 77) >= var { base } else { mix32(base ^ (c + 1).wrapping_mul(0x51ED_27)) };
            if p.mutate > 0 && rnd(base ^ p.mutate.wrapping_mul(0x2545_F491), key, 55) < 0.33 {
                s = mix32(s ^ p.mutate.wrapping_mul(0x9E37_79B1));
            }
            s
        };
        let mut ph = [(0u32, 0u32); 12];
        let mut nph = 0usize;
        if st.free {
            let mut t = (rnd(cs(9000), 1, 1) * 12.0) as u32;
            let mut k = 0u32;
            while t + 24 < cyc && nph < 12 {
                let len = (30 + (rnd(cs(9100 + k), k, 2) * 54.0) as u32).min(cyc - t);
                ph[nph] = (t, len);
                nph += 1;
                t += len + 12 + (rnd(cs(9200 + k), k, 3) * 30.0) as u32;
                k += 1;
            }
        } else {
            for &(s, l) in st.phrases {
                if nph < 12 {
                    ph[nph] = (s as u32, l as u32);
                    nph += 1;
                }
            }
        }
        for pi in 0..nph {
            let (ps, pl) = ph[pi];
            let pend = (ps + pl).min(cyc);
            let next_start = if pi + 1 < nph { ph[pi + 1].0 } else { cyc + ph[0].0 };
            let answer = st.call_resp && pi % 2 == 1;
            let call = st.call_resp && pi % 2 == 0;
            let pk = (pi as u32 + 1) * 211;
            let dens_p = if call { dens * 0.55 } else if answer { (dens * 1.4).min(1.0) } else { dens };
            let cluster_p = (st.cluster * (0.4 + 0.6 * p.density)).clamp(0.0, 0.97);

            // 1. which slots speak
            let mut ht = [0u16; 64];
            let mut hu = [0u8; 64];
            let mut nh = 0usize;
            let mut t = ps;
            let mut j = 0u32;
            let mut prev_hit = false;
            while t < pend && nh < 64 {
                let abs = c0 + t;
                let beat = t / TPB; // relative to the cycle, so a repeat draws the same unit
                let u = if st.grid.len() == 1 { st.grid[0].0 as u32 } else { pick_weighted(st.grid, rnd(cs(5000 + beat), 5000 + beat, 1)) };
                let key = pk * 64 + j;
                let s = cs(key);
                let mut prob = (dens_p * (0.5 + 0.7 * strength(abs))).clamp(0.0, 1.0);
                if prev_hit {
                    prob += (1.0 - prob) * cluster_p;
                }
                if call {
                    prob *= if abs % TPB == 0 { 1.4 } else { 0.7 };
                }
                let hit = nh == 0 || rnd(s, key, 1) < prob;
                if hit {
                    ht[nh] = t as u16;
                    hu[nh] = u as u8;
                    nh += 1;
                }
                prev_hit = hit;
                t += u;
                j += 1;
            }
            if nh == 0 {
                continue;
            }
            // 2. words: a gap closes a word; long runs are broken so words stay word-sized
            let mut word_start = [false; 64];
            word_start[0] = true;
            let mut run = 0u32;
            for i in 1..nh {
                run += 1;
                let gap = (ht[i] - ht[i - 1]) as u32;
                if gap > hu[i - 1] as u32 || run >= 3 + (rnd(cs(pk * 64 + i as u32), i as u32, 3) * 3.0) as u32 {
                    word_start[i] = true;
                    run = 0;
                }
            }
            // 3. the phrase's small vowel set (assonance), the pitch walk, the syllables themselves
            let pal = [
                pick(st.vowels, rnd(cs(pk), pk, 11)).unwrap_or(V_AH),
                pick(st.vowels, rnd(cs(pk), pk, 12)).unwrap_or(V_AH),
                pick(st.vowels, rnd(cs(pk), pk, 13)).unwrap_or(V_AH),
            ];
            let mut walk = 0.0f32;
            for i in 0..nh {
                let abs = c0 + ht[i] as u32;
                let key = pk * 64 + i as u32;
                let s = cs(key);
                let first = i == 0;
                let lastp = i == nh - 1;
                let st_s = strength(abs);
                let stressed = if st.robot { abs % 24 == 0 } else { st.stress.iter().any(|&x| (abs % BAR) as u16 == x) };
                let thr = acc_amt * (0.10 + 0.55 * st_s) + if stressed { 0.45 * acc_amt } else { 0.0 } + if call { 0.30 * acc_amt } else { 0.0 };
                let accent = if st.robot { stressed } else { rnd(s, key, 2) < thr.clamp(0.0, 0.97) };
                let mut vel = if st.robot { 96.0 } else { 64.0 + 26.0 * st_s + rnd(s, key, 3) * 22.0 };
                if accent {
                    vel += 22.0;
                }
                if word_start[i] && !accent && !st.robot {
                    vel += 4.0;
                }
                if call {
                    vel += 8.0;
                }
                if word_start[i] && !st.robot {
                    walk += (rnd(s, key, 4) - 0.5) * 2.0 * st.contour * 0.8;
                    walk = walk.clamp(-st.contour * 1.5, st.contour * 1.5);
                }
                let frac = i as f32 / (nh.max(2) - 1) as f32;
                let mut pitch = walk + st.decl * (0.5 - frac) + if accent { 1.5 } else { 0.0 } + (rnd(s, key, 5) - 0.5) * 1.5;
                if st.robot {
                    pitch = [0.0, 0.0, 7.0, 5.0][i % 4];
                }
                if call {
                    pitch += 2.0;
                }
                if lastp && !st.robot && rnd(s, key, 6) < 0.18 * var + 0.06 {
                    pitch += 3.0; // the question lift
                }
                let vowel = if st.robot {
                    st.vowels[i % st.vowels.len()]
                } else if rnd(s, key, 7) < st.assonance {
                    pal[(rnd(s, key, 8) * 3.0) as usize % 3]
                } else {
                    pick(st.vowels, rnd(s, key, 9)).unwrap_or(V_AH)
                };
                let long = lastp || ht[(i + 1).min(nh - 1)] - ht[i] >= 12;
                let vowel2 = if !st.robot && long && rnd(s, key, 14) < 0.28 {
                    match vowel {
                        V_EH | V_AE | V_AH => V_EE,
                        V_OH | V_AW => V_OO,
                        _ => vowel,
                    }
                } else {
                    vowel
                };
                let on_p = if word_start[i] { 0.92 } else { 0.66 };
                let onset = if rnd(s, key, 10) < on_p { pick(st.onsets, rnd(s, key, 15)).unwrap_or(C_NONE) } else { C_NONE };
                let word_end = i + 1 >= nh || word_start[i + 1];
                let coda = if word_end && rnd(s, key, 16) < st.coda_p { pick(st.codas, rnd(s, key, 17)).unwrap_or(C_NONE) } else { C_NONE };
                let avail = if i + 1 < nh { (ht[i + 1] - ht[i]) as u32 } else { pend.saturating_sub(ht[i] as u32) };
                let legato = if call { 1.0 } else { st.legato };
                let len = if lastp { (st.tail as u32).max(hu[i] as u32).min(avail.max(3)) } else { ((avail as f32 * legato) as u32).max(2) };
                // timing: swing on the late sixteenth / late eighth, pocket, a little human drift
                let tt = abs % 24;
                let mut shift = 0.0f32;
                if tt == 6 || tt == 18 {
                    shift += swing * 2.6;
                } else if tt == 12 && !st.grid.iter().any(|g| g.0 == 6 && g.1 >= 3) {
                    shift += swing * 4.5;
                }
                shift += pocket * 3.4;
                if !st.robot {
                    shift += (rnd(s, key, 18) - 0.5) * var;
                }
                let tick_abs = abs as i32;
                let mut off8 = (shift * 8.0).round() as i32;
                if tick_abs * 8 + off8 < 0 {
                    off8 = -tick_abs * 8;
                }
                let mut flags = 0u8;
                if first {
                    flags |= F_PHRASE;
                }
                if lastp {
                    flags |= F_END;
                }
                if word_start[i] {
                    flags |= F_WORD;
                }
                if first {
                    let roomy = (abs as i32) - last_end >= 14 || (pi == 0 && c == 0);
                    let bp = (st.breath * (0.2 + 1.6 * p.breath)).clamp(0.0, 1.0);
                    if roomy && rnd(cs(pk), pk, 20) < bp {
                        flags |= F_BREATH;
                    }
                }
                if out.n < MAXS {
                    out.syl[out.n] = Syl {
                        tick: abs.min(loop_ticks - 1) as u16,
                        off: off8.clamp(-127, 127) as i8,
                        len: len.min(u16::MAX as u32) as u16,
                        vel: vel.clamp(20.0, 127.0) as u8,
                        accent,
                        flags,
                        pitch: pitch.round().clamp(-24.0, 24.0) as i8,
                        vowel,
                        vowel2,
                        onset,
                        coda,
                    };
                    out.n += 1;
                }
            }
            last_end = (c0 + ht[nh - 1] as u32) as i32 + st.tail as i32;
            // 4. an ad-lib in the rest after the phrase, when there is room
            let al_p = (st.adlib * (0.2 + 1.6 * p.adlib)).clamp(0.0, 0.95);
            let at = (c0 + pend + 6 + 5) / 6 * 6;
            let room_to = c0 + next_start;
            if al_p > 0.0 && room_to > at + 26 && at < loop_ticks && rnd(cs(pk), pk, 30) < al_p && out.n < MAXS {
                let r = rnd(cs(pk), pk, 31);
                let (vowel, vowel2, onset, len) = if r < 0.34 {
                    (V_EH, V_EE, C_Y, 16) // "yeah"-ish
                } else if r < 0.67 {
                    (V_AH, V_AH, C_H, 12) // "huh"
                } else {
                    (V_OH, V_OO, C_W, 18) // "woo"
                };
                out.syl[out.n] = Syl { tick: at as u16, off: 0, len, vel: 112, accent: true, flags: F_ADLIB, pitch: 5, vowel, vowel2, onset, coda: C_NONE };
                out.n += 1;
            }
        }
    }
    // 5. order by real start time (swing and pocket can swap neighbours): insertion sort, nearly sorted already
    for i in 1..out.n {
        let x = out.syl[i];
        let key = x.tick as i32 * 8 + x.off as i32;
        let mut j = i;
        while j > 0 && (out.syl[j - 1].tick as i32 * 8 + out.syl[j - 1].off as i32) > key {
            out.syl[j] = out.syl[j - 1];
            j -= 1;
        }
        out.syl[j] = x;
    }
}

/// Verse syllables per bar (what DENSITY really did).
pub fn syllables_per_bar(p: &Pattern) -> f32 {
    p.list().iter().filter(|s| !s.has(F_ADLIB)).count() as f32 / p.bars.max(1) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make(style: usize, f: impl Fn(&mut GenParams)) -> Box<Pattern> {
        let mut gp = GenParams::default_for(style);
        f(&mut gp);
        let mut p = Box::new(Pattern::new());
        generate(&gp, &mut p);
        p
    }

    fn bytes(p: &Pattern) -> Vec<u8> {
        let mut v = Vec::new();
        for s in p.list() {
            v.extend_from_slice(&s.tick.to_le_bytes());
            v.push(s.off as u8);
            v.extend_from_slice(&s.len.to_le_bytes());
            v.extend_from_slice(&[s.vel, s.accent as u8, s.flags, s.pitch as u8, s.vowel, s.vowel2, s.onset, s.coda]);
        }
        v
    }

    #[test]
    fn same_inputs_give_the_same_flow_and_a_new_seed_gives_a_new_one() {
        for st in 0..N_STYLES {
            let a = make(st, |g| g.seed = 77);
            let b = make(st, |g| g.seed = 77);
            let c = make(st, |g| g.seed = 78);
            assert_eq!(bytes(&a), bytes(&b), "{} not deterministic", STYLES[st].name);
            assert_ne!(bytes(&a), bytes(&c), "{}: seed 77 and 78 gave the same flow", STYLES[st].name);
        }
    }

    #[test]
    fn every_style_makes_sorted_in_range_syllables_at_every_length() {
        for st in 0..N_STYLES {
            for bars in [2usize, 4, 8] {
                for seed in [1u32, 2, 3, 99, 4096] {
                    let p = make(st, |g| {
                        g.seed = seed;
                        g.bars = bars;
                        g.density = 0.9;
                    });
                    assert!(p.n >= 2, "{} {bars} bars seed {seed}: only {} syllables", STYLES[st].name, p.n);
                    let loop_t = p.loop_ticks() as f32;
                    let mut last = -1.0f32;
                    for s in p.list() {
                        assert!(s.len >= 1 && s.vel >= 1 && s.vel <= 127);
                        assert!((s.vowel as usize) < N_VOWELS && (s.vowel2 as usize) < N_VOWELS && (s.onset as usize) < N_CONS && (s.coda as usize) < N_CONS);
                        let t = s.start();
                        assert!(t >= 0.0 && t < loop_t, "{}: syllable at {t} outside {loop_t}", STYLES[st].name);
                        assert!(t >= last, "{}: not sorted", STYLES[st].name);
                        last = t;
                    }
                    assert!(p.list().iter().any(|s| s.has(F_PHRASE)) && p.list().iter().any(|s| s.has(F_END)));
                }
            }
        }
    }

    #[test]
    fn density_moves_the_syllable_count_the_right_way() {
        for st in 0..N_STYLES {
            let (mut lo, mut hi) = (0.0, 0.0);
            for seed in 1..=12u32 {
                lo += syllables_per_bar(&make(st, |g| { g.density = 0.1; g.seed = seed; g.bars = 8; }));
                hi += syllables_per_bar(&make(st, |g| { g.density = 0.9; g.seed = seed; g.bars = 8; }));
            }
            assert!(hi > lo * 1.15, "{}: density 0.1 gave {lo}, 0.9 gave {hi}", STYLES[st].name);
        }
    }

    #[test]
    fn variation_zero_repeats_the_first_cycle_and_one_does_not() {
        for st in [0usize, 5, 6, 10, 12] {
            let cyc = STYLES[st].cycle as u32 * BAR;
            let same = make(st, |g| { g.variation = 0.0; g.bars = 8; g.seed = 5; });
            let first: Vec<(u16, u8)> = same.list().iter().filter(|s| (s.tick as u32) < cyc).map(|s| (s.tick, s.vowel)).collect();
            let second: Vec<(u16, u8)> = same.list().iter().filter(|s| (s.tick as u32) >= cyc && (s.tick as u32) < 2 * cyc).map(|s| (s.tick - cyc as u16, s.vowel)).collect();
            assert!(!first.is_empty());
            assert_eq!(first, second, "{}: variation 0 should repeat", STYLES[st].name);
            let diff = make(st, |g| { g.variation = 1.0; g.bars = 8; g.seed = 5; });
            let f1: Vec<u16> = diff.list().iter().filter(|s| (s.tick as u32) < cyc).map(|s| s.tick).collect();
            let f2: Vec<u16> = diff.list().iter().filter(|s| (s.tick as u32) >= cyc && (s.tick as u32) < 2 * cyc).map(|s| s.tick - cyc as u16).collect();
            assert_ne!(f1, f2, "{}: variation 1 should differ", STYLES[st].name);
        }
    }

    #[test]
    fn styles_are_distinct_by_the_numbers() {
        // signature per style: (syllables per bar, share on the 16th grid, share on triplet positions, mean length)
        let mut sigs: Vec<[f32; 4]> = Vec::new();
        for st in 0..N_STYLES {
            let (mut n, mut on16, mut trip, mut len, mut tot) = (0.0, 0.0, 0.0, 0.0, 0.0);
            for seed in 1..=16u32 {
                let p = make(st, |g| { g.seed = seed; g.bars = 8; g.variation = 0.5; });
                for s in p.list().iter().filter(|s| !s.has(F_ADLIB)) {
                    tot += 1.0;
                    len += s.len as f32;
                    if s.tick % 6 == 0 { on16 += 1.0 }
                    if s.tick % 8 == 0 && s.tick % 24 != 0 { trip += 1.0 }
                }
                n += syllables_per_bar(&p);
            }
            sigs.push([n / 16.0, on16 / tot, trip / tot, len / tot]);
        }
        let near = |a: &[f32; 4], b: &[f32; 4]| (a[0] - b[0]).abs() / a[0].max(b[0]) < 0.06 && (a[1] - b[1]).abs() < 0.04 && (a[2] - b[2]).abs() < 0.04 && (a[3] - b[3]).abs() / a[3].max(b[3]) < 0.06;
        for i in 0..sigs.len() {
            for j in i + 1..sigs.len() {
                assert!(!near(&sigs[i], &sigs[j]), "{} and {} are too alike: {:?} vs {:?}", STYLES[i].name, STYLES[j].name, sigs[i], sigs[j]);
            }
        }
        let get = |name: &str| sigs[STYLES.iter().position(|s| s.name == name).unwrap()];
        assert!(get("TRAP TRIPLET")[2] > 0.3, "trap should sit on triplets: {:?}", get("TRAP TRIPLET"));
        assert!(get("BOOM BAP")[2] < 0.05);
        assert!(get("CHOPPER")[0] > get("MUMBLE DRAG")[0] * 2.0);
        assert!(get("SING-RAP")[3] > get("CHOPPER")[3] * 1.5);
    }

    #[test]
    fn swing_and_pocket_move_syllables_off_the_grid_in_the_right_direction() {
        let straight = make(0, |g| { g.swing = 0.0; g.variation = 0.0; g.seed = 9; });
        let swung = make(0, |g| { g.swing = 1.0; g.variation = 0.0; g.seed = 9; });
        let late = |p: &Pattern| {
            let v: Vec<f32> = p.list().iter().filter(|s| s.tick % 12 == 6).map(|s| s.off as f32 / 8.0).collect();
            v.iter().sum::<f32>() / v.len().max(1) as f32
        };
        assert!(late(&swung) > late(&straight) + 1.0, "swing: {} vs {}", late(&swung), late(&straight));
        let ahead = make(0, |g| { g.pocket = 0.0; g.variation = 0.0; g.seed = 9; });
        let behind = make(0, |g| { g.pocket = 1.0; g.variation = 0.0; g.seed = 9; });
        let mean = |p: &Pattern| p.list().iter().map(|s| s.off as f32 / 8.0).sum::<f32>() / p.n as f32;
        assert!(mean(&behind) > mean(&ahead) + 2.0, "pocket: {} vs {}", mean(&behind), mean(&ahead));
    }

    #[test]
    fn breaths_ad_libs_and_call_response_show_up_when_asked() {
        let many = |st: usize, f: &dyn Fn(&mut GenParams)| -> (usize, usize) {
            let (mut b, mut a) = (0, 0);
            for seed in 1..=10u32 {
                let p = make(st, |g| { g.seed = seed; g.bars = 8; f(g); });
                b += p.list().iter().filter(|s| s.has(F_BREATH)).count();
                a += p.list().iter().filter(|s| s.has(F_ADLIB)).count();
            }
            (b, a)
        };
        let (b0, a0) = many(13, &|g| { g.breath = 0.0; g.adlib = 0.0 });
        let (b1, a1) = many(13, &|g| { g.breath = 1.0; g.adlib = 1.0 });
        assert!(b1 > b0 + 5 && a1 > a0 + 5, "freestyle breaths {b0}->{b1}, ad-libs {a0}->{a1}");
        let p = make(3, |g| { g.bars = 8; g.variation = 0.0; g.density = 0.6; });
        let bar_count = |bar: u32| p.list().iter().filter(|s| !s.has(F_ADLIB) && (s.tick as u32 / BAR) == bar).count();
        let calls: usize = (0..4).map(|k| bar_count(k * 2)).sum();
        let answers: usize = (0..4).map(|k| bar_count(k * 2 + 1)).sum();
        assert!(answers as f32 > calls as f32 * 1.6, "answers {answers} vs calls {calls}");
    }

    #[test]
    fn the_robot_is_exact_and_the_pattern_never_overflows() {
        let p = make(14, |g| { g.density = 1.0; g.bars = 8; g.variation = 1.0; });
        assert!(p.list().iter().all(|s| s.tick % 6 == 0 && s.off == 0), "robot flow must sit dead on the sixteenths");
        assert!(p.list().iter().all(|s| s.vel == 96 || s.vel == 118), "robot flow has two levels at most");
        for st in 0..N_STYLES {
            let p = make(st, |g| { g.density = 1.0; g.bars = 8; g.variation = 1.0; g.breath = 1.0; g.adlib = 1.0; });
            assert!(p.n <= MAXS);
        }
    }
}
