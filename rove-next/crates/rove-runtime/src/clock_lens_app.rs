//! Native ROVE Clock Lens schema.
use crate::registry::{Registry, RegistryError, SignalEntry, SignalPorts, State};
use rove_audio::clock_lens::{ClockLens, INPUTS, OUTPUTS};
use rove_core::{Parameter, Scale};
use rove_sdk::{
    app::{Category, Control, Descriptor, Update},
    signal::SignalProcessor,
};

pub const ID: &str = "sndkit_clock";

const fn control(
    local_id: u32,
    id: &'static str,
    name: &'static str,
    range: (f32, f32, f32),
    unit: &'static str,
) -> Control {
    let (min, max, default) = range;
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
            smoothing_ms: 0.0,
        },
        update: Update::Live,
    }
}

static DESCRIPTOR: Descriptor = Descriptor {
    id: ID,
    name: "ROVE Clock Lens",
    version: 1,
    category: Category::Utility,
    note_input: false,
    audio_input: false,
    controls: &[control(
        0,
        "timeout",
        "Clock timeout",
        (0.1, 10.0, 2.0),
        "s",
    )],
};

fn factory(state: &State) -> Option<Box<dyn SignalProcessor>> {
    let mut engine = ClockLens::default();
    for control in state.descriptor().controls {
        if !engine.set_control(control.local_id, state.get(control.parameter.id)?) {
            return None;
        }
    }
    Some(Box::new(engine))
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
