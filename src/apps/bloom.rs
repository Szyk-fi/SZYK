//! A generative circular sequencer built from two groups of the same
//! kind of element -- **dots** -- never a separate "arm" concept.
//!
//! **Outer dots** sit on the boundary circle at fixed, evenly-spaced
//! angles -- they never move, each can be switched on or off, and
//! there's a count for how many exist. They're the trigger
//! references, same role the old "arms" played, just static and
//! togglable instead of rotating and bendable.
//!
//! **Inner dots** carry the notes: each orbits on its own fixed
//! concentric ring (ring radius set by its index -- innermost =
//! lowest note, outermost = highest, spread across an adjustable
//! Octave Range), each spinning at its own multiple of the shape's
//! base dot speed. By default every dot starts at the same fixed
//! 12-o'clock position, so they start bunched together on the
//! 12-o'clock radial, gradually spread apart as the faster ones lap
//! the slower ones, and -- because the per-dot speed multipliers are
//! simple rational steps -- periodically re-converge. Turning on
//! `Selection::RandomStart` for a shape instead gives each dot its
//! own random starting phase on the next Retrigger/dot-count change,
//! so the same shape doesn't unfold into an identical pattern every
//! time -- Randomize always turns this on for exactly that reason.
//!
//! A note fires whenever an inner dot's orbit crosses an *active*
//! outer dot's fixed angle. Since the outer dot's position never
//! moves, the trigger reference -- and the line that flashes from it
//! to the center when it fires -- are both static, like the boundary
//! circle itself; only the inner dots visibly orbit.
//!
//! Changing either dot count (inner or outer) resets every inner
//! dot's phase back to its 12-o'clock start -- ring/angle assignments
//! shift when a count changes, so a clean restart avoids a dot
//! jumping mid-orbit into a different ring.
//!
//! 8 independent shape instances, each with its own dots/scale/voice,
//! all mixing together, same architecture as Madness/Pam's: a shared
//! Master Clock BPM, per-shape Running (off by default, deliberately
//! first in that shape's tree) and Randomize, and Speed/Level exposed
//! to the shared ModBus.
//!
//! Simplified: one global trigger probability, not per-dot; up to 16
//! inner dots and 8 outer dots; Ping-Pong direction's trigger timing
//! is approximate right at the bounce instant (see `crosses`' doc
//! comment) -- everything else about crossing detection here is
//! exact, not a visual approximation.

use crate::app::play_kit::{self as kit, KitConfig, Knob, Layer, PlayHost, PlayKit, Routes, Throw};
use crate::app::{App, Input};
use crate::apps::plaits::{ENGINE_NAMES, ROOT_NAMES, SCALE_TYPES};
use crate::audio::AudioProcessor;
use crate::audio_bus::AudioBus;
use crate::display::{aa, FrameBuffer, HEIGHT, WIDTH};
use crate::mixer_bus::MixerBus;
use crate::modbus::ModBus;
use crate::note_bus::{NoteBus, NoteOut, NoteRoute};
use crate::paramlist::ParamList;
use crate::plaits_ffi::{PlaitsParams, PlaitsVoice};
use crate::util::{accelerate, AtomicF32};

#[path = "bloom/bell.rs"]
pub mod bell;
#[path = "bloom/face.rs"]
pub mod face;
#[path = "bloom/snap.rs"]
pub mod snap; // snap
#[path = "bloom/ui.rs"]
pub mod ui;
/// The slide (`slide_kit`, the "Tentacles" look in `anemone_slide.rs`).
#[path = "anemone_slide.rs"]
pub mod slide;

#[cfg(test)]
#[path = "bloom/bell_tests.rs"]
mod bell_tests;
#[cfg(test)]
#[path = "bloom/face_tests.rs"]
mod face_tests;
#[cfg(test)]
#[path = "bloom/snap_tests.rs"]
mod snap_tests; // snap

use face::{FaceRow, FaceState};
use crate::spleen_fonts::{SPLEEN_16X32, SPLEEN_6X12};
use embedded_graphics::mono_font::MonoTextStyle;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{Circle, Line, PrimitiveStyle, Rectangle};
use embedded_graphics::text::Text;
use std::f32::consts::{FRAC_PI_2, TAU};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

const NUM_SHAPES: usize = 8;
const MIN_DOTS: usize = 2;
/// Doubled from the original 16 -- Harmony Bloom (the real generative
/// MIDI plugin this app takes inspiration from) can run dense enough
/// patterns to feel like a woven web rather than a simple orbit; see
/// `INNER_DOT_PX`/`OUTER_DOT_PX` for the matching visual shrink that
/// keeps a fully-populated shape legible instead of a smear.
const MAX_DOTS: usize = 32;
// A light, airy starting shape: few dots, slow, in a pentatonic scale, played by a soft resonant voice, so a new
// Anemone sounds open and pleasant before anything is tuned.
const DEFAULT_DOTS: usize = 7;
const DEFAULT_OUTER_ACTIVE: [bool; 8] = [true, true, false, true, true, false, false, false];
const DEFAULT_SPEED_CURVE: u32 = 1;
// A slight fan and ring twist so the dots drift across the gates instead of lining up with them.
const DEFAULT_DOT_ANGLE_OFFSET: f32 = 0.11;
const DEFAULT_RING_ROTATION_OFFSET: f32 = 0.25;
const DEFAULT_OUTER_ANGLE_OFFSET: f32 = 0.04;
const MIN_OUTER: usize = 1;
/// Matches Harmony Bloom's own "Trigger Bars x8" exactly -- 8 is the
/// real count there too, not a simplification.
const MAX_OUTER: usize = 8;
const DEFAULT_OUTER: usize = 5;
const MIN_OCTAVE_RANGE: u32 = 1;
const MAX_OCTAVE_RANGE: u32 = 4;
const DEFAULT_OCTAVE_RANGE: u32 = 3;
/// Harmony Bloom's own Octave Transpose is a fixed 5-stop control
/// (-24/-12/0/+12/+24 semitones), not a continuous knob -- ported
/// exactly, since a continuous transpose would mostly just retune
/// mid-scale rather than cleanly shift octaves.
const OCTAVE_TRANSPOSE_STEPS: [i32; 5] = [-24, -12, 0, 12, 24];
const DEFAULT_OCTAVE_TRANSPOSE_INDEX: usize = 2; // 0
/// Absolute note-number clamp range (Min/Max Note) -- generous enough
/// to cover every note `note_for_position` can produce even at max
/// Octave Range/Transpose, without being unbounded.
const MIN_ABS_NOTE: i32 = 0;
const MAX_ABS_NOTE: i32 = 127;
/// Per-trigger-bar (outer dot) octave offset range -- Harmony Bloom's
/// "Trigger Bars" each carry their own Octave (+ Random Octave)
/// setting; ported as a small fixed range rather than the full
/// absolute-note range, since this is a per-trigger *offset* on top
/// of whatever the shape's own pitch mapping already produced.
const MIN_OUTER_OCTAVE: i32 = -2;
const MAX_OUTER_OCTAVE: i32 = 2;
/// How many scale degrees a shape's own Custom Scale can toggle --
/// one per semitone in an octave, edited via the first 12 of the 16
/// physical pads (see `Selection::ScaleCustomEdit`), the same
/// "repurpose the grid while a mode's active" idiom Sequencer's Grid
/// Edit/Pad Perform already use.
const NUM_CUSTOM_DEGREES: usize = 12;
/// `Selection::Scale`'s value one past `SCALE_TYPES`' real presets --
/// Anemone's own "Custom Scale" slot, backed by `ShapeParams::
/// custom_scale`, since `SCALE_TYPES` itself is a shared `&'static`
/// table other apps also read and shouldn't be mutated/extended here.
fn custom_scale_index() -> u32 {
    SCALE_TYPES.len() as u32
}
/// Base multiplier applied to every dot's speed, on top of its own
/// per-index step below.
const DOT_SPEED_MULT: f32 = 0.35;
/// Each dot's Linear-curve (`speed_curve == 0`) speed multiple is
/// `1 + dot_index * DOT_SPEED_STEP`. All dots start at the same phase
/// by default (see `ShapeParams::new`), so this is what makes them
/// gradually spread apart and then periodically snap back into
/// alignment -- see `dot_speed_mult` for the other curves.
const DOT_SPEED_STEP: f32 = 0.2;

/// A dot's speed multiple (on top of `DOT_SPEED_MULT`), by `curve`
/// (`ShapeParams::speed_curve`, set as part of a `Pattern`):
///   0 Linear -- `1 + d * DOT_SPEED_STEP`, a smooth ramp (the
///     original/"Spiral" behavior).
///   1 Alternating -- even and odd dots ramp at very different rates,
///     interleaving fast and slow orbits instead of a smooth spread.
///   2 Clustered -- dots in groups of 4 share nearly the same speed,
///     so they orbit (and fire) together as a chord-like cluster that
///     itself drifts around the circle, rather than each dot tracing
///     its own independent path.
fn dot_speed_mult(d: usize, curve: u32) -> f32 {
    match curve {
        1 => {
            let half = (d / 2) as f32;
            if d.is_multiple_of(2) {
                1.0 + half * DOT_SPEED_STEP * 0.5
            } else {
                1.0 + half * DOT_SPEED_STEP * 2.5
            }
        }
        2 => {
            let cluster = (d / 4) as f32;
            1.0 + cluster * DOT_SPEED_STEP * 3.0
        }
        _ => 1.0 + d as f32 * DOT_SPEED_STEP,
    }
}

/// One curated starting shape -- see `Selection::Pattern`.
struct PatternPreset {
    dots: usize,
    outer: usize,
    outer_active: [bool; MAX_OUTER],
    speed_curve: u32,
    dot_angle_offset: f32,
    ring_rotation_offset: f32,
    outer_angle_offset: f32,
}

const PATTERN_NAMES: [&str; 50] = [
    "Halo", "Fan", "Pinwheel", "Mandala", "Web",
    "Cluster", "Lattice", "Vortex", "Corona", "Helix",
    "Starburst", "Lotus", "Fractal", "Orbit", "Ripple",
    "Weave", "Prism", "Aurora", "Comet", "Whirl",
    "Bramble", "Thicket", "Trellis", "Canopy", "Frost",
    "Crystal", "Echo", "Pulse", "Drift", "Tangle",
    "Coral", "Rosette", "Chrysanthemum", "Fern", "Ivy",
    "Vine", "Meadow", "Garden", "Dandelion", "Marigold",
    "Poppy", "Iris", "Orchid", "Tulip", "Peony",
    "Sunflower", "Clover", "Wisteria", "Jasmine", "Camellia",
];

/// Index 0 ("Spiral") intentionally matches every `ShapeParams::new`
/// default exactly -- selecting it is a real no-op, a documented
/// "back to the original look" choice, not a placeholder. Indices 1-5
/// are hand-tuned hero shapes; the rest are generated across a wide
/// spread of dot/outer counts, speed curves, and offsets so scrolling
/// through all 50 turns up something genuinely different each time,
/// not near-duplicates.
const PATTERN_PRESETS: [PatternPreset; 50] = [
    // 0: Halo (the factory default)
    PatternPreset {
        dots: DEFAULT_DOTS,
        outer: DEFAULT_OUTER,
        outer_active: DEFAULT_OUTER_ACTIVE,
        speed_curve: DEFAULT_SPEED_CURVE,
        dot_angle_offset: DEFAULT_DOT_ANGLE_OFFSET,
        ring_rotation_offset: DEFAULT_RING_ROTATION_OFFSET,
        outer_angle_offset: DEFAULT_OUTER_ANGLE_OFFSET,
    },
    // 1: Fan
    PatternPreset {
        dots: 12,
        outer: 4,
        outer_active: [true, true, true, true, false, false, false, false],
        speed_curve: 0,
        dot_angle_offset: 0.080,
        ring_rotation_offset: 0.000,
        outer_angle_offset: 0.000,
    },
    // 2: Pinwheel
    PatternPreset {
        dots: 16,
        outer: 5,
        outer_active: [true, true, true, true, true, false, false, false],
        speed_curve: 1,
        dot_angle_offset: 0.150,
        ring_rotation_offset: 0.000,
        outer_angle_offset: 0.000,
    },
    // 3: Mandala
    PatternPreset {
        dots: 12,
        outer: 6,
        outer_active: [true, true, true, true, true, true, false, false],
        speed_curve: 0,
        dot_angle_offset: 0.000,
        ring_rotation_offset: 0.500,
        outer_angle_offset: 0.000,
    },
    // 4: Web
    PatternPreset {
        dots: 20,
        outer: 8,
        outer_active: [true, true, true, true, true, true, true, true],
        speed_curve: 2,
        dot_angle_offset: 0.050,
        ring_rotation_offset: 0.250,
        outer_angle_offset: 0.000,
    },
    // 5: Cluster
    PatternPreset {
        dots: 16,
        outer: 4,
        outer_active: [true, true, true, true, false, false, false, false],
        speed_curve: 2,
        dot_angle_offset: 0.000,
        ring_rotation_offset: 0.000,
        outer_angle_offset: 0.125,
    },
    // 6: Lattice
    PatternPreset {
        dots: 13,
        outer: 3,
        outer_active: [true, true, true, false, false, false, false, false],
        speed_curve: 0,
        dot_angle_offset: -0.128,
        ring_rotation_offset: -0.082,
        outer_angle_offset: 0.076,
    },
    // 7: Vortex
    PatternPreset {
        dots: 20,
        outer: 6,
        outer_active: [true, true, false, true, true, true, false, false],
        speed_curve: 1,
        dot_angle_offset: -0.091,
        ring_rotation_offset: -0.029,
        outer_angle_offset: 0.147,
    },
    // 8: Corona
    PatternPreset {
        dots: 27,
        outer: 1,
        outer_active: [true, false, false, false, false, false, false, false],
        speed_curve: 2,
        dot_angle_offset: -0.054,
        ring_rotation_offset: 0.024,
        outer_angle_offset: 0.218,
    },
    // 9: Helix
    PatternPreset {
        dots: 3,
        outer: 4,
        outer_active: [true, true, true, true, false, false, false, false],
        speed_curve: 0,
        dot_angle_offset: -0.017,
        ring_rotation_offset: 0.077,
        outer_angle_offset: 0.289,
    },
    // 10: Starburst
    PatternPreset {
        dots: 10,
        outer: 7,
        outer_active: [true, true, true, true, false, true, true, false],
        speed_curve: 1,
        dot_angle_offset: 0.020,
        ring_rotation_offset: 0.130,
        outer_angle_offset: 0.360,
    },
    // 11: Lotus
    PatternPreset {
        dots: 17,
        outer: 2,
        outer_active: [true, true, false, false, false, false, false, false],
        speed_curve: 2,
        dot_angle_offset: 0.057,
        ring_rotation_offset: 0.183,
        outer_angle_offset: -0.369,
    },
    // 12: Fractal
    PatternPreset {
        dots: 24,
        outer: 5,
        outer_active: [true, true, false, true, true, false, false, false],
        speed_curve: 0,
        dot_angle_offset: 0.094,
        ring_rotation_offset: 0.236,
        outer_angle_offset: -0.298,
    },
    // 13: Orbit
    PatternPreset {
        dots: 31,
        outer: 8,
        outer_active: [true, false, true, true, true, true, false, true],
        speed_curve: 1,
        dot_angle_offset: 0.131,
        ring_rotation_offset: 0.289,
        outer_angle_offset: -0.227,
    },
    // 14: Ripple
    PatternPreset {
        dots: 7,
        outer: 3,
        outer_active: [true, true, true, false, false, false, false, false],
        speed_curve: 2,
        dot_angle_offset: 0.168,
        ring_rotation_offset: 0.342,
        outer_angle_offset: -0.156,
    },
    // 15: Weave
    PatternPreset {
        dots: 14,
        outer: 6,
        outer_active: [true, true, true, true, false, true, false, false],
        speed_curve: 0,
        dot_angle_offset: 0.205,
        ring_rotation_offset: 0.395,
        outer_angle_offset: -0.085,
    },
    // 16: Prism
    PatternPreset {
        dots: 21,
        outer: 1,
        outer_active: [true, false, false, false, false, false, false, false],
        speed_curve: 1,
        dot_angle_offset: 0.242,
        ring_rotation_offset: 0.448,
        outer_angle_offset: -0.014,
    },
    // 17: Aurora
    PatternPreset {
        dots: 28,
        outer: 4,
        outer_active: [true, true, false, true, false, false, false, false],
        speed_curve: 2,
        dot_angle_offset: 0.279,
        ring_rotation_offset: -0.499,
        outer_angle_offset: 0.057,
    },
    // 18: Comet
    PatternPreset {
        dots: 4,
        outer: 7,
        outer_active: [true, false, true, true, true, true, false, false],
        speed_curve: 0,
        dot_angle_offset: 0.316,
        ring_rotation_offset: -0.446,
        outer_angle_offset: 0.128,
    },
    // 19: Whirl
    PatternPreset {
        dots: 11,
        outer: 2,
        outer_active: [true, true, false, false, false, false, false, false],
        speed_curve: 1,
        dot_angle_offset: -0.347,
        ring_rotation_offset: -0.393,
        outer_angle_offset: 0.199,
    },
    // 20: Bramble
    PatternPreset {
        dots: 18,
        outer: 5,
        outer_active: [true, true, true, true, false, false, false, false],
        speed_curve: 2,
        dot_angle_offset: -0.310,
        ring_rotation_offset: -0.340,
        outer_angle_offset: 0.270,
    },
    // 21: Thicket
    PatternPreset {
        dots: 25,
        outer: 8,
        outer_active: [true, true, true, false, true, true, true, true],
        speed_curve: 0,
        dot_angle_offset: -0.273,
        ring_rotation_offset: -0.287,
        outer_angle_offset: 0.341,
    },
    // 22: Trellis
    PatternPreset {
        dots: 32,
        outer: 3,
        outer_active: [true, true, false, false, false, false, false, false],
        speed_curve: 1,
        dot_angle_offset: -0.236,
        ring_rotation_offset: -0.234,
        outer_angle_offset: -0.388,
    },
    // 23: Canopy
    PatternPreset {
        dots: 8,
        outer: 6,
        outer_active: [true, false, true, true, true, true, false, false],
        speed_curve: 2,
        dot_angle_offset: -0.199,
        ring_rotation_offset: -0.181,
        outer_angle_offset: -0.317,
    },
    // 24: Frost
    PatternPreset {
        dots: 15,
        outer: 1,
        outer_active: [true, false, false, false, false, false, false, false],
        speed_curve: 0,
        dot_angle_offset: -0.162,
        ring_rotation_offset: -0.128,
        outer_angle_offset: -0.246,
    },
    // 25: Crystal
    PatternPreset {
        dots: 22,
        outer: 4,
        outer_active: [true, true, true, true, false, false, false, false],
        speed_curve: 1,
        dot_angle_offset: -0.125,
        ring_rotation_offset: -0.075,
        outer_angle_offset: -0.175,
    },
    // 26: Echo
    PatternPreset {
        dots: 29,
        outer: 7,
        outer_active: [true, true, true, false, true, true, true, false],
        speed_curve: 2,
        dot_angle_offset: -0.088,
        ring_rotation_offset: -0.022,
        outer_angle_offset: -0.104,
    },
    // 27: Pulse
    PatternPreset {
        dots: 5,
        outer: 2,
        outer_active: [true, true, false, false, false, false, false, false],
        speed_curve: 0,
        dot_angle_offset: -0.051,
        ring_rotation_offset: 0.031,
        outer_angle_offset: -0.033,
    },
    // 28: Drift
    PatternPreset {
        dots: 12,
        outer: 5,
        outer_active: [true, false, true, true, true, false, false, false],
        speed_curve: 1,
        dot_angle_offset: -0.014,
        ring_rotation_offset: 0.084,
        outer_angle_offset: 0.038,
    },
    // 29: Tangle
    PatternPreset {
        dots: 19,
        outer: 8,
        outer_active: [true, true, true, true, true, false, true, true],
        speed_curve: 2,
        dot_angle_offset: 0.023,
        ring_rotation_offset: 0.137,
        outer_angle_offset: 0.109,
    },
    // 30: Coral
    PatternPreset {
        dots: 26,
        outer: 3,
        outer_active: [true, true, true, false, false, false, false, false],
        speed_curve: 0,
        dot_angle_offset: 0.060,
        ring_rotation_offset: 0.190,
        outer_angle_offset: 0.180,
    },
    // 31: Rosette
    PatternPreset {
        dots: 2,
        outer: 6,
        outer_active: [true, true, true, false, true, true, false, false],
        speed_curve: 1,
        dot_angle_offset: 0.097,
        ring_rotation_offset: 0.243,
        outer_angle_offset: 0.251,
    },
    // 32: Chrysanthemum
    PatternPreset {
        dots: 9,
        outer: 1,
        outer_active: [true, false, false, false, false, false, false, false],
        speed_curve: 2,
        dot_angle_offset: 0.134,
        ring_rotation_offset: 0.296,
        outer_angle_offset: 0.322,
    },
    // 33: Fern
    PatternPreset {
        dots: 16,
        outer: 4,
        outer_active: [true, false, true, true, false, false, false, false],
        speed_curve: 0,
        dot_angle_offset: 0.171,
        ring_rotation_offset: 0.349,
        outer_angle_offset: 0.393,
    },
    // 34: Ivy
    PatternPreset {
        dots: 23,
        outer: 7,
        outer_active: [true, true, true, true, true, false, true, false],
        speed_curve: 1,
        dot_angle_offset: 0.208,
        ring_rotation_offset: 0.402,
        outer_angle_offset: -0.336,
    },
    // 35: Vine
    PatternPreset {
        dots: 30,
        outer: 2,
        outer_active: [true, true, false, false, false, false, false, false],
        speed_curve: 2,
        dot_angle_offset: 0.245,
        ring_rotation_offset: 0.455,
        outer_angle_offset: -0.265,
    },
    // 36: Meadow
    PatternPreset {
        dots: 6,
        outer: 5,
        outer_active: [true, true, true, false, true, false, false, false],
        speed_curve: 0,
        dot_angle_offset: 0.282,
        ring_rotation_offset: -0.492,
        outer_angle_offset: -0.194,
    },
    // 37: Garden
    PatternPreset {
        dots: 13,
        outer: 8,
        outer_active: [true, true, false, true, true, true, true, false],
        speed_curve: 1,
        dot_angle_offset: 0.319,
        ring_rotation_offset: -0.439,
        outer_angle_offset: -0.123,
    },
    // 38: Dandelion
    PatternPreset {
        dots: 20,
        outer: 3,
        outer_active: [true, false, true, false, false, false, false, false],
        speed_curve: 2,
        dot_angle_offset: -0.344,
        ring_rotation_offset: -0.386,
        outer_angle_offset: -0.052,
    },
    // 39: Marigold
    PatternPreset {
        dots: 27,
        outer: 6,
        outer_active: [true, true, true, true, true, false, false, false],
        speed_curve: 0,
        dot_angle_offset: -0.307,
        ring_rotation_offset: -0.333,
        outer_angle_offset: 0.019,
    },
    // 40: Poppy
    PatternPreset {
        dots: 3,
        outer: 1,
        outer_active: [true, false, false, false, false, false, false, false],
        speed_curve: 1,
        dot_angle_offset: -0.270,
        ring_rotation_offset: -0.280,
        outer_angle_offset: 0.090,
    },
    // 41: Iris
    PatternPreset {
        dots: 10,
        outer: 4,
        outer_active: [true, true, true, false, false, false, false, false],
        speed_curve: 2,
        dot_angle_offset: -0.233,
        ring_rotation_offset: -0.227,
        outer_angle_offset: 0.161,
    },
    // 42: Orchid
    PatternPreset {
        dots: 17,
        outer: 7,
        outer_active: [true, true, false, true, true, true, true, false],
        speed_curve: 0,
        dot_angle_offset: -0.196,
        ring_rotation_offset: -0.174,
        outer_angle_offset: 0.232,
    },
    // 43: Tulip
    PatternPreset {
        dots: 24,
        outer: 2,
        outer_active: [true, false, false, false, false, false, false, false],
        speed_curve: 1,
        dot_angle_offset: -0.159,
        ring_rotation_offset: -0.121,
        outer_angle_offset: 0.303,
    },
    // 44: Peony
    PatternPreset {
        dots: 31,
        outer: 5,
        outer_active: [true, true, true, true, true, false, false, false],
        speed_curve: 2,
        dot_angle_offset: -0.122,
        ring_rotation_offset: -0.068,
        outer_angle_offset: 0.374,
    },
    // 45: Sunflower
    PatternPreset {
        dots: 7,
        outer: 8,
        outer_active: [true, true, true, true, false, true, true, true],
        speed_curve: 0,
        dot_angle_offset: -0.085,
        ring_rotation_offset: -0.015,
        outer_angle_offset: -0.355,
    },
    // 46: Clover
    PatternPreset {
        dots: 14,
        outer: 3,
        outer_active: [true, true, true, false, false, false, false, false],
        speed_curve: 1,
        dot_angle_offset: -0.048,
        ring_rotation_offset: 0.038,
        outer_angle_offset: -0.284,
    },
    // 47: Wisteria
    PatternPreset {
        dots: 21,
        outer: 6,
        outer_active: [true, true, false, true, true, true, false, false],
        speed_curve: 2,
        dot_angle_offset: -0.011,
        ring_rotation_offset: 0.091,
        outer_angle_offset: -0.213,
    },
    // 48: Jasmine
    PatternPreset {
        dots: 28,
        outer: 1,
        outer_active: [true, false, false, false, false, false, false, false],
        speed_curve: 0,
        dot_angle_offset: 0.026,
        ring_rotation_offset: 0.144,
        outer_angle_offset: -0.142,
    },
    // 49: Camellia
    PatternPreset {
        dots: 4,
        outer: 4,
        outer_active: [true, true, true, true, false, false, false, false],
        speed_curve: 1,
        dot_angle_offset: 0.063,
        ring_rotation_offset: 0.197,
        outer_angle_offset: -0.071,
    },
];
const MIN_SPEED_HZ: f32 = 0.02;
const MAX_SPEED_HZ: f32 = 4.0;
const DEFAULT_SPEED_HZ: f32 = 0.16;
const MIN_BPM: f32 = 40.0;
const MAX_BPM: f32 = 300.0;
const DEFAULT_BPM: f32 = 120.0;
const DIRECTION_NAMES: [&str; 3] = ["Forward", "Reverse", "Ping-Pong"];
const CLOCK_MODS: [(&str, f32); 9] =
    [("/8", 0.125), ("/4", 0.25), ("/2", 0.5), ("x1", 1.0), ("x2", 2.0), ("x3", 3.0), ("x4", 4.0), ("x8", 8.0), ("x16", 16.0)];

