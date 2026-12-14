//! Stable four-control descriptor for bounded executable stereo cartridges.
use crate::registry::{Entry, Registry, RegistryError, State};
use rove_audio::program::Program;
use rove_core::{Parameter, Scale};
use rove_sdk::{
    app::{Category, Control, Descriptor, Update},
    Processor,
};

pub const ID: &str = "program_stereo";
pub const DEFAULT_PROGRAM: &str = "ROVE-DSP 1\ncopy 0 0\nout 0 1\n";

const fn parameter(local_id: u32, key: &'static str, name: &'static str) -> Control {
    Control {
        local_id,
        name,
        update: Update::Live,
        parameter: Parameter {
            id: key,
            unit: "normalized",
            min: 0.0,
            max: 1.0,
            default: 0.5,
            scale: Scale::Linear,
            smoothing_ms: 0.0,
        },
    }
}

static DESCRIPTOR: Descriptor = Descriptor {
    id: ID,
    name: "Program Stereo",
    version: 1,
    category: Category::Effect,
    note_input: false,
    audio_input: true,
    controls: &[
        parameter(0, "p0", "Parameter 1"),
        parameter(1, "p1", "Parameter 2"),
        parameter(2, "p2", "Parameter 3"),
        parameter(3, "p3", "Parameter 4"),
    ],
};

fn factory(state: &State) -> Option<Box<dyn Processor>> {
    let program = Program::decode(state.program_source()?).ok()?;
    let mut machine = program.instantiate();
    for control in DESCRIPTOR.controls {
        if !machine.set_parameter(control.local_id, state.get(control.parameter.id)?) {
            return None;
        }
    }
    Some(Box::new(machine))
}

pub(crate) fn register(registry: &mut Registry) -> Result<(), RegistryError> {
    registry.register(Entry {
        descriptor: &DESCRIPTOR,
        factory,
    })
}
