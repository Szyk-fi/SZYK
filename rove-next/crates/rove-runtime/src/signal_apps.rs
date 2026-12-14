//! Native ADSR registration, retaining legacy normalized dial values.
use crate::registry::{Registry, RegistryError, SignalEntry, SignalPorts, State};
use rove_audio::legacy_adsr::{LegacyAdsr, DEFAULTS, INPUTS, OUTPUTS};
use rove_core::{Parameter, Scale};
use rove_sdk::{
    app::{Category, Control, Descriptor, Update},
    signal::SignalProcessor,
};

const fn dial(local_id: u32, id: &'static str, name: &'static str, default: f32) -> Control {
    Control {
        local_id,
        name,
        parameter: Parameter {
            id,
            unit: "normalized",
            min: 0.0,
            max: 1.0,
            default,
            scale: Scale::Linear,
            smoothing_ms: 0.0,
        },
        update: Update::Live,
    }
}

static ADSR: Descriptor = Descriptor {
    id: "adsr",
    name: "ADSR",
    version: 1,
    category: Category::Utility,
    note_input: false,
    audio_input: false,
    controls: &[
        dial(0, "attack", "Attack", DEFAULTS[0]),
        dial(1, "decay", "Decay", DEFAULTS[1]),
        dial(2, "sustain", "Sustain", DEFAULTS[2]),
        dial(3, "release", "Release", DEFAULTS[3]),
    ],
};

fn factory(state: &State) -> Option<Box<dyn SignalProcessor>> {
    let mut processor = LegacyAdsr::default();
    for control in ADSR.controls {
        if !processor.set_control(control.local_id, state.get(control.parameter.id)?) {
            return None;
        }
    }
    Some(Box::new(processor))
}

pub fn register(registry: &mut Registry) -> Result<(), RegistryError> {
    registry.register_signal(SignalEntry {
        descriptor: &ADSR,
        ports: SignalPorts {
            inputs: &INPUTS,
            outputs: &OUTPUTS,
        },
        factory,
    })
}