fn bump(value: &AtomicF32, delta: i32, sensitivity: f32, min: f32, max: f32) {
    let next = (value.get() + accelerate(delta) * sensitivity * (max - min) * 0.05).clamp(min, max);
    value.set(next);
}

fn note_for_position(pos: usize, intervals: &[i32], root: u32) -> i32 {
    let len = intervals.len().max(1);
    let degree = pos % len;
    let octave = pos / len;
    60 + root as i32 + intervals.get(degree).copied().unwrap_or(0) + octave as i32 * 12
}

/// The real interval list a shape's current Scale selection resolves
/// to -- either straight from the shared `SCALE_TYPES` preset table,
/// or (once Scale reaches `custom_scale_index()`) this shape's own
/// `custom_scale` degree toggles, read live off the atomics. An empty
/// custom scale (every degree off) falls back to a single root-only
/// "interval" rather than an empty slice, so `note_for_position`'s
/// `% len` never divides by zero.
fn resolved_scale_intervals(sp: &ShapeParams) -> Vec<i32> {
    let scale = sp.scale.load(Ordering::Relaxed);
    if scale == custom_scale_index() {
        let degrees: Vec<i32> = (0..NUM_CUSTOM_DEGREES as i32).filter(|&d| sp.custom_scale[d as usize].load(Ordering::Relaxed)).collect();
        if degrees.is_empty() { vec![0] } else { degrees }
    } else {
        SCALE_TYPES[scale as usize % SCALE_TYPES.len()].1.to_vec()
    }
}

/// Maps a raw, unbounded, monotonically-accumulating phase to the
/// actual 0..1 angle used for *drawing* -- Forward/Reverse just wrap,
/// Ping-Pong triangle-wraps (bounces at 0 and 1). Only used for
/// visual placement; crossing detection uses the raw value directly
/// (see `crosses`), not this.
fn display_phase(raw: f32, direction: u32) -> f32 {
    if direction == 2 {
        let m = raw.rem_euclid(2.0);
        if m <= 1.0 {
            m
        } else {
            2.0 - m
        }
    } else {
        raw.rem_euclid(1.0)
    }
}

/// Whether the continuously-swept **raw** (unwrapped) interval from
/// `prev_raw` to `new_raw` passes through any point congruent to
/// `target` modulo 1 turn.
///
/// This replaces an earlier, buggy approach (independently wrapping
/// each endpoint to 0..1 with `rem_euclid`, then taking their plain
/// min/max as the swept interval): whenever a block's sweep itself
/// crossed the 0/1 wrap point, that produced the *complementary* arc
/// -- silently reporting false crossings for targets in the short arc
/// between the two wrapped endpoints, and missing real crossings for
/// targets in the long arc that was actually swept. Working in raw
/// (never-wrapped) space and checking every `target + k` near the
/// current window sidesteps that entirely, however many full turns
/// have already accumulated.
///
/// Not adjusted for Ping-Pong's bounce (the displayed angle isn't a
/// linear function of the raw accumulator there) -- trigger timing is
/// exact for Forward/Reverse, and only approximate right at a
/// Ping-Pong bounce instant. A fully correct fix would track the
/// reflected phase family separately; given how briefly that instant
/// lasts, this was judged not worth the added complexity.
fn crosses(prev_raw: f32, new_raw: f32, target: f32) -> bool {
    let lo = prev_raw.min(new_raw);
    let hi = prev_raw.max(new_raw);
    if hi - lo > 3.0 {
        return true; // pathologically large jump this block -- just fire
    }
    let start_k = (lo - target).floor() - 1.0;
    for i in 0..5 {
        let t = target + start_k + i as f32;
        if t > lo && t <= hi {
            return true;
        }
    }
    false
}

/// The fixed ring radius (as a fraction of the outer circle) a given
/// inner dot orbits on -- assigned by index, spread evenly from near
/// the center (lowest note) to near the edge (highest), never
/// changing while the dot spins. This is what note pitch is keyed to.
fn dot_radius_frac(d: usize, num_dots: usize) -> f32 {
    (d as f32 + 0.5) / num_dots.max(1) as f32
}

/// The fixed angle (in turns) an outer dot sits at -- evenly spaced
/// around the boundary, index 0 at 12 o'clock, never changing.
fn outer_angle_turns(o: usize, num_outer: usize) -> f32 {
    o as f32 / num_outer.max(1) as f32
}

/// Dot `d`'s current angular bias (in turns) from `DotAngleOffset`
/// (a linear fan/pinwheel stagger, `dot_angle_offset * d`) and
/// `RingRotationOffset` (an alternating flip added to odd-indexed
/// dots only) -- both real Pam's-modulation targets, so this is
/// recomputed fresh every block/frame from the *current* (possibly
/// externally-modulated) offset values, not baked into the dot's own
/// phase accumulator. Added directly to a dot's raw phase for
/// display; subtracted from an outer dot's target angle for the
/// equivalent effect in `crosses`-based trigger detection (see
/// `process`'s own comment on why).
fn dot_angle_bias(d: usize, dot_angle_offset: f32, ring_rotation_offset: f32) -> f32 {
    let stagger = dot_angle_offset * d as f32;
    let flip = if d % 2 == 1 { ring_rotation_offset } else { 0.0 };
    stagger + flip
}

/// This shape's real (possibly Pam's-modulated) Direction index --
/// the same "base + external, wrapped" combination `process` uses for
/// audio, shared here so both visual renderers (`bloom_visual`/
/// `draw`) show the direction actually playing, not just the manual
/// base setting.
fn modulated_direction(sp: &ShapeParams) -> u32 {
    (sp.direction.load(Ordering::Relaxed) as i32 + sp.ext_direction.get().round() as i32).rem_euclid(DIRECTION_NAMES.len() as i32) as u32
}

// --- Anemone's own palette: flat solid colors, not gradients -- warm
// cream ground, one bold orange accent, 4 solid terracotta-to-orange
// "petal" bands -- the same Teenage-Engineering-inspired cream/orange
// treatment the Visualizer app uses, not the earlier purple
// night-garden scheme. This replaces this sim's shared green-
// monochrome LCD look -- this app's own visual personality, not a
// device-wide theme change. Every other app keeps the shared look
// from paramlist.rs's `ACCENT`. The Slint live panel
// (`slint_home_live.rs`'s `BloomPalette`) mirrors these same hues so
// the two renderers read as one design, not two. ---

/// Flat cream background fill, painted over the shared black clear at
/// the top of `draw` -- see `os.rs`'s per-frame `fb.clear(BLACK)`.
const BLOOM_BG: Rgb565 = Rgb565::new(18, 36, 17);
/// Near-black ink -- the title and this app's darkest, boldest text
/// (dark-on-cream, not light-on-dark like every other app's screen).
const BLOOM_TITLE: Rgb565 = Rgb565::new(4, 6, 2);
/// Bold orange -- this app's menu accent / status text.
const BLOOM_ACCENT: Rgb565 = Rgb565::new(11, 8, 1);
/// Muted warm taupe -- secondary/dim text.
const BLOOM_DIM: Rgb565 = Rgb565::new(5, 9, 4);
/// The selected menu row's highlight chip -- a solid orange fill (see
/// `draw`'s `draw_themed` call, which pairs this with cream text).
const BLOOM_CHIP_BG: Rgb565 = BLOOM_ACCENT;
/// The boundary circle's stroke -- one crisp flat line, no glow.
const BLOOM_RING: Rgb565 = Rgb565::new(17, 30, 11);
/// The spiral connecting the inner dots -- same flat line color.
const BLOOM_SPIRAL: Rgb565 = BLOOM_RING;
/// An outer dot (trigger bar) that's toggled off entirely.
const BLOOM_OUTER_INACTIVE: Rgb565 = Rgb565::new(26, 51, 23);
/// An outer dot that's active but hasn't just fired -- flat
/// terracotta, reusing `PETAL_BANDS[0]` rather than its own hue.
const BLOOM_OUTER_OFF: Rgb565 = PETAL_BANDS[0];
/// The flash an outer dot (and its line to center) makes the instant
/// it fires -- one flat bright amber, not a blended glow.
const BLOOM_OUTER_LIT: Rgb565 = Rgb565::new(31, 30, 7);
/// The flash an inner dot makes the instant it triggers a note.
const BLOOM_INNER_LIT: Rgb565 = BLOOM_OUTER_LIT;

/// The 4 solid "petal" bands an un-lit inner dot's ring falls into
/// (terracotta innermost/lowest note -> bold orange outermost/
/// highest), a flat color-block poster print rather than a smooth
/// per-pixel gradient.
const PETAL_BANDS: [Rgb565; 4] = [
    Rgb565::new(23, 25, 6), // terracotta
    Rgb565::new(26, 31, 6), // amber-orange
    Rgb565::new(28, 38, 7), // gold-orange
    Rgb565::new(31, 22, 4), // bold orange
];

