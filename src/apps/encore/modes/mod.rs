//! Play modes: the ways the lane in your hands is played live. A mode is a `Surface`: it turns touch, the play pads
//! and the hands into held notes and control values for the current lane. Whatever a mode produces goes the same way
//! as the play pads' notes and the depth sensors' values (the lane's held keys and the two hand controls), so it is
//! remembered by the same history and KEEP works the same in every mode. Two modes (CHOP, REEL) do not play notes
//! of their own: they move the position of the lane's kept loop (`Head`), and the engine remembers what the loop
//! then plays, so KEEP works on them too.
//!
//! Every lane's surface runs every frame (a ball thrown in ORBIT or a line drawn in DRAW goes on while another lane
//! is played); touch, pads, hands and stick go to the current lane's surface only.
//!
//! One file per mode. A mode that is not finished is not in `MODE_NAMES`, so it cannot be chosen.

pub mod air;
pub mod chop;
pub mod draw;
pub mod flux;
pub mod glide;
pub mod orbit;
pub mod planets;
pub mod pads;
pub mod reel;
pub mod strum;
pub mod wheel;

use super::model::HANDS;
use crate::apps::pedalboard::canvas::Canvas;

pub const M_PADS: i32 = 0;
pub const M_GLIDE: i32 = 1;
pub const M_FLUX: i32 = 2;
pub const M_STRUM: i32 = 3;
pub const M_CHOP: i32 = 4;
pub const M_ORBIT: i32 = 5;
pub const M_DRAW: i32 = 6;
pub const M_AIR: i32 = 7;
pub const M_WHEEL: i32 = 8;
pub const M_REEL: i32 = 9;
pub const M_PLANETS: i32 = 10;
/// The finished modes, in the order the mode buttons step through them.
pub const MODE_NAMES: [&str; 11] = ["PADS", "GLIDE", "FLUX", "STRUM", "CHOP", "ORBIT", "DRAW", "AIR", "WHEEL", "REEL", "PLANETS"];
/// Modes that work with pads and keys only (the SNAP has no touch and no depth sensors): PADS. GLIDE, FLUX, STRUM,
/// CHOP, ORBIT, DRAW, WHEEL, REEL and PLANETS need a finger on a screen, AIR needs the two sensors.
pub const SNAP_MODES: [i32; 1] = [M_PADS];

/// In these modes the catch remembers what the lane's loop itself plays (the mode acts on the loop, not on notes).
pub fn remembers_loop(mode: i32) -> bool {
    mode == M_CHOP || mode == M_REEL
}

/// The surface's rectangle on the 800 x 432 picture.
pub const AX: i32 = 112;
pub const AY: i32 = 112;
pub const AW: i32 = 344;
pub const AH: i32 = 316;

/// What a surface is told about the lane it plays.
#[derive(Clone, Copy)]
pub struct Ctx {
    /// The note scale degree 0 is on this lane.
    pub tonic: i32,
    pub scale: usize,
    /// The lane's pads are drum hits, not scale notes.
    pub hits: bool,
    pub rgb: u32,
    /// The eight play pads: held now, and went down this tick (all up for a lane that is not the current one).
    pub pad_held: [bool; 8],
    pub pad_hit: [bool; 8],
    /// A lane is in the player's hands (FLUX acts on the whole band when none is).
    pub in_hands: bool,
    /// The FLUX pair (an index of `fx::FLUX_PAIRS`).
    pub pair: usize,
    /// The two depth sensors as they read now (`None`: no hand over it), whatever the lane's hand rows are set to.
    /// Only for the lane in the player's hands.
    pub sensors: [Option<f32>; HANDS],
    /// The stick, -1..1: right, up.
    pub stick: [f32; 2],
    /// The engine's count in ticks (it runs whether the band plays or not) and the timing grid in ticks.
    pub now: i64,
    pub grid: i64,
    /// The lane's kept loop: its length in bars (0: none), where it is 0..1 (negative: not playing), and for each
    /// of its sixteen slices the loudest note that starts in it (0: none).
    pub bars: u8,
    pub pos: f32,
    pub slices: [u8; 16],
    /// The rows a mode reads: Chop repeat (0..3), Orbit gravity (0..1), Wheel voicing (0..2), Air vibrato (0..1).
    pub rep: usize,
    pub gravity: f32,
    pub voicing: usize,
    pub vibrato: f32,
}

impl Ctx {
    /// A lane in A minor with nothing held, for tests and for letting go.
    pub fn plain() -> Ctx {
        Ctx { tonic: 60, scale: 2, hits: false, rgb: crate::apps::encore::ui::INK, pad_held: [false; 8], pad_hit: [false; 8], in_hands: false, pair: 0, sensors: [None; HANDS], stick: [0.0; 2], now: 0, grid: 24, bars: 0, pos: -1.0, slices: [0; 16], rep: 0, gravity: 0.0, voicing: 0, vibrato: 0.5 }
    }
}

/// What a mode asks the lane's loop position to do (CHOP, REEL). The engine does it (`engine.rs`, `do_tick`); the
/// loop's own time goes on underneath, so `Free` is always back in time.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Head {
    /// The loop plays as it is.
    #[default]
    Free,
    /// The `len` ticks from `from` are played again and again, from the moment this is asked.
    Repeat { from: u16, len: u16 },
    /// The loop stands still; what it held stays down while the lane's own voice falls in pitch.
    Stop,
    /// The loop is where the hand puts it: it moves to tick `to` (at most 24 ticks a tick), playing what it passes.
    Scrub { to: u16 },
    /// The loop runs backward from where it is.
    Reverse,
}

pub const H_FREE: u8 = 0;
pub const H_REPEAT: u8 = 1;
pub const H_STOP: u8 = 2;
pub const H_SCRUB: u8 = 3;
pub const H_REVERSE: u8 = 4;

