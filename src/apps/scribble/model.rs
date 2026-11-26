//! Scribble's settings and the few numbers every part of it agrees on.

use crate::app::music_scales;
use crate::apps::voice_kit::Def;

/// The modes that are finished, in the order of the rail. A mode that is not finished is not in this list, so it
/// cannot be chosen and none of its rows are shown.
pub const MODE_NAMES: [&str; MODES] = ["SCRATCH", "REEL", "CRANK", "BOW", "GRAIN", "STEP", "DIAL", "JUGGLE", "FLIP", "ROLL", "RISER", "PHASE"];
pub const MODES: usize = 12;
pub const M_SCRATCH: i32 = 0;
pub const M_REEL: i32 = 1;
pub const M_CRANK: i32 = 2;
pub const M_BOW: i32 = 3;
pub const M_GRAIN: i32 = 4;
pub const M_STEP: i32 = 5;
pub const M_DIAL: i32 = 6;
pub const M_JUGGLE: i32 = 7;
pub const M_FLIP: i32 = 8;
pub const M_ROLL: i32 = 9;
pub const M_RISER: i32 = 10;
pub const M_PHASE: i32 = 11;

/// The highlight this app is drawn with when the owner has chosen nothing else.
pub const NATIVE_ACCENT: u32 = 0xE4572E;
/// The highlight now: the app's own colour, the shared accent when apps follow it, else `NATIVE_ACCENT` (docs/THEME.md).
pub fn accent() -> u32 {
    crate::theme::accent_for("Scribble", NATIVE_ACCENT)
}
/// The colours of the four cue points.
pub const CUE_RGB: [u32; 4] = [0xE9B44C, 0x4FB6D9, 0xA58BE8, 0x7FE0C0];

/// One turn of the platter at 33 1/3 rpm lasts this long, and that is the speed a sound plays at its own pitch.
pub const TURN_SECONDS: f64 = 1.8;
pub const RPM_33: f32 = 100.0 / 3.0;
pub const RPM_45: f32 = 45.0;
/// The screen is ticked this often; an app with no platter under it steps its own stand-in by this much a tick.
pub const TICK_S: f64 = 1.0 / 30.0;

const fn d(label: &'static str, min: i32, max: i32, default: i32, step: i32) -> Def {
    Def { label, min, max, default, step, wrap: false }
}
const fn dw(label: &'static str, min: i32, max: i32, default: i32) -> Def {
    Def { label, min, max, default, step: 1, wrap: true }
}

pub const P_MODE: usize = 0;
pub const P_LEVEL: usize = 1;
pub const P_ROOT: usize = 2;
pub const P_SCALE: usize = 3;
pub const P_TEMPO: usize = 4;
pub const P_SYNC: usize = 5;
pub const P_TORQUE: usize = 6;
pub const S_SPEED: usize = 7;
pub const S_PITCH: usize = 8;
pub const S_CURVE: usize = 9;
pub const S_SHOTS: usize = 10;
pub const S_FADE: usize = 11;
pub const R_CATCH: usize = 12;
pub const R_RATE: usize = 13;
pub const R_FALL: usize = 14;
pub const C_MOTOR: usize = 15;
pub const C_TUNE: usize = 16;
pub const C_DECAY: usize = 17;
pub const C_TONE: usize = 18;
pub const B_BODY: usize = 19;
pub const B_GRIP: usize = 20;
pub const B_OCT: usize = 21;
pub const B_DRAG: usize = 22;
pub const B_SPACE: usize = 23;
pub const G_MOTOR: usize = 24;
pub const G_SIZE: usize = 25;
pub const G_DENS: usize = 26;
pub const G_SPREAD: usize = 27;
pub const G_PITCH: usize = 28;
pub const ST_LEN: usize = 29;
pub const ST_OCT: usize = 30;
pub const ST_GATE: usize = 31;
pub const ST_DETENT: usize = 32;
pub const D_FEEL: usize = 33;
pub const D_TURN: usize = 34;
pub const D_STEPS: usize = 35;
pub const D_AMOUNT: usize = 36;
pub const D_STRENGTH: usize = 37;
pub const J_LOOP: usize = 38;
pub const J_QUANT: usize = 39;
pub const J_DETENT: usize = 40;
pub const J_DRAG: usize = 41;
pub const F_TURN: usize = 42;
pub const F_DETENT: usize = 43;
pub const F_RELEASE: usize = 44;
pub const RO_RATE: usize = 45;
pub const RO_ACCENT: usize = 46;
pub const RO_BEND: usize = 47;
pub const RO_DETENT: usize = 48;
pub const RO_LATCH: usize = 49;
pub const RI_FILTER: usize = 50;
pub const RI_NOISE: usize = 51;
pub const RI_ROLL: usize = 52;
pub const RI_PITCH: usize = 53;
pub const RI_IMPACT: usize = 54;
pub const RI_BARS: usize = 55;
pub const RI_TURNS: usize = 56;
pub const RI_PULL: usize = 57;
pub const RI_LETGO: usize = 58;
pub const PH_SRC: usize = 59;
pub const PH_LEN: usize = 60;
pub const PH_SPEED: usize = 61;
pub const PH_DRIFT: usize = 62;
pub const PH_DETENT: usize = 63;
pub const PH_PAN: usize = 64;
pub const PH_SPLIT: usize = 65;
pub const PH_OCT: usize = 66;
pub const NP: usize = 67;