/// An un-lit inner dot's resting color -- one of `PETAL_BANDS`,
/// picked by ring (`frac` = `dot_radius_frac`, 0 innermost/lowest
/// note, 1 outermost/highest). Quantized into flat bands, not a
/// smooth blend -- see the module palette doc comment.
fn bloom_petal_color(frac: f32) -> Rgb565 {
    let idx = (frac.clamp(0.0, 0.999) * PETAL_BANDS.len() as f32) as usize;
    PETAL_BANDS[idx.min(PETAL_BANDS.len() - 1)]
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Selection {
    MasterBpm,
    /// Where Anemone's notes go: its own Plaits voices, another app (any
    /// instrument on the note bus), or nowhere -- "signal only", when the
    /// CV outputs below are all that matters.
    Plays,
    /// A setting of the instrument Plays points at, listed under Plays.
    /// Shape `.0` plays its notes on an instrument, none, or its own Plaits voice
    /// (shown as "Engine" under Pattern).
    ShapePlays(usize),
    /// Setting `.1` of the instrument shape `.0` plays, listed under its Engine.
    InstSetting(usize, usize),
    /// Gate CV: high while a note sounds (Decay sets how long). App, then
    /// input, like every other modulation output.
    GateApp,
    GateInput,
    /// Pitch CV of the last note, 0..1 over MIDI 0..127.
    PitchApp,
    PitchInput,
    /// Randomizes every one of the 8 shapes at once -- press-only,
    /// same "hold SELECT" idiom as the per-shape `Randomize`, just
    /// scoped to all of them. Lives in the Master Clock group since
    /// it isn't any one shape's own action.
    RandomizeAll,
    Running(usize),
    /// Applies a curated bundle (dot/outer counts, outer layout,
    /// speed curve, and all 3 offsets below) in one step -- a
    /// deliberate, named starting shape, unlike `Randomize`'s fully
    /// chaotic reassignment. See `PATTERN_PRESETS`.
    Pattern(usize),
    Dots(usize),
    OuterDots(usize),
    OuterActive(usize, usize),
    /// This trigger bar's fixed octave offset -- ignored while
    /// `OuterRandomOctave` is on for the same dot.
    OuterOctave(usize, usize),
    /// Picks a fresh random octave offset (within `MIN_OUTER_OCTAVE`.
    /// `MAX_OUTER_OCTAVE`) every time this trigger bar fires, instead
    /// of always using its fixed `OuterOctave`.
    OuterRandomOctave(usize, usize),
    /// Rotates the whole ring of outer trigger dots by this many
    /// turns -- changes which angles the inner dots cross (and so the
    /// rhythm) without touching dot/outer counts.
    OuterAngleOffset(usize),
    /// Staggers each inner dot's starting angle by `dot_index *
    /// this many turns` -- a fixed fan/pinwheel spread applied on
    /// top of whatever `RandomStart` would otherwise produce (0.0 for
    /// all, or a fresh random value per dot). See `reset_dot_phases`.
    DotAngleOffset(usize),
    /// Adds this many turns to every *odd*-indexed dot's starting
    /// angle (even dots unaffected) -- an alternating flip that
    /// produces a symmetric/radial look rather than a one-directional
    /// fan. Combines with `DotAngleOffset`. See `reset_dot_phases`.
    RingRotationOffset(usize),
    Scale(usize),
    /// Toggles Custom Scale Edit mode for this shape -- while on, the
    /// grid stops doing nothing (Anemone has no other grid use) and
    /// instead toggles this shape's 12 `custom_scale` degrees, pads
    /// 0-11 mapped straight to semitones. Same "takes over the grid"
    /// convention Sequencer's Grid Edit/Pad Perform use. Only
    /// meaningful once Scale is set to Custom.
    ScaleCustomEdit(usize),
    Root(usize),
    OctaveRange(usize),
    /// One of the 5 fixed `OCTAVE_TRANSPOSE_STEPS` stops.
    OctaveTranspose(usize),
    MinNote(usize),
    MaxNote(usize),
    /// While on, editing Min/Max Note moves the other bound by the
    /// same amount, keeping the range's width fixed.
    LinkRangeNotes(usize),
    Direction(usize),
    TempoSync(usize),
    Speed(usize),
    ClockMod(usize),
    Probability(usize),
    VelMin(usize),
    VelMax(usize),
    Engine(usize),
    Harmonics(usize),
    Timbre(usize),
    Decay(usize),
    /// An audio source (any app's output on the audio bus) this shape
    /// opens and closes with its notes, like a rhythmic gate.
    GateSource(usize),
    GateLevel(usize),
    Randomize(usize),
    /// Snaps every inner dot back to its start (12-o'clock, or a
    /// fresh random spread if `RandomStart` is on) on demand -- today
    /// that only happens automatically when a dot count changes (see
    /// `reset_dot_phases`); this exposes the same reset as its own
    /// action.
    Retrigger(usize),
    /// Off (default): every inner dot always restarts at the same
    /// 12-o'clock position -- the same shape unfolds identically
    /// every time a dot count changes or Retrigger fires. On: each
    /// dot gets its own random starting phase instead, so the same
    /// shape produces a different-looking (and different-sounding)
    /// pattern each time. See `reset_dot_phases`.
    RandomStart(usize),
}

#[derive(Clone, Copy)]
enum Row {
    /// STOP SOUND: a row after the last group that asks the runtime to stop this app (`app::request_stop`). It has no control id.
    Stop,
    Group(usize),
    Leaf(Selection),
}

const NUM_GROUPS: usize = 1 + NUM_SHAPES;

struct ShapeParams {
    running: AtomicBool,
    /// Index into `PATTERN_PRESETS` -- purely a UI cursor/display
    /// value; applying a preset writes its bundle straight into this
    /// shape's other fields, same as `Randomize` does.
    pattern: AtomicUsize,
    dots: AtomicUsize,
    outer: AtomicUsize,
    outer_active: [AtomicBool; MAX_OUTER],
    /// See `Selection::OuterAngleOffset`/`DotAngleOffset`/
    /// `RingRotationOffset`.
    outer_angle_offset: AtomicF32,
    dot_angle_offset: AtomicF32,
    ring_rotation_offset: AtomicF32,
    /// Which formula `dot_speed_mult` uses for this shape's per-dot
    /// speed multiplier -- set by `Pattern`, not directly editable
    /// (keeps the menu from growing another whole row set for what's
    /// really just part of a preset's identity).
    speed_curve: AtomicU32,
    /// Fixed per-trigger-bar octave offset -- see `Selection::
    /// OuterOctave`.
    outer_octave: [AtomicI32; MAX_OUTER],
    /// See `Selection::OuterRandomOctave`.
    outer_random_octave: [AtomicBool; MAX_OUTER],
    scale: AtomicU32,
    /// This shape's own Custom Scale degree toggles (one per
    /// semitone) -- only read when `scale == custom_scale_index()`,
    /// see `resolved_scale_intervals`. Edited via the grid while
    /// `Selection::ScaleCustomEdit` is on for this shape.
    custom_scale: [AtomicBool; NUM_CUSTOM_DEGREES],
    root: AtomicU32,
    octave_range: AtomicU32,
    /// Index into `OCTAVE_TRANSPOSE_STEPS`.
    octave_transpose: AtomicUsize,
    min_note: AtomicI32,
    max_note: AtomicI32,
    link_range_notes: AtomicBool,
    direction: AtomicU32,
    tempo_sync: AtomicBool,
    speed_hz: AtomicF32,
    clock_mod: AtomicUsize,
    probability: AtomicF32,
    vel_min: AtomicF32,
    vel_max: AtomicF32,
    engine: AtomicU32,
    harmonics: AtomicF32,
    timbre: AtomicF32,
    decay: AtomicF32,
    /// 0 = off, else audio bus index + 1 (see `Selection::GateSource`).
    gate_src: AtomicU32,
    gate_level: AtomicF32,
    /// Each inner dot's own raw (unwrapped) phase accumulator. All
    /// start at 0.0 (the same 12-o'clock spot), or a random spread
    /// if `random_start` is on, and spin at their own multiple of the
    /// base dot speed -- see `DOT_SPEED_STEP`.
    dot_phases: [AtomicF32; MAX_DOTS],
    /// See `Selection::RandomStart`.
    random_start: AtomicBool,
    last_fired_dot: AtomicUsize,
    last_fired_outer: AtomicUsize,
    /// This shape's real Pam's-assignable modulation targets --
    /// Speed, Direction, and the 3 pattern-shaping offsets. Each is
    /// added continuously into its own parameter every block (same
    /// additive convention every other modbus target in this build
    /// uses), so patching an LFO/clock into one actually sweeps it
    /// live, not just on the next Retrigger.
    ext_speed: Arc<AtomicF32>,
    ext_direction: Arc<AtomicF32>,
    ext_outer_angle_offset: Arc<AtomicF32>,
    ext_dot_angle_offset: Arc<AtomicF32>,
    ext_ring_rotation_offset: Arc<AtomicF32>,
    /// Counts every note this shape fires (the audio thread adds one per trigger); the screen compares it with
    /// what it last saw to flare the dot that fired.
    fires: AtomicU32,
}

impl ShapeParams {
    fn new(shape_num: usize, modbus: &ModBus) -> Self {
        Self {
            running: AtomicBool::new(false),
            pattern: AtomicUsize::new(0),
            dots: AtomicUsize::new(DEFAULT_DOTS),
            outer: AtomicUsize::new(DEFAULT_OUTER),
            outer_active: std::array::from_fn(|o| AtomicBool::new(DEFAULT_OUTER_ACTIVE[o])),
            outer_angle_offset: AtomicF32::new(DEFAULT_OUTER_ANGLE_OFFSET),
            dot_angle_offset: AtomicF32::new(DEFAULT_DOT_ANGLE_OFFSET),
            ring_rotation_offset: AtomicF32::new(DEFAULT_RING_ROTATION_OFFSET),
            speed_curve: AtomicU32::new(DEFAULT_SPEED_CURVE),
            outer_octave: std::array::from_fn(|_| AtomicI32::new(0)),
            outer_random_octave: std::array::from_fn(|_| AtomicBool::new(false)),
            scale: AtomicU32::new(6), // Major pentatonic
            custom_scale: std::array::from_fn(|_| AtomicBool::new(false)),
            root: AtomicU32::new(0),
            octave_range: AtomicU32::new(DEFAULT_OCTAVE_RANGE),
            octave_transpose: AtomicUsize::new(DEFAULT_OCTAVE_TRANSPOSE_INDEX),
            min_note: AtomicI32::new(MIN_ABS_NOTE),
            max_note: AtomicI32::new(MAX_ABS_NOTE),
            link_range_notes: AtomicBool::new(false),
            direction: AtomicU32::new(0),
            tempo_sync: AtomicBool::new(false),
            speed_hz: AtomicF32::new(DEFAULT_SPEED_HZ),
            clock_mod: AtomicUsize::new(3),
            probability: AtomicF32::new(0.85),
            vel_min: AtomicF32::new(0.4),
            vel_max: AtomicF32::new(1.0),
            engine: AtomicU32::new(20), // Modal
            harmonics: AtomicF32::new(0.5),
            timbre: AtomicF32::new(0.6),
            decay: AtomicF32::new(0.72),
            gate_src: AtomicU32::new(0),
            gate_level: AtomicF32::new(0.8),
            dot_phases: std::array::from_fn(|_| AtomicF32::new(0.0)),
            random_start: AtomicBool::new(false),
            // usize::MAX, not 0 -- so nothing shows as "lit" before a
            // real trigger has ever fired.
            last_fired_dot: AtomicUsize::new(usize::MAX),
            last_fired_outer: AtomicUsize::new(usize::MAX),
            ext_speed: modbus.register(format!("Anemone {shape_num}: Speed")),
            ext_direction: modbus.register(format!("Anemone {shape_num}: Direction")),
            ext_outer_angle_offset: modbus.register(format!("Anemone {shape_num}: Outer Angle")),
            ext_dot_angle_offset: modbus.register(format!("Anemone {shape_num}: Dot Angle")),
            ext_ring_rotation_offset: modbus.register(format!("Anemone {shape_num}: Ring Rotation")),
            fires: AtomicU32::new(0),
        }
    }
}

struct Params {
    master_bpm: AtomicF32,
    /// Gate / Pitch CV routes: 0 = off, else ModBus target index + 1.
    gate_cv: AtomicUsize,
    pitch_cv: AtomicUsize,
    shapes: [ShapeParams; NUM_SHAPES],
    /// The temple bell (`bell.rs`): the screen counts rings and says which note (MIDI) the prime is; the audio thread
    /// strikes once per count it has not seen. `bell_kill` counts the stops (STOP ALL, STOP SOUND).
    bell_ring: AtomicU32,
    bell_note: AtomicU32,
    bell_kill: AtomicU32,
    /// This app's rendered mono output, republished every block for
    /// another app (Clouds) to tap -- see audio_bus.rs.
    bus_out: Arc<Mutex<Vec<f32>>>,
    /// This app's channel fader in the Mixer app, plus its own
    /// modulation input -- see mixer_bus.rs.
    mix_level: Arc<AtomicF32>,
    ext_mix_level: Arc<AtomicF32>,
}

impl Params {
    fn new(modbus: &ModBus, audio_bus: &AudioBus, mixer_bus: &MixerBus) -> Self {
        let (mix_level, ext_mix_level) = mixer_bus.register("Anemone", modbus);
        Self {
            master_bpm: AtomicF32::new(DEFAULT_BPM),
            gate_cv: AtomicUsize::new(0),
            pitch_cv: AtomicUsize::new(0),
            shapes: std::array::from_fn(|i| ShapeParams::new(i + 1, modbus)),
            bell_ring: AtomicU32::new(0),
            bell_note: AtomicU32::new(60),
            bell_kill: AtomicU32::new(0),
            bus_out: audio_bus.register("Anemone"),
            mix_level,
            ext_mix_level,
        }
    }
}

pub struct BloomApp {
    params: Arc<Params>,
    sensitivity: Arc<AtomicF32>,
    nav_speed: Arc<AtomicF32>,
    list: ParamList,
    expanded: [bool; NUM_GROUPS],
    last_shape: usize,
    rng: u32,
    /// `Some(shape)` while Custom Scale Edit mode is active for that
    /// shape -- see `Selection::ScaleCustomEdit` and `tick()`'s
    /// early-return branch. `None` (the default) is normal menu/grid
    /// behavior (Anemone otherwise doesn't use the grid at all).
    custom_scale_edit: Option<usize>,
    prev_grid: [bool; 16],
    /// The shared play view (play_kit.rs).
    kit: PlayKit,
    modbus: Arc<ModBus>,
    /// Where each shape's notes go (see `Selection::ShapePlays`); the
    /// sending ends go to the audio thread with the processor.
    note_routes: Vec<NoteRoute>,
    note_outs: Option<Vec<NoteOut>>,
    /// `V/Oct Out`, `Gate Out`, `Trig Out`: the notes of all eight shapes as cables.
    cv_plan: Option<crate::note_bus::NoteCvPlan>,
    /// For the names of the audio sources a shape can gate.
    audio_bus: Arc<AudioBus>,
    /// The paged rows, the picture's flares and the greeting bell (face.rs).
    pub face: FaceState,
    /// ROVE (touch) or SNAP (keys only); the simulator and the tests set it.
    pub layout: crate::snap_input::Layout, // snap
    pub snap: snap::SnapState, // snap
    /// The slide; `None` in the older tests (they drive the face), and unused on the SNAP (`slide_on`).
    slide: Option<crate::ui_kit::slide_kit::Slide>,
    /// A finger that went down on one of HOME's keys, until it lifts.
    key_down: bool,
}

/// One note route per shape: shape 1's is "Anemone Shape 1" on the note bus.
fn shape_routes(bus: Option<Arc<NoteBus>>) -> (Vec<NoteRoute>, Vec<NoteOut>) {
    (0..NUM_SHAPES).map(|s| NoteRoute::new(bus.clone(), &format!("Anemone Shape {}", s + 1), "bloom", true)).unzip()
}

/// Play-view control indexes (see `BloomApp::kit_sel`). Every one acts
/// on the focused shape -- the one the circle shows and F3 runs.
const C_SPEED: usize = 0;
const C_OUTER_ANGLE: usize = 1;
const C_PROBABILITY: usize = 2;
const C_DOT_ANGLE: usize = 3;
const C_TIMBRE: usize = 4;
const C_DECAY: usize = 6;
const C_RING_ROTATION: usize = 7;
const C_PATTERN: usize = 10;
/// Not a parameter: which of the 8 shapes the play view (and F3) acts
/// on. Kept as the menu's own selection, so R1 lands on that shape.
const C_SHAPE: usize = 15;
const KIT_CONTROLS: usize = 16;
/// The Custom Scale editor as a pad layer: being on it *is* Custom
/// Scale Edit mode (see `BloomApp::tick`/`toggle_grid_mode`).
const SCALE_LAYER: u8 = 0;
const SCALE_LAYER_LABEL: &str = "SCALE";

fn kit_config() -> KitConfig {
    KitConfig {
        app_id: "bloom",
        // Anemone's only pad behaviour is the Custom Scale editor, which used
        // to be reachable only from the menu and was off by default -- so
        // it goes last, not first: the app still opens with pads that
        // can't silently rewrite a scale, and F2 (or the menu's Edit
        // Custom Scale row, as before) reaches it.
        // Throws first: on Controls, knob 2 follows the grabbed pad
        // instead of the hero pair, which is the wrong default.
        layers: vec![Layer::Throws, Layer::Controls, Layer::Moments, Layer::Native(SCALE_LAYER, SCALE_LAYER_LABEL)],
        hero: vec![[C_SPEED, C_OUTER_ANGLE], [C_PROBABILITY, C_DOT_ANGLE], [C_TIMBRE, 5], [C_DECAY, C_RING_ROTATION]],
        // 50 curated patterns: stepping through them is the quickest way
        // to a new shape.
        browse: Some(C_PATTERN),
        // Stick: dot speed on X, rotating the trigger dots on Y (which
        // angles get crossed -- the rhythm). Hands: fanning the dots apart
        // (Dot Angle) and density (Probability).
        routes: Routes { stick_x: Some(C_SPEED), stick_y: Some(C_OUTER_ANGLE), hand_l: Some(C_DOT_ANGLE), hand_r: Some(C_PROBABILITY) },
        throws: vec![
            Throw { control: C_SPEED, to: 1.0, label: "FAST" },
            Throw { control: C_SPEED, to: 0.0, label: "CRAWL" },
            // Offsets span -1..1 turns, so +-1 is no rotation at all; 0.75
            // is +half a turn.
            Throw { control: C_OUTER_ANGLE, to: 0.75, label: "FLIP" },
            Throw { control: C_DOT_ANGLE, to: 0.6, label: "FAN" },
            Throw { control: C_RING_ROTATION, to: 0.75, label: "MIRROR" },
            Throw { control: C_PROBABILITY, to: 0.0, label: "HUSH" },
            Throw { control: C_TIMBRE, to: 1.0, label: "BRIGHT" },
            Throw { control: C_DECAY, to: 1.0, label: "LONG" },
        ],
        // A keyboard toggling scale degrees would be a surprise, not a
        // feature.
        midi_to_pads: false,
        own_expression: false,
    }
}

impl BloomApp {
    pub fn new(sensitivity: Arc<AtomicF32>, nav_speed: Arc<AtomicF32>, modbus: Arc<ModBus>, audio_bus: Arc<AudioBus>, mixer_bus: Arc<MixerBus>) -> Self {
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.subsec_nanos())
            .unwrap_or(24681);
        let (note_routes, note_outs) = shape_routes(None);
        Self {
            params: Arc::new(Params::new(&modbus, &audio_bus, &mixer_bus)),
            sensitivity,
            nav_speed,
            list: ParamList::new(),
            expanded: [true; NUM_GROUPS],
            last_shape: 0,
            rng: seed | 1,
            custom_scale_edit: None,
            prev_grid: [false; 16],
            kit: PlayKit::new(kit_config(), !cfg!(test)),
            modbus,
            note_routes,
            note_outs: Some(note_outs),
            cv_plan: None,
            audio_bus: Arc::clone(&audio_bus),
            face: FaceState::new(),
            layout: snap::ROVE, // snap
            snap: snap::SnapState::default(), // snap
            slide: if cfg!(test) { None } else { Some(crate::ui_kit::slide_kit::Slide::new(&slide::SPEC)) },
            key_down: false,
        }
    }

    /// Gives it `V/Oct Out`, `Gate Out` and `Trig Out` (declared by `create`).
    pub fn with_cv(mut self, plan: crate::note_bus::NoteCvPlan) -> Self {
        self.cv_plan = Some(plan);
        self
    }

    /// Lets Anemone play other apps (see note_bus.rs).
    pub fn with_notes(mut self, bus: Option<Arc<NoteBus>>) -> Self {
        let (routes, outs) = shape_routes(bus);
        self.note_routes = routes;
        self.note_outs = Some(outs);
        self
    }

    /// The audio sources a shape's gate can open: every output on the audio
    /// bus except Anemone's own (gating itself would feed back).
    fn gate_choices(&self) -> Vec<usize> {
        self.audio_bus.names().iter().enumerate().filter(|(_, n)| n.as_str() != "Anemone" && !n.is_empty()).map(|(i, _)| i + 1).collect()
    }

    fn gate_source_name(&self, s: usize) -> String {
        match self.params.shapes[s].gate_src.load(Ordering::Relaxed) as usize {
            0 => "Off".into(),
            i => { let n = self.audio_bus.source_name(i - 1); if n == "none" || n == "none found" { "?".into() } else { n } }
        }
    }

    /// Steps shape `s`'s gate through Off and each audio source.
    fn step_gate_source(&self, s: usize, step: i32) {
        let mut stops = vec![0usize];
        stops.extend(self.gate_choices());
        let cur = self.params.shapes[s].gate_src.load(Ordering::Relaxed) as usize;
        let at = stops.iter().position(|&x| x == cur).unwrap_or(0) as i32;
        let next = stops[(at + step.signum()).rem_euclid(stops.len() as i32) as usize];
        self.params.shapes[s].gate_src.store(next as u32, Ordering::Relaxed);
    }

    /// The shape the screen, F3 and the play view act on -- whatever the
    /// menu's selection points into.
    fn focus_shape(&self) -> usize {
        let rows = self.visible_rows();
        self.current_shape(&rows)
    }

    /// Moves the menu's selection onto shape `s`'s group row, so the
    /// circle, F3 and a later R1 into the menu all follow.
    fn set_focus_shape(&mut self, s: usize) {
        let rows = self.visible_rows();
        if let Some(idx) = rows.iter().position(|r| matches!(r, Row::Group(g) if *g == s + 1)) {
            self.list.selected = idx;
        }
        self.last_shape = s;
    }

    /// Ignores L1's peek on purpose: peeking at Controls doesn't leave
    /// the editor.
    fn on_scale_layer(&self) -> bool {
        self.kit.layer_label() == SCALE_LAYER_LABEL
    }

    fn next_rand01(&mut self) -> f32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        self.rng as f32 / u32::MAX as f32
    }

    /// Restarts every inner dot at its 12-o'clock start, or -- if
    /// `Selection::RandomStart` is on for this shape -- gives each
    /// dot its own fresh random starting phase instead, so the same
    /// shape doesn't unfold into the identical pattern every time.
    /// Called whenever a dot count changes, since ring/angle
    /// assignments shift and a dot mid-orbit would otherwise jump.
    fn reset_dot_phases(&mut self, s: usize) {
        let random_start = self.params.shapes[s].random_start.load(Ordering::Relaxed);
        // Drawn unconditionally so this method never needs a second
        // borrow of `self` while `sp` is alive below.
        let random_phases: [f32; MAX_DOTS] = std::array::from_fn(|_| self.next_rand01());
        let sp = &self.params.shapes[s];
        // `DotAngleOffset`/`RingRotationOffset` are no longer baked in
        // here -- they're real Pam's-modulation targets now, applied
        // continuously every block (see `dot_angle_bias` in
        // `process`/`bloom_visual`/`draw`) so an LFO patched into one
        // actually sweeps live instead of only updating on the next
        // reset. This only ever resets the raw orbit position.
        for (d, p) in sp.dot_phases.iter().enumerate() {
            p.set(if random_start { random_phases[d] } else { 0.0 });
        }
        sp.last_fired_dot.store(usize::MAX, Ordering::Relaxed);
        sp.last_fired_outer.store(usize::MAX, Ordering::Relaxed);
    }

    /// Writes a curated `PATTERN_PRESETS` bundle into this shape and
    /// restarts its dots -- see `Selection::Pattern`.
    fn apply_pattern(&mut self, s: usize, idx: usize) {
        let idx = idx % PATTERN_PRESETS.len();
        let preset = &PATTERN_PRESETS[idx];
        let sp = &self.params.shapes[s];
        sp.pattern.store(idx, Ordering::Relaxed);
        sp.dots.store(preset.dots.clamp(MIN_DOTS, MAX_DOTS), Ordering::Relaxed);
        sp.outer.store(preset.outer.clamp(MIN_OUTER, MAX_OUTER), Ordering::Relaxed);
        for (o, active) in preset.outer_active.iter().enumerate() {
            sp.outer_active[o].store(*active, Ordering::Relaxed);
        }
        sp.speed_curve.store(preset.speed_curve, Ordering::Relaxed);
        sp.dot_angle_offset.set(preset.dot_angle_offset);
        sp.ring_rotation_offset.set(preset.ring_rotation_offset);
        sp.outer_angle_offset.set(preset.outer_angle_offset);
        self.reset_dot_phases(s);
    }

    fn group_leaves(&self, g: usize) -> Vec<Selection> {
        if g == 0 {
            let mut v = vec![Selection::Plays];
            v.extend([Selection::GateApp, Selection::GateInput, Selection::PitchApp, Selection::PitchInput, Selection::MasterBpm, Selection::RandomizeAll]);
            return v;
        }
        let s = g - 1;
        // Running comes first -- the master on/off for this shape.
        // Pattern right after it -- a curated starting shape (dots,
        // outer count/layout, speed curve, offsets) to build from,
        // distinct from Randomize's fully chaotic reassignment below.
        let mut v = vec![Selection::Running(s), Selection::Pattern(s), Selection::ShapePlays(s)];
        // The engine: Anemone's own Plaits voice (with its parameters), or an
        // instrument, whose settings (patch, plugin, ...) then list right here.
        if self.note_routes[s].route() == crate::note_bus::INTERNAL {
            v.extend([Selection::Engine(s), Selection::Harmonics(s), Selection::Timbre(s), Selection::Decay(s)]);
        } else {
            v.extend((0..self.note_routes[s].settings().len()).map(|i| Selection::InstSetting(s, i)));
            // Notes sent elsewhere still need a length: Decay sets it.
            v.push(Selection::Decay(s));
        }
        // Any app's audio can be opened and closed by this shape's notes.
        v.push(Selection::GateSource(s));
        if self.params.shapes[s].gate_src.load(Ordering::Relaxed) > 0 {
            v.push(Selection::GateLevel(s));
        }
        v.extend([Selection::Dots(s), Selection::OuterDots(s)]);
        let num_outer = self.params.shapes[s].outer.load(Ordering::Relaxed).clamp(MIN_OUTER, MAX_OUTER);
        for o in 0..num_outer {
            v.push(Selection::OuterActive(s, o));
            v.push(Selection::OuterOctave(s, o));
            v.push(Selection::OuterRandomOctave(s, o));
        }
        v.push(Selection::OuterAngleOffset(s));
        v.push(Selection::DotAngleOffset(s));
        v.push(Selection::RingRotationOffset(s));
        v.push(Selection::Scale(s));
        if self.params.shapes[s].scale.load(Ordering::Relaxed) == custom_scale_index() {
            v.push(Selection::ScaleCustomEdit(s));
        }
        v.push(Selection::Root(s));
        v.push(Selection::OctaveRange(s));
        v.push(Selection::OctaveTranspose(s));
        v.push(Selection::MinNote(s));
        v.push(Selection::MaxNote(s));
        v.push(Selection::LinkRangeNotes(s));
        v.push(Selection::Direction(s));
        v.push(Selection::TempoSync(s));
        if self.params.shapes[s].tempo_sync.load(Ordering::Relaxed) {
            v.push(Selection::ClockMod(s));
        } else {
            v.push(Selection::Speed(s));
        }
        v.push(Selection::Probability(s));
        v.push(Selection::VelMin(s));
        v.push(Selection::VelMax(s));
        v.push(Selection::Randomize(s));
        v.push(Selection::Retrigger(s));
        v.push(Selection::RandomStart(s));
        v
    }

    fn visible_rows(&self) -> Vec<Row> {
        self.rows_with_groups(&self.expanded)
    }
    fn rows_with_groups(&self, expanded: &[bool]) -> Vec<Row> {
        let mut rows = Vec::new();
        for g in 0..NUM_GROUPS {
            rows.push(Row::Group(g));
            if expanded[g] {
                for sel in self.group_leaves(g) {
                    rows.push(Row::Leaf(sel));
                }
            }
        }
        rows.push(Row::Stop);
        rows
    }
    fn controller_entries(&self) -> Vec<(usize, Selection)> {
        let mut group = 0;
        self.rows_with_groups(&vec![true; self.expanded.len()])
            .into_iter()
            .filter_map(|r| match r {
                Row::Group(g) => {
                    group = g;
                    None
                }
                Row::Leaf(sel) => Some((group, sel)),
                Row::Stop => None,
            })
            .collect()
    }

    fn selection_shape(sel: Selection) -> Option<usize> {
        match sel {
            Selection::MasterBpm | Selection::RandomizeAll | Selection::Plays | Selection::GateApp | Selection::GateInput | Selection::PitchApp | Selection::PitchInput => None,
            Selection::Running(s)
            | Selection::Pattern(s)
            | Selection::Dots(s)
            | Selection::OuterDots(s)
            | Selection::OuterActive(s, _)
            | Selection::OuterOctave(s, _)
            | Selection::OuterRandomOctave(s, _)
            | Selection::OuterAngleOffset(s)
            | Selection::DotAngleOffset(s)
            | Selection::RingRotationOffset(s)
            | Selection::Scale(s)
            | Selection::ScaleCustomEdit(s)
            | Selection::Root(s)
            | Selection::OctaveRange(s)
            | Selection::OctaveTranspose(s)
            | Selection::MinNote(s)
            | Selection::MaxNote(s)
            | Selection::LinkRangeNotes(s)
            | Selection::Direction(s)
            | Selection::TempoSync(s)
            | Selection::Speed(s)
            | Selection::ClockMod(s)
            | Selection::Probability(s)
            | Selection::VelMin(s)
            | Selection::VelMax(s)
            | Selection::ShapePlays(s)
            | Selection::InstSetting(s, _)
            | Selection::Engine(s)
            | Selection::Harmonics(s)
            | Selection::Timbre(s)
            | Selection::Decay(s)
            | Selection::GateSource(s)
            | Selection::GateLevel(s)
            | Selection::Randomize(s)
            | Selection::Retrigger(s)
            | Selection::RandomStart(s) => Some(s),
        }
    }

    fn current_shape(&self, rows: &[Row]) -> usize {
        match rows.get(self.list.selected) {
            Some(Row::Group(g)) if *g >= 1 => *g - 1,
            Some(Row::Leaf(sel)) => Self::selection_shape(*sel).unwrap_or(self.last_shape),
            _ => self.last_shape,
        }
    }

    fn leaf_name(&self, sel: Selection) -> String {
        match sel {
            Selection::MasterBpm => "BPM".into(),
            Selection::Plays => "Plays".into(),
            Selection::ShapePlays(_) => "Engine".into(),
            Selection::InstSetting(sh, i) => format!("  {}", self.note_routes[sh].settings().get(i).map_or(String::new(), |s| s.label.clone())),
            Selection::GateApp => "Gate CV".into(),
            Selection::GateInput => "  Gate input".into(),
            Selection::PitchApp => "Pitch CV".into(),
            Selection::PitchInput => "  Pitch input".into(),
            Selection::RandomizeAll => "Randomize All".into(),
            Selection::Running(_) => "Running".into(),
            Selection::Pattern(_) => "Pattern".into(),
            Selection::Dots(_) => "Dots".into(),
            Selection::OuterDots(_) => "Outer Dots".into(),
            Selection::OuterActive(_, o) => format!("Outer {} Active", o + 1),
            Selection::OuterOctave(_, o) => format!("Outer {} Octave", o + 1),
            Selection::OuterRandomOctave(_, o) => format!("Outer {} Rand Oct", o + 1),
            Selection::OuterAngleOffset(_) => "Outer Angle Offset".into(),
            Selection::DotAngleOffset(_) => "Dot Angle Offset".into(),
            Selection::RingRotationOffset(_) => "Ring Rotation".into(),
            Selection::Scale(_) => "Main scale".into(),
            Selection::ScaleCustomEdit(_) => "Edit Custom Scale".into(),
            Selection::Root(_) => "Root note".into(),
            Selection::OctaveRange(_) => "Octave Range".into(),
            Selection::OctaveTranspose(_) => "Octave Transpose".into(),
            Selection::MinNote(_) => "Min Note".into(),
            Selection::MaxNote(_) => "Max Note".into(),
            Selection::LinkRangeNotes(_) => "Link Range Notes".into(),
            Selection::Direction(_) => "Direction".into(),
            Selection::TempoSync(_) => "Tempo Sync".into(),
            Selection::Speed(_) => "Speed".into(),
            Selection::ClockMod(_) => "Clock Mod".into(),
            Selection::Probability(_) => "Probability".into(),
            Selection::VelMin(_) => "Vel Min".into(),
            Selection::VelMax(_) => "Vel Max".into(),
            Selection::Engine(_) => "  Voice".into(),
            Selection::Harmonics(_) => "Harmonics".into(),
            Selection::Timbre(_) => "Timbre".into(),
            Selection::GateSource(_) => "Gate audio".into(),
            Selection::GateLevel(_) => "  Gate level".into(),
            Selection::Decay(s) => if self.note_routes[s].route() == crate::note_bus::INTERNAL { "  Decay".into() } else { "  Note length".into() },
            Selection::Randomize(_) => "Randomize".into(),
            Selection::Retrigger(_) => "Retrigger".into(),
            Selection::RandomStart(_) => "Random Start".into(),
        }
    }

    fn leaf_value(&self, sel: Selection) -> String {
        match sel {
            Selection::MasterBpm => format!("{:.0}", self.params.master_bpm.get()),
            Selection::Plays => {
                let first = self.note_routes[0].route();
                if self.note_routes.iter().all(|r| r.route() == first) { self.note_routes[0].label() } else { "mixed (per shape)".into() }
            }
            Selection::ShapePlays(s) => self.note_routes[s].label(),
            Selection::InstSetting(sh, i) => self.note_routes[sh].settings().get(i).map_or(String::new(), |s| s.value.clone()),
            Selection::GateApp => crate::modbus::Patch::app_label(&self.modbus, self.params.gate_cv.load(Ordering::Relaxed)),
            Selection::GateInput => crate::modbus::Patch::input_label(&self.modbus, self.params.gate_cv.load(Ordering::Relaxed)),
            Selection::PitchApp => crate::modbus::Patch::app_label(&self.modbus, self.params.pitch_cv.load(Ordering::Relaxed)),
            Selection::PitchInput => crate::modbus::Patch::input_label(&self.modbus, self.params.pitch_cv.load(Ordering::Relaxed)),
            Selection::RandomizeAll => "hold SELECT".into(),
            Selection::Running(s) => {
                if self.params.shapes[s].running.load(Ordering::Relaxed) { "running".into() } else { "stopped".into() }
            }
            Selection::Pattern(s) => PATTERN_NAMES[self.params.shapes[s].pattern.load(Ordering::Relaxed) % PATTERN_NAMES.len()].to_string(),
            Selection::Dots(s) => format!("{}", self.params.shapes[s].dots.load(Ordering::Relaxed)),
            Selection::OuterDots(s) => format!("{}", self.params.shapes[s].outer.load(Ordering::Relaxed)),
            Selection::OuterActive(s, o) => {
                if self.params.shapes[s].outer_active[o].load(Ordering::Relaxed) { "on".into() } else { "off".into() }
            }
            Selection::OuterOctave(s, o) => format!("{:+}", self.params.shapes[s].outer_octave[o].load(Ordering::Relaxed)),
            Selection::OuterRandomOctave(s, o) => {
                if self.params.shapes[s].outer_random_octave[o].load(Ordering::Relaxed) { "on".into() } else { "off".into() }
            }
            Selection::OuterAngleOffset(s) => format!("{:+.0}%", self.params.shapes[s].outer_angle_offset.get() * 100.0),
            Selection::DotAngleOffset(s) => format!("{:+.0}%", self.params.shapes[s].dot_angle_offset.get() * 100.0),
            Selection::RingRotationOffset(s) => format!("{:+.0}%", self.params.shapes[s].ring_rotation_offset.get() * 100.0),
            Selection::Scale(s) => {
                let scale = self.params.shapes[s].scale.load(Ordering::Relaxed);
                if scale == custom_scale_index() {
                    "Custom".into()
                } else {
                    SCALE_TYPES[scale as usize % SCALE_TYPES.len()].0.to_string()
                }
            }
            Selection::ScaleCustomEdit(s) => {
                if self.custom_scale_edit == Some(s) { "ON -- SELECT to exit".into() } else { "off".into() }
            }
            Selection::Root(s) => ROOT_NAMES[self.params.shapes[s].root.load(Ordering::Relaxed) as usize % 12].to_string(),
            Selection::OctaveRange(s) => format!("{} oct", self.params.shapes[s].octave_range.load(Ordering::Relaxed)),
            Selection::OctaveTranspose(s) => {
                let idx = self.params.shapes[s].octave_transpose.load(Ordering::Relaxed) % OCTAVE_TRANSPOSE_STEPS.len();
                format!("{:+}", OCTAVE_TRANSPOSE_STEPS[idx])
            }
            Selection::MinNote(s) => format!("{}", self.params.shapes[s].min_note.load(Ordering::Relaxed)),
            Selection::MaxNote(s) => format!("{}", self.params.shapes[s].max_note.load(Ordering::Relaxed)),
            Selection::LinkRangeNotes(s) => {
                if self.params.shapes[s].link_range_notes.load(Ordering::Relaxed) { "on".into() } else { "off".into() }
            }
            Selection::Direction(s) => {
                let idx = self.params.shapes[s].direction.load(Ordering::Relaxed) as usize % DIRECTION_NAMES.len();
                DIRECTION_NAMES[idx].to_string()
            }
            Selection::TempoSync(s) => {
                if self.params.shapes[s].tempo_sync.load(Ordering::Relaxed) { "on".into() } else { "off".into() }
            }
            Selection::Speed(s) => format!("{:.2} Hz", self.params.shapes[s].speed_hz.get()),
            Selection::ClockMod(s) => {
                CLOCK_MODS[self.params.shapes[s].clock_mod.load(Ordering::Relaxed) % CLOCK_MODS.len()].0.to_string()
            }
            Selection::Probability(s) => format!("{:.0}%", self.params.shapes[s].probability.get() * 100.0),
            Selection::VelMin(s) => format!("{:.2}", self.params.shapes[s].vel_min.get()),
            Selection::VelMax(s) => format!("{:.2}", self.params.shapes[s].vel_max.get()),
            Selection::Engine(s) => ENGINE_NAMES[self.params.shapes[s].engine.load(Ordering::Relaxed) as usize % 24].to_string(),
            Selection::Harmonics(s) => format!("{:.2}", self.params.shapes[s].harmonics.get()),
            Selection::Timbre(s) => format!("{:.2}", self.params.shapes[s].timbre.get()),
            Selection::Decay(s) => format!("{:.2}", self.params.shapes[s].decay.get()),
            Selection::GateSource(s) => self.gate_source_name(s),
            Selection::GateLevel(s) => format!("{:.0}%", self.params.shapes[s].gate_level.get() * 100.0),
            Selection::Randomize(_) => "hold SELECT".into(),
            Selection::Retrigger(_) => "hold SELECT".into(),
            Selection::RandomStart(s) => {
                if self.params.shapes[s].random_start.load(Ordering::Relaxed) { "on".into() } else { "off".into() }
            }
        }
    }

    fn group_summary(&self, g: usize) -> String {
        if g == 0 {
            return format!("{:.0} BPM", self.params.master_bpm.get());
        }
        let s = g - 1;
        let running = if self.params.shapes[s].running.load(Ordering::Relaxed) { "" } else { " (stopped)" };
        format!(
            "{} dots, {} outer{}",
            self.params.shapes[s].dots.load(Ordering::Relaxed),
            self.params.shapes[s].outer.load(Ordering::Relaxed),
            running
        )
    }

    fn edit(&mut self, sel: Selection, delta: i32) {
        if delta == 0 {
            return;
        }
        let sensitivity = self.sensitivity.get();
        let step = delta.signum();
        match sel {
            Selection::Plays => {
                // Every shape plays the same next thing.
                self.note_routes[0].step(step);
                let next = self.note_routes[0].route();
                for r in &self.note_routes[1..] {
                    r.set(next);
                }
            }
            Selection::ShapePlays(s) => self.note_routes[s].step(step),
            Selection::InstSetting(sh, i) => self.note_routes[sh].adjust(i, step),
            Selection::GateApp => self.params.gate_cv.store(crate::modbus::Patch::step_app(&self.modbus, self.params.gate_cv.load(Ordering::Relaxed), step), Ordering::Relaxed),
            Selection::GateInput => self.params.gate_cv.store(crate::modbus::Patch::step_input(&self.modbus, self.params.gate_cv.load(Ordering::Relaxed), step), Ordering::Relaxed),
            Selection::PitchApp => self.params.pitch_cv.store(crate::modbus::Patch::step_app(&self.modbus, self.params.pitch_cv.load(Ordering::Relaxed), step), Ordering::Relaxed),
            Selection::PitchInput => self.params.pitch_cv.store(crate::modbus::Patch::step_input(&self.modbus, self.params.pitch_cv.load(Ordering::Relaxed), step), Ordering::Relaxed),
            Selection::MasterBpm => {
                let next = (self.params.master_bpm.get() + accelerate(delta) * sensitivity * 2.0).clamp(MIN_BPM, MAX_BPM);
                self.params.master_bpm.set(next);
            }
            Selection::Running(s) => self.params.shapes[s].running.store(delta > 0, Ordering::Relaxed),
            Selection::Pattern(s) => {
                let cur = self.params.shapes[s].pattern.load(Ordering::Relaxed) as i32;
                let next = (cur + step).rem_euclid(PATTERN_NAMES.len() as i32) as usize;
                self.apply_pattern(s, next);
            }
            Selection::Dots(s) => {
                let cur = self.params.shapes[s].dots.load(Ordering::Relaxed) as i32;
                let next = (cur + step).clamp(MIN_DOTS as i32, MAX_DOTS as i32);
                self.params.shapes[s].dots.store(next as usize, Ordering::Relaxed);
                self.reset_dot_phases(s);
            }
            Selection::OuterDots(s) => {
                let cur = self.params.shapes[s].outer.load(Ordering::Relaxed) as i32;
                let next = (cur + step).clamp(MIN_OUTER as i32, MAX_OUTER as i32);
                self.params.shapes[s].outer.store(next as usize, Ordering::Relaxed);
                self.reset_dot_phases(s);
            }
            Selection::OuterActive(s, o) => self.params.shapes[s].outer_active[o].store(delta > 0, Ordering::Relaxed),
            Selection::OuterOctave(s, o) => {
                let cur = self.params.shapes[s].outer_octave[o].load(Ordering::Relaxed);
                let next = (cur + step).clamp(MIN_OUTER_OCTAVE, MAX_OUTER_OCTAVE);
                self.params.shapes[s].outer_octave[o].store(next, Ordering::Relaxed);
            }
            Selection::OuterRandomOctave(s, o) => self.params.shapes[s].outer_random_octave[o].store(delta > 0, Ordering::Relaxed),
            Selection::OuterAngleOffset(s) => bump(&self.params.shapes[s].outer_angle_offset, delta, sensitivity, -1.0, 1.0),
            Selection::DotAngleOffset(s) => {
                bump(&self.params.shapes[s].dot_angle_offset, delta, sensitivity, -1.0, 1.0);
                // Immediate feedback, same convention `Dots`/`OuterDots`
                // already use -- otherwise the change wouldn't show
                // until the next unrelated Retrigger/count change.
                self.reset_dot_phases(s);
            }
            Selection::RingRotationOffset(s) => {
                bump(&self.params.shapes[s].ring_rotation_offset, delta, sensitivity, -1.0, 1.0);
                self.reset_dot_phases(s);
            }
            Selection::Scale(s) => {
                // +1 for the Custom slot past the real presets -- see
                // `custom_scale_index`.
                let cur = self.params.shapes[s].scale.load(Ordering::Relaxed) as i32;
                let next = (cur + step).rem_euclid(SCALE_TYPES.len() as i32 + 1);
                self.params.shapes[s].scale.store(next as u32, Ordering::Relaxed);
            }
            Selection::ScaleCustomEdit(s) => self.custom_scale_edit = if delta > 0 { Some(s) } else { None },
            Selection::Root(s) => {
                let cur = self.params.shapes[s].root.load(Ordering::Relaxed) as i32;
                let next = (cur + step).rem_euclid(12);
                self.params.shapes[s].root.store(next as u32, Ordering::Relaxed);
            }
            Selection::OctaveRange(s) => {
                let cur = self.params.shapes[s].octave_range.load(Ordering::Relaxed) as i32;
                let next = (cur + step).clamp(MIN_OCTAVE_RANGE as i32, MAX_OCTAVE_RANGE as i32);
                self.params.shapes[s].octave_range.store(next as u32, Ordering::Relaxed);
            }
            Selection::OctaveTranspose(s) => {
                let cur = self.params.shapes[s].octave_transpose.load(Ordering::Relaxed) as i32;
                let next = (cur + step).rem_euclid(OCTAVE_TRANSPOSE_STEPS.len() as i32);
                self.params.shapes[s].octave_transpose.store(next as usize, Ordering::Relaxed);
            }
            Selection::MinNote(s) => {
                let sp = &self.params.shapes[s];
                let cur = sp.min_note.load(Ordering::Relaxed);
                let next = (cur + step).clamp(MIN_ABS_NOTE, sp.max_note.load(Ordering::Relaxed));
                sp.min_note.store(next, Ordering::Relaxed);
                if sp.link_range_notes.load(Ordering::Relaxed) {
                    let moved = next - cur;
                    let next_max = (sp.max_note.load(Ordering::Relaxed) + moved).clamp(next, MAX_ABS_NOTE);
                    sp.max_note.store(next_max, Ordering::Relaxed);
                }
            }
            Selection::MaxNote(s) => {
                let sp = &self.params.shapes[s];
                let cur = sp.max_note.load(Ordering::Relaxed);
                let next = (cur + step).clamp(sp.min_note.load(Ordering::Relaxed), MAX_ABS_NOTE);
                sp.max_note.store(next, Ordering::Relaxed);
                if sp.link_range_notes.load(Ordering::Relaxed) {
                    let moved = next - cur;
                    let next_min = (sp.min_note.load(Ordering::Relaxed) + moved).clamp(MIN_ABS_NOTE, next);
                    sp.min_note.store(next_min, Ordering::Relaxed);
                }
            }
            Selection::LinkRangeNotes(s) => self.params.shapes[s].link_range_notes.store(delta > 0, Ordering::Relaxed),
            Selection::Direction(s) => {
                let cur = self.params.shapes[s].direction.load(Ordering::Relaxed) as i32;
                let next = (cur + step).rem_euclid(DIRECTION_NAMES.len() as i32);
                self.params.shapes[s].direction.store(next as u32, Ordering::Relaxed);
            }
            Selection::TempoSync(s) => self.params.shapes[s].tempo_sync.store(delta > 0, Ordering::Relaxed),
            Selection::Speed(s) => bump(&self.params.shapes[s].speed_hz, delta, sensitivity, MIN_SPEED_HZ, MAX_SPEED_HZ),
            Selection::ClockMod(s) => {
                let cur = self.params.shapes[s].clock_mod.load(Ordering::Relaxed) as i32;
                let next = (cur + step).rem_euclid(CLOCK_MODS.len() as i32);
                self.params.shapes[s].clock_mod.store(next as usize, Ordering::Relaxed);
            }
            Selection::Probability(s) => bump(&self.params.shapes[s].probability, delta, sensitivity, 0.0, 1.0),
            Selection::VelMin(s) => bump(&self.params.shapes[s].vel_min, delta, sensitivity, 0.0, 1.0),
            Selection::VelMax(s) => bump(&self.params.shapes[s].vel_max, delta, sensitivity, 0.0, 1.0),
            Selection::Engine(s) => {
                let cur = self.params.shapes[s].engine.load(Ordering::Relaxed) as i32;
                let next = (cur + step).rem_euclid(24);
                self.params.shapes[s].engine.store(next as u32, Ordering::Relaxed);
            }
            Selection::Harmonics(s) => bump(&self.params.shapes[s].harmonics, delta, sensitivity, 0.0, 1.0),
            Selection::Timbre(s) => bump(&self.params.shapes[s].timbre, delta, sensitivity, 0.0, 1.0),
            Selection::Decay(s) => bump(&self.params.shapes[s].decay, delta, sensitivity, 0.0, 1.0),
            Selection::GateSource(s) => self.step_gate_source(s, step),
            Selection::GateLevel(s) => bump(&self.params.shapes[s].gate_level, delta, sensitivity, 0.0, 1.0),
            Selection::RandomStart(s) => self.params.shapes[s].random_start.store(delta > 0, Ordering::Relaxed),
            Selection::Randomize(_) | Selection::RandomizeAll | Selection::Retrigger(_) => {} // action only fires on press -- see reset()
        }
    }

    fn reset(&mut self, sel: Selection) {
        match sel {
            Selection::MasterBpm => self.params.master_bpm.set(DEFAULT_BPM),
            Selection::Plays => self.note_routes.iter().for_each(|r| r.reset()),
            Selection::ShapePlays(s) => self.note_routes[s].reset(),
            Selection::InstSetting(..) => {}
            Selection::GateApp | Selection::GateInput => self.params.gate_cv.store(0, Ordering::Relaxed),
            Selection::PitchApp | Selection::PitchInput => self.params.pitch_cv.store(0, Ordering::Relaxed),
            Selection::Pattern(s) => self.apply_pattern(s, 0),
            Selection::OuterAngleOffset(s) => self.params.shapes[s].outer_angle_offset.set(DEFAULT_OUTER_ANGLE_OFFSET),
            Selection::DotAngleOffset(s) => {
                self.params.shapes[s].dot_angle_offset.set(DEFAULT_DOT_ANGLE_OFFSET);
                self.reset_dot_phases(s);
            }
            Selection::RingRotationOffset(s) => {
                self.params.shapes[s].ring_rotation_offset.set(DEFAULT_RING_ROTATION_OFFSET);
                self.reset_dot_phases(s);
            }
            Selection::Dots(s) => {
                self.params.shapes[s].dots.store(DEFAULT_DOTS, Ordering::Relaxed);
                self.reset_dot_phases(s);
            }
            Selection::OuterDots(s) => {
                self.params.shapes[s].outer.store(DEFAULT_OUTER, Ordering::Relaxed);
                self.reset_dot_phases(s);
            }
            Selection::OctaveRange(s) => self.params.shapes[s].octave_range.store(DEFAULT_OCTAVE_RANGE, Ordering::Relaxed),
            Selection::OctaveTranspose(s) => self.params.shapes[s].octave_transpose.store(DEFAULT_OCTAVE_TRANSPOSE_INDEX, Ordering::Relaxed),
            Selection::MinNote(s) => self.params.shapes[s].min_note.store(MIN_ABS_NOTE, Ordering::Relaxed),
            Selection::MaxNote(s) => self.params.shapes[s].max_note.store(MAX_ABS_NOTE, Ordering::Relaxed),
            Selection::LinkRangeNotes(s) => self.params.shapes[s].link_range_notes.store(false, Ordering::Relaxed),
            Selection::OuterOctave(s, o) => self.params.shapes[s].outer_octave[o].store(0, Ordering::Relaxed),
            Selection::OuterRandomOctave(s, o) => self.params.shapes[s].outer_random_octave[o].store(false, Ordering::Relaxed),
            Selection::ScaleCustomEdit(_) => self.custom_scale_edit = None,
            Selection::Speed(s) => self.params.shapes[s].speed_hz.set(DEFAULT_SPEED_HZ),
            Selection::ClockMod(s) => self.params.shapes[s].clock_mod.store(3, Ordering::Relaxed),
            Selection::Probability(s) => self.params.shapes[s].probability.set(1.0),
            Selection::VelMin(s) => self.params.shapes[s].vel_min.set(0.6),
            Selection::VelMax(s) => self.params.shapes[s].vel_max.set(1.0),
            Selection::Harmonics(s) => self.params.shapes[s].harmonics.set(0.5),
            Selection::Timbre(s) => self.params.shapes[s].timbre.set(0.5),
            Selection::Decay(s) => self.params.shapes[s].decay.set(0.4),
            Selection::GateSource(s) => self.params.shapes[s].gate_src.store(0, Ordering::Relaxed),
            Selection::GateLevel(s) => self.params.shapes[s].gate_level.set(0.8),
            Selection::Randomize(s) => self.randomize(s),
            Selection::RandomizeAll => {
                for s in 0..NUM_SHAPES {
                    self.randomize(s);
                }
            }
            Selection::Retrigger(s) => self.reset_dot_phases(s),
            Selection::RandomStart(s) => self.params.shapes[s].random_start.store(false, Ordering::Relaxed),
            // No sensible single default: the master switch shouldn't
            // get flipped by a "reset" press, and these have no one
            // obvious default.
            Selection::Running(_)
            | Selection::OuterActive(_, _)
            | Selection::Scale(_)
            | Selection::Root(_)
            | Selection::Direction(_)
            | Selection::TempoSync(_)
            | Selection::Engine(_) => {}
        }
    }

    /// Reassigns most of one shape's parameters at once for quick
    /// exploration -- deliberately leaves Running alone, so
    /// randomizing doesn't also start something running.
    fn randomize(&mut self, s: usize) {
        let dots = MIN_DOTS + (self.next_rand01() * (MAX_DOTS - MIN_DOTS + 1) as f32) as usize;
        let outer = MIN_OUTER + (self.next_rand01() * (MAX_OUTER - MIN_OUTER + 1) as f32) as usize;
        let outer_active: [bool; MAX_OUTER] = std::array::from_fn(|_| self.next_rand01() < 0.8);
        let outer_octave: [i32; MAX_OUTER] =
            std::array::from_fn(|_| MIN_OUTER_OCTAVE + (self.next_rand01() * (MAX_OUTER_OCTAVE - MIN_OUTER_OCTAVE + 1) as f32) as i32);
        let outer_random_octave: [bool; MAX_OUTER] = std::array::from_fn(|_| self.next_rand01() < 0.2);
        // Bounded to the real presets only -- never randomly lands on
        // the Custom slot (which would likely be silent: an untouched
        // custom scale starts with every degree off).
        let scale = (self.next_rand01() * SCALE_TYPES.len() as f32) as u32;
        let root = (self.next_rand01() * 12.0) as u32;
        let octave_range = MIN_OCTAVE_RANGE + (self.next_rand01() * (MAX_OCTAVE_RANGE - MIN_OCTAVE_RANGE + 1) as f32) as u32;
        let direction = (self.next_rand01() * DIRECTION_NAMES.len() as f32) as u32;
        let speed_hz = MIN_SPEED_HZ + self.next_rand01() * (MAX_SPEED_HZ - MIN_SPEED_HZ);
        let clock_mod = (self.next_rand01() * CLOCK_MODS.len() as f32) as usize;
        let probability = 0.4 + self.next_rand01() * 0.6;
        let v0 = self.next_rand01();
        let v1 = self.next_rand01();
        let engine = (self.next_rand01() * 24.0) as u32;
        let harmonics = self.next_rand01();
        let timbre = self.next_rand01();
        let decay = self.next_rand01();
        let speed_curve = (self.next_rand01() * 3.0) as u32;
        // Moderate ranges (not the full -1..1 a manual knob allows) --
        // Randomize already stacks a fully random start phase on top
        // (see `random_start` below), so a wild offset on top of that
        // would mostly just add noise rather than a legible shape.
        let dot_angle_offset = (self.next_rand01() - 0.5) * 0.4;
        let ring_rotation_offset = (self.next_rand01() - 0.5) * 0.6;
        let outer_angle_offset = (self.next_rand01() - 0.5) * 0.5;

        let sp = &self.params.shapes[s];
        sp.dots.store(dots.clamp(MIN_DOTS, MAX_DOTS), Ordering::Relaxed);
        sp.outer.store(outer.clamp(MIN_OUTER, MAX_OUTER), Ordering::Relaxed);
        for (o, active) in outer_active.iter().enumerate() {
            sp.outer_active[o].store(*active, Ordering::Relaxed);
            sp.outer_octave[o].store(outer_octave[o], Ordering::Relaxed);
            sp.outer_random_octave[o].store(outer_random_octave[o], Ordering::Relaxed);
        }
        sp.scale.store(scale, Ordering::Relaxed);
        sp.root.store(root, Ordering::Relaxed);
        sp.octave_range.store(octave_range.clamp(MIN_OCTAVE_RANGE, MAX_OCTAVE_RANGE), Ordering::Relaxed);
        sp.direction.store(direction, Ordering::Relaxed);
        sp.speed_hz.set(speed_hz);
        sp.clock_mod.store(clock_mod, Ordering::Relaxed);
        sp.probability.set(probability);
        sp.vel_min.set(v0.min(v1));
        sp.vel_max.set(v0.max(v1).max(v0.min(v1) + 0.05));
        sp.engine.store(engine, Ordering::Relaxed);
        sp.harmonics.set(harmonics);
        sp.timbre.set(timbre);
        sp.decay.set(decay);
        sp.speed_curve.store(speed_curve, Ordering::Relaxed);
        sp.dot_angle_offset.set(dot_angle_offset);
        sp.ring_rotation_offset.set(ring_rotation_offset);
        sp.outer_angle_offset.set(outer_angle_offset);
        // Randomize should always hand back a fresh-looking pattern,
        // not the same 12-o'clock bunch every time -- see
        // `Selection::RandomStart`'s doc comment for the complaint
        // this fixes.
        self.params.shapes[s].random_start.store(true, Ordering::Relaxed);
        self.reset_dot_phases(s);
    }
}

