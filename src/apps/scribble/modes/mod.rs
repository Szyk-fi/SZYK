//! Scribble's modes. Each is one file with two halves: what the screen thread does with the platter, the pads and
//! the hands (a `Mode`), and what the audio thread plays (its engine, run from `engine.rs`).
//!
//! Every mode has the same furniture, so the hands learn it once: eight tiles (the two top rows of pads), one
//! segmented control (the first pads of the bottom row), four words (the third row of pads), one stepped choice
//! between two chevrons, and the platter in the middle. A mode fills a `Panel` with what those say now.
//!
//! A mode that is not finished is not in `model::MODE_NAMES`, so it cannot be chosen.

pub mod bow;
pub mod crank;
pub mod dial;
pub mod flip;
pub mod grain;
pub mod juggle;
pub mod phase;
pub mod reel;
pub mod riser;
pub mod roll;
pub mod scratch;
pub mod step;

use super::model::*;
use super::shared::Shared;
use super::sounds::Sound;
use crate::app::Param;
use crate::apps::pedalboard::canvas::Canvas;
use crate::platter::{Motor, Reading};
use crate::ui_kit::{self as kit, Face};

/// The middle of the platter on the 800 x 432 picture, and how far its art reaches.
pub const CX: f32 = 312.0;
pub const CY: f32 = 244.0;
pub const ART_R: f32 = 176.0;
/// The disc in the middle (the platter itself) and the circle its dot runs on.
pub const DISC_R: f32 = 70.0;
pub const DOT_R: f32 = 62.0;

#[derive(Clone, Default)]
pub struct Tile {
    pub text: String,
    pub on: bool,
    /// A small dot in the tile's corner (a cue point that is set).
    pub dot: Option<u32>,
}

impl Tile {
    pub fn new(text: impl Into<String>, on: bool) -> Tile {
        Tile { text: text.into(), on, dot: None }
    }
}

/// What a mode's furniture says now.
#[derive(Clone, Default)]
pub struct Panel {
    /// The grey words beside the wordmark.
    pub sub: String,
    pub tiles: [Tile; 8],
    pub seg_cap: &'static str,
    /// Two to four segments.
    pub seg: Vec<&'static str>,
    pub seg_on: Option<usize>,
    pub words: [&'static str; 4],
    pub words_on: [bool; 4],
    pub foot_cap: &'static str,
    pub foot: String,
    /// The line under the stepped choice: what a hand or the platter does here.
    pub hint: String,
    /// The two captions under the platter.
    pub left: String,
    pub right: String,
}

/// What a mode is told and may ask for.
pub struct Cx<'a> {
    pub sh: &'a Shared,
    /// The sound on the platter.
    pub sound: &'a Sound,
    /// L1 is held.
    pub shift: bool,
    /// The transport is running.
    pub running: bool,
    pub bpm: f32,
    pub frames: u32,
    /// The platter's angle now (radians, unwrapped).
    pub angle: f64,
    /// Something to tell the player (the app shows it in place of the grey words for a few seconds).
    pub say: Option<String>,
    /// Step the sound on the platter by this many.
    pub sound_step: i32,
    /// What REEL hears (empty: nothing), and a step of that choice.
    pub source: &'a str,
    pub source_step: i32,
    /// The transport's beat, what STEP's notes play (a name), and a step of that choice.
    pub beat: f64,
    pub plays: &'a str,
    pub route_step: i32,
    /// The modulation bus (none in a host without one).
    pub modbus: Option<&'a crate::modbus::ModBus>,
}

impl Cx<'_> {
    pub fn say(&mut self, s: impl Into<String>) {
        self.say = Some(s.into());
    }
}

pub trait Mode {
    fn panel(&self, cx: &Cx, p: &Reading) -> Panel;
    /// Tile `k` (0..8) went down or came up.
    fn pad(&mut self, _cx: &mut Cx, _k: usize, _down: bool) {}
    fn seg(&mut self, _cx: &mut Cx, _k: usize) {}
    fn word(&mut self, _cx: &mut Cx, _k: usize) {}
    /// The stepped choice: one back (-1) or one on.
    fn foot(&mut self, _cx: &mut Cx, _d: i32) {}
    /// One tick: reads the platter and the hands, and says what it wants of the motor.
    fn frame(&mut self, cx: &mut Cx, p: &Reading, hands: [f32; 2]) -> Motor;
    /// The picture round the platter (the app draws the disc and its dot on top).
    fn art(&self, c: &mut Canvas, cx: &Cx, p: &Reading);
    /// The large word on the disc and the small line under it (with its colour).
    fn disc(&self, cx: &Cx, p: &Reading) -> (String, bool, String, u32);
    /// The mode came on screen, or is left.
    fn enter(&mut self, _cx: &mut Cx) {}
    fn leave(&mut self, _cx: &mut Cx) {}
    /// What a saved patch keeps beside the settings, and how it comes back.
    fn extras(&self, _sh: &Shared) -> Vec<Param> {
        Vec::new()
    }
    fn restore(&mut self, _sh: &Shared, _saved: &[Param]) {}
    /// Every tick, whichever mode is on screen: what must go on when the mode is not being played (DIAL's wheels
    /// keep sending their values).
    fn always(&mut self, _sh: &Shared, _modbus: Option<&crate::modbus::ModBus>) {}
}

pub fn all() -> Vec<Box<dyn Mode>> {
    vec![Box::new(scratch::Scratch::new()), Box::new(reel::Reel::new()), Box::new(crank::Crank::new()), Box::new(bow::Bow::new()), Box::new(grain::GrainMode::new()), Box::new(step::Step::new()), Box::new(dial::Dial::new()), Box::new(juggle::Juggle::new()), Box::new(flip::Flip::new()), Box::new(roll::Roll::new()), Box::new(riser::Riser::new()), Box::new(phase::Phase::new())]
}

/// A point on a circle round the platter: `a` in radians, 0 = up, clockwise.
#[inline]
pub fn polar(r: f32, a: f32) -> (f32, f32) {
    (CX + r * a.sin(), CY - r * a.cos())
}

/// The platter's disc with the dot that turns with the real one, a large word and a small line.
pub fn draw_disc(c: &mut Canvas, angle: f64, big: &str, numeral: bool, small: &str, small_rgb: u32) {
    c.circle(CX, CY, DISC_R, 0x0D0D0D);
    c.ring(CX, CY, DISC_R, 1.0, kit::LINE2);
    let a = angle.rem_euclid(std::f64::consts::TAU) as f32;
    let (x, y) = polar(DOT_R, a);
    c.circle(x, y, 5.0, accent());
    if numeral {
        kit::text(c, big, CX as i32, CY as i32 + 12, Face::C46, kit::INK, 0, 2.0);
        kit::text(c, small, CX as i32, CY as i32 + 34, Face::R14, small_rgb, 0, 2.0);
    } else {
        // a name too long for the disc at its usual spacing is set closer
        let track = if kit::width(big, Face::C24, 3.0) <= 100 { 3.0 } else { 1.0 };
        let big = kit::clip(big, Face::C24, track, 100);
        kit::text(c, &big, CX as i32, CY as i32 + 4, Face::C24, kit::INK, 0, track);
        kit::text(c, small, CX as i32, CY as i32 + 26, Face::R14, small_rgb, 0, 2.0);
    }
}
