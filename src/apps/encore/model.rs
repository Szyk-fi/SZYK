//! Encore's data: the settings table, a lane's loop (notes and two control lines), the scale helpers and the text form
//! a loop is saved in. Nothing here touches audio or the screen.
//!
//! Time is counted in ticks, 96 to a beat, and a bar is four beats (Encore is 4/4 only). A loop is 1, 2, 4 or 8 bars.
//! A control line has 48 points to a bar (one every 8 ticks, about 10 ms at 120 BPM); a point is 0..254, or
//! `CTL_NONE` where no hand was over the sensor.

use crate::app::music_scales;
use crate::apps::voice_kit::Def;

pub const LANES: usize = 4;
pub const HANDS: usize = 2;
pub const MAX_BARS: usize = 8;
pub const TPB: i64 = 96;
pub const BAR_TICKS: i64 = 4 * TPB;
/// Most notes one loop holds. A catch with more keeps the first `MAXN` in time order and says so.
pub const MAXN: usize = 128;
pub const CTL_PER_BAR: usize = 48;
pub const CTL_TICKS: i64 = BAR_TICKS / CTL_PER_BAR as i64;
pub const CTLN: usize = MAX_BARS * CTL_PER_BAR;
pub const CTL_NONE: u8 = 255;
pub const KEEP_BARS: [u8; 4] = [1, 2, 4, 8];

/// The eight hits of a HITS lane, as the General MIDI drum notes, so a drum app played through "Plays" gets the right drums.
pub const HIT_NOTES: [u8; 8] = [36, 38, 42, 46, 39, 45, 37, 49];
pub const HIT_NAMES: [&str; 8] = ["KICK", "SNARE", "HAT", "OPEN", "CLAP", "TOM", "RIM", "CRASH"];
pub const KICK_NOTE: u8 = 36;

/// Which of the kit's eight sounds a note plays: the General MIDI note if it is one of the eight, else by its number.
pub fn hit_of(note: u8) -> usize {
    HIT_NOTES.iter().position(|n| *n == note).unwrap_or(note as usize % 8)
}

// ---------------------------------------------------------------------------------------------------------------
// the settings
// ---------------------------------------------------------------------------------------------------------------

/// Settings per lane.
pub const LP: usize = 12;
pub const L_VOICE: usize = 0;
pub const L_PADS: usize = 1;
pub const L_OCT: usize = 2;
pub const L_LEVEL: usize = 3;
pub const L_PAN: usize = 4;
pub const L_TONE: usize = 5;
pub const L_SPACE: usize = 6;
pub const L_ECHO: usize = 7;
pub const L_DUCK: usize = 8;
pub const L_HANDL: usize = 9;
pub const L_HANDR: usize = 10;
pub const L_MODE: usize = 11;
/// Setting `k` of lane `lane`.
pub const fn lp(lane: usize, k: usize) -> usize {
    lane * LP + k
}

const G: usize = LANES * LP;
pub const P_LANE: usize = G;
pub const P_BAND: usize = G + 1;
pub const P_ROOT: usize = G + 2;
pub const P_SCALE: usize = G + 3;
pub const P_TEMPO: usize = G + 4;
pub const P_SYNC: usize = G + 5;
pub const P_PULL: usize = G + 6;
pub const P_GRID: usize = G + 7;
pub const P_SNAP: usize = G + 8;
pub const P_MODE: usize = G + 9;
pub const P_JOIN: usize = G + 10;
pub const P_CLICK: usize = G + 11;
pub const P_DUCKREL: usize = G + 12;
pub const P_REVSIZE: usize = G + 13;
pub const P_REVLVL: usize = G + 14;
pub const P_ECHOTIME: usize = G + 15;
pub const P_ECHOFB: usize = G + 16;
pub const P_ECHOLVL: usize = G + 17;
pub const P_CEIL: usize = G + 18;
pub const P_MASTER: usize = G + 19;
pub const P_GLIDE: usize = G + 20;
pub const P_FLUX: usize = G + 21;
pub const P_CHOP: usize = G + 22;
pub const P_GRAV: usize = G + 23;
pub const P_VIBRATO: usize = G + 24;
pub const P_VOICING: usize = G + 25;
pub const P_FALL: usize = G + 26;
pub const NP: usize = G + 27;

