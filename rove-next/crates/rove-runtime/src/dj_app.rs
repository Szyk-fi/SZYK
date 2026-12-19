//! Two-deck DJ player and mixer (rove-audio `dj`) as one app. Transport
//! controls (play, cue, seek, loop, nudge) are commands from the deck
//! screen, not saved settings; the mixer's knobs and the tempo are.
use crate::registry::{Entry, Registry, RegistryError, State};
pub use rove_audio::dj;
use rove_audio::dj::{Dj, EQ_MAX_DB, EQ_MIN_DB, STRIDE};
use rove_core::{Parameter, Scale};
use rove_sdk::{
    app::{Category, Control, Descriptor, Update},
    profile::{Kind, PadMode, Profile},
    Processor,
};

pub const ID: &str = "dj";

const fn control(
    local_id: u32,
    id: &'static str,
    name: &'static str,
    unit: &'static str,
    range: (f32, f32, f32),
) -> Control {
    Control {
        local_id,
        name,
        parameter: Parameter {
            id,
            unit,
            min: range.0,
            max: range.1,
            default: range.2,
            scale: Scale::Linear,
            smoothing_ms: 0.0,
        },
        update: Update::Live,
    }
}

/// One deck's saved mixer and tempo controls, keyed `<what>_a` / `_b`.
macro_rules! strip {
    ($d:expr, $s:literal, $n:literal) => {
        [
            control(
                $d * STRIDE + dj::TEMPO,
                concat!("tempo_", $s),
                concat!($n, " tempo"),
                "%",
                (-50.0, 50.0, 0.0),
            ),
            control(
                $d * STRIDE + dj::TRIM,
                concat!("trim_", $s),
                concat!($n, " trim"),
                "linear",
                (0.0, 2.0, 1.0),
            ),
            control(
                $d * STRIDE + dj::HIGH,
                concat!("high_", $s),
                concat!($n, " high"),
                "dB",
                (EQ_MIN_DB, EQ_MAX_DB, 0.0),
            ),
            control(
                $d * STRIDE + dj::MID,
                concat!("mid_", $s),
                concat!($n, " mid"),
                "dB",
                (EQ_MIN_DB, EQ_MAX_DB, 0.0),
            ),
            control(
                $d * STRIDE + dj::LOW,
                concat!("low_", $s),
                concat!($n, " low"),
                "dB",
                (EQ_MIN_DB, EQ_MAX_DB, 0.0),
            ),
            control(
                $d * STRIDE + dj::FILTER,
                concat!("filter_", $s),
                concat!($n, " filter"),
                "ratio",
                (-1.0, 1.0, 0.0),
            ),
            control(
                $d * STRIDE + dj::FADER,
                concat!("fader_", $s),
                concat!($n, " fader"),
                "linear",
                (0.0, 1.0, 1.0),
            ),
        ]
    };
}

const A: [Control; 7] = strip!(0, "a", "A");
const B: [Control; 7] = strip!(1, "b", "B");

static CONTROLS: [Control; 16] = [
    control(
        dj::CROSSFADER,
        "crossfader",
        "Crossfader",
        "ratio",
        (-1.0, 1.0, 0.0),
    ),
    control(dj::MASTER, "master", "Master", "linear", (0.0, 1.0, 0.9)),
    A[0],
    A[1],
    A[2],
    A[3],
    A[4],
    A[5],
    A[6],
    B[0],
    B[1],
    B[2],
    B[3],
    B[4],
    B[5],
    B[6],
];

static DESCRIPTOR: Descriptor = Descriptor {
    id: ID,
    name: "DJ",
    version: 1,
    category: Category::Instrument,
    note_input: false,
    audio_input: false,
    controls: &CONTROLS,
};

/// Per-deck command ids, for the deck screen (not saved controls).
pub fn command(deck: u32, what: u32) -> u32 {
    deck * STRIDE + what
}

fn factory(state: &State) -> Option<Box<dyn Processor>> {
    let mut dj = Dj::default();
    for c in DESCRIPTOR.controls {
        if !dj.set_parameter(c.local_id, state.get(c.parameter.id)?) {
            return None;
        }
    }
    Some(Box::new(dj))
}

/// A performance surface whose pads play its decks: the pad map offers
/// these per deck (8 pads each), and the deck commands carry the presses.
static PROFILE: Profile = Profile {
    kind: Kind::Performance,
    macros: &["crossfader", "filter_a", "filter_b", "fader_a", "fader_b"],
    pad_modes: &[
        PadMode {
            id: "cues",
            name: "Cues",
            pads: 8,
        },
        PadMode {
            id: "loop",
            name: "Loop",
            pads: 8,
        },
        PadMode {
            id: "roll",
            name: "Roll",
            pads: 8,
        },
        PadMode {
            id: "chop",
            name: "Chop",
            pads: 16,
        },
    ],
    follows_tempo: true,
    tags: &["dj", "decks", "beat_chop"],
};

pub fn register(registry: &mut Registry) -> Result<(), RegistryError> {
    registry.register(Entry {
        descriptor: &DESCRIPTOR,
        factory,
    })?;
    registry.register_profile(ID, &PROFILE)
}
