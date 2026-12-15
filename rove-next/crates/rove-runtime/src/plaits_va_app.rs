//! Trusted runtime registration of the Plaits VA-derived instrument.
use crate::registry::{Entry, Registry, RegistryError, State};
use rove_audio::plaits_va::{Instrument, Model, BOUNDS, GAIN, HARMONICS, MORPH, TIMBRE};
use rove_core::{Parameter, Scale};
use rove_sdk::{
    app::{Category, Control, Descriptor, Update},
    Processor,
};

pub const ID: &str = "plaits_va";
pub const FM_ID: &str = "plaits_fm";
pub const PD_ID: &str = "plaits_pd";
pub const WS_ID: &str = "plaits_ws";
pub const ADD_ID: &str = "plaits_additive";
pub const GRAIN_ID: &str = "plaits_grain";
pub const WT_ID: &str = "plaits_wavetable";
pub const CHORD_ID: &str = "plaits_chord";
pub const STRINGS_ID: &str = "plaits_string_machine";
pub const CHIP_ID: &str = "plaits_chiptune";
pub const MODAL_ID: &str = "plaits_modal";
pub const PHYSICAL_STRING_ID: &str = "plaits_string";
pub const BASS_DRUM_ID: &str = "plaits_bass_drum";
pub const HAT_ID: &str = "plaits_hi_hat";
pub const SNARE_ID: &str = "plaits_snare_drum";
pub const PARTICLE_ID: &str = "plaits_particle";
pub const NOISE_ID: &str = "plaits_noise";
pub const SWARM_ID: &str = "plaits_swarm";

const fn control(local_id: u32, id: &'static str, name: &'static str) -> Control {
    let (min, max, default) = BOUNDS[local_id as usize];
    Control {
        local_id,
        name,
        parameter: Parameter {
            id,
            unit: "linear",
            min,
            max,
            default,
            scale: Scale::Linear,
            smoothing_ms: 5.0,
        },
        update: Update::Live,
    }
}

static DESCRIPTOR: Descriptor = Descriptor {
    id: ID,
    name: "ROVE Analog",
    version: 1,
    category: Category::Instrument,
    note_input: true,
    audio_input: false,
    controls: &[
        control(GAIN, "gain", "Gain"),
        control(HARMONICS, "harmonics", "Harmonics"),
        control(TIMBRE, "timbre", "Timbre"),
        control(MORPH, "morph", "Morph"),
    ],
};

static FM: Descriptor = Descriptor {
    id: FM_ID,
    name: "ROVE Feedback FM",
    version: 1,
    category: Category::Instrument,
    note_input: true,
    audio_input: false,
    controls: &[
        control(GAIN, "gain", "Gain"),
        control(HARMONICS, "harmonics", "Ratio"),
        control(TIMBRE, "timbre", "FM Amount"),
        control(MORPH, "morph", "Feedback"),
    ],
};

static PD: Descriptor = Descriptor {
    id: PD_ID,
    name: "ROVE Phase Warp",
    version: 1,
    category: Category::Instrument,
    note_input: true,
    audio_input: false,
    controls: &[
        control(GAIN, "gain", "Gain"),
        control(HARMONICS, "harmonics", "Ratio"),
        control(TIMBRE, "timbre", "Distortion"),
        control(MORPH, "morph", "Asymmetry"),
    ],
};

static WS: Descriptor = Descriptor {
    id: WS_ID,
    name: "ROVE Wavefold",
    version: 1,
    category: Category::Instrument,
    note_input: true,
    audio_input: false,
    controls: &[
        control(GAIN, "gain", "Gain"),
        control(HARMONICS, "harmonics", "Transfer Curve"),
        control(TIMBRE, "timbre", "Fold Amount"),
        control(MORPH, "morph", "Slope"),
    ],
};

static ADD: Descriptor = Descriptor {
    id: ADD_ID,
    name: "ROVE Partials",
    version: 1,
    category: Category::Instrument,
    note_input: true,
    audio_input: false,
    controls: &[
        control(GAIN, "gain", "Gain"),
        control(HARMONICS, "harmonics", "Harmonic Peaks"),
        control(TIMBRE, "timbre", "Centroid"),
        control(MORPH, "morph", "Spectral Slope"),
    ],
};

