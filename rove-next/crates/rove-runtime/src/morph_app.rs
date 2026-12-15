//! Trusted single-bus Morph effect with internal harmonic carrier.
use crate::registry::{Entry, Registry, RegistryError, State};
use rove_audio::morph_effect::{
    MorphEffect, ATTACK, BOUNDS, DEPTH, FREQUENCY, GAIN, HARMONICS, MIX, MODE, RELEASE,
};
use rove_core::{Parameter, Scale};
use rove_sdk::{
    app::{Category, Control, Descriptor, Update},
    Processor,
};

const fn control(
    local_id: u32,
    id: &'static str,
    name: &'static str,
    unit: &'static str,
) -> Control {
    let (min, max, default) = BOUNDS[local_id as usize];
    Control {
        local_id,
        name,
        parameter: Parameter {
            id,
            unit,
            min,
            max,
            default,
            scale: if local_id == FREQUENCY {
                Scale::Logarithmic
            } else {
                Scale::Linear
            },
            smoothing_ms: if matches!(local_id, ATTACK | RELEASE) {
                0.0
            } else {
                10.0
            },
        },
        update: Update::Live,
    }
}

static DESCRIPTOR: Descriptor = Descriptor {
    id: "morph_effect",
    name: "ROVE Morph",
    version: 1,
    category: Category::Effect,
    note_input: false,
    audio_input: true,
    controls: &[
        control(MODE, "mode", "Algorithm 0-4", "index"),
        control(DEPTH, "depth", "Depth", "linear"),
        control(FREQUENCY, "frequency", "Internal Carrier", "Hz"),
        control(HARMONICS, "harmonics", "Carrier Harmonics", "linear"),
        control(ATTACK, "attack", "Vocoder Attack", "ms"),
        control(RELEASE, "release", "Vocoder Release", "ms"),
        control(MIX, "mix", "Mix", "linear"),
        control(GAIN, "gain", "Output Gain", "linear"),
    ],
};

fn factory(state: &State) -> Option<Box<dyn Processor>> {
    let mut effect = MorphEffect::default();
    for control in DESCRIPTOR.controls {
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
