//! Native Hold Lab schema.
use crate::registry::{Registry, RegistryError, SignalEntry, SignalPorts, State};
use rove_audio::hold_lab::{HoldLab, INPUTS, OUTPUTS};
use rove_core::{Parameter, Scale};
use rove_sdk::{
    app::{Category, Control, Descriptor, Update},
    signal::SignalProcessor,
};

pub const ID: &str = "dsp_hold_lab";

static DESCRIPTOR: Descriptor = Descriptor {
    id: ID,
    name: "ROVE Hold Lab",
    version: 1,
    category: Category::Utility,
    note_input: false,
    audio_input: false,
    controls: &[
        Control {
            local_id: 0,
            name: "Glide half-time",
            parameter: Parameter {
                id: "half_time",
                unit: "s",
                min: 0.001,
                max: 5.0,
                default: 0.1,
                scale: Scale::Logarithmic,
                smoothing_ms: 0.0,
            },
            update: Update::Live,
        },
        Control {
            local_id: 1,
            name: "Glide source",
            parameter: Parameter {
                id: "source",
                unit: "index",
                min: 0.0,
                max: 2.0,
                default: 0.0,
                scale: Scale::Linear,
                smoothing_ms: 0.0,
            },
            update: Update::Live,
        },
    ],
};

fn factory(state: &State) -> Option<Box<dyn SignalProcessor>> {
    let mut processor = HoldLab::default();
    for control in state.descriptor().controls {
        if !processor.set_control(control.local_id, state.get(control.parameter.id)?) {
            return None;
        }
    }
    Some(Box::new(processor))
}

pub fn register(registry: &mut Registry) -> Result<(), RegistryError> {
    registry.register_signal(SignalEntry {
        descriptor: &DESCRIPTOR,
        ports: SignalPorts {
            inputs: &INPUTS,
            outputs: &OUTPUTS,
        },
        factory,
    })
}