pub static DEFS: [Def; NP] = [
    dw("Mode", 0, MODES as i32 - 1, 0),
    d("Level", 0, 100, 80, 5),
    // A minor pentatonic: five notes that cannot clash, for the modes whose pads are notes
    dw("Root", 0, 11, 9),
    dw("Scale", 0, 15, 7),
    d("Tempo", 40, 220, 92, 1),
    dw("Transport", 0, 1, 0),
    // 3 % of the motor's most (about 0.25 mN m) starts the platter in a third of a second and lets a finger stop it,
    // as a slipmat does
    d("Platter torque", 1, 100, 3, 1),
    dw("Scratch platter", 0, 2, 0),
    // tenths of a percent, as a deck's pitch slider: -8.0 % to +8.0 %
    d("Scratch pitch", -80, 80, 0, 1),
    dw("Scratch fader curve", 0, 2, 1),
    d("Scratch one-shots", 0, 100, 80, 5),
    d("Scratch cue fade", 1, 20, 3, 1),
    dw("Reel catch up", 0, 2, 0),
    // how much faster than it arrived the sound is played while it catches up
    d("Reel catch speed", 5, 100, 25, 5),
    // how long the pitch takes to fall when the platter is held, milliseconds
    d("Reel hold fall", 0, 2000, 300, 50),
    dw("Crank motor", 0, 2, 0),
    dw("Crank tune", 0, 4, 0),
    // how long a tine rings: 10 is 0.55 s, 100 is 2.8 s (to 1/e)
    d("Crank ring", 10, 100, 50, 5),
    d("Crank tone", 0, 100, 60, 5),
    dw("Bow body", 0, 2, 0),
    dw("Bow grip", 0, 2, 1),
    d("Bow octave", -1, 2, 0, 1),
    // how much the platter pushes back as the note sings
    d("Bow drag", 0, 100, 50, 5),
    d("Bow space", 0, 100, 25, 5),
    dw("Grain motor", 0, 2, 0),
    // milliseconds
    d("Grain size", 10, 500, 120, 10),
    // grains started a second
    d("Grain density", 2, 60, 20, 2),
    // how far round the centre the grains start: 100 is a quarter of the sound either way
    d("Grain spread", 0, 100, 15, 5),
    d("Grain pitch", -12, 12, 0, 1),
    dw("Step length", 0, 1, 0),
    d("Step octave", -1, 1, 0, 1),
    // how much of a step a note sent to another instrument is held
    d("Step gate", 10, 100, 60, 5),
    // how firmly the platter clicks from step to step when it is turned by hand (100 is 3 mN m)
    d("Step detent", 0, 100, 60, 5),
    dw("Dial feel", 0, 3, 0),
    // how far the platter turns for the whole range: half a turn
    dw("Dial turn", 0, 3, 1),
    // DETENT: how many values the range has
    d("Dial steps", 2, 32, 12, 1),
    // how much of an input's range a wheel sent to it moves it, either way from the middle
    d("Dial amount", 0, 100, 100, 5),
    // how firm the clicks and the spring are
    d("Dial strength", 0, 100, 60, 5),
    // how far the sounding deck goes before it comes round again: off, half a bar, a bar
    dw("Juggle loop", 0, 2, 2),
    // when a switch asked for happens: at once, on the next beat, on the next bar
    dw("Juggle switch", 0, 2, 1),
    // how firmly the held deck clicks into a bar line (100 is 8 mN m a radian)
    d("Juggle notch", 0, 100, 50, 5),
    // how much the held deck resists the hand
    d("Juggle drag", 0, 100, 30, 5),
    // how much of the sound one turn of the platter digs through: one, two or four seconds
    dw("Flip turn", 0, 2, 1),
    // how firmly the platter clicks into a hit (100 is 12 mN m a radian)
    d("Flip notch", 0, 100, 50, 5),
    // how long a chop takes to die away when it is cut short or reaches its end, milliseconds
    d("Flip release", 5, 500, 20, 5),
    // the rate the platter is on: 1/4, 1/8, 1/8T, 1/16, 1/16T, 1/32, 1/64
    d("Roll rate", 0, 6, 3, 1),
    // how much of a hit's loudness comes from how fast the platter is moving (0: every hit is full)
    d("Roll accent", 0, 100, 50, 5),
    // how far the left hand right over its sensor moves the pitch, semitones
    d("Roll hand pitch", 0, 24, 12, 1),
    // how firmly the platter clicks from rate to rate (100 is 10 mN m a radian)
    d("Roll notch", 0, 100, 60, 5),
    dw("Roll pads", 0, 1, 0),
    // how far the high-pass on what Scribble hears rises: 100 is 20 Hz to 4 kHz
    d("Riser filter", 0, 100, 100, 5),
    d("Riser noise", 0, 100, 60, 5),
    d("Riser snare roll", 0, 100, 70, 5),
    d("Riser pitch", 0, 100, 50, 5),
    d("Riser impact", 0, 100, 80, 5),
    // how long BUILD takes to wind it by motor: 1, 2, 4, 8 or 16 bars
    dw("Riser bars", 0, 4, 2),
    // how many turns of the platter are the whole way
    d("Riser turns", 1, 8, 3, 1),
    // how hard the motor pushes back at full (100 is 5 mN m)
    d("Riser pull", 0, 100, 50, 5),
    dw("Riser let go", 0, 1, 0),
    // what the two copies play: Scribble's own short sequence, or STEP's pattern
    dw("Phase sequence", 0, 1, 0),
    // how many steps the own sequence has
    d("Phase length", 2, 16, 8, 1),
    // the second copy at half, the same or twice the speed
    dw("Phase second copy", 0, 2, 1),
    // the motor turns the platter by itself: steps of offset a minute (0: off)
    d("Phase drift", 0, 60, 0, 1),
    // how firmly the platter clicks into an offset where the copies lock (100 is 14 mN m a radian)
    d("Phase notch", 0, 100, 50, 5),
    dw("Phase pan", 0, 1, 1),
    // SPLIT: how far apart the two copies are (100: the first all left, the second all right)
    d("Phase split", 0, 100, 100, 5),
    d("Phase octave", -1, 1, 0, 1),
];