#[allow(dead_code)] // not used by the main binary
impl BloomApp {
    /// Real, windowed `(name, value, is_group)` rows -- mirrors this
    /// app's own `draw()` row-building, exposed for an alternate
    /// renderer (a live Slint screen) instead of drawn.
    pub(crate) fn display_rows(&self) -> Vec<(String, String, bool)> {
        self.visible_rows()
            .iter()
            .map(|row| match row {
                Row::Group(g) => {
                    let arrow = if self.expanded[*g] { "v" } else { ">" };
                    let name = if *g == 0 { "Master Clock".to_string() } else { format!("Shape {g}") };
                    let summary = if *g == 0 { self.group_summary(*g) } else {
                        let sp = &self.params.shapes[*g - 1];
                        format!("{}n / {}g{}", sp.dots.load(Ordering::Relaxed),
                            sp.outer.load(Ordering::Relaxed),
                            if sp.running.load(Ordering::Relaxed) { "" } else { " · off" })
                    };
                    (format!("{arrow} {name}"), summary, true)
                }
                Row::Leaf(sel) => (self.leaf_name(*sel), self.leaf_value(*sel), false),
                Row::Stop => ("Stop Sound".to_string(), "Press".to_string(), false),
            })
            .collect()
    }

    pub(crate) fn selected_row(&self) -> usize {
        self.list.selected
    }

    /// `display_rows`, windowed to at most `visible` rows around the
    /// current selection -- see `ParamList::centered_scroll_window`. Returns
    /// `(window, selected_index_in_window, has_more_above,
    /// has_more_below)`.
    pub(crate) fn windowed_rows(&mut self, visible: usize) -> (Vec<(String, String, bool)>, usize, bool, bool) {
        let rows = self.display_rows();
        if rows.is_empty() || visible == 0 {
            return (rows, 0, false, false);
        }
        let (start, end) = self.list.centered_scroll_window(visible, rows.len());
        let window = rows[start..end].to_vec();
        (window, self.list.selected - start, start > 0, end < rows.len())
    }

