//! Native DaisySP ladder filter effect schema.
use crate::registry::{Entry, Registry, RegistryError, State};
use rove_audio::ladder_effect::{LadderEffect, BOUNDS, DEFAULTS};
use rove_core::{Parameter, Scale};
use rove_sdk::{
    app::{Category, Control, Descriptor, Update},
    Processor,
};

pub const ID: &str = "daisy_ladder";

const fn control(
    local_id: u32,
    id: &'static str,
    name: &'static str,
    unit: &'static str,
) -> Control {
    let (min, max) = BOUNDS[local_id as usize];
    Control {
        local_id,
        name,
        parameter: Parameter {
            id,
            unit,
            min,
            max,
            default: DEFAULTS[local_id as usize],
            scale: if local_id == 0 {
                Scale::Logarithmic
            } else {
                Scale::Linear
            },
            smoothing_ms: if local_id == 4 { 0.0 } else { 5.0 },
        },
        update: Update::Live,
    }
}

static DESCRIPTOR: Descriptor = Descriptor {
    id: ID,
    name: "ROVE Ladder Lab",
    version: 1,
    category: Category::Effect,
    note_input: false,
    audio_input: true,
    controls: &[
        control(0, "cutoff", "Cutoff", "Hz"),
        control(1, "resonance", "Resonance", "linear"),
        control(2, "passband", "Passband compensation", "linear"),
        control(3, "drive", "Input drive", "linear"),
        control(
            4,
            "mode",
            "LP24 / LP12 / BP24 / BP12 / HP24 / HP12",
            "index",
        ),
        control(5, "mix", "Dry / wet", "linear"),
    ],
};

fn factory(state: &State) -> Option<Box<dyn Processor>> {
    let mut effect = LadderEffect::default();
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
