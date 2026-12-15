//! Trusted native spectral processing effect.
use crate::registry::{Entry, Registry, RegistryError, State};
use rove_audio::spectral_effect::{
    SpectralEffect, BLUR, BOUNDS, COMB, CUTOFF, FEEDBACK, FREEZE, MIX, SPACING, TILT,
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
            scale: Scale::Linear,
            smoothing_ms: if local_id == MIX { 10.0 } else { 0.0 },
        },
        update: Update::Live,
    }
}

static DESCRIPTOR: Descriptor = Descriptor {
    id: "spectral_effect",
    name: "ROVE Spectral",
    version: 1,
    category: Category::Effect,
    note_input: false,
    audio_input: true,
    controls: &[
        control(MIX, "mix", "Mix", "linear"),
        control(FREEZE, "freeze", "Freeze", "index"),
        control(CUTOFF, "cutoff", "Cutoff", "Nyquist ratio"),
        control(BLUR, "blur", "Spectral Blur", "linear"),
        control(COMB, "comb", "Comb Depth", "linear"),
        control(SPACING, "spacing", "Comb Spacing", "bins"),
        control(FEEDBACK, "feedback", "Spectral Memory", "linear"),
        control(TILT, "tilt", "Spectral Tilt", "linear"),
    ],
};

fn factory(state: &State) -> Option<Box<dyn Processor>> {
    let mut effect = SpectralEffect::default();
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