impl Head {
    /// What makes this a new gesture: its kind, and for a repeat where it starts (a new length or a new scrub
    /// place is the same gesture going on).
    pub fn gesture(self) -> (u8, u16) {
        match self {
            Head::Free => (H_FREE, 0),
            Head::Repeat { from, .. } => (H_REPEAT, from),
            Head::Stop => (H_STOP, 0),
            Head::Scrub { .. } => (H_SCRUB, 0),
            Head::Reverse => (H_REVERSE, 0),
        }
    }
    /// One word for the audio thread: kind, the gesture's number, and two amounts.
    pub fn pack(self, seq: u32) -> u64 {
        let (k, a, b) = match self {
            Head::Free => (H_FREE, 0, 0),
            Head::Repeat { from, len } => (H_REPEAT, from, len),
            Head::Stop => (H_STOP, 0, 0),
            Head::Scrub { to } => (H_SCRUB, to, 0),
            Head::Reverse => (H_REVERSE, 0, 0),
        };
        k as u64 | ((seq as u64 & 0xFFFF) << 8) | (a as u64) << 24 | (b as u64) << 40
    }
    /// `pack`'s word as (kind, gesture number, first amount, second amount).
    pub fn unpack(v: u64) -> (u8, u32, i64, i64) {
        ((v & 0xFF) as u8, ((v >> 8) & 0xFFFF) as u32, ((v >> 24) & 0xFFFF) as i64, ((v >> 40) & 0xFFFF) as i64)
    }
}

/// What a surface asks for this tick.
pub struct Play {
    /// The notes it holds, one velocity each (0 = not held).
    pub notes: [u8; 128],
    /// The two control values it gives (the same two the depth sensors give).
    pub hands: [Option<f32>; HANDS],
    /// Something the app should do: step the FLUX pair.
    pub next_pair: bool,
    /// Pitch bend of the lane's own voice, in semitones (AIR's vibrato).
    pub bend: f32,
    /// What the lane's loop position should do (CHOP, REEL).
    pub head: Head,
    /// The mode uses the depth sensors itself (ORBIT: gravity), so they do not move the lane's two controls.
    pub own_hands: bool,
    /// The mode uses the stick itself (CHOP: the repeat length), so it does not bend the pitch or throw the echo.
    pub own_stick: bool,
    /// A row the mode sets (its index and the new value): a control on the surface that is also a menu row.
    pub set: Option<(usize, i32)>,
    /// The mode plays from the engine's count (DRAW: a drawn bar), so its notes must not move the count: the rule
    /// that a first note out of silence is a downbeat is for notes a player times, not for these.
    pub clocked: bool,
}

impl Play {
    pub fn new() -> Play {
        Play { notes: [0; 128], hands: [None; HANDS], next_pair: false, bend: 0.0, head: Head::Free, own_hands: false, own_stick: false, set: None, clocked: false }
    }
}

/// A touch on the surface, in pixels from its top-left corner.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Touch {
    Down(f32, f32),
    Move(f32, f32),
    Up,
}

impl Ctx {
    /// The colour the surface is lit with: the lane's when it is in the player's hands, ink when none is.
    pub fn light(&self) -> u32 {
        if self.in_hands {
            self.rgb
        } else {
            crate::apps::encore::ui::INK
        }
    }
}

pub trait Surface {
    fn touch(&mut self, t: Touch, cx: &Ctx);
    /// One frame: what the surface holds now.
    fn tick(&mut self, cx: &Ctx, out: &mut Play);
    /// Draws the surface into its rectangle (`AX`, `AY`, `AW`, `AH`).
    fn paint(&self, c: &mut Canvas, cx: &Ctx);
    /// Lets go of everything (leaving the app, PANIC, a change of mode).
    fn let_go(&mut self);
    /// The play pads are the surface's own (STRUM, WHEEL: they pick the chord) and do not play notes.
    fn takes_pads(&self) -> bool {
        false
    }
}

/// One lane's surfaces, one of each mode, so every lane remembers its own.
pub struct Surfaces {
    pub pads: pads::Pads,
    pub glide: glide::Glide,
    pub flux: flux::Flux,
    pub strum: strum::Strum,
    pub chop: chop::Chop,
    pub orbit: orbit::Orbit,
    pub draw: draw::Draw,
    pub air: air::Air,
    pub wheel: wheel::Wheel,
    pub reel: reel::Reel,
    pub planets: planets::Planets,
}

impl Surfaces {
    pub fn new() -> Surfaces {
        Surfaces {
            pads: pads::Pads,
            glide: glide::Glide::new(),
            flux: flux::Flux::new(),
            strum: strum::Strum::new(),
            chop: chop::Chop::new(),
            orbit: orbit::Orbit::new(),
            draw: draw::Draw::new(),
            air: air::Air::new(),
            wheel: wheel::Wheel::new(),
            reel: reel::Reel::new(),
            planets: planets::Planets::new(),
        }
    }
    pub fn get(&mut self, mode: i32) -> &mut dyn Surface {
        match mode {
            M_GLIDE => &mut self.glide,
            M_FLUX => &mut self.flux,
            M_STRUM => &mut self.strum,
            M_CHOP => &mut self.chop,
            M_ORBIT => &mut self.orbit,
            M_DRAW => &mut self.draw,
            M_AIR => &mut self.air,
            M_WHEEL => &mut self.wheel,
            M_REEL => &mut self.reel,
            M_PLANETS => &mut self.planets,
            _ => &mut self.pads,
        }
    }
    pub fn let_go(&mut self) {
        for m in 0..MODE_NAMES.len() as i32 {
            self.get(m).let_go();
        }
    }
}
