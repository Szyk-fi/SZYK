//! Trusted native descriptor for the struck modal body.
use crate::registry::{Entry, Registry, RegistryError, State};
use rove_audio::rings_instrument::{
    Instrument, BRIGHTNESS, DAMPING, GAIN, POSITION, SPREAD, STRUCTURE,
};
use rove_core::{Parameter, Scale};
use rove_sdk::{
    app::{Category, Control, Descriptor, Update},
    Processor,
};

pub const ID: &str = "rings_body";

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
            smoothing_ms: if local_id == GAIN || local_id == SPREAD {
                5.0
            } else {
                0.0
            },
        },
        update: Update::Live,
    }
}

static DESCRIPTOR: Descriptor = Descriptor {
    id: ID,
    name: "ROVE Resonant Body",
    version: 1,
    category: Category::Instrument,
    note_input: true,
    audio_input: false,
    controls: &[
        control(GAIN, "Gain", "gain", 0.6),
        control(STRUCTURE, "Structure (next strike)", "structure", 0.25),
        control(BRIGHTNESS, "Brightness (next strike)", "brightness", 0.5),
        control(DAMPING, "Damping (next strike)", "damping", 0.5),
        control(POSITION, "Position (next strike)", "position", 0.3),
        control(SPREAD, "Stereo spread", "spread", 0.8),
    ],
};

fn factory(state: &State) -> Option<Box<dyn Processor>> {
    let mut instrument = Instrument::new()?;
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