static GRAIN: Descriptor = Descriptor {
    id: GRAIN_ID,
    name: "ROVE Grainlets",
    version: 1,
    category: Category::Instrument,
    note_input: true,
    audio_input: false,
    controls: &[
        control(GAIN, "gain", "Gain"),
        control(HARMONICS, "harmonics", "Formant Ratio"),
        control(TIMBRE, "timbre", "Formant Frequency"),
        control(MORPH, "morph", "Grain Shape"),
    ],
};

static WT: Descriptor = Descriptor {
    id: WT_ID,
    name: "ROVE Wave Atlas",
    version: 1,
    category: Category::Instrument,
    note_input: true,
    audio_input: false,
    controls: &[
        control(GAIN, "gain", "Gain"),
        control(HARMONICS, "harmonics", "Bank Z"),
        control(TIMBRE, "timbre", "Wave X"),
        control(MORPH, "morph", "Wave Y"),
    ],
};

static CHORD: Descriptor = Descriptor {
    id: CHORD_ID,
    name: "ROVE Chord",
    version: 1,
    category: Category::Instrument,
    note_input: true,
    audio_input: false,
    controls: &[
        control(GAIN, "gain", "Gain"),
        control(HARMONICS, "harmonics", "Chord"),
        control(TIMBRE, "timbre", "Inversion"),
        control(MORPH, "morph", "Registration / Wave"),
    ],
};

static STRINGS: Descriptor = Descriptor {
    id: STRINGS_ID,
    name: "ROVE String Machine",
    version: 1,
    category: Category::Instrument,
    note_input: true,
    audio_input: false,
    controls: &[
        control(GAIN, "gain", "Gain"),
        control(HARMONICS, "harmonics", "Chord"),
        control(TIMBRE, "timbre", "Filter / Ensemble"),
        control(MORPH, "morph", "Registration"),
    ],
};

static CHIP: Descriptor = Descriptor {
    id: CHIP_ID,
    name: "ROVE Chiptune",
    version: 1,
    category: Category::Instrument,
    note_input: true,
    audio_input: false,
    controls: &[
        control(GAIN, "gain", "Gain"),
        control(HARMONICS, "harmonics", "Chord"),
        control(TIMBRE, "timbre", "Inversion"),
        control(MORPH, "morph", "Pulse Shape"),
    ],
};

static SWARM: Descriptor = Descriptor {
    id: SWARM_ID,
    name: "ROVE Swarm",
    version: 1,
    category: Category::Instrument,
    note_input: true,
    audio_input: false,
    controls: &[
        control(GAIN, "gain", "Gain"),
        control(HARMONICS, "harmonics", "Spread"),
        control(TIMBRE, "timbre", "Density"),
        control(MORPH, "morph", "Grain Size"),
    ],
};

static NOISE: Descriptor = Descriptor {
    id: NOISE_ID,
    name: "ROVE Noise",
    version: 1,
    category: Category::Instrument,
    note_input: true,
    audio_input: false,
    controls: &[
        control(GAIN, "gain", "Gain"),
        control(HARMONICS, "harmonics", "Filter Mode"),
        control(TIMBRE, "timbre", "Clock Rate"),
        control(MORPH, "morph", "Resonance"),
    ],
};

static PARTICLE: Descriptor = Descriptor {
    id: PARTICLE_ID,
    name: "ROVE Particles",
    version: 1,
    category: Category::Instrument,
    note_input: true,
    audio_input: false,
    controls: &[
        control(GAIN, "gain", "Gain"),
        control(HARMONICS, "harmonics", "Spread"),
        control(TIMBRE, "timbre", "Density"),
        control(MORPH, "morph", "Diffusion / Q"),
    ],
};