    /// The real orbiting-dots clock face for whichever shape is
    /// currently browsed -- same data `draw()`'s own circle sketch
    /// reads, exposed as plain center-relative coordinates for an
    /// alternate renderer instead of drawn directly.
    pub(crate) fn bloom_visual(&self) -> crate::app::BloomVisual {
        let rows = self.visible_rows();
        let shape = self.current_shape(&rows);
        let sp = &self.params.shapes[shape];
        let direction = modulated_direction(sp);
        let num_dots = sp.dots.load(Ordering::Relaxed).clamp(MIN_DOTS, MAX_DOTS);
        let num_outer = sp.outer.load(Ordering::Relaxed).clamp(MIN_OUTER, MAX_OUTER);
        let last_fired_dot = sp.last_fired_dot.load(Ordering::Relaxed);
        let last_fired_outer = sp.last_fired_outer.load(Ordering::Relaxed);
        let running = sp.running.load(Ordering::Relaxed);
        let pattern_name = PATTERN_NAMES[sp.pattern.load(Ordering::Relaxed) % PATTERN_NAMES.len()].to_string();
        let outer_angle_offset = sp.outer_angle_offset.get() + sp.ext_outer_angle_offset.get();
        let dot_angle_offset = sp.dot_angle_offset.get() + sp.ext_dot_angle_offset.get();
        let ring_rotation_offset = sp.ring_rotation_offset.get() + sp.ext_ring_rotation_offset.get();

        let outer = (0..num_outer)
            .map(|o| {
                let active = sp.outer_active[o].load(Ordering::Relaxed);
                let lit = o == last_fired_outer;
                let angle = (outer_angle_turns(o, num_outer) + outer_angle_offset) * TAU - FRAC_PI_2;
                (angle.cos(), angle.sin(), active, lit)
            })
            .collect();

        let inner = (0..num_dots)
            .map(|d| {
                let frac = dot_radius_frac(d, num_dots);
                let bias = dot_angle_bias(d, dot_angle_offset, ring_rotation_offset);
                let base = display_phase(sp.dot_phases[d].get() + bias, direction);
                let angle = base * TAU - FRAC_PI_2;
                (frac * angle.cos(), frac * angle.sin(), d == last_fired_dot, frac)
            })
            .collect();

        crate::app::BloomVisual { shape_index: shape, running, pattern_name, outer, inner }
    }

    /// Custom Scale Edit mode's entire input handling, replacing the
    /// normal menu-navigation body while active (see
    /// `custom_scale_edit`) -- pads 0-11 (row-major, same physical
    /// layout every other grid-editing app uses) each toggle one
    /// semitone of this shape's `custom_scale` degrees on a fresh
    /// press; pads 12-15 are unused (only 12 semitones exist).
    /// Pressing knob1 exits back to the normal menu, same convention
    /// Sequencer's Grid Edit uses.
    fn tick_custom_scale_edit(&mut self, shape: usize, input: &Input) {
        if input.knob1_press {
            self.custom_scale_edit = None;
        }
        for i in 0..NUM_CUSTOM_DEGREES {
            if input.grid[i] && !self.prev_grid[i] {
                let sp = &self.params.shapes[shape];
                let cur = sp.custom_scale[i].load(Ordering::Relaxed);
                sp.custom_scale[i].store(!cur, Ordering::Relaxed);
            }
        }
        self.prev_grid = input.grid;
    }
}

impl BloomApp {
    /// The menu leaf behind each play-view control, for the focused
    /// shape. Control 0 follows the shape's own Tempo Sync the way its
    /// menu does: Speed when free-running, Clock Mod when synced.
    fn kit_sel(&self, i: usize) -> Option<Selection> {
        let s = self.focus_shape();
        Some(match i {
            C_SPEED => {
                if self.params.shapes[s].tempo_sync.load(Ordering::Relaxed) { Selection::ClockMod(s) } else { Selection::Speed(s) }
            }
            C_OUTER_ANGLE => Selection::OuterAngleOffset(s),
            C_PROBABILITY => Selection::Probability(s),
            C_DOT_ANGLE => Selection::DotAngleOffset(s),
            C_TIMBRE => Selection::Timbre(s),
            5 => Selection::Harmonics(s),
            C_DECAY => Selection::Decay(s),
            C_RING_ROTATION => Selection::RingRotationOffset(s),
            8 => Selection::Dots(s),
            9 => Selection::OuterDots(s),
            C_PATTERN => Selection::Pattern(s),
            11 => Selection::Engine(s),
            12 => Selection::Scale(s),
            13 => Selection::Root(s),
            // An action: grab it on the Controls layer, press knob 2.
            14 => Selection::Randomize(s),
            C_SHAPE => return None,
            _ => return None,
        })
    }

    /// Ranges match `edit()`'s clamps exactly.
    fn knob(&self, sel: Selection) -> Knob<'_> {
        let p = &self.params;
        match sel {
            Selection::Speed(s) => Knob::F(&p.shapes[s].speed_hz, MIN_SPEED_HZ, MAX_SPEED_HZ),
            Selection::OuterAngleOffset(s) => Knob::F(&p.shapes[s].outer_angle_offset, -1.0, 1.0),
            Selection::DotAngleOffset(s) => Knob::F(&p.shapes[s].dot_angle_offset, -1.0, 1.0),
            Selection::RingRotationOffset(s) => Knob::F(&p.shapes[s].ring_rotation_offset, -1.0, 1.0),
            Selection::Probability(s) => Knob::F(&p.shapes[s].probability, 0.0, 1.0),
            Selection::Harmonics(s) => Knob::F(&p.shapes[s].harmonics, 0.0, 1.0),
            Selection::Timbre(s) => Knob::F(&p.shapes[s].timbre, 0.0, 1.0),
            Selection::Decay(s) => Knob::F(&p.shapes[s].decay, 0.0, 1.0),
            Selection::Engine(s) => Knob::U(&p.shapes[s].engine, 24),
            // +1 for the Custom slot, same as `edit()`.
            Selection::Scale(s) => Knob::U(&p.shapes[s].scale, SCALE_TYPES.len() as u32 + 1),
            Selection::Root(s) => Knob::U(&p.shapes[s].root, 12),
            _ => Knob::None,
        }
    }

    /// Controls stored in `AtomicUsize`s, which `Knob` has no variant
    /// for -- (atomic, min, max) handled by hand instead.
    fn usize_knob(&self, sel: Selection) -> Option<(&AtomicUsize, usize, usize)> {
        let p = &self.params;
        match sel {
            Selection::ClockMod(s) => Some((&p.shapes[s].clock_mod, 0, CLOCK_MODS.len() - 1)),
            Selection::Dots(s) => Some((&p.shapes[s].dots, MIN_DOTS, MAX_DOTS)),
            Selection::OuterDots(s) => Some((&p.shapes[s].outer, MIN_OUTER, MAX_OUTER)),
            Selection::Pattern(s) => Some((&p.shapes[s].pattern, 0, PATTERN_PRESETS.len() - 1)),
            _ => None,
        }
    }

    /// The shape the SCALE layer's pads edit.
    fn scale_edit_shape(&self) -> usize {
        self.custom_scale_edit.unwrap_or_else(|| self.focus_shape())
    }
}

impl BloomApp {
    /// The slide is up (on the Rove screen; the SNAP has its own keys and picture).
    fn slide_on(&self) -> bool {
        self.slide.is_some() && !self.layout.is_snap()
    }

    /// What the slide's pictures read besides the controls: the focused shape's orbit, the flares, every shape's counts.
    fn slide_live(&self) -> crate::ui_kit::slide_kit::Live {
        let v = self.bloom_visual();
        let sp = &self.params.shapes[v.shape_index];
        let meta = vec![v.shape_index as f32, v.running as u8 as f32, v.outer.len() as f32, v.inner.len() as f32, self.face.bell_age];
        let outer: Vec<f32> = v.outer.iter().flat_map(|o| [o.0, o.1, o.2 as u8 as f32, o.3 as u8 as f32]).collect();
        let inner: Vec<f32> = v.inner.iter().flat_map(|d| [d.0, d.1, d.2 as u8 as f32, d.3]).collect();
        let run: Vec<f32> = self.params.shapes.iter().map(|s| s.running.load(Ordering::Relaxed) as u8 as f32).collect();
        let counts: Vec<f32> = self
            .params
            .shapes
            .iter()
            .map(|s| s.dots.load(Ordering::Relaxed) as f32)
            .chain(self.params.shapes.iter().map(|s| s.outer.load(Ordering::Relaxed) as f32))
            .collect();
        let mut scale = vec![0.0f32; 12];
        for i in resolved_scale_intervals(sp) {
            scale[i.rem_euclid(12) as usize] = 1.0;
        }
        scale.push(sp.root.load(Ordering::Relaxed) as f32);
        crate::ui_kit::slide_kit::Live {
            lanes: vec![meta, outer, inner, run, counts, self.face.flash_outer.to_vec(), self.face.flash_dot.to_vec(), scale],
            status: v.pattern_name,
            running: Some(v.running),
            ..Default::default()
        }
    }

    fn slide_with<R>(&mut self, f: impl FnOnce(&mut dyn PlayHost) -> R) -> R {
        f(self)
    }

    /// One frame with the slide up: the play kit as ever (pads, stick, hands, the Custom Scale editor), with the knobs,
    /// shoulders and D-pad left to the slide.
    fn tick_slide(&mut self, input: &Input) {
        use crate::ui_kit::slide_kit::Slide;
        self.face_advance();
        if face::is_action(input) {
            self.greet();
        }
        if self.custom_scale_edit.is_some() && !self.on_scale_layer() {
            self.kit.set_native(SCALE_LAYER);
        }
        self.kit.menu = false;
        let stripped = Slide::strip(input);
        let mut play = std::mem::take(&mut self.kit);
        let step = play.tick(self, &stripped);
        self.kit = play;
        if let Some(mut s) = self.slide.take() {
            s.tick(self, input);
            self.slide = Some(s);
        }
        if let Some(shape) = self.custom_scale_edit {
            self.tick_custom_scale_edit(shape, &step.input);
            if self.custom_scale_edit.is_none() && self.on_scale_layer() {
                self.kit.next_layer();
            }
        }
    }

    /// A finger landing on one of HOME's keys (a shape, the orbit, RUN, STOP ALL, BELL, RANDOM). True when one took it.
    fn home_key(&mut self, x: f32, y: f32) -> bool {
        let Some(s) = self.slide.as_ref() else { return false };
        if s.scroll.abs() > 0.5 {
            return false;
        }
        let Some(key) = slide::key_at(x, y) else { return false };
        let was_greeted = self.face.greeted;
        self.greet();
        match key {
            slide::Key::Tile(i) => self.set_focus_shape(i.min(NUM_SHAPES - 1)),
            slide::Key::Orbit | slide::Key::Run => self.toggle_running(),
            slide::Key::StopAll => self.hush(),
            slide::Key::Bell => {
                if was_greeted {
                    self.ring_bell();
                }
            }
            slide::Key::Random => {
                let s = self.focus_shape();
                self.reset(Selection::Randomize(s));
            }
        }
        true
    }

    /// Points the slide's theme file at another folder (tests).
    #[cfg(test)]
    pub fn set_slide_dir(&mut self, dir: std::path::PathBuf) {
        if let Some(s) = self.slide.as_mut() {
            s.set_dir(dir);
        }
    }
}

impl PlayHost for BloomApp {
    fn kit_control_count(&self) -> usize {
        KIT_CONTROLS
    }
    fn kit_label(&self, i: usize) -> String {
        match self.kit_sel(i) {
            Some(sel) => self.leaf_name(sel),
            None => "Shape".into(),
        }
    }
    fn kit_value(&self, i: usize) -> String {
        match self.kit_sel(i) {
            Some(sel) => self.leaf_value(sel),
            None => format!("{} of {NUM_SHAPES}", self.focus_shape() + 1),
        }
    }
    fn kit_norm(&self, i: usize) -> Option<f32> {
        let sel = self.kit_sel(i)?;
        if let Some((a, lo, hi)) = self.usize_knob(sel) {
            return Some((a.load(Ordering::Relaxed).clamp(lo, hi) - lo) as f32 / (hi - lo) as f32);
        }
        self.knob(sel).norm()
    }
    fn kit_stepped(&self, i: usize) -> bool {
        match self.kit_sel(i) {
            Some(sel) => self.usize_knob(sel).is_some() || self.knob(sel).stepped(),
            None => true,
        }
    }
    fn kit_edit(&mut self, i: usize, delta: i32) {
        match self.kit_sel(i) {
            // The menu's edit() restarts the orbit after every detent of
            // these two, a leftover from before they were applied live
            // (`dot_angle_bias`). On a performance knob that would restart
            // the pattern while you turn it, so the play view only moves
            // the value; the menu row keeps its old behaviour.
            Some(Selection::DotAngleOffset(s)) => bump(&self.params.shapes[s].dot_angle_offset, delta, self.sensitivity.get(), -1.0, 1.0),
            Some(Selection::RingRotationOffset(s)) => bump(&self.params.shapes[s].ring_rotation_offset, delta, self.sensitivity.get(), -1.0, 1.0),
            Some(sel) => self.edit(sel, delta),
            None if delta != 0 => {
                let next = (self.focus_shape() as i32 + delta.signum()).rem_euclid(NUM_SHAPES as i32) as usize;
                self.set_focus_shape(next);
            }
            None => {}
        }
    }
    fn kit_reset(&mut self, i: usize) {
        if let Some(sel) = self.kit_sel(i) {
            self.reset(sel);
        }
    }
    fn kit_set_norm(&mut self, i: usize, v: f32) {
        let Some(sel) = self.kit_sel(i) else { return };
        let Some((cur, lo, hi)) = self.usize_knob(sel).map(|(a, lo, hi)| (a.load(Ordering::Relaxed), lo, hi)) else {
            self.knob(sel).set(v);
            return;
        };
        let next = lo + (v.clamp(0.0, 1.0) * (hi - lo) as f32).round() as usize;
        if cur == next {
            return;
        }
        // The same side effects the menu's edit() has: a count change
        // restarts the dots (rings get reassigned), a pattern applies its
        // whole bundle.
        match sel {
            Selection::Pattern(s) => self.apply_pattern(s, next),
            Selection::Dots(s) => {
                self.params.shapes[s].dots.store(next, Ordering::Relaxed);
                self.reset_dot_phases(s);
            }
            Selection::OuterDots(s) => {
                self.params.shapes[s].outer.store(next, Ordering::Relaxed);
                self.reset_dot_phases(s);
            }
            Selection::ClockMod(s) => self.params.shapes[s].clock_mod.store(next, Ordering::Relaxed),
            _ => {}
        }
    }
    /// A pattern rewrites dots/outer/offsets, so it has to land first or
    /// it would wipe out the moment's own values for those.
    fn kit_recall(&mut self, v: &serde_json::Value) {
        let Some(items) = v.as_array() else { return };
        let order = std::iter::once(C_PATTERN).chain((0..KIT_CONTROLS).filter(|&i| i != C_PATTERN));
        for i in order {
            if let Some(x) = items.get(i).and_then(|x| x.as_f64()) {
                self.kit_set_norm(i, (x as f32).clamp(0.0, 1.0));
            }
        }
    }
    fn kit_pad_label(&self, _layer: u8, pad: usize) -> String {
        if pad >= NUM_CUSTOM_DEGREES {
            return String::new();
        }
        let root = self.params.shapes[self.scale_edit_shape()].root.load(Ordering::Relaxed) as usize;
        ROOT_NAMES[(root + pad) % 12].to_string()
    }
    fn kit_pad_color(&self, _layer: u8, pad: usize, held: bool) -> crate::led_output::PadColor {
        use crate::led_output::PadColor;
        if pad >= NUM_CUSTOM_DEGREES {
            return PadColor::Off;
        }
        let on = self.params.shapes[self.scale_edit_shape()].custom_scale[pad].load(Ordering::Relaxed);
        if held {
            PadColor::Red
        } else if on {
            PadColor::Green
        } else if pad == 0 {
            PadColor::Blue // the root, so the row reads as a keyboard
        } else {
            PadColor::Off
        }
    }
    fn kit_line(&self) -> String {
        if self.on_scale_layer() {
            let s = self.scale_edit_shape();
            let custom = self.params.shapes[s].scale.load(Ordering::Relaxed) == custom_scale_index();
            return format!("Shape {} scale{}", s + 1, if custom { "" } else { ": set Custom" });
        }
        let s = self.focus_shape();
        let sp = &self.params.shapes[s];
        let state = if sp.running.load(Ordering::Relaxed) { "running" } else { "stopped: F3" };
        format!("Shape {} {state}", s + 1)
    }
}

impl App for BloomApp {
    fn controller_settings(&self) -> Option<Vec<crate::app::Setting>> {
        Some(
            self.controller_entries()
                .into_iter()
                .map(|(g, sel)| {
                    let group: String = if g == 0 {
                        "Clock".into()
                    } else {
                        format!("Shape {g}")
                    };
                    crate::app::Setting {
                        label: format!("{group} / {}", self.leaf_name(sel)),
                        value: self.leaf_value(sel),
                    }
                })
                .collect(),
        )
    }
    fn controller_adjust(&mut self, index: usize, delta: i32) {
        if let Some((_, sel)) = self.controller_entries().get(index).copied() {
            self.edit(sel, delta);
        }
    }
    fn controller_select(&mut self, index: usize) {
        if let Some((group, sel)) = self.controller_entries().get(index).copied() {
            self.expanded[group] = true;

            self.list.selected = self
                .visible_rows()
                .iter()
                .position(|r| matches!(r,Row::Leaf(s) if *s==sel))
                .unwrap_or(self.list.selected);
        }
    }

