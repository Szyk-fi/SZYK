//! Play modes: the ways the lane in your hands is played live. A mode is a `Surface`: it turns touch, the play pads
//! and the hands into held notes and control values for the current lane. Whatever a mode produces goes the same way
//! as the play pads' notes and the depth sensors' values (the lane's held keys and the two hand controls), so it is
//! remembered by the same history and KEEP works the same in every mode.
//!
//! One file per mode. A mode that is not finished is not in `MODE_NAMES`, so it cannot be chosen.

pub mod flux;
pub mod glide;
pub mod pads;
pub mod strum;

use super::model::HANDS;
use crate::apps::pedalboard::canvas::Canvas;

pub const M_PADS: i32 = 0;
pub const M_GLIDE: i32 = 1;
pub const M_FLUX: i32 = 2;
pub const M_STRUM: i32 = 3;
/// The finished modes, in the order the mode buttons step through them.
pub const MODE_NAMES: [&str; 4] = ["PADS", "GLIDE", "FLUX", "STRUM"];
/// Modes that work with pads and keys only (the SNAP has no touch): PADS. STRUM needs a swipe, GLIDE and FLUX a drag.
pub const SNAP_MODES: [i32; 1] = [M_PADS];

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
    /// The eight play pads: held now, and went down this tick.
    pub pad_held: [bool; 8],
    pub pad_hit: [bool; 8],
    /// A lane is in the player's hands (FLUX acts on the whole band when none is).
    pub in_hands: bool,
    /// The FLUX pair (an index of `fx::FLUX_PAIRS`).
    pub pair: usize,
}

/// What a surface asks for this tick.
pub struct Play {
    /// The notes it holds, one velocity each (0 = not held).
    pub notes: [u8; 128],
    /// The two control values it gives (the same two the depth sensors give).
    pub hands: [Option<f32>; HANDS],
    /// Something the app should do: step the FLUX pair.
    pub next_pair: bool,
}

impl Play {
    pub fn new() -> Play {
        Play { notes: [0; 128], hands: [None; HANDS], next_pair: false }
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
    /// The play pads are the surface's own (STRUM: they pick the chord) and do not play notes.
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
}

impl Surfaces {
    pub fn new() -> Surfaces {
        Surfaces { pads: pads::Pads, glide: glide::Glide::new(), flux: flux::Flux::new(), strum: strum::Strum::new() }
    }
    pub fn get(&mut self, mode: i32) -> &mut dyn Surface {
        match mode {
            M_GLIDE => &mut self.glide,
            M_FLUX => &mut self.flux,
            M_STRUM => &mut self.strum,
            _ => &mut self.pads,
        }
    }
    pub fn let_go(&mut self) {
        for m in 0..MODE_NAMES.len() as i32 {
            self.get(m).let_go();
        }
    }
}
