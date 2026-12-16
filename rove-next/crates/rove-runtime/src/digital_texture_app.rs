//! Native Digital Texture effect schema.
use crate::registry::{Entry, Registry, RegistryError, State};
use rove_audio::digital_texture::{DigitalTexture, BOUNDS, DEFAULTS};
use rove_core::{Parameter, Scale};
use rove_sdk::{
    app::{Category, Control, Descriptor, Update},
    Processor,
};

pub const ID: &str = "daisy_texture";

const fn control(local_id: u32, id: &'static str, name: &'static str) -> Control {
    let (min, max) = BOUNDS[local_id as usize];
    Control {
        local_id,
        name,
        parameter: Parameter {
            id,
            unit: "linear",
            min,
            max,
            default: DEFAULTS[local_id as usize],
            scale: Scale::Linear,
            smoothing_ms: 5.0,
        },
        update: Update::Live,
    }
}

static DESCRIPTOR: Descriptor = Descriptor {
    id: ID,
    name: "ROVE Digital Texture",
    version: 1,
    category: Category::Effect,
    note_input: false,
    audio_input: true,
    controls: &[
        control(0, "downsample", "Downsample"),
        control(1, "crush", "Bit reduction"),
        control(2, "smooth", "Smooth crushing"),
        control(3, "fold", "Fold gain"),
        control(4, "offset", "Fold offset"),
        control(5, "drive", "Drive"),
        control(6, "mix", "Dry / wet"),
    ],
};

fn factory(state: &State) -> Option<Box<dyn Processor>> {
    let mut effect = DigitalTexture::default();
    for control in state.descriptor().controls {
        if !effect.set_parameter(control.local_id, state.get(control.parameter.id)?) {
            return None;
        }
    }
    Some(Box::new(effect))
}

pub fn register(registry: &mut Registry) -> Result<(), RegistryError> {
    registry.register(Entry {
        descriptor: &DESCRIPTOR,
        factory,
    })
}