    fn play_surface(&self) -> bool {
        true
    }
    fn instrument_settings(&self) -> Vec<crate::app::Setting> {
        crate::app::play_kit::settings_of(self)
    }
    fn setting_shapes(&self) -> Vec<crate::app::RowShape> {
        crate::app::play_kit::setting_shapes_of(self)
    }
    fn instance_params(&self) -> Vec<crate::app::Param> {
        crate::app::play_kit::params_of(self)
    }
    fn restore_params(&mut self, saved: &[crate::app::Param]) {
        crate::app::play_kit::restore_in(self, saved)
    }
    fn adjust_setting(&mut self, index: usize, delta: i32) {
        crate::app::play_kit::adjust_in(self, index, delta)
    }
    fn play_column(&self) -> Option<crate::app::PlayColumn> {
        (!self.kit.menu).then(|| self.kit.column(self))
    }
    fn grid_mode_label(&self) -> Option<&'static str> {
        Some(self.kit.layer_label())
    }
    /// Landing on the SCALE layer enters Custom Scale Edit for the
    /// focused shape; leaving it exits.
    fn toggle_grid_mode(&mut self) {
        self.kit.next_layer();
        self.custom_scale_edit = if self.on_scale_layer() { Some(self.focus_shape()) } else { None };
    }
    fn grid_led_overlay(&self) -> [crate::led_output::PadColor; 16] {
        self.kit.led_overlay(self)
    }

    fn slint_row_shapes(&self) -> Vec<crate::app::RowShape> {
        crate::app::play_kit::shapes_of_ranged(self, &self.slint_rows(), ROW_RANGES)
    }
    fn slint_rows(&self) -> Vec<(String, String, bool)> {
        self.display_rows()
    }
    fn slint_scale_info(&self) -> Option<crate::app::music_scales::ScaleInfo> {
        match self.visible_rows().get(self.list.selected) { Some(Row::Leaf(Selection::Scale(s) | Selection::Root(s) | Selection::ScaleCustomEdit(s))) => {let p=&self.params.shapes[*s];Some(crate::app::music_scales::ScaleInfo::from_intervals(if p.scale.load(Ordering::Relaxed)==custom_scale_index(){"Custom"}else{SCALE_TYPES[p.scale.load(Ordering::Relaxed) as usize % SCALE_TYPES.len()].0},p.root.load(Ordering::Relaxed) as i32,&resolved_scale_intervals(p)))}, _ => None }
    }
    fn slint_selected(&self) -> usize {
        self.selected_row()
    }
    fn slint_windowed_rows(&mut self, visible: usize) -> (Vec<(String, String, bool)>, usize, bool, bool) {
        self.windowed_rows(visible)
    }

    fn wants_fullscreen(&self) -> bool {
        self.slide_on()
    }
    fn wide(&self) -> Option<&'static crate::ui_kit::pan::WideSpec> {
        self.slide.as_ref().filter(|_| self.slide_on()).map(|s| s.spec.wide)
    }
    fn wide_modal(&self) -> bool {
        self.slide_on()
    }
    fn platter(&self) -> Option<crate::platter::Motor> {
        self.slide.as_ref().filter(|_| self.slide_on()).map(|s| s.motor)
    }
    fn paint_window(&mut self, _view_x: i32, _w: i32, _h: i32) -> Vec<u8> {
        if !self.slide_on() {
            return Vec::new();
        }
        let live = self.slide_live();
        match self.slide.take() {
            Some(s) => {
                let out = self.slide_with(|h| s.paint(&*h, live));
                self.slide = Some(s);
                out
            }
            None => Vec::new(),
        }
    }
    /// HOME's own keys answer first (the finger stays theirs until it lifts); everything else is the slide's.
    fn slint_pointer_wide(&mut self, x: f32, y: f32, _view_x: f32) -> bool {
        if !self.slide_on() {
            return false;
        }
        let lift = x < 0.0 || y < 0.0;
        if self.key_down {
            if lift {
                self.key_down = false;
            }
            return true;
        }
        if !lift && self.home_key(x, y) {
            self.key_down = true;
            return true;
        }
        match self.slide.take() {
            Some(mut s) => {
                let r = self.slide_with(|h| s.pointer(h, x, y));
                self.slide = Some(s);
                r
            }
            None => false,
        }
    }

    fn slint_extra(&mut self) -> crate::app::SlintExtra {
        if self.slide_on() {
            return match crate::ui_kit::pan::rest_picture(self, 0) {
                Some(e) => crate::app::SlintExtra::Screen(e),
                None => crate::app::SlintExtra::None,
            };
        }
        // The full menu (R1) is the list; the play view is the face: the orbit, the shapes and the paged rows (face.rs).
        if self.kit.menu && !self.layout.is_snap() {
            return crate::app::SlintExtra::None;
        }
        let px = self.paint();
        let (w, h) = if self.layout.is_snap() { (ui::SNAP_W, ui::SNAP_H) } else { (ui::W, ui::H) };
        crate::app::SlintExtra::Screen(crate::app::ScreenExtra { frame_rgba: px, width: w as u32, height: h as u32 })
    }

    fn slint_pointer_pick(&mut self, x: f32, y: f32) {
        self.face_pointer(x, y);
    }

    fn on_enter(&mut self) {
        // the bell rings once more on the first thing done after each opening
        self.face.greeted = false;
    }

    fn on_exit(&mut self) {
        self.snap.map.reset(); // snap
    }

    /// STOP SOUND: the bell ends with everything else (the shapes' transport is stopped by the runtime wrapper).
    fn silence(&mut self) {
        self.params.bell_kill.fetch_add(1, Ordering::Relaxed);
    }

    /// Reflects/controls whichever shape is currently focused (the
    /// one the right-hand panel is showing) -- there's no single
    /// "the" Running for this app since it's per-shape, so the
    /// OS-level Start/Stop button (F3) acts on whichever one you're
    /// actually looking at, same target `Selection::Running` in the
    /// menu already edits.
    fn running(&self) -> Option<bool> {
        let rows = self.visible_rows();
        let shape = self.current_shape(&rows);
        Some(self.params.shapes[shape].running.load(Ordering::Relaxed))
    }

    /// Any shape running: Anemone's shapes are eight independent generators, so it keeps playing after you leave
    /// while one of them runs, not only when the focused one does (`running`).
    fn self_running(&self) -> bool {
        self.params.shapes.iter().any(|s| s.running.load(Ordering::Relaxed))
    }

    /// The SHAPE button: on to the next of the eight shapes.
    fn rove_action(&mut self) {
        let next = (self.focus_shape() + 1) % NUM_SHAPES;
        self.set_focus_shape(next);
    }

    fn toggle_running(&mut self) {
        let rows = self.visible_rows();
        let shape = self.current_shape(&rows);
        let cur = self.params.shapes[shape].running.load(Ordering::Relaxed);
        self.params.shapes[shape].running.store(!cur, Ordering::Relaxed);
    }

    fn tick(&mut self, input: &Input) {
        if self.slide_on() {
            self.tick_slide(input);
            return;
        }
        self.face_advance();
        if self.layout.is_snap() {
            // snap: the SNAP has its own keys (snap.rs)
            crate::snap_input::SnapApp::snap_tick(self, &crate::snap_input::Keys::from_input(input)); // snap
            return; // snap
        } // snap
        if face::is_action(input) {
            self.greet();
        }
        // Custom Scale Edit mode needs the pads, which only a native layer
        // passes through -- so entering it from the menu (or any other
        // way) puts the pads on the SCALE layer.
        if self.custom_scale_edit.is_some() && !self.on_scale_layer() {
            self.kit.set_native(SCALE_LAYER);
        }
        // The play view takes the knobs and D-pad first; in the menu they
        // pass straight through.
        let mut play = std::mem::take(&mut self.kit);
        let step = play.tick(self, input);
        self.kit = play;
        let input = &step.input;

        if let Some(shape) = self.custom_scale_edit {
            self.tick_custom_scale_edit(shape, input);
            // Knob 1 (in the menu) exits the mode; the pads leave the
            // editor with it.
            if self.custom_scale_edit.is_none() && self.on_scale_layer() {
                self.kit.next_layer();
            }
            return;
        }

        let rows = self.visible_rows();
        self.list.navigate_input(input, rows.len(), self.nav_speed.get() as i32);
        let current = rows.get(self.list.selected).copied();

        if input.knob1_press {
            if let Some(Row::Group(g)) = current {
                self.expanded[g] = true; // menus scroll, they don't collapse
            }
        }
        if matches!(current, Some(Row::Stop)) && (input.knob2_press || input.knob2 != 0) {
            crate::app::request_stop();
        }
        if let Some(Row::Leaf(sel)) = current {
            self.edit(sel, input.knob2);
            if input.knob2_press {
                self.reset(sel);
            }
        }
        self.last_shape = self.current_shape(&rows);
        // The menu's Edit Custom Scale row just switched the mode on.
        if self.custom_scale_edit.is_some() && !self.on_scale_layer() {
            self.kit.set_native(SCALE_LAYER);
        }
    }

    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        let notes: [NoteOut; NUM_SHAPES] = {
            let mut outs = self.note_outs.take().unwrap_or_default().into_iter();
            std::array::from_fn(|_| outs.next().unwrap_or_else(NoteOut::detached))
        };
        let cv = self.cv_plan.as_ref().and_then(|plan| plan.follow(notes.iter().map(|n| n.tap_handle()).collect()));
        Some(Box::new(BloomProcessor {
            params: Arc::clone(&self.params),
            shapes: std::array::from_fn(|i| ShapeRuntime::new(i as u32)),
            mono_buf: Vec::new(),
            notes,
            cv,
            modbus: Arc::clone(&self.modbus),
            gate_left: 0.0,
            pitch: 0.0,
            audio: Some(Arc::clone(&self.audio_bus)),
            gate_mix: Vec::new(),
            gate_scratch: Vec::new(),
            cables: Default::default(),
            bell: bell::Bell::new(48_000.0),
            bell_seen: self.params.bell_ring.load(Ordering::Relaxed),
            kill_seen: self.params.bell_kill.load(Ordering::Relaxed),
        }))
    }

    fn draw(&mut self, fb: &mut FrameBuffer) {
        // This app's own botanical palette, painted over the shared
        // black clear -- see the palette constants' doc comment.
        Rectangle::new(Point::new(0, 0), Size::new(WIDTH as u32, HEIGHT as u32))
            .into_styled(PrimitiveStyle::with_fill(BLOOM_BG))
            .draw(fb)
            .ok();

        let title = MonoTextStyle::new(&SPLEEN_16X32, BLOOM_TITLE);
        Text::new("Anemone", Point::new(16, 30), title).draw(fb).ok();

        let accent = MonoTextStyle::new(&SPLEEN_6X12, BLOOM_ACCENT);
        let dim = MonoTextStyle::new(&SPLEEN_6X12, BLOOM_DIM);

        let rows = self.visible_rows();
        let display_rows: Vec<(String, String)> = rows
            .iter()
            .map(|row| match row {
                Row::Group(g) => {
                    let arrow = if self.expanded[*g] { "v" } else { ">" };
                    let name = if *g == 0 { "Master Clock".to_string() } else { format!("Shape {g}") };
                    (format!("{arrow} {name}"), self.group_summary(*g))
                }
                Row::Leaf(sel) => (format!("    {}", self.leaf_name(*sel)), self.leaf_value(*sel)),
                Row::Stop => ("    Stop Sound".to_string(), "Press".to_string()),
            })
            .collect();
        // `BLOOM_CHIP_BG` is a solid orange fill (not a translucent
        // tint), so the selected row's own text must be cream
        // (`BLOOM_BG`) to read against it, not `BLOOM_ACCENT` (which
        // -- now that the chip itself *is* that same orange -- would
        // be invisible orange-on-orange.
        if self.kit.menu {
            self.list.draw_themed(fb, 16, 44, 24, 10, &display_rows, BLOOM_BG, BLOOM_DIM, BLOOM_CHIP_BG);
        } else if let Some(col) = self.play_column() {
            // Ends at x=366, clear of the circle (its left edge is x=390).
            let pal = kit::draw::Palette { bg: BLOOM_BG, ink: BLOOM_TITLE, accent: BLOOM_ACCENT, dim: BLOOM_DIM, faint: BLOOM_RING };
            kit::draw::column(fb, &col, 16, 40, 350, 280, pal);
        }

        // --- Right: the fixed circle; static outer dots on its
        // boundary (the trigger references); inner dots each
        // orbiting on their own fixed concentric ring (pitch). ---
        let shape = self.current_shape(&rows);
        let sp = &self.params.shapes[shape];
        let cx = 500;
        let cy = 170;
        let radius = 110.0f32;
        let direction = modulated_direction(sp);
        let num_dots = sp.dots.load(Ordering::Relaxed).clamp(MIN_DOTS, MAX_DOTS);
        let num_outer = sp.outer.load(Ordering::Relaxed).clamp(MIN_OUTER, MAX_OUTER);
        let last_fired_dot = sp.last_fired_dot.load(Ordering::Relaxed);
        let last_fired_outer = sp.last_fired_outer.load(Ordering::Relaxed);
        let running = sp.running.load(Ordering::Relaxed);
        let outer_angle_offset = sp.outer_angle_offset.get() + sp.ext_outer_angle_offset.get();
        let dot_angle_offset = sp.dot_angle_offset.get() + sp.ext_dot_angle_offset.get();
        let ring_rotation_offset = sp.ring_rotation_offset.get() + sp.ext_ring_rotation_offset.get();

        aa::ring(fb, cx as f32, cy as f32, radius, 1.0, BLOOM_RING);

        // Outer dots -- static trigger references on the boundary.
        for o in 0..num_outer {
            let active = sp.outer_active[o].load(Ordering::Relaxed);
            let lit = o == last_fired_outer;
            let angle = (outer_angle_turns(o, num_outer) + outer_angle_offset) * TAU - FRAC_PI_2;
            let tip = Point::new(cx + (radius * angle.cos()) as i32, cy + (radius * angle.sin()) as i32);

            let color = if !active {
                BLOOM_OUTER_INACTIVE
            } else if lit {
                BLOOM_OUTER_LIT
            } else {
                BLOOM_OUTER_OFF
            };
            if active {
                // A permanent, subtle reference line from center to
                // this active outer dot -- always on (not just a
                // flash the instant it fires), thin and low-key so it
                // reads as a quiet guide line, not an event.
                aa::line(fb, cx as f32 + 0.5, cy as f32 + 0.5, tip.x as f32 + 0.5, tip.y as f32 + 0.5, 1.0, BLOOM_RING);
            }
            let dd: i32 = if lit { 8 } else { 5 };
            aa::disc(fb, tip.x as f32 + (dd % 2) as f32 * 0.5, tip.y as f32 + (dd % 2) as f32 * 0.5, dd as f32 / 2.0, color);
        }

        // Inner dots -- the notes, each on its own fixed ring. Since
        // ring radius grows with index and each dot has drifted to
        // its own angle, connecting them innermost-to-outermost in
        // index order traces a spiraling line through the current
        // moment -- purely visual, no bearing on triggering.
        let mut dot_points: [Point; MAX_DOTS] = [Point::new(cx, cy); MAX_DOTS];
        for d in 0..num_dots {
            let r = radius * dot_radius_frac(d, num_dots);
            let bias = dot_angle_bias(d, dot_angle_offset, ring_rotation_offset);
            let base = display_phase(sp.dot_phases[d].get() + bias, direction);
            let angle = base * TAU - FRAC_PI_2;
            dot_points[d] = Point::new(cx + (r * angle.cos()) as i32, cy + (r * angle.sin()) as i32);
        }

        let spiral: Vec<(f32, f32)> = dot_points[..num_dots].iter().map(|p| (p.x as f32 + 0.5, p.y as f32 + 0.5)).collect();
        aa::polyline(fb, &spiral, 1.0, BLOOM_SPIRAL);

        // Denser patterns (more inner dots -- up to 32 now, was 16)
        // shrink a step so a fully-populated shape reads as a woven
        // web instead of a smear of overlapping circles, same
        // adjustment the Slint panel makes.
        let dense = num_dots > 16;
        for d in 0..num_dots {
            let lit = d == last_fired_dot;
            let color = if lit { BLOOM_INNER_LIT } else { bloom_petal_color(dot_radius_frac(d, num_dots)) };
            let dd: i32 = match (lit, dense) {
                (true, false) => 5,
                (false, false) => 3,
                (true, true) => 4,
                (false, true) => 2,
            };
            let p = dot_points[d];
            aa::disc(fb, p.x as f32 + (dd % 2) as f32 * 0.5, p.y as f32 + (dd % 2) as f32 * 0.5, dd as f32 / 2.0, color);
        }

        let status = if running { "running" } else { "stopped" };
        Text::new(&format!("Shape {} -- {}", shape + 1, status), Point::new(420, 300), accent).draw(fb).ok();

        let hint = match rows.get(self.list.selected) {
            _ if !self.kit.menu => "◀▶ SPEED/ROTATE · ▲▼ PATTERN · R1 MENU".to_string(),
            Some(Row::Group(_)) => "up/down: browse   SELECT: expand/collapse".to_string(),
            Some(Row::Stop) => "SELECT or left/right: stop this app's sound".to_string(),
            Some(Row::Leaf(sel)) => format!("left/right: change {}   hold SELECT: reset", self.leaf_name(*sel)),
            None => String::new(),
        };
        Text::new(&hint, Point::new(16, 337), dim).draw(fb).ok();
    }
}

/// How many notes a single shape can sound at once. Simultaneous
/// triggers are common here -- most strikingly right when the dots
/// periodically re-converge and several can cross an outer dot in
/// the same block -- so one voice per shape (retriggering, cutting
/// off whatever was still decaying) would lose most of that. 8 gives
/// real polyphony without turning every shape into a 16-voice choir.
const NUM_VOICES: usize = 8;

/// One of a shape's polyphonic voices. Engine/Harmonics/Timbre/Decay
/// are shared per shape (one "instrument"); only note, velocity and
/// the one-shot trigger pulse are per-voice.
struct PolyVoice {
    voice: PlaitsVoice,
    voice_buf: Vec<f32>,
    note: f32,
    velocity: f32,
    trigger: bool,
    /// Set to the shape's trigger counter each time this voice is
    /// (re)allocated -- lets `trigger_note` steal whichever voice was
    /// used longest ago (simple round-robin voice stealing).
    last_used: u64,
}

impl PolyVoice {
    fn new() -> Self {
        Self { voice: PlaitsVoice::new(), voice_buf: Vec::new(), note: 60.0, velocity: 1.0, trigger: false, last_used: 0 }
    }
}

struct ShapeRuntime {
    voices: [PolyVoice; NUM_VOICES],
    voice_gen: u64,
    rng: u32,
    /// Seconds the shape's audio gate stays open after its last note.
    gate_hold: f32,
    gate_env: f32,
}

impl ShapeRuntime {
    fn new(seed: u32) -> Self {
        Self {
            voices: std::array::from_fn(|_| PolyVoice::new()),
            voice_gen: 0,
            gate_hold: 0.0,
            gate_env: 0.0,
            rng: 0x9E3779B9 ^ (seed.wrapping_mul(0x85EBCA6B) | 1),
        }
    }

    fn next_rand01(&mut self) -> f32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        self.rng as f32 / u32::MAX as f32
    }

    /// Allocates a new note to whichever voice was least recently
    /// triggered, so overlapping/simultaneous notes each get their
    /// own decay instead of all retriggering a single shared voice.
    fn trigger_note(&mut self, note: f32, velocity: f32) {
        self.voice_gen += 1;
        let idx = self.voices.iter().enumerate().min_by_key(|(_, v)| v.last_used).map(|(i, _)| i).unwrap_or(0);
        let v = &mut self.voices[idx];
        v.note = note;
        v.velocity = velocity;
        v.trigger = true;
        v.last_used = self.voice_gen;
    }
}

struct BloomProcessor {
    params: Arc<Params>,
    shapes: [ShapeRuntime; NUM_SHAPES],
    mono_buf: Vec<f32>,
    /// One sending end per shape.
    notes: [NoteOut; NUM_SHAPES],
    /// Follows `notes` for the CV outputs.
    cv: Option<crate::note_bus::NoteCv>,
    modbus: Arc<ModBus>,
    /// Seconds the Gate CV stays high.
    gate_left: f32,
    /// Pitch CV, 0..1.
    pitch: f32,
    /// Where the audio a shape gates comes from.
    audio: Option<Arc<AudioBus>>,
    /// The gated audio mixed so far this block, and a copy of a source's block.
    gate_mix: Vec<f32>,
    gate_scratch: Vec<f32>,
    /// The Gate and Pitch CV outputs, each a cable on the dial it is patched to (adds, never overwrites).
    cables: [crate::modbus::CableOut; 2],
    /// The temple bell and the counts of rings and stops it has answered.
    bell: bell::Bell,
    bell_seen: u32,
    kill_seen: u32,
}

impl AudioProcessor for BloomProcessor {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        let frames = buffer.len() / channels;
        self.mono_buf.clear();
        self.mono_buf.resize(frames, 0.0);
        self.gate_mix.clear();
        self.gate_mix.resize(frames, 0.0);
        let dt = frames as f32 / sample_rate;
        // The temple bell: a stop first, then a ring (both are counts the screen raised; nothing allocates here).
        self.bell.set_rate(sample_rate);
        let kills = self.params.bell_kill.load(Ordering::Relaxed);
        if kills != self.kill_seen {
            self.kill_seen = kills;
            self.bell.kill();
        }
        let rings = self.params.bell_ring.load(Ordering::Relaxed);
        if rings != self.bell_seen {
            self.bell_seen = rings;
            self.bell.strike(bell::midi_to_hz(self.params.bell_note.load(Ordering::Relaxed)), bell::GREETING_VELOCITY);
        }
        let master_bpm = self.params.master_bpm.get().max(1.0);

        // Counts how many voices actually contributed audible signal
        // this block, across every shape's pool -- used below as a
        // headroom divisor, same normalize-by-active-voices approach
        // plaits.rs's poly mode already uses (see its `headroom`
        // there), just measured from rendered peak rather than a held
        // gate, since these are one-shot decaying triggers rather than
        // held notes. Without this, a re-convergence moment (several
        // dots crossing active outer dots close together, possibly
        // across more than one running shape) sums unboundedly and
        // clips no matter how low Vel Min/Max or the Mixer's Anemone
        // fader are set -- neither actually reduces how many voices
        // stack, only how loud each one is.
        let mut active_voices: usize = 0;