static MODAL: Descriptor = Descriptor {
    id: MODAL_ID,
    name: "ROVE Resonator",
    version: 1,
    category: Category::Instrument,
    note_input: true,
    audio_input: false,
    controls: &[
        control(GAIN, "gain", "Gain"),
        control(HARMONICS, "harmonics", "Structure"),
        control(TIMBRE, "timbre", "Brightness"),
        control(MORPH, "morph", "Damping"),
    ],
};

static PHYSICAL_STRING: Descriptor = Descriptor {
    id: PHYSICAL_STRING_ID,
    name: "ROVE String Resonator",
    version: 1,
    category: Category::Instrument,
    note_input: true,
    audio_input: false,
    controls: &[
        control(GAIN, "gain", "Gain"),
        control(HARMONICS, "harmonics", "Bridge / Dispersion"),
        control(TIMBRE, "timbre", "Brightness"),
        control(MORPH, "morph", "Damping"),
    ],
};

static BASS_DRUM: Descriptor = Descriptor {
    id: BASS_DRUM_ID,
    name: "ROVE Bass Drum",
    version: 1,
    category: Category::Instrument,
    note_input: true,
    audio_input: false,
    controls: &[
        control(GAIN, "gain", "Gain"),
        control(HARMONICS, "harmonics", "FM / Drive"),
        control(TIMBRE, "timbre", "Tone"),
        control(MORPH, "morph", "Decay"),
    ],
};

static SNARE: Descriptor = Descriptor {
    id: SNARE_ID,
    name: "ROVE Snare Drum",
    version: 1,
    category: Category::Instrument,
    note_input: true,
    audio_input: false,
    controls: &[
        control(GAIN, "gain", "Gain"),
        control(HARMONICS, "harmonics", "Snappy"),
        control(TIMBRE, "timbre", "Tone / FM"),
        control(MORPH, "morph", "Decay"),
    ],
};

static HAT: Descriptor = Descriptor {
    id: HAT_ID,
    name: "ROVE Hi-Hat",
    version: 1,
    category: Category::Instrument,
    note_input: true,
    audio_input: false,
    controls: &[
        control(GAIN, "gain", "Gain"),
        control(HARMONICS, "harmonics", "Noise"),
        control(TIMBRE, "timbre", "Metal Tone"),
        control(MORPH, "morph", "Decay"),
    ],
};

pub(crate) fn model_for_id(id: &str) -> Option<Model> {
    Some(match id {
        ID => Model::Analog,
        FM_ID => Model::FeedbackFm,
        PD_ID => Model::PhaseDistortion,
        WS_ID => Model::Waveshaping,
        ADD_ID => Model::Additive,
        GRAIN_ID => Model::Grain,
        WT_ID => Model::Wavetable,
        CHORD_ID => Model::Chord,
        STRINGS_ID => Model::StringMachine,
        CHIP_ID => Model::Chiptune,
        PARTICLE_ID => Model::Particles,
        NOISE_ID => Model::Noise,
        SWARM_ID => Model::Swarm,
        MODAL_ID => Model::Modal,
        PHYSICAL_STRING_ID => Model::PhysicalString,
        BASS_DRUM_ID => Model::BassDrum,
        HAT_ID => Model::HiHat,
        SNARE_ID => Model::SnareDrum,
        _ => return None,
    })
}

fn factory(state: &State) -> Option<Box<dyn Processor>> {
    let mut synth = Instrument::with_model(model_for_id(state.descriptor().id)?);
    for control in state.descriptor().controls {
        if !synth.set_parameter(control.local_id, state.get(control.parameter.id)?) {
            return None;
        }
    }
    Some(Box::new(synth))
}

pub fn register(registry: &mut Registry) -> Result<(), RegistryError> {
    for descriptor in [
        &DESCRIPTOR, &FM, &PD, &WS, &ADD, &GRAIN, &WT, &CHORD, &STRINGS, &CHIP, &SWARM,
        &NOISE, &PARTICLE, &MODAL, &PHYSICAL_STRING, &BASS_DRUM, &SNARE, &HAT,
    ] {
        registry.register(Entry {
            descriptor,
            factory,
        })?;
    }
    Ok(())
}