pub const VOICES: [&str; 5] = ["KIT", "BASS", "KEYS", "LEAD", "PAD"];
pub const PADS: [&str; 2] = ["SCALE", "HITS"];
pub const TARGETS: [&str; 5] = ["TONE", "SPACE", "ECHO", "LEVEL", "APP INPUT"];
pub const T_TONE: i32 = 0;
pub const T_SPACE: i32 = 1;
pub const T_ECHO: i32 = 2;
pub const T_LEVEL: i32 = 3;
pub const T_APP: i32 = 4;
/// The timing grid a catch pulls toward, in ticks.
pub const GRIDS: [(&str, i64); 5] = [("1/8", 48), ("1/8 T", 32), ("1/16", 24), ("1/16 T", 16), ("1/32", 12)];
pub const MODES: [&str; 2] = ["REPLACE", "LAYER"];
pub const JOINS: [&str; 2] = ["ON PLAY", "FIRST NOTE"];
pub const ONOFF: [&str; 2] = ["OFF", "ON"];
/// Echo times in beats.
pub const ECHO_TIMES: [(&str, f32); 4] = [("1/16", 0.25), ("1/8", 0.5), ("1/8 D", 0.75), ("1/4", 1.0)];
pub const SCALE_SHORT: [&str; 16] = ["CHROMATIC", "MAJOR", "MINOR", "DORIAN", "MIXOLYDIAN", "HARM MINOR", "MAJ PENTA", "MIN PENTA", "PHRYGIAN", "LYDIAN", "LOCRIAN", "MAJ BLUES", "MIN BLUES", "WHOLE TONE", "DIM W-H", "DIM H-W"];

const LANE_LABELS: [[&str; LP]; LANES] = [
    ["Lane 1 voice", "Lane 1 pads", "Lane 1 octave", "Lane 1 level", "Lane 1 pan", "Lane 1 tone", "Lane 1 space", "Lane 1 echo", "Lane 1 duck", "Lane 1 left hand", "Lane 1 right hand", "Lane 1 mode"],
    ["Lane 2 voice", "Lane 2 pads", "Lane 2 octave", "Lane 2 level", "Lane 2 pan", "Lane 2 tone", "Lane 2 space", "Lane 2 echo", "Lane 2 duck", "Lane 2 left hand", "Lane 2 right hand", "Lane 2 mode"],
    ["Lane 3 voice", "Lane 3 pads", "Lane 3 octave", "Lane 3 level", "Lane 3 pan", "Lane 3 tone", "Lane 3 space", "Lane 3 echo", "Lane 3 duck", "Lane 3 left hand", "Lane 3 right hand", "Lane 3 mode"],
    ["Lane 4 voice", "Lane 4 pads", "Lane 4 octave", "Lane 4 level", "Lane 4 pan", "Lane 4 tone", "Lane 4 space", "Lane 4 echo", "Lane 4 duck", "Lane 4 left hand", "Lane 4 right hand", "Lane 4 mode"],
];
/// The starting values of the four lanes: a drum kit, a bass, keys and a lead. Reasons for the mix numbers: the kick and
/// bass sit in the middle and dry; the bass ducks 60 % under the kick (a gain dip of about 8 dB at its deepest) and the
/// keys a little; keys and lead sit a little to either side with some room; the lead has the most echo.
const LANE_START: [[i32; LP]; LANES] = [
    // voice pads oct level pan tone space echo duck left right mode
    [0, 1, 0, 80, 0, 100, 10, 0, 0, T_TONE, T_SPACE, 0],
    [1, 0, 0, 75, 0, 70, 0, 0, 60, T_TONE, T_SPACE, 0],
    [2, 0, 0, 60, -15, 80, 30, 10, 20, T_TONE, T_SPACE, 0],
    [3, 0, 0, 65, 15, 85, 35, 25, 0, T_TONE, T_SPACE, 0],
];
/// min, max, step, wrap of each lane setting.
const LANE_RANGE: [(i32, i32, i32, bool); LP] = [(0, 4, 1, true), (0, 1, 1, true), (-2, 2, 1, false), (0, 100, 5, false), (-50, 50, 5, false), (0, 100, 5, false), (0, 100, 5, false), (0, 100, 5, false), (0, 100, 5, false), (0, 4, 1, true), (0, 4, 1, true), (0, super::modes::MODE_NAMES.len() as i32 - 1, 1, true)];

