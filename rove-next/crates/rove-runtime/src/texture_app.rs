//! Trusted live granular effect descriptor and factory.
use crate::registry::{Entry, Registry, RegistryError, State};
use rove_audio::texture_effect::{
    TextureEffect, BOUNDS, DENSITY, DIFFUSION, FEEDBACK, FREEZE, MIX, POSITION, SIZE, SPEED,
};
use rove_core::{Parameter, Scale};
use rove_sdk::{
    app::{Category, Control, Descriptor, Update},
    Processor,
};

pub const ID: &str = "texture_effect";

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
            scale: Scale::Linear,
            smoothing_ms: if matches!(local_id, MIX | FEEDBACK | DIFFUSION) {
                10.0
            } else {
                0.0
            },
        },
        update: Update::Live,
    }
}

static DESCRIPTOR: Descriptor = Descriptor {
    id: ID,
    name: "ROVE Texture",
    version: 1,
    category: Category::Effect,
    note_input: false,
    audio_input: true,
    controls: &[
        control(MIX, "mix", "Mix", "linear"),
        control(SIZE, "size", "Grain Size", "ms"),
        control(DENSITY, "density", "Density", "grains/s"),
        control(POSITION, "position", "History Position", "s"),
        control(SPEED, "speed", "Playback Ratio", "ratio"),
        control(FEEDBACK, "feedback", "Feedback", "linear"),
        control(DIFFUSION, "diffusion", "Diffusion", "linear"),
        control(FREEZE, "freeze", "Freeze", "index"),
    ],
};

fn factory(state: &State) -> Option<Box<dyn Processor>> {
    let mut effect = TextureEffect::new(0x5445_5854);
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
