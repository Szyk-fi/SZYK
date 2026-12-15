//! Trusted runtime registration of the Plaits VA-derived instrument.
use crate::registry::{Entry, Registry, RegistryError, State};
use rove_audio::plaits_va::{Instrument, BOUNDS, GAIN, HARMONICS, MORPH, TIMBRE};
use rove_core::{Parameter, Scale};
use rove_sdk::{
    app::{Category, Control, Descriptor, Update},
    Processor,
};

pub const ID: &str = "plaits_va";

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

fn factory(state: &State) -> Option<Box<dyn Processor>> {
    let mut synth = Instrument::default();
    for control in DESCRIPTOR.controls {
        if !synth.set_parameter(control.local_id, state.get(control.parameter.id)?) {
            return None;
        }
    }
    Some(Box::new(synth))
}

pub fn register(registry: &mut Registry) -> Result<(), RegistryError> {
    registry.register(Entry {
        descriptor: &DESCRIPTOR,
        factory,
    })
}