const fn d(label: &'static str, min: i32, max: i32, default: i32, step: i32) -> Def {
    Def { label, min, max, default, step, wrap: false }
}
const fn dw(label: &'static str, min: i32, max: i32, default: i32) -> Def {
    Def { label, min, max, default, step: 1, wrap: true }
}

const GLOBALS: [Def; NP - G] = [
    dw("Lane", 0, 3, 0),
    dw("Starter band", 0, (super::bands::BANDS.len() - 1) as i32, 1),
    dw("Key", 0, 11, 9),
    dw("Scale", 0, 15, 2),
    d("Tempo", 50, 200, 112, 1),
    d("Transport", 0, 1, 0, 1),
    // How far a kept note moves toward the grid. 60 % tightens a loose take and leaves some of its feel.
    d("Timing pull", 0, 100, 60, 5),
    dw("Timing grid", 0, 4, 2),
    d("Key snap", 0, 1, 1, 1),
    d("Keep mode", 0, 1, 0, 1),
    d("Band joins", 0, 1, 0, 1),
    d("Click", 0, 1, 0, 1),
    // How long the duck takes to let go, in ms: 160 ms is about a sixteenth at 94 BPM, so the bass is back before the next one.
    d("Duck release", 40, 400, 160, 20),
    d("Reverb size", 0, 100, 55, 5),
    d("Reverb level", 0, 100, 60, 5),
    dw("Echo time", 0, 3, 2),
    d("Echo feedback", 0, 90, 40, 5),
    d("Echo level", 0, 100, 60, 5),
    // The limiter's ceiling in dB below full scale. -1 dB leaves a little room for whatever comes after the Mixer.
    d("Ceiling", -12, 0, -1, 1),
    d("Master", 0, 100, 80, 5),
    // GLIDE mode: how long the lane's own voice takes to slide to the next note, 0 to 400 ms. 40 % = 160 ms.
    d("Glide", 0, 100, 40, 5),
    dw("Flux pair", 0, 3, 0),
    // CHOP: how much of a held slice is repeated: all of it, a half, a quarter, an eighth. All of it is the plain chop.
    dw("Chop repeat", 0, 3, 0),
    // ORBIT: how hard the balls are pulled down when no left hand says. 0: none, they fly straight for ever.
    d("Orbit gravity", 0, 100, 0, 5),
    // AIR: how far small quick movements of the right hand bend the pitch. 50 % = up to half a semitone each way.
    d("Air vibrato", 0, 100, 50, 5),
    // WHEEL: the voicing the play pads use, and the one last touched: CLOSE, WIDE, OPEN.
    dw("Wheel voicing", 0, 2, 0),
    // REEL: how long the pitch takes to fall when the reel is stopped by hand, in ms. 400 ms is about a tape deck's.
    d("Reel fall", 100, 1000, 400, 50),
];

