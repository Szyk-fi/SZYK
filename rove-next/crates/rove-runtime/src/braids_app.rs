//! Trusted schema for the initial Braids-derived folding instrument.
use crate::registry::{Entry, Registry, RegistryError, State};
use rove_audio::braids_instrument::{Instrument, BALANCE, GAIN, TIMBRE};
use rove_core::{Parameter, Scale};
use rove_sdk::{
    app::{Category, Control, Descriptor, Update},
    Processor,
};

pub const ID: &str = "braids_fold";

const fn control(local_id: u32, name: &'static str, id: &'static str, default: f32) -> Control {
    Control {
        local_id,
        name,
        parameter: Parameter {
            id,
            unit: "linear",
            min: 0.0,
            max: 1.0,
            default,
            scale: Scale::Linear,
            smoothing_ms: 5.0,
        },
        update: Update::Live,
    }
}

static DESCRIPTOR: Descriptor = Descriptor {
    id: ID,
    name: "ROVE Fold",
    version: 1,
    category: Category::Instrument,
    note_input: true,
    audio_input: false,
    controls: &[
        control(GAIN, "Gain", "gain", 0.6),
        control(TIMBRE, "Fold", "timbre", 0.4),
        control(BALANCE, "Wave blend", "balance", 0.5),
    ],
};

fn factory(state: &State) -> Option<Box<dyn Processor>> {
    let mut instrument = Instrument::default();
    for control in state.descriptor().controls {
        if !instrument.set_parameter(control.local_id, state.get(control.parameter.id)?) {
            return None;
        }
    }
    Some(Box::new(instrument))
}

pub fn register(registry: &mut Registry) -> Result<(), RegistryError> {
    registry.register(Entry {
        descriptor: &DESCRIPTOR,
        factory,
    })
}