pub const SPEEDS: [&str; 3] = ["33", "45", "FREE"];
pub const CURVES: [&str; 3] = ["SMOOTH", "SHARP", "CUT"];
pub const SCALE_SHORT: [&str; 16] = ["CHROMATIC", "MAJOR", "MINOR", "DORIAN", "MIXOLYDIAN", "HARM MINOR", "MAJ PENTA", "MIN PENTA", "PHRYGIAN", "LYDIAN", "LOCRIAN", "MAJ BLUES", "MIN BLUES", "WHOLE TONE", "DIM W-H", "DIM H-W"];

/// True for a setting that is a pick from a few names, not a number.
pub fn is_choice(i: usize) -> bool {
    matches!(i, P_MODE | P_ROOT | P_SCALE | P_SYNC | S_SPEED | S_CURVE | R_CATCH | C_MOTOR | C_TUNE | B_BODY | B_GRIP | G_MOTOR | ST_LEN | D_FEEL | D_TURN | J_LOOP | J_QUANT | F_TURN | RO_RATE | RO_LATCH | RI_BARS | RI_LETGO | PH_SRC | PH_SPEED | PH_PAN)
}

/// The mode a setting belongs to (`None`: it is for every mode).
pub fn mode_of(i: usize) -> Option<i32> {
    match i {
        S_SPEED..=S_FADE => Some(M_SCRATCH),
        R_CATCH..=R_FALL => Some(M_REEL),
        C_MOTOR..=C_TONE => Some(M_CRANK),
        B_BODY..=B_SPACE => Some(M_BOW),
        G_MOTOR..=G_PITCH => Some(M_GRAIN),
        ST_LEN..=ST_DETENT => Some(M_STEP),
        D_FEEL..=D_STRENGTH => Some(M_DIAL),
        J_LOOP..=J_DRAG => Some(M_JUGGLE),
        F_TURN..=F_RELEASE => Some(M_FLIP),
        RO_RATE..=RO_LATCH => Some(M_ROLL),
        RI_FILTER..=RI_LETGO => Some(M_RISER),
        PH_SRC..=PH_OCT => Some(M_PHASE),
        _ => None,
    }
}

/// The torque limit in mN m for the Platter torque setting (a percentage of the motor's most).
pub fn torque_of(percent: i32) -> f32 {
    crate::platter::MAX_TORQUE_MNM * percent.clamp(1, 100) as f32 / 100.0
}

/// The semitones of scale step `deg` (any whole number: it runs on through the octaves).
pub fn degree_semis(scale: usize, deg: i32) -> i32 {
    let iv = music_scales::intervals(scale);
    let n = iv.len() as i32;
    iv[deg.rem_euclid(n) as usize] + 12 * deg.div_euclid(n)
}

pub fn note_name(n: i32) -> String {
    format!("{}{}", music_scales::ROOT_NAMES[n.rem_euclid(12) as usize], n.div_euclid(12) - 1)
}

/// The crossfader: how much of the platter is heard with the left hand at `hand` (0 away .. 1 close), for each curve.
/// SMOOTH is an equal-power fade over the whole reach; SHARP stays full until the hand is half way and is shut at
/// three quarters; CUT is a switch at half way.
pub fn fader(curve: i32, hand: f32) -> f32 {
    let h = hand.clamp(0.0, 1.0);
    match curve {
        0 => (std::f32::consts::FRAC_PI_2 * (1.0 - h)).sin(),
        1 => (1.0 - (h - 0.5) / 0.25).clamp(0.0, 1.0),
        _ => {
            if h < 0.5 {
                1.0
            } else {
                0.0
            }
        }
    }
}
