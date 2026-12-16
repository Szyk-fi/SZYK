//! Native granular effect descriptors; shared controls, distinct seed laws.
use crate::registry::{Entry, Registry, RegistryError, State};
use rove_audio::grain_effect::{
    Family, GrainEffect, BOUNDS, DENSITY, DIFFUSION, FEEDBACK, FREEZE, MIX, PITCH, POSITION,
    RANDOM, REVERSE, SEED, SHAPE, SIZE, SPREAD,
};
use rove_core::{Parameter, Scale};
use rove_sdk::{
    app::{Category, Control, Descriptor, Update},
    Processor,
};

pub const CLOUD_ID: &str = "cloud_grains";
pub const BEAD_ID: &str = "bead_grains";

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

static CONTROLS: [Control; 13] = [
    control(MIX, "mix", "Dry / wet", "linear"),
    control(SIZE, "size", "Grain size", "linear"),
    control(DENSITY, "density", "Density", "linear"),
    control(POSITION, "position", "History position", "linear"),
    control(PITCH, "pitch", "Pitch", "semitones"),
    control(FEEDBACK, "feedback", "Feedback", "linear"),
    control(DIFFUSION, "diffusion", "Diffusion", "linear"),
    control(FREEZE, "freeze", "Freeze", "index"),
    control(SPREAD, "spread", "Stereo spread", "linear"),
    control(REVERSE, "reverse", "Reverse chance", "linear"),
    control(SHAPE, "shape", "Window shape", "index"),
    control(RANDOM, "random", "Position scatter", "linear"),
    control(SEED, "seed", "Manual seed (rising edge)", "index"),
];

static CLOUD: Descriptor = Descriptor {
    id: CLOUD_ID,
    name: "ROVE Cloud Field",
    version: 1,
    category: Category::Effect,
    note_input: false,
    audio_input: true,
    controls: &CONTROLS,
};

static BEAD: Descriptor = Descriptor {
    id: BEAD_ID,
    name: "ROVE Grain Scatter",
    version: 1,
    category: Category::Effect,
    note_input: false,
    audio_input: true,
    controls: &CONTROLS,
};

fn factory(state: &State) -> Option<Box<dyn Processor>> {
    let family = match state.descriptor().id {
        CLOUD_ID => Family::Cloud,
        BEAD_ID => Family::Bead,
        _ => return None,
    };
    let mut effect = GrainEffect::new(family, 0x4752_4149);
    for control in state.descriptor().controls {
        if !effect.set_parameter(control.local_id, state.get(control.parameter.id)?) {
            return None;
        }
    }
    Some(Box::new(effect))
}

pub fn register(registry: &mut Registry) -> Result<(), RegistryError> {
    for descriptor in [&CLOUD, &BEAD] {
        registry.register(Entry {
            descriptor,
            factory,
        })?;
    }
    Ok(())
}
