//! Trusted plucked-string instrument.
use crate::registry::{Entry, Registry, RegistryError, State};
use rove_audio::string_instrument::{
    StringInstrument, BOUNDS, DAMPING, DECAY, DISPERSION, GAIN, NOISE, PLUCK, RELEASE, SPREAD,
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
            smoothing_ms: if matches!(local_id, GAIN | SPREAD) {
                5.0
            } else {
                0.0
            },
        },
        update: Update::Live,
    }
}

static DESCRIPTOR: Descriptor = Descriptor {
    id: "string_instrument",
    name: "ROVE String",
    version: 1,
    category: Category::Instrument,
    note_input: true,
    audio_input: false,
    controls: &[
        control(GAIN, "gain", "Gain", "linear"),
        control(DECAY, "decay", "Decay (new notes)", "s"),
        control(DAMPING, "damping", "Damping (new notes)", "linear"),
        control(DISPERSION, "dispersion", "Dispersion (new notes)", "linear"),
        control(PLUCK, "pluck", "Contact Length (new notes)", "linear"),
        control(NOISE, "noise", "Noise Blend (new notes)", "linear"),
        control(RELEASE, "release", "Release (new notes)", "ms"),
        control(SPREAD, "spread", "Stereo Spread", "linear"),
    ],
};

fn factory(state: &State) -> Option<Box<dyn Processor>> {
    let mut synth = StringInstrument::default();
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