const fn build_defs() -> [Def; NP] {
    const E: Def = Def { label: "", min: 0, max: 1, default: 0, step: 1, wrap: false };
    let mut a = [E; NP];
    let mut l = 0;
    while l < LANES {
        let mut k = 0;
        while k < LP {
            let (min, max, step, wrap) = LANE_RANGE[k];
            a[l * LP + k] = Def { label: LANE_LABELS[l][k], min, max, default: LANE_START[l][k], step, wrap };
            k += 1;
        }
        l += 1;
    }
    let mut i = 0;
    while i < NP - G {
        let g = &GLOBALS[i];
        a[G + i] = Def { label: g.label, min: g.min, max: g.max, default: g.default, step: g.step, wrap: g.wrap };
        i += 1;
    }
    a
}

pub static DEFS: [Def; NP] = build_defs();

/// Settings that are choices (drawn as segments) rather than numbers.
pub fn is_choice(i: usize) -> bool {
    if i < G {
        return matches!(i % LP, L_VOICE | L_PADS | L_HANDL | L_HANDR | L_MODE);
    }
    matches!(i, P_LANE | P_BAND | P_ROOT | P_SCALE | P_SYNC | P_GRID | P_SNAP | P_MODE | P_JOIN | P_CLICK | P_ECHOTIME | P_FLUX | P_CHOP | P_VOICING)
}

// ---------------------------------------------------------------------------------------------------------------
// the key
// ---------------------------------------------------------------------------------------------------------------

pub fn in_scale(note: i32, root: i32, scale: usize) -> bool {
    let pc = (note - root).rem_euclid(12);
    music_scales::intervals(scale).contains(&pc)
}

/// The scale note nearest to `note` (the lower one when two are as near).
pub fn snap_to_scale(note: i32, root: i32, scale: usize) -> i32 {
    for off in 0..12 {
        if in_scale(note - off, root, scale) {
            return (note - off).clamp(0, 127);
        }
        if in_scale(note + off, root, scale) {
            return (note + off).clamp(0, 127);
        }
    }
    note.clamp(0, 127)
}

/// Scale degree `deg` (0 = the tonic, negative below it) as semitones from the tonic.
pub fn degree_semis(scale: usize, deg: i32) -> i32 {
    let iv = music_scales::intervals(scale);
    let n = iv.len() as i32;
    iv[deg.rem_euclid(n) as usize] + 12 * deg.div_euclid(n)
}

/// The lowest note a voice's pads start from (the tonic at or just under it is degree 0).
pub fn voice_base(voice: i32) -> i32 {
    match voice {
        1 => 36,
        3 => 72,
        4 => 48,
        _ => 60,
    }
}

/// The tonic a SCALE lane counts its degrees from: the key note nearest the voice's base, moved by the Octave row.
pub fn lane_tonic(voice: i32, octave: i32, root: i32) -> i32 {
    let base = voice_base(voice) + 12 * octave;
    let up = (root - base).rem_euclid(12);
    base + if up > 6 { up - 12 } else { up }
}

pub fn note_name(n: i32) -> String {
    format!("{}{}", music_scales::ROOT_NAMES[n.rem_euclid(12) as usize], n.div_euclid(12) - 1)
}

// ---------------------------------------------------------------------------------------------------------------
// a loop
// ---------------------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Note {
    /// Ticks from the loop's start.
    pub at: u16,
    /// Length in ticks.
    pub len: u16,
    pub note: u8,
    pub vel: u8,
}

/// One lane's loop. `bars == 0`: the lane is empty.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Loop {
    pub bars: u8,
    pub n: u8,
    pub notes: [Note; MAXN],
    /// The two hands' control lines. Only the first `bars * CTL_PER_BAR` points count.
    pub ctl: [[u8; CTLN]; HANDS],
}

impl Loop {
    pub const EMPTY: Loop = Loop { bars: 0, n: 0, notes: [Note { at: 0, len: 0, note: 0, vel: 0 }; MAXN], ctl: [[CTL_NONE; CTLN]; HANDS] };

