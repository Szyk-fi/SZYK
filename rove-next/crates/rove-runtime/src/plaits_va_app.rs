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

fn factory(state: &State) -> Option<Box<dyn Processor>> {
    let model = match state.descriptor().id {
        ID => Model::Analog,
        FM_ID => Model::FeedbackFm,
        PD_ID => Model::PhaseDistortion,
        _ => return None,
    };
    let mut synth = Instrument::with_model(model);
    for control in state.descriptor().controls {
        if !synth.set_parameter(control.local_id, state.get(control.parameter.id)?) {
            return None;
        }
    }
    Some(Box::new(synth))
}

pub fn register(registry: &mut Registry) -> Result<(), RegistryError> {
    for descriptor in [&DESCRIPTOR, &FM, &PD] {
        registry.register(Entry {
            descriptor,
            factory,
        })?;
    }
    Ok(())
}
