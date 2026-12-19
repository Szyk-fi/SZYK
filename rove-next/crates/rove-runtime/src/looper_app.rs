//! Four-track phrase looper (rove-audio `looper`) as an effect app.
//!
//! The mode controls are commands: a saved mode is not replayed when the
//! app starts, since loop audio is not saved and "record" on load would
//! surprise a player. Levels and the dry level are restored as usual.
use crate::registry::{Entry, Registry, RegistryError, State};
/// The engine's command and report numbers, for apps that drive it.
pub use rove_audio::looper;
use rove_audio::looper::{Looper, MAX_TRACKS, TRACKS};
use rove_core::{Parameter, Scale};
use rove_sdk::{
    app::{Category, Control, Descriptor, Update},
    profile::{Kind, PadMode, Profile},
    Processor,
};

pub const ID: &str = "looper";
/// The studio's clip recorder: the same engine on a bar grid, four clips
/// per instrument, each up to [`CLIP_SECONDS`] long.
pub const CLIPS_ID: &str = "clips";
/// 16 s is 8 bars at 120 BPM (4 at 60); eight clips of it are 98 MB at
/// 48 kHz, so a studio of a dozen instruments still fits easily.
pub const CLIP_SECONDS: usize = 16;
/// Clips per instrument: scenes in the studio.
pub const CLIP_COUNT: usize = MAX_TRACKS;

const fn mode(track: u32, id: &'static str, name: &'static str) -> Control {
    Control {
        local_id: track * 4 + looper::MODE,
        name,
        parameter: Parameter {
            id,
            unit: "index",
            min: 0.0,
            max: 5.0,
            default: 0.0,
            scale: Scale::Linear,
            smoothing_ms: 0.0,
        },
        update: Update::Live,
    }
}

const fn level(track: u32, id: &'static str, name: &'static str) -> Control {
    Control {
        local_id: track * 4 + looper::LEVEL,
        name,
        parameter: Parameter {
            id,
            unit: "linear",
            min: 0.0,
            max: 1.0,
            default: 0.8,
            scale: Scale::Linear,
            smoothing_ms: 10.0,
        },
        update: Update::Live,
    }
}

/// Level keys, track by track; the device's Busker screen uses them.
pub const LEVELS: [&str; MAX_TRACKS] = [
    "level_1", "level_2", "level_3", "level_4", "level_5", "level_6", "level_7", "level_8",
];
/// Mode keys: 0 stop, 1 play, 2 record, 3 overdub, 4 clear, 5 undo.
pub const MODES: [&str; MAX_TRACKS] = [
    "mode_1", "mode_2", "mode_3", "mode_4", "mode_5", "mode_6", "mode_7", "mode_8",
];

static CONTROLS: [Control; 9] = [
    level(0, "level_1", "Loop 1 level"),
    level(1, "level_2", "Loop 2 level"),
    level(2, "level_3", "Loop 3 level"),
    level(3, "level_4", "Loop 4 level"),
    Control {
        local_id: looper::DRY,
        name: "Input level",
        parameter: Parameter {
            id: "dry",
            unit: "linear",
            min: 0.0,
            max: 1.0,
            default: 1.0,
            scale: Scale::Linear,
            smoothing_ms: 10.0,
        },
        update: Update::Live,
    },
    mode(0, "mode_1", "Loop 1 mode"),
    mode(1, "mode_2", "Loop 2 mode"),
    mode(2, "mode_3", "Loop 3 mode"),
    mode(3, "mode_4", "Loop 4 mode"),
];

static DESCRIPTOR: Descriptor = Descriptor {
    id: ID,
    name: "Looper",
    version: 1,
    category: Category::Effect,
    note_input: false,
    audio_input: true,
    controls: &CONTROLS,
};

static CLIP_CONTROLS: [Control; 17] = [
    level(0, "level_1", "Clip 1 level"),
    level(1, "level_2", "Clip 2 level"),
    level(2, "level_3", "Clip 3 level"),
    level(3, "level_4", "Clip 4 level"),
    level(4, "level_5", "Clip 5 level"),
    level(5, "level_6", "Clip 6 level"),
    level(6, "level_7", "Clip 7 level"),
    level(7, "level_8", "Clip 8 level"),
    Control {
        local_id: looper::DRY,
        name: "Input level",
        parameter: Parameter {
            id: "dry",
            unit: "linear",
            min: 0.0,
            max: 1.0,
            default: 1.0,
            scale: Scale::Linear,
            smoothing_ms: 10.0,
        },
        update: Update::Live,
    },
    mode(0, "mode_1", "Clip 1 mode"),
    mode(1, "mode_2", "Clip 2 mode"),
    mode(2, "mode_3", "Clip 3 mode"),
    mode(3, "mode_4", "Clip 4 mode"),
    mode(4, "mode_5", "Clip 5 mode"),
    mode(5, "mode_6", "Clip 6 mode"),
    mode(6, "mode_7", "Clip 7 mode"),
    mode(7, "mode_8", "Clip 8 mode"),
];

static CLIPS: Descriptor = Descriptor {
    id: CLIPS_ID,
    name: "Clips",
    version: 1,
    category: Category::Effect,
    note_input: false,
    audio_input: true,
    controls: &CLIP_CONTROLS,
};

fn levels(state: &State) -> Option<[f32; TRACKS]> {
    Some([
        state.get(LEVELS[0])?,
        state.get(LEVELS[1])?,
        state.get(LEVELS[2])?,
        state.get(LEVELS[3])?,
    ])
}

fn factory(state: &State) -> Option<Box<dyn Processor>> {
    Some(Box::new(Looper::new(levels(state)?, state.get("dry")?)?))
}

fn clips_factory(state: &State) -> Option<Box<dyn Processor>> {
    let mut levels = [0.0; CLIP_COUNT];
    for (level, key) in levels.iter_mut().zip(LEVELS) {
        *level = state.get(key)?;
    }
    Some(Box::new(Looper::with_tracks(
        &levels,
        state.get("dry")?,
        CLIP_SECONDS,
    )?))
}

/// A looper is played, not patched as a tone shaper, so it lists as a
/// performance app; its four levels and the input level are the macros, and
/// the pads get one record/play/stop pad per track.
static PROFILE: Profile = Profile {
    kind: Kind::Performance,
    macros: &["level_1", "level_2", "level_3", "level_4", "dry"],
    pad_modes: &[PadMode {
        id: "tracks",
        name: "Tracks",
        pads: 8,
    }],
    follows_tempo: false,
    tags: &["looper", "live"],
};

/// Clips follow the studio's bar grid; their pads launch clips.
static CLIPS_PROFILE: Profile = Profile {
    kind: Kind::Performance,
    macros: &["level_1", "level_2", "level_3", "level_4", "dry"],
    pad_modes: &[PadMode {
        id: "clips",
        name: "Clips",
        pads: 8,
    }],
    follows_tempo: true,
    tags: &["looper", "studio"],
};

pub fn register(registry: &mut Registry) -> Result<(), RegistryError> {
    registry.register(Entry {
        descriptor: &DESCRIPTOR,
        factory,
    })?;
    registry.register_profile(ID, &PROFILE)?;
    registry.register(Entry {
        descriptor: &CLIPS,
        factory: clips_factory,
    })?;
    registry.register_profile(CLIPS_ID, &CLIPS_PROFILE)
}