    pub fn is_empty(&self) -> bool {
        self.bars == 0
    }
    pub fn ticks(&self) -> i64 {
        self.bars as i64 * BAR_TICKS
    }
    pub fn points(&self) -> usize {
        self.bars as usize * CTL_PER_BAR
    }
    pub fn notes(&self) -> &[Note] {
        &self.notes[..self.n as usize]
    }
    pub fn has_ctl(&self, hand: usize) -> bool {
        self.ctl[hand][..self.points()].iter().any(|v| *v != CTL_NONE)
    }
    /// Adds a note, keeping the notes in time order. False when the loop is full.
    pub fn push(&mut self, note: Note) -> bool {
        let n = self.n as usize;
        if n >= MAXN {
            return false;
        }
        let mut i = n;
        while i > 0 && self.notes[i - 1].at > note.at {
            self.notes[i] = self.notes[i - 1];
            i -= 1;
        }
        self.notes[i] = note;
        self.n += 1;
        true
    }

    /// The loop as text, for a saved patch: `bars|at,len,note,vel;...|left line|right line`, a line being runs
    /// `value x count` in hexadecimal.
    pub fn to_text(&self) -> String {
        if self.is_empty() {
            return "0".to_string();
        }
        let notes: Vec<String> = self.notes().iter().map(|n| format!("{},{},{},{}", n.at, n.len, n.note, n.vel)).collect();
        let line = |h: usize| {
            let mut out: Vec<String> = Vec::new();
            let pts = &self.ctl[h][..self.points()];
            let mut i = 0;
            while i < pts.len() {
                let mut j = i;
                while j < pts.len() && pts[j] == pts[i] {
                    j += 1;
                }
                out.push(format!("{:02x}x{}", pts[i], j - i));
                i = j;
            }
            out.join(",")
        };
        format!("{}|{}|{}|{}", self.bars, notes.join(";"), line(0), line(1))
    }

    /// Reads `to_text`'s form. Anything it cannot read gives `None` (the lane is then left as it was).
    pub fn from_text(s: &str) -> Option<Loop> {
        let mut parts = s.trim().split('|');
        let bars: u8 = parts.next()?.trim().parse().ok()?;
        let mut lp = Loop::EMPTY;
        if bars == 0 {
            return Some(lp);
        }
        if !KEEP_BARS.contains(&bars) {
            return None;
        }
        lp.bars = bars;
        let ticks = lp.ticks();
        for item in parts.next().unwrap_or("").split(';').filter(|x| !x.trim().is_empty()) {
            let v: Vec<i64> = item.split(',').filter_map(|x| x.trim().parse().ok()).collect();
            if v.len() != 4 || v[0] < 0 || v[0] >= ticks || v[1] < 1 || !(0..128).contains(&v[2]) || !(1..128).contains(&v[3]) {
                return None;
            }
            lp.push(Note { at: v[0] as u16, len: v[1].min(ticks - 1) as u16, note: v[2] as u8, vel: v[3] as u8 });
        }
        for h in 0..HANDS {
            let mut i = 0;
            for run in parts.next().unwrap_or("").split(',').filter(|x| !x.trim().is_empty()) {
                let (v, n) = run.trim().split_once('x')?;
                let v = u8::from_str_radix(v, 16).ok()?;
                let n: usize = n.parse().ok()?;
                for _ in 0..n {
                    if i < lp.points() {
                        lp.ctl[h][i] = v;
                        i += 1;
                    }
                }
            }
        }
        Some(lp)
    }
}

/// Moves a loop's notes into a new key: by the change of key note (the shorter way round), then onto the scale.
pub fn rekey(lp: &mut Loop, old_root: i32, root: i32, scale: usize) {
    let mut shift = (root - old_root).rem_euclid(12);
    if shift > 6 {
        shift -= 12;
    }
    for n in lp.notes[..lp.n as usize].iter_mut() {
        n.note = snap_to_scale(n.note as i32 + shift, root, scale) as u8;
    }
}