        for s in 0..NUM_SHAPES {
            let sp = &self.params.shapes[s];
            let rt = &mut self.shapes[s];
            let running = sp.running.load(Ordering::Relaxed);

            if running {
                let base_speed = if sp.tempo_sync.load(Ordering::Relaxed) {
                    let ratio = CLOCK_MODS[sp.clock_mod.load(Ordering::Relaxed) % CLOCK_MODS.len()].1;
                    (master_bpm / 60.0) * ratio
                } else {
                    sp.speed_hz.get()
                };
                let speed = (base_speed + sp.ext_speed.get()).max(0.0);
                let direction = (sp.direction.load(Ordering::Relaxed) as i32 + sp.ext_direction.get().round() as i32)
                    .rem_euclid(DIRECTION_NAMES.len() as i32) as u32;
                let dir_sign = if direction == 1 { -1.0 } else { 1.0 };
                let probability = sp.probability.get();
                let num_dots = sp.dots.load(Ordering::Relaxed).clamp(MIN_DOTS, MAX_DOTS);
                let num_outer = sp.outer.load(Ordering::Relaxed).clamp(MIN_OUTER, MAX_OUTER);
                // Resolved once per shape per block, not per crossing
                // -- doesn't change mid-block, and a Custom Scale with
                // many degrees toggled would otherwise re-filter the
                // same 12 atomics on every single crossing event.
                let intervals = resolved_scale_intervals(sp);
                let octave_transpose_semitones =
                    OCTAVE_TRANSPOSE_STEPS[sp.octave_transpose.load(Ordering::Relaxed) % OCTAVE_TRANSPOSE_STEPS.len()];
                let min_note = sp.min_note.load(Ordering::Relaxed);
                let max_note = sp.max_note.load(Ordering::Relaxed).max(min_note);

                // Each inner dot has its own phase and its own speed
                // multiple of the base dot rate -- all seeded at 0.0
                // (see ShapeParams::new), so they start bunched
                // together at 12 o'clock and gradually spread apart,
                // periodically re-converging since the multipliers
                // are simple rational steps. A note fires whenever a
                // dot's orbit crosses an *active* outer dot's fixed
                // (static) angle.
                let speed_curve = sp.speed_curve.load(Ordering::Relaxed);
                let outer_angle_offset = sp.outer_angle_offset.get() + sp.ext_outer_angle_offset.get();
                let dot_angle_offset = sp.dot_angle_offset.get() + sp.ext_dot_angle_offset.get();
                let ring_rotation_offset = sp.ring_rotation_offset.get() + sp.ext_ring_rotation_offset.get();
                for d in 0..num_dots {
                    let mult = dot_speed_mult(d, speed_curve);
                    let rate = speed * DOT_SPEED_MULT * mult * dir_sign;
                    let prev_raw = sp.dot_phases[d].get();
                    let new_raw = prev_raw + rate * dt;
                    sp.dot_phases[d].set(new_raw);

                    // Equivalent to adding this dot's current bias to
                    // its own phase before checking the crossing --
                    // subtracting it from the target instead means
                    // `dot_phases` itself never needs the (live,
                    // possibly modulated) bias baked in, see
                    // `dot_angle_bias`'s doc comment.
                    let bias = dot_angle_bias(d, dot_angle_offset, ring_rotation_offset);
                    for o in 0..num_outer {
                        if !sp.outer_active[o].load(Ordering::Relaxed) {
                            continue;
                        }
                        let target = outer_angle_turns(o, num_outer) + outer_angle_offset - bias;
                        if crosses(prev_raw, new_raw, target) && rt.next_rand01() < probability {
                            let t = dot_radius_frac(d, num_dots);
                            let root = sp.root.load(Ordering::Relaxed);
                            let oct_range = sp.octave_range.load(Ordering::Relaxed).max(MIN_OCTAVE_RANGE);
                            let scale_len = intervals.len().max(1);
                            let total_positions = scale_len * oct_range as usize;
                            let degree_pos = ((t * total_positions as f32) as usize).min(total_positions.saturating_sub(1));

                            // This trigger bar's own octave offset --
                            // either its fixed `OuterOctave`, or (if
                            // `OuterRandomOctave` is on) a fresh random
                            // pick within the same range every time it
                            // fires. See `Selection::OuterOctave`/
                            // `OuterRandomOctave`.
                            let outer_octaves = if sp.outer_random_octave[o].load(Ordering::Relaxed) {
                                let span = (MAX_OUTER_OCTAVE - MIN_OUTER_OCTAVE + 1) as f32;
                                MIN_OUTER_OCTAVE + (rt.next_rand01() * span) as i32
                            } else {
                                sp.outer_octave[o].load(Ordering::Relaxed)
                            };

                            let raw_note = note_for_position(degree_pos, &intervals, root) + octave_transpose_semitones + outer_octaves * 12;
                            let note = raw_note.clamp(min_note, max_note) as f32;

                            let vmin = sp.vel_min.get().min(sp.vel_max.get());
                            let vmax = sp.vel_min.get().max(sp.vel_max.get());
                            let velocity = vmin + rt.next_rand01() * (vmax - vmin);
                            // Own voices, another app, or nothing but the CVs.
                            let gate_s = 0.05 + sp.decay.get() * 0.95;
                            if !self.notes[s].external() {
                                // Played on its own voices (or nowhere): the CV outputs still follow it.
                                self.notes[s].mirror_trigger(note.clamp(0.0, 127.0) as u8, (velocity * 127.0).clamp(1.0, 127.0) as u8, (gate_s * sample_rate) as u32);
                            }
                            if self.notes[s].internal() {
                                rt.trigger_note(note, velocity);
                            } else if self.notes[s].external() {
                                self.notes[s].trigger(note.clamp(0.0, 127.0) as u8, (velocity * 127.0).clamp(1.0, 127.0) as u8, (gate_s * sample_rate) as u32);
                            }
                            rt.gate_hold = rt.gate_hold.max(gate_s);
                            self.gate_left = self.gate_left.max(gate_s);
                            self.pitch = (note / 127.0).clamp(0.0, 1.0);
                            sp.last_fired_dot.store(d, Ordering::Relaxed);
                            sp.last_fired_outer.store(o, Ordering::Relaxed);
                            sp.fires.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                }
            }

            let engine = sp.engine.load(Ordering::Relaxed) as i32;
            let harmonics = sp.harmonics.get();
            let timbre = sp.timbre.get();
            let decay = sp.decay.get();

            // Render every voice in the shape's pool -- most are
            // silently decaying or idle most of the time, but this is
            // what lets several notes (e.g. a re-convergence moment)
            // actually overlap instead of one stealing the shape's
            // only voice out from under another.
            for v in rt.voices.iter_mut() {
                let params = PlaitsParams {
                    engine,
                    note: v.note,
                    harmonics,
                    timbre,
                    morph: 0.5,
                    decay,
                    lpg_colour: 0.5,
                    trigger: v.trigger,
                };
                v.voice_buf.clear();
                v.voice_buf.resize(frames, 0.0);
                v.voice.render(&mut v.voice_buf, sample_rate, &params);
                v.trigger = false; // one-shot pulse, consumed this block

                let peak = v.voice_buf.iter().fold(0.0f32, |a, s| a.max(s.abs()));
                if peak > 1e-4 {
                    active_voices += 1;
                }

                let gain = v.velocity;
                for (m, sample) in self.mono_buf.iter_mut().zip(v.voice_buf.iter()) {
                    *m += *sample * gain;
                }
            }

            // The shape's audio gate: another app's output, let through while
            // this shape's notes are sounding (a short attack, and a release
            // that follows Decay). It is not divided by the voice count, and
            // a source that is busy being written this instant counts as silent
            // rather than making the audio thread wait.
            let gate_src = sp.gate_src.load(Ordering::Relaxed) as usize;
            let level = sp.gate_level.get();
            let attack = 1.0 - (-1.0 / (0.004 * sample_rate)).exp();
            let release = 1.0 - (-1.0 / ((0.02 + decay * 0.6) * sample_rate)).exp();
            let have_audio = gate_src > 0 && self.audio.as_ref().is_some_and(|audio| match audio.peek(gate_src - 1).as_ref().map(|b| b.try_lock()) {
                Some(Ok(b)) => {
                    self.gate_scratch.clear();
                    self.gate_scratch.extend(b.iter().take(frames));
                    self.gate_scratch.resize(frames, 0.0);
                    true
                }
                _ => false,
            });
            for i in 0..frames {
                let open = rt.gate_hold > 0.0;
                rt.gate_hold = (rt.gate_hold - 1.0 / sample_rate).max(0.0);
                let target = if open { 1.0 } else { 0.0 };
                rt.gate_env += (target - rt.gate_env) * if target > rt.gate_env { attack } else { release };
                if have_audio {
                    self.gate_mix[i] += self.gate_scratch[i] * rt.gate_env * level;
                }
            }
        }

        let headroom = active_voices.max(1) as f32;
        for (m, g) in self.mono_buf.iter_mut().zip(self.gate_mix.iter()) {
            *m = *m / headroom + *g;
        }
        // the bell sits on top of the shapes, not divided by how many voices are sounding
        self.bell.render_add(&mut self.mono_buf);

        // Notes sent elsewhere end on time; the CVs follow the last note.
        for n in self.notes.iter_mut() {
            n.advance(frames as u32);
        }
        if let Some(cv) = self.cv.as_mut() {
            cv.process(frames, sample_rate);
        }
        let gate = if self.gate_left > 0.0 { 1.0 } else { 0.0 };
        self.gate_left = (self.gate_left - dt).max(0.0);
        for (k, (route, v)) in [(self.params.gate_cv.load(Ordering::Relaxed), gate), (self.params.pitch_cv.load(Ordering::Relaxed), self.pitch)].into_iter().enumerate() {
            self.cables[k].write(&self.modbus, route, v);
        }

        {
            let mut bus_out = self.params.bus_out.lock().unwrap();
            bus_out.clear();
            bus_out.extend_from_slice(&self.mono_buf);
        }

        // The Mixer app's channel fader for this app -- applied only
        // to what reaches the device, not to `bus_out` above (see
        // plaits.rs for the same pattern).
        let mix_level = (self.params.mix_level.get() + self.params.ext_mix_level.get()).clamp(0.0, 2.0);
        for (frame, sample) in buffer.chunks_mut(channels).zip(self.mono_buf.iter()) {
            for out in frame.iter_mut() {
                *out = *sample * mix_level;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Regression test for the "nothing appears to move" report: with
    /// a shape's Running on, each inner dot's raw phase must actually
    /// advance across process() calls, and crossing an active outer
    /// dot's angle must fire a trigger with real (in-range) indices
    /// rather than the stale default.
    #[test]
    fn running_shape_advances_phases_and_fires() {
        let modbus = ModBus::new();
        let audio_bus = AudioBus::new();
        let mixer_bus = MixerBus::new();
        let params = Arc::new(Params::new(&modbus, &audio_bus, &mixer_bus));
        params.shapes[0].running.store(true, Ordering::Relaxed);
        params.shapes[0].speed_hz.set(2.0); // fast, so the test doesn't need many blocks

        let mut proc = BloomProcessor { params: Arc::clone(&params), shapes: std::array::from_fn(|i| ShapeRuntime::new(i as u32)), mono_buf: Vec::new(), notes: std::array::from_fn(|_| NoteOut::detached()), cv: None, modbus: Arc::new(ModBus::new()), gate_left: 0.0, pitch: 0.0, audio: None, gate_mix: Vec::new(), gate_scratch: Vec::new(), cables: Default::default(), bell: bell::Bell::new(48_000.0), bell_seen: 0, kill_seen: 0 };

        let dot0_start = params.shapes[0].dot_phases[0].get();
        let gen_start = proc.shapes[0].voice_gen;

        let mut buffer = vec![0.0f32; 512 * 2];
        for _ in 0..200 {
            proc.process(&mut buffer, 2, 48000.0);
        }

        let dot0_end = params.shapes[0].dot_phases[0].get();

        assert!((dot0_end - dot0_start).abs() > 0.01, "dot phase did not advance: {dot0_start} -> {dot0_end}");
        assert!(proc.shapes[0].voice_gen > gen_start, "expected at least one trigger over 200 blocks at 2 Hz");

        let fired_dot = params.shapes[0].last_fired_dot.load(Ordering::Relaxed);
        let fired_outer = params.shapes[0].last_fired_outer.load(Ordering::Relaxed);
        assert!(fired_dot < MAX_DOTS, "last_fired_dot left at sentinel/out-of-range: {fired_dot}");
        assert!(fired_outer < MAX_OUTER, "last_fired_outer left at sentinel/out-of-range: {fired_outer}");
    }

    /// Before any trigger has occurred, nothing should read as "lit"
    /// -- this is the sentinel-default bug that made dot/outer 0 look
    /// permanently flashed from frame one.
    #[test]
    fn nothing_lit_before_first_trigger() {
        let modbus = ModBus::new();
        let audio_bus = AudioBus::new();
        let mixer_bus = MixerBus::new();
        let params = Params::new(&modbus, &audio_bus, &mixer_bus);
        let last_fired_dot = params.shapes[0].last_fired_dot.load(Ordering::Relaxed);
        let last_fired_outer = params.shapes[0].last_fired_outer.load(Ordering::Relaxed);
        assert!((0..MAX_DOTS).all(|d| d != last_fired_dot));
        assert!((0..MAX_OUTER).all(|o| o != last_fired_outer));
    }

    /// Changing either dot count must reset every inner dot back to
    /// its 12-o'clock start (and clear the "lit" markers), per the
    /// "when adding or subtracting dots, reset the other dots"
    /// requirement.
    #[test]
    fn changing_dot_count_resets_phases() {
        let modbus = Arc::new(ModBus::new());
        let audio_bus = Arc::new(AudioBus::new());
        let mixer_bus = Arc::new(MixerBus::new());
        let sensitivity = Arc::new(AtomicF32::new(0.1));
        let nav_speed = Arc::new(AtomicF32::new(6.0));
        let mut app = BloomApp::new(sensitivity, nav_speed, modbus, audio_bus, mixer_bus);

        app.params.shapes[0].dot_phases[3].set(0.42);
        app.params.shapes[0].last_fired_dot.store(3, Ordering::Relaxed);
        app.params.shapes[0].last_fired_outer.store(1, Ordering::Relaxed);

        app.edit(Selection::Dots(0), 1);

        assert_eq!(app.params.shapes[0].dot_phases[3].get(), 0.0);
        assert_eq!(app.params.shapes[0].last_fired_dot.load(Ordering::Relaxed), usize::MAX);
        assert_eq!(app.params.shapes[0].last_fired_outer.load(Ordering::Relaxed), usize::MAX);

        app.params.shapes[0].dot_phases[2].set(0.77);
        app.edit(Selection::OuterDots(0), 1);
        assert_eq!(app.params.shapes[0].dot_phases[2].get(), 0.0);
    }

    /// Two overlapping notes must sound as two distinct voices, not
    /// one stealing/retriggering a single shared voice -- the
    /// "only one note triggers at a time" report.
    #[test]
    fn overlapping_triggers_use_distinct_voices() {
        let mut rt = ShapeRuntime::new(0);
        rt.trigger_note(60.0, 1.0);
        let first_idx = rt.voices.iter().position(|v| v.trigger).expect("first trigger should mark a voice");

        rt.trigger_note(67.0, 0.8);
        let triggered: Vec<usize> = rt.voices.iter().enumerate().filter(|(_, v)| v.trigger).map(|(i, _)| i).collect();

        assert_eq!(triggered.len(), 2, "both notes should still show as triggered (nothing consumed them yet): {triggered:?}");
        assert!(triggered.contains(&first_idx), "the first voice must not have been overwritten by the second trigger");

        let notes: Vec<f32> = triggered.iter().map(|&i| rt.voices[i].note).collect();
        assert!(notes.contains(&60.0) && notes.contains(&67.0), "both distinct notes must be present: {notes:?}");
    }

    /// Regression test for "turned everything down but it's still
    /// distorting a lot more than expected": many notes converging at
    /// once (worst case -- every voice in every shape's pool, same
    /// note, same block) must not sum to an amplitude that grows with
    /// voice count. Neither Vel Min/Max nor the Mixer's Anemone fader
    /// can fix that on their own -- they scale every voice's gain
    /// uniformly, not the number of voices stacking -- so this
    /// active-voice headroom division (mirroring plaits.rs's poly
    /// mode) is what actually keeps a re-convergence moment bounded.
    #[test]
    fn many_simultaneous_voices_stay_headroom_normalized() {
        let modbus = ModBus::new();
        let audio_bus = AudioBus::new();
        let mixer_bus = MixerBus::new();
        let params = Arc::new(Params::new(&modbus, &audio_bus, &mixer_bus));
        for s in 0..NUM_SHAPES {
            params.shapes[s].vel_min.set(1.0);
            params.shapes[s].vel_max.set(1.0);
        }

        let mut proc = BloomProcessor { params: Arc::clone(&params), shapes: std::array::from_fn(|i| ShapeRuntime::new(i as u32)), mono_buf: Vec::new(), notes: std::array::from_fn(|_| NoteOut::detached()), cv: None, modbus: Arc::new(ModBus::new()), gate_left: 0.0, pitch: 0.0, audio: None, gate_mix: Vec::new(), gate_scratch: Vec::new(), cables: Default::default(), bell: bell::Bell::new(48_000.0), bell_seen: 0, kill_seen: 0 };

        for s in 0..NUM_SHAPES {
            for _ in 0..NUM_VOICES {
                proc.shapes[s].trigger_note(60.0, 1.0);
            }
        }

        let mut buffer = vec![0.0f32; 512 * 2];
        let mut peak = 0.0f32;
        for _ in 0..20 {
            proc.process(&mut buffer, 2, 48000.0);
            peak = peak.max(buffer.iter().cloned().fold(0.0f32, |a, x| a.max(x.abs())));
        }

        assert!(peak < 1.5, "peak grew with voice count instead of staying headroom-normalized: {peak}");
    }

    /// The freshly-constructed, untouched `Params` -- the exact state
    /// a brand new app instance starts in -- must have every shape
    /// default to stopped. With N apps all loaded (and someday
    /// possibly far more), an app that defaults to *running* is a
    /// real risk on its own, not just an inconvenience.
    #[test]
    fn every_shape_defaults_to_stopped() {
        let modbus = ModBus::new();
        let audio_bus = AudioBus::new();
        let mixer_bus = MixerBus::new();
        let params = Params::new(&modbus, &audio_bus, &mixer_bus);
        for s in 0..NUM_SHAPES {
            assert!(!params.shapes[s].running.load(Ordering::Relaxed), "shape {s} must start stopped, not running");
        }
    }

    fn new_app() -> BloomApp {
        let sensitivity = Arc::new(AtomicF32::new(0.1));
        let nav_speed = Arc::new(AtomicF32::new(1.0));
        let modbus = Arc::new(ModBus::new());
        let audio_bus = Arc::new(AudioBus::new());
        let mixer_bus = Arc::new(MixerBus::new());
        BloomApp::new(sensitivity, nav_speed, modbus, audio_bus, mixer_bus)
    }

    /// A Custom Scale with specific degrees toggled must resolve to
    /// exactly those degrees (in order), and an untouched (all-off)
    /// Custom Scale must fall back to a single root-only interval
    /// rather than an empty slice that would divide by zero.
    #[test]
    fn custom_scale_resolves_to_its_toggled_degrees() {
        let app = new_app();
        let sp = &app.params.shapes[0];
        sp.scale.store(custom_scale_index(), Ordering::Relaxed);

        assert_eq!(resolved_scale_intervals(sp), vec![0], "an all-off custom scale must fall back to a single root-only interval, not empty");

        sp.custom_scale[0].store(true, Ordering::Relaxed);
        sp.custom_scale[4].store(true, Ordering::Relaxed);
        sp.custom_scale[7].store(true, Ordering::Relaxed);
        assert_eq!(resolved_scale_intervals(sp), vec![0, 4, 7], "expected exactly the 3 toggled degrees, in order");
    }

    /// Pad presses while `ScaleCustomEdit` is active for a shape must
    /// toggle that shape's `custom_scale` degrees (pads 0-11 mapped
    /// straight to semitones), and knob1 must exit back to the normal
    /// menu -- the same "takes over the grid" contract Sequencer's
    /// Grid Edit already guarantees for its own mode.
    #[test]
    fn custom_scale_edit_mode_toggles_degrees_via_the_grid_and_exits_on_knob1() {
        let mut app = new_app();
        app.kit.menu = true; // knob 1 exiting is the menu's gesture
        app.custom_scale_edit = Some(2);

        let mut grid = [false; 16];
        grid[5] = true;
        app.tick(&Input { grid, ..Default::default() });
        assert!(app.params.shapes[2].custom_scale[5].load(Ordering::Relaxed), "pad 5 should have toggled degree 5 on");

        // Release and a fresh press toggles it back off.
        app.tick(&Input { grid: [false; 16], ..Default::default() });
        app.tick(&Input { grid, ..Default::default() });
        assert!(!app.params.shapes[2].custom_scale[5].load(Ordering::Relaxed), "a second fresh press should toggle it back off");

        assert!(app.custom_scale_edit.is_some(), "must still be in edit mode before knob1 is pressed");
        app.tick(&Input { knob1_press: true, ..Default::default() });
        assert_eq!(app.custom_scale_edit, None, "knob1 press must exit Custom Scale Edit mode");
        assert_ne!(app.grid_mode_label(), Some(SCALE_LAYER_LABEL), "and the pads leave the editor with it");
    }

    #[test]
    fn opens_playable_knob1_is_speed_d_pad_browses_patterns_and_r1_opens_the_menu() {
        let mut app = new_app();
        assert!(app.play_column().is_some(), "play view first");
        let speed = app.params.shapes[0].speed_hz.get();
        app.tick(&Input { knob1: 3, ..Default::default() });
        assert!(app.params.shapes[0].speed_hz.get() > speed, "knob 1 is shape 1's Speed on the play view");
        app.tick(&Input { navigation_steps: -1, ..Default::default() });
        assert_eq!(app.params.shapes[0].pattern.load(Ordering::Relaxed), 1, "D-pad up = next pattern");
        assert_eq!(app.params.shapes[0].dots.load(Ordering::Relaxed), PATTERN_PRESETS[1].dots, "and it really applies");
        app.tick(&Input { shoulder_press: [false, true], ..Default::default() });
        assert!(app.play_column().is_none(), "R1 opens the full menu");
    }

    /// The SHAPE action (`rove_action`) steps through all eight shapes and wraps; the picture's tile follows.
    #[test]
    fn the_shape_button_steps_through_the_eight_shapes() {
        let mut app = new_app();
        let first = app.focus_shape();
        for step in 1..=NUM_SHAPES {
            app.rove_action();
            assert_eq!(app.focus_shape(), (first + step) % NUM_SHAPES, "step {step}");
            assert_eq!(app.bloom_visual().shape_index, app.focus_shape(), "the picture shows the shape it is on");
        }
        assert_eq!(app.focus_shape(), first, "eight presses come back round");
    }

    /// The shape control on the Controls layer moves what F3 runs.
    #[test]
    fn the_controls_layer_shape_pad_picks_what_f3_runs() {
        let mut app = new_app();
        app.toggle_grid_mode();
        assert_eq!(app.grid_mode_label(), Some("CONTROLS"));
        app.tick(&Input { grid: std::array::from_fn(|i| i == kit::rank_pad(C_SHAPE)), ..Default::default() });
        app.tick(&Input { knob2: 1, ..Default::default() });
        assert_eq!(app.focus_shape(), 1);
        app.toggle_running();
        assert!(app.params.shapes[1].running.load(Ordering::Relaxed) && !app.params.shapes[0].running.load(Ordering::Relaxed));
    }

    /// The old Custom Scale Edit pad behaviour lives on as the SCALE
    /// layer: reaching it with F2 enters the mode, the pads toggle
    /// degrees, and F2 off it exits.
    #[test]
    fn the_scale_layer_is_custom_scale_edit() {
        let mut app = new_app();
        for _ in 0..3 {
            app.toggle_grid_mode();
        }
        assert_eq!(app.grid_mode_label(), Some(SCALE_LAYER_LABEL));
        assert_eq!(app.custom_scale_edit, Some(0));
        app.tick(&Input { grid: std::array::from_fn(|i| i == 4), ..Default::default() });
        assert!(app.params.shapes[0].custom_scale[4].load(Ordering::Relaxed), "pad 4 toggles degree 4");
        app.toggle_grid_mode();
        assert_eq!(app.custom_scale_edit, None, "leaving the layer leaves the mode");
        app.tick(&Input { grid: std::array::from_fn(|i| i == 4), ..Default::default() });
        assert!(app.params.shapes[0].custom_scale[4].load(Ordering::Relaxed), "and pads no longer edit the scale");
    }

    /// Octave Transpose must shift every triggered note by exactly
    /// that many semitones -- verified by comparing the note a fixed
    /// crossing produces at `+0` vs. the `+24` stop.
    #[test]
    fn octave_transpose_shifts_triggered_notes_by_exactly_that_many_semitones() {
        let trigger_once = |octave_transpose_index: usize| -> f32 {
            let modbus = ModBus::new();
            let audio_bus = AudioBus::new();
            let mixer_bus = MixerBus::new();
            let params = Arc::new(Params::new(&modbus, &audio_bus, &mixer_bus));
            params.shapes[0].running.store(true, Ordering::Relaxed);
            params.shapes[0].speed_hz.set(4.0);
            params.shapes[0].octave_transpose.store(octave_transpose_index, Ordering::Relaxed);
            let mut proc = BloomProcessor { params: Arc::clone(&params), shapes: std::array::from_fn(|i| ShapeRuntime::new(i as u32)), mono_buf: Vec::new(), notes: std::array::from_fn(|_| NoteOut::detached()), cv: None, modbus: Arc::new(ModBus::new()), gate_left: 0.0, pitch: 0.0, audio: None, gate_mix: Vec::new(), gate_scratch: Vec::new(), cables: Default::default(), bell: bell::Bell::new(48_000.0), bell_seen: 0, kill_seen: 0 };
            let mut buffer = vec![0.0f32; 512 * 2];
            for _ in 0..400 {
                proc.process(&mut buffer, 2, 48000.0);
                let fired = params.shapes[0].last_fired_dot.load(Ordering::Relaxed);
                if fired != usize::MAX {
                    let idx = proc.shapes[0].voices.iter().enumerate().max_by_key(|(_, v)| v.last_used).map(|(i, _)| i).unwrap();
                    return proc.shapes[0].voices[idx].note;
                }
            }
            panic!("expected at least one trigger over 400 blocks");
        };

        let base = trigger_once(DEFAULT_OCTAVE_TRANSPOSE_INDEX); // +0
        let up_two_octaves = trigger_once(4); // OCTAVE_TRANSPOSE_STEPS[4] == +24
        assert!(
            (up_two_octaves - base - 24.0).abs() < 0.01,
            "expected the +24 stop to land exactly 24 semitones above +0: base={base}, +24={up_two_octaves}"
        );
    }

    /// Min/Max Note must clamp every triggered note into range, even
    /// when the shape's own pitch mapping (Root/Octave Range/Octave
    /// Transpose) would otherwise put it outside -- verified with a
    /// deliberately narrow window.
    #[test]
    fn min_max_note_clamps_triggered_notes_into_range() {
        let modbus = ModBus::new();
        let audio_bus = AudioBus::new();
        let mixer_bus = MixerBus::new();
        let params = Arc::new(Params::new(&modbus, &audio_bus, &mixer_bus));
        params.shapes[0].running.store(true, Ordering::Relaxed);
        params.shapes[0].speed_hz.set(4.0);
        params.shapes[0].octave_range.store(MAX_OCTAVE_RANGE, Ordering::Relaxed); // wide native range
        params.shapes[0].min_note.store(60, Ordering::Relaxed);
        params.shapes[0].max_note.store(61, Ordering::Relaxed); // deliberately narrow
        let mut proc = BloomProcessor { params: Arc::clone(&params), shapes: std::array::from_fn(|i| ShapeRuntime::new(i as u32)), mono_buf: Vec::new(), notes: std::array::from_fn(|_| NoteOut::detached()), cv: None, modbus: Arc::new(ModBus::new()), gate_left: 0.0, pitch: 0.0, audio: None, gate_mix: Vec::new(), gate_scratch: Vec::new(), cables: Default::default(), bell: bell::Bell::new(48_000.0), bell_seen: 0, kill_seen: 0 };

        let mut buffer = vec![0.0f32; 512 * 2];
        let mut saw_a_trigger = false;
        for _ in 0..400 {
            proc.process(&mut buffer, 2, 48000.0);
            if params.shapes[0].last_fired_dot.load(Ordering::Relaxed) != usize::MAX {
                saw_a_trigger = true;
                for v in proc.shapes[0].voices.iter() {
                    if v.note != 60.0 {
                        // A voice that's never been triggered still
                        // holds its `PolyVoice::new()` default (60.0)
                        // -- only check ones this shape could plausibly
                        // have just written.
                        assert!((60.0..=61.0).contains(&v.note), "triggered note {} escaped the 60..=61 Min/Max Note window", v.note);
                    }
                }
            }
        }
        assert!(saw_a_trigger, "expected at least one trigger over 400 blocks");
    }

    /// A trigger bar's fixed `OuterOctave` must shift only notes
    /// crossing *that* bar, by exactly that many octaves -- proven by
    /// giving two outer dots different fixed octaves and confirming
    /// both real values appear over enough blocks to cross each.
    #[test]
    fn outer_octave_offsets_apply_per_trigger_bar() {
        let modbus = ModBus::new();
        let audio_bus = AudioBus::new();
        let mixer_bus = MixerBus::new();
        let params = Arc::new(Params::new(&modbus, &audio_bus, &mixer_bus));
        params.shapes[0].running.store(true, Ordering::Relaxed);
        params.shapes[0].speed_hz.set(3.0);
        params.shapes[0].outer.store(2, Ordering::Relaxed);
        params.shapes[0].outer_octave[0].store(0, Ordering::Relaxed);
        params.shapes[0].outer_octave[1].store(2, Ordering::Relaxed); // +2 octaves = +24 semitones
        let mut proc = BloomProcessor { params: Arc::clone(&params), shapes: std::array::from_fn(|i| ShapeRuntime::new(i as u32)), mono_buf: Vec::new(), notes: std::array::from_fn(|_| NoteOut::detached()), cv: None, modbus: Arc::new(ModBus::new()), gate_left: 0.0, pitch: 0.0, audio: None, gate_mix: Vec::new(), gate_scratch: Vec::new(), cables: Default::default(), bell: bell::Bell::new(48_000.0), bell_seen: 0, kill_seen: 0 };

        let mut notes_by_outer: [Vec<f32>; 2] = [Vec::new(), Vec::new()];
        let mut buffer = vec![0.0f32; 512 * 2];
        for _ in 0..1500 {
            proc.process(&mut buffer, 2, 48000.0);
            let outer = params.shapes[0].last_fired_outer.load(Ordering::Relaxed);
            if outer < 2 {
                let idx = proc.shapes[0].voices.iter().enumerate().max_by_key(|(_, v)| v.last_used).map(|(i, _)| i).unwrap();
                notes_by_outer[outer].push(proc.shapes[0].voices[idx].note);
            }
        }
        assert!(!notes_by_outer[0].is_empty() && !notes_by_outer[1].is_empty(), "expected both outer dots to fire at least once over 1500 blocks");
        let avg = |v: &[f32]| v.iter().sum::<f32>() / v.len() as f32;
        assert!(
            (avg(&notes_by_outer[1]) - avg(&notes_by_outer[0]) - 24.0).abs() < 6.0,
            "outer dot 1 (+2 oct) should average ~24 semitones above outer dot 0 (+0 oct): {} vs {}",
            avg(&notes_by_outer[1]),
            avg(&notes_by_outer[0])
        );
    }

    /// Retrigger must reset a shape's dot phases on demand, the same
    /// way changing a dot count already does automatically -- proven
    /// by advancing a running shape's phase, then confirming
    /// `Selection::Retrigger` zeroes it back out.
    #[test]
    fn retrigger_resets_dot_phases_on_demand() {
        let mut app = new_app();
        app.params.shapes[0].dot_phases[0].set(1.75);
        app.params.shapes[0].last_fired_dot.store(3, Ordering::Relaxed);
        app.reset(Selection::Retrigger(0));
        assert_eq!(app.params.shapes[0].dot_phases[0].get(), 0.0, "Retrigger must reset the phase back to 0.0");
        assert_eq!(app.params.shapes[0].last_fired_dot.load(Ordering::Relaxed), usize::MAX, "Retrigger must also clear the lit marker");
    }

    /// Random Start off (the default) must keep the exact old
    /// behavior -- every dot snaps back to 0.0 (12 o'clock), the same
    /// spot every time -- so a shape with it off still unfolds
    /// identically after every Retrigger, exactly as before this
    /// Preset index 0 ("Spiral") must be a true no-op against every
    /// `ShapeParams::new` default -- selecting it should never change
    /// a freshly-constructed shape's behavior, since it documents
    /// "back to the original look."
    #[test]
    fn spiral_preset_matches_every_fresh_shape_default() {
        let mut app = new_app();
        app.apply_pattern(0, 0);
        let sp = &app.params.shapes[0];
        assert_eq!(sp.dots.load(Ordering::Relaxed), DEFAULT_DOTS);
        assert_eq!(sp.outer.load(Ordering::Relaxed), DEFAULT_OUTER);
        assert_eq!(sp.speed_curve.load(Ordering::Relaxed), DEFAULT_SPEED_CURVE);
        assert_eq!(sp.dot_angle_offset.get(), DEFAULT_DOT_ANGLE_OFFSET);
        assert_eq!(sp.ring_rotation_offset.get(), DEFAULT_RING_ROTATION_OFFSET);
        assert_eq!(sp.outer_angle_offset.get(), DEFAULT_OUTER_ANGLE_OFFSET);
    }

    /// Applying a non-Spiral preset must actually change the shape's
    /// geometry (dots/outer/offsets) in one step, not just record
    /// which preset is selected.
    #[test]
    fn applying_a_pattern_changes_shape_geometry() {
        let mut app = new_app();
        app.apply_pattern(0, 3); // "Mandala"
        let sp = &app.params.shapes[0];
        assert_eq!(sp.dots.load(Ordering::Relaxed), PATTERN_PRESETS[3].dots);
        assert_eq!(sp.outer.load(Ordering::Relaxed), PATTERN_PRESETS[3].outer);
        assert_eq!(sp.ring_rotation_offset.get(), PATTERN_PRESETS[3].ring_rotation_offset);
        assert_eq!(sp.pattern.load(Ordering::Relaxed), 3);
    }

    /// Dot Angle Offset is the direct fix for "just spirals" -- with
    /// it set, dots must land at genuinely different angles from each
    /// other, not all bunched at the same spot the way the plain
    /// default does. It's also a real Pam's-modulation target now
    /// (applied continuously, not baked into `dot_phases` at reset --
    /// see `dot_angle_bias`'s doc comment), so this checks the bias
    /// helper directly rather than the raw phase accumulator.
    #[test]
    fn dot_angle_offset_spreads_dots_to_distinct_starting_angles() {
        let b0 = dot_angle_bias(0, 0.1, 0.0);
        let b1 = dot_angle_bias(1, 0.1, 0.0);
        let b2 = dot_angle_bias(2, 0.1, 0.0);
        assert_ne!(b0, b1);
        assert_ne!(b1, b2);
        assert!((b1 - b0 - 0.1).abs() < 1e-6, "each dot should be staggered by exactly one offset step from the last");
    }

    /// Ring Rotation Offset must only touch odd-indexed dots (the
    /// "alternating flip" this control is documented to do), leaving
    /// even-indexed dots unaffected.
    #[test]
    fn ring_rotation_offset_only_flips_odd_dots() {
        assert_eq!(dot_angle_bias(0, 0.0, 0.5), 0.0, "even dot 0 must be untouched");
        assert_eq!(dot_angle_bias(1, 0.0, 0.5), 0.5, "odd dot 1 must get the full flip");
        assert_eq!(dot_angle_bias(2, 0.0, 0.5), 0.0, "even dot 2 must be untouched");
    }

    /// Dot Angle Offset is a real Pam's target -- an externally
    /// patched value (`ext_dot_angle_offset`, standing in for an LFO)
    /// must visibly move the rendered dot position immediately,
    /// without needing a Retrigger/reset first. `bloom_visual` is what
    /// both live renderers actually read every frame, so this is the
    /// real end-to-end check that modulation isn't silently a no-op
    /// between resets.
    #[test]
    fn dot_angle_offset_modulation_moves_the_live_visual_without_a_reset() {
        let mut app = new_app();
        app.params.shapes[0].dots.store(4, Ordering::Relaxed);
        app.reset_dot_phases(0);
        let before = app.bloom_visual().inner[2];
        app.params.shapes[0].ext_dot_angle_offset.set(0.2);
        let after = app.bloom_visual().inner[2];
        assert_ne!((before.0, before.1), (after.0, after.1), "modulating Dot Angle Offset should move dot 2's rendered position without any reset");
    }

    /// Outer Angle Offset must actually rotate which raw phase value
    /// fires a trigger bar -- shifting the target by a fixed amount
    /// Direction is a real Pam's target too -- an external value
    /// (standing in for e.g. a step sequencer stepping through
    /// Forward/Reverse/Ping-Pong) must add into the base Direction
    /// index and wrap, the same additive-modulation convention every
    /// other target in this build uses.
    #[test]
    fn direction_modulation_adds_and_wraps() {
        let sp_direction = |app: &BloomApp| modulated_direction(&app.params.shapes[0]);
        let app = new_app();
        assert_eq!(sp_direction(&app), 0, "Forward by default");
        app.params.shapes[0].ext_direction.set(1.0);
        assert_eq!(sp_direction(&app), 1, "external +1 should select Reverse");
        app.params.shapes[0].ext_direction.set(3.0);
        assert_eq!(sp_direction(&app), 0, "external +3 should wrap back to Forward (3 % 3 == 0)");
    }

    /// Every one of the 5 Pam's-assignable Anemone targets (per shape)
    /// must actually be registered on the shared ModBus -- this is
    /// literally what makes them selectable from Pam's own target
    /// list (`ModBus::names`, queried live -- see pams.rs).
    #[test]
    fn all_5_pams_targets_are_registered_per_shape() {
        let sensitivity = Arc::new(AtomicF32::new(0.1));
        let nav_speed = Arc::new(AtomicF32::new(1.0));
        let modbus = Arc::new(ModBus::new());
        let audio_bus = Arc::new(AudioBus::new());
        let mixer_bus = Arc::new(MixerBus::new());
        let _app = BloomApp::new(sensitivity, nav_speed, Arc::clone(&modbus), audio_bus, mixer_bus);

        let names = modbus.names();
        for expected in ["Speed", "Direction", "Outer Angle", "Dot Angle", "Ring Rotation"] {
            let full = format!("Anemone 1: {expected}");
            assert!(names.contains(&full), "expected modbus target {full:?}, got {names:?}");
        }
        assert!(!names.iter().any(|n| n.contains("Anemone 1: Level")), "Level should no longer be a Anemone Pam's target");
    }

    /// should shift exactly where `crosses` reports a hit.
    #[test]
    fn outer_angle_offset_shifts_the_real_trigger_target() {
        let num_outer = 4;
        let base_target = outer_angle_turns(1, num_outer);
        assert!(crosses(base_target - 0.01, base_target + 0.01, base_target));

        let offset = 0.2;
        let shifted_target = base_target + offset;
        // The un-shifted crossing window must NOT catch the
        // offset-shifted target -- proving the offset actually moved
        // where a hit registers, not just relabeled the same spot.
        assert!(!crosses(base_target - 0.01, base_target + 0.01, shifted_target));
        assert!(crosses(shifted_target - 0.01, shifted_target + 0.01, shifted_target));
    }

    /// `dot_speed_mult`'s Clustered curve (2) is documented to group
    /// dots in 4s sharing nearly the same speed -- confirm dots 0-3
    /// All 50 patterns must have distinct names and every field within
    /// its real valid range -- a generated table is exactly the kind
    /// of data an off-by-one in the generating formula could quietly
    /// push out of bounds without ever panicking at the call site
    /// (`apply_pattern` clamps), so this checks the source data
    /// itself, not just that applying it survives.
    #[test]
    fn all_50_patterns_are_named_uniquely_and_stay_in_range() {
        assert_eq!(PATTERN_NAMES.len(), 50);
        assert_eq!(PATTERN_PRESETS.len(), 50);
        let mut names: Vec<&str> = PATTERN_NAMES.to_vec();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), 50, "every pattern name must be unique");
        for (i, p) in PATTERN_PRESETS.iter().enumerate() {
            assert!((MIN_DOTS..=MAX_DOTS).contains(&p.dots), "pattern {i} ({}) dots {} out of range", PATTERN_NAMES[i], p.dots);
            assert!((MIN_OUTER..=MAX_OUTER).contains(&p.outer), "pattern {i} ({}) outer {} out of range", PATTERN_NAMES[i], p.outer);
            assert!(p.speed_curve <= 2, "pattern {i} ({}) speed_curve {} unknown", PATTERN_NAMES[i], p.speed_curve);
            assert!(p.outer_active[..p.outer].iter().any(|&a| a), "pattern {i} ({}) has no active outer dots -- it would never trigger anything", PATTERN_NAMES[i]);
        }
    }

    /// Every one of the 50 must actually apply and run a block without
    /// panicking -- the real end-to-end guarantee, beyond just the
    /// source data being in-range.
    #[test]
    fn every_pattern_applies_and_runs_without_panicking() {
        let mut app = new_app();
        let mut proc = BloomProcessor { params: Arc::clone(&app.params), shapes: std::array::from_fn(|i| ShapeRuntime::new(i as u32)), mono_buf: Vec::new(), notes: std::array::from_fn(|_| NoteOut::detached()), cv: None, modbus: Arc::new(ModBus::new()), gate_left: 0.0, pitch: 0.0, audio: None, gate_mix: Vec::new(), gate_scratch: Vec::new(), cables: Default::default(), bell: bell::Bell::new(48_000.0), bell_seen: 0, kill_seen: 0 };
        let mut buffer = vec![0.0f32; 128 * 2];
        for idx in 0..PATTERN_PRESETS.len() {
            app.apply_pattern(0, idx);
            app.params.shapes[0].running.store(true, Ordering::Relaxed);
            for _ in 0..3 {
                proc.process(&mut buffer, 2, 48000.0);
            }
        }
    }

    /// share one multiple and dots 4-7 share a different one.
    #[test]
    fn clustered_speed_curve_groups_dots_in_fours() {
        assert_eq!(dot_speed_mult(0, 2), dot_speed_mult(3, 2), "dots 0-3 must share the same cluster speed");
        assert_ne!(dot_speed_mult(3, 2), dot_speed_mult(4, 2), "dot 4 must be a different cluster than dot 3");
    }

    #[test]
    fn random_start_off_keeps_every_dot_at_the_same_start() {
        let mut app = new_app();
        for i in 0..4 {
            app.params.shapes[0].dot_phases[i].set(0.42);
        }
        app.reset(Selection::Retrigger(0));
        for i in 0..4 {
            assert_eq!(app.params.shapes[0].dot_phases[i].get(), 0.0, "Random Start is off by default -- every dot should reset to 0.0");
        }
    }

    /// The actual fix for "the same maddening pattern over and over
    /// again": with Random Start on, a Retrigger must give at least
    /// some dots a different starting phase than plain 0.0 -- not the
    /// same 12-o'clock bunch every time.
    #[test]
    fn random_start_on_spreads_dot_phases_instead_of_bunching_at_zero() {
        let mut app = new_app();
        app.edit(Selection::RandomStart(0), 1);
        assert!(app.params.shapes[0].random_start.load(Ordering::Relaxed));
        app.reset_dot_phases(0);
        let any_nonzero = (0..MAX_DOTS).any(|i| app.params.shapes[0].dot_phases[i].get() != 0.0);
        assert!(any_nonzero, "Random Start on should give at least one dot a non-zero starting phase");
    }

    /// Randomize is the "give me a fresh pattern" action -- it must
    /// leave Random Start on afterward so the *next* Retrigger (or
    /// dot-count change) doesn't quietly snap back to the boring
    /// 12-o'clock start either.
    #[test]
    fn randomize_turns_on_random_start() {
        let mut app = new_app();
        assert!(!app.params.shapes[0].random_start.load(Ordering::Relaxed));
        app.reset(Selection::Randomize(0));
        assert!(app.params.shapes[0].random_start.load(Ordering::Relaxed), "Randomize should turn Random Start on so future retriggers stay varied");
    }

    /// Randomize All must reassign every one of the 8 shapes, not
    /// just one -- verified by giving every shape the exact same
    /// starting Dots count and confirming at least one differs after
    /// (astronomically unlikely for a real RNG to reassign all 8 back
    /// to the identical value it started from).
    #[test]
    fn randomize_all_touches_every_shape() {
        let mut app = new_app();
        for s in 0..NUM_SHAPES {
            app.params.shapes[s].dots.store(5, Ordering::Relaxed);
        }
        app.reset(Selection::RandomizeAll);
        let any_changed = (0..NUM_SHAPES).any(|s| app.params.shapes[s].dots.load(Ordering::Relaxed) != 5);
        assert!(any_changed, "expected Randomize All to reassign at least one shape's Dots away from its shared starting value");
    }

    /// Link Range Notes must move the other bound by the same amount
    /// when one is edited, keeping the range's width fixed -- and
    /// must leave it alone (normal clamp-only behavior) while off.
    #[test]
    fn link_range_notes_preserves_width_only_while_on() {
        let mut app = new_app();
        app.params.shapes[0].min_note.store(50, Ordering::Relaxed);
        app.params.shapes[0].max_note.store(60, Ordering::Relaxed);

        // Off (default): editing Min must not move Max.
        app.edit(Selection::MinNote(0), 1);
        assert_eq!(app.params.shapes[0].min_note.load(Ordering::Relaxed), 51);
        assert_eq!(app.params.shapes[0].max_note.load(Ordering::Relaxed), 60, "Max must stay put while Link is off");

        // On: editing Min must move Max by the same delta.
        app.params.shapes[0].link_range_notes.store(true, Ordering::Relaxed);
        app.edit(Selection::MinNote(0), 1);
        assert_eq!(app.params.shapes[0].min_note.load(Ordering::Relaxed), 52);
        assert_eq!(app.params.shapes[0].max_note.load(Ordering::Relaxed), 61, "Max must follow Min by the same +1 while Link is on");
    }

    /// Each shape picks its own engine right under Pattern: its own Plaits
    /// voice (with the voice's parameters), nothing, or any instrument, whose
    /// own settings then list there. The Plaits rows are gone from the bottom.
    #[test]
    fn each_shape_picks_its_engine_under_pattern() {
        let bus = Arc::new(NoteBus::new());
        let voltage = bus.declare_instrument("voltage", "Voltage").unwrap();
        let mut app = new_app().with_notes(Some(Arc::clone(&bus)));
        let leaves = |app: &BloomApp, s: usize| app.group_leaves(s + 1);
        let l = leaves(&app, 0);
        let pos = |v: &[Selection], x: Selection| v.iter().position(|y| *y == x);
        assert_eq!(&l[..3], &[Selection::Running(0), Selection::Pattern(0), Selection::ShapePlays(0)], "Engine sits right under Pattern");
        assert_eq!(&l[3..7], &[Selection::Engine(0), Selection::Harmonics(0), Selection::Timbre(0), Selection::Decay(0)], "its own voice and parameters follow");
        assert!(pos(&l, Selection::Engine(0)) < pos(&l, Selection::Dots(0)), "the engine is not at the bottom any more");
        assert_eq!(l.iter().filter(|x| **x == Selection::Engine(0)).count(), 1);
        // Shape 2 plays Voltage: the voice rows give way to the instrument's.
        app.note_routes[1].set(voltage);
        let l = leaves(&app, 1);
        assert_eq!(&l[..3], &[Selection::Running(1), Selection::Pattern(1), Selection::ShapePlays(1)]);
        assert!(!l.contains(&Selection::Engine(1)) && !l.contains(&Selection::Harmonics(1)), "no Plaits rows for an instrument");
        assert!(l.contains(&Selection::Decay(1)), "the note length stays");
        assert_eq!(app.leaf_value(Selection::ShapePlays(1)), "Voltage");
        assert_eq!(app.leaf_value(Selection::ShapePlays(0)), "Own sound", "shape 1 is untouched");
        assert_eq!(app.leaf_value(Selection::Plays), "mixed (per shape)");
        // The top Plays row sets every shape at once.
        app.edit(Selection::Plays, 1);
        let first = app.note_routes[0].route();
        assert!(app.note_routes.iter().all(|r| r.route() == first));
    }

    /// A shape can open and close any app's audio with its notes.
    #[test]
    fn a_shape_can_gate_any_audio_source_but_not_its_own_output() {
        let audio = Arc::new(AudioBus::new());
        let mut app = BloomApp::new(Arc::new(AtomicF32::new(0.1)), Arc::new(AtomicF32::new(1.0)), Arc::new(ModBus::new()), Arc::clone(&audio), Arc::new(MixerBus::new()));
        audio.register("Looper");
        audio.register("Sampler");
        assert_eq!(app.leaf_value(Selection::GateSource(0)), "Off");
        assert!(!app.group_leaves(1).contains(&Selection::GateLevel(0)), "no level until there is a source");
        app.edit(Selection::GateSource(0), 1);
        assert_eq!(app.leaf_value(Selection::GateSource(0)), "Looper", "Anemone's own output is skipped");
        assert!(app.group_leaves(1).contains(&Selection::GateLevel(0)));
        app.edit(Selection::GateSource(0), 1);
        assert_eq!(app.leaf_value(Selection::GateSource(0)), "Sampler");
        app.edit(Selection::GateSource(0), 1);
        assert_eq!(app.leaf_value(Selection::GateSource(0)), "Off", "and it wraps back to off");
        app.edit(Selection::GateSource(0), -1);
        assert_eq!(app.leaf_value(Selection::GateSource(0)), "Sampler");
        app.reset(Selection::GateSource(0));
        assert_eq!(app.leaf_value(Selection::GateSource(0)), "Off");
    }

    #[test]
    fn a_gated_source_is_heard_only_while_the_shapes_notes_sound() {
        let audio = Arc::new(AudioBus::new());
        let source = audio.register("Looper");
        let mut app = BloomApp::new(Arc::new(AtomicF32::new(0.1)), Arc::new(AtomicF32::new(1.0)), Arc::new(ModBus::new()), Arc::clone(&audio), Arc::new(MixerBus::new()));
        app.edit(Selection::GateSource(0), 1);
        app.params.shapes[0].decay.set(0.0);
        let mut proc = BloomProcessor { params: Arc::clone(&app.params), shapes: std::array::from_fn(|i| ShapeRuntime::new(i as u32)), mono_buf: Vec::new(), notes: std::array::from_fn(|_| NoteOut::detached()), cv: None, modbus: Arc::new(ModBus::new()), gate_left: 0.0, pitch: 0.0, audio: Some(Arc::clone(&audio)), gate_mix: Vec::new(), gate_scratch: Vec::new(), cables: Default::default(), bell: bell::Bell::new(48_000.0), bell_seen: 0, kill_seen: 0 };
        let mut buf = vec![0.0f32; 1024];
        let mut block = |proc: &mut BloomProcessor| {
            *source.lock().unwrap() = vec![0.5; 512];
            buf.fill(0.0);
            proc.process(&mut buf, 2, 48_000.0);
            buf.iter().fold(0.0f32, |m, s| m.max(s.abs()))
        };
        let idle = block(&mut proc);
        assert!(idle < 0.01, "closed: nothing comes through ({idle})");
        proc.shapes[0].gate_hold = 0.5;
        let open = block(&mut proc);
        assert!(open > 0.3 && open < 0.5, "open: the source at the gate level (80% of 0.5): {open}");
        proc.shapes[0].gate_hold = 0.0;
        let mut last = open;
        for _ in 0..40 {
            last = block(&mut proc);
        }
        assert!(last < 0.01, "it closes again once the notes end: {last}");
        app.params.shapes[0].gate_level.set(0.25);
        proc.shapes[0].gate_hold = 0.5;
        for _ in 0..4 {
            block(&mut proc);
        }
        let quiet = block(&mut proc);
        assert!(quiet < open * 0.5, "the gate level scales it: {quiet} vs {open}");
    }

    #[test]
    fn a_gate_with_no_source_or_a_vanished_one_stays_silent_and_safe() {
        let audio = Arc::new(AudioBus::new());
        let app = BloomApp::new(Arc::new(AtomicF32::new(0.1)), Arc::new(AtomicF32::new(1.0)), Arc::new(ModBus::new()), Arc::clone(&audio), Arc::new(MixerBus::new()));
        app.params.shapes[0].gate_src.store(9, Ordering::Relaxed); // no such source
        let mut proc = BloomProcessor { params: Arc::clone(&app.params), shapes: std::array::from_fn(|i| ShapeRuntime::new(i as u32)), mono_buf: Vec::new(), notes: std::array::from_fn(|_| NoteOut::detached()), cv: None, modbus: Arc::new(ModBus::new()), gate_left: 0.0, pitch: 0.0, audio: Some(Arc::clone(&audio)), gate_mix: Vec::new(), gate_scratch: Vec::new(), cables: Default::default(), bell: bell::Bell::new(48_000.0), bell_seen: 0, kill_seen: 0 };
        proc.shapes[0].gate_hold = 1.0;
        let mut buf = vec![0.0f32; 1024];
        proc.process(&mut buf, 2, 48_000.0);
        assert!(buf.iter().all(|s| s.abs() < 0.01), "a source that is not there adds nothing");
        assert_eq!(app.leaf_value(Selection::GateSource(0)), "?");
    }
}

/// Builds the app from the shared services (see `AppContext` and
/// registry.rs) -- the one entry point the app registry needs, so this
/// file can be dropped in or removed without editing anything else.
pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn crate::app::App> {
    let modbus: Arc<ModBus> = ctx.get();
    let plan = crate::note_bus::NoteCvPlan::declare(&modbus, "bloom", "Anemone");
    Box::new(BloomApp::new(ctx.named("sensitivity"), ctx.named("nav_speed"), ctx.get(), ctx.get(), ctx.get()).with_notes(ctx.try_get()).with_cv(plan))
}

/// The real range of each numeric row of this app's menu (what its edit code clamps to), for the row bars.
const ROW_RANGES: &[crate::app::Range] = &[
    crate::app::Range::new("BPM", 40.0, 300.0, 0.0),
    crate::app::Range::pick("Voice", &ENGINE_NAMES),
    crate::app::Range::pick("Direction", &DIRECTION_NAMES),
    crate::app::Range::new("Dots", 2.0, 32.0, 1.0),
    crate::app::Range::new("Outer Dots", 1.0, 8.0, 1.0),
    crate::app::Range::new("Octave Range", 1.0, 4.0, 1.0),
    crate::app::Range::new("Octave Transpose", -24.0, 24.0, 12.0),
    crate::app::Range::new("Min Note", 0.0, 127.0, 0.0),
    crate::app::Range::new("Max Note", 0.0, 127.0, 0.0),
    crate::app::Range::new("Speed", 0.02, 4.0, 0.0),
    crate::app::Range::new("Outer 1 Octave", -2.0, 2.0, 1.0),
    crate::app::Range::new("Outer 2 Octave", -2.0, 2.0, 1.0),
    crate::app::Range::new("Outer 3 Octave", -2.0, 2.0, 1.0),
    crate::app::Range::new("Outer 4 Octave", -2.0, 2.0, 1.0),
    crate::app::Range::new("Outer 5 Octave", -2.0, 2.0, 1.0),
    crate::app::Range::new("Outer 6 Octave", -2.0, 2.0, 1.0),
    crate::app::Range::new("Outer 7 Octave", -2.0, 2.0, 1.0),
    crate::app::Range::new("Outer 8 Octave", -2.0, 2.0, 1.0),
];

#[cfg(test)]
mod stack_tests {
    use super::*;

    /// End to end: Anemone's Gate Out routed to a dial adds to a real CV Tools lane on the same dial.
    #[test]
    fn an_anemone_gate_out_and_a_cv_tools_lane_stack_on_one_dial() {
        let mut bed = crate::patch_stress::StackBed::new();
        let mut app = BloomApp::new(Arc::new(AtomicF32::new(0.1)), Arc::new(AtomicF32::new(1.0)), Arc::clone(&bed.rig.w.modbus), Arc::new(AudioBus::new()), Arc::new(MixerBus::new()));
        app.params.gate_cv.store(bed.target(), Ordering::Relaxed);
        for s in 0..NUM_SHAPES { app.params.shapes[s].running.store(true, Ordering::Relaxed); }
        let mut p = app.audio_processor().unwrap();
        let mut buf = vec![0.0f32; 512 * 2];
        bed.check(|| p.process(&mut buf, 2, 48_000.0), false);
    }
}

/// A fresh app with its slide up, for the slide's tests (the older tests drive the face, so `new` leaves it off there).
#[cfg(test)]
pub fn slide_test_app() -> BloomApp {
    let mut app = BloomApp::new(Arc::new(AtomicF32::new(0.1)), Arc::new(AtomicF32::new(1.0)), Arc::new(ModBus::new()), Arc::new(AudioBus::new()), Arc::new(MixerBus::new()));
    app.slide = Some(crate::ui_kit::slide_kit::Slide::new(&slide::SPEC));
    app
}
