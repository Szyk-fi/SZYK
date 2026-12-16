//! Native Random Motion control cartridge.
use crate::registry::{Registry, RegistryError, SignalEntry, SignalPorts, State};
use rove_audio::random_motion::{RandomMotion, BOUNDS, DEFAULTS, INPUTS, OUTPUTS};
use rove_core::{Parameter, Scale};
use rove_sdk::{
    app::{Category, Control, Descriptor, Update},
    signal::SignalProcessor,
};

pub const ID: &str = "marbles_motion";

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
            scale: Scale::Linear,
            smoothing_ms: 0.0,
        },
        update: Update::Live,
    }
}

static DESCRIPTOR: Descriptor = Descriptor {
    id: ID,
    name: "ROVE Random Motion",
    version: 1,
    category: Category::Utility,
    note_input: false,
    audio_input: false,
    controls: &[
        control(0, "rate", "Clock rate", "Hz"),
        control(1, "external", "External clock", "index"),
        control(2, "model", "Gate model", "index"),
        control(3, "bias", "Gate bias", "linear"),
        control(4, "deja", "Loop mutation", "linear"),
        control(5, "length", "Loop length", "steps"),
        control(6, "center", "CV center", "linear"),
        control(7, "spread", "CV spread", "linear"),
        control(8, "steps", "CV quantization", "steps"),
        control(9, "correlation", "CV correlation", "linear"),
    ],
};

fn factory(state: &State) -> Option<Box<dyn SignalProcessor>> {
    let mut processor = RandomMotion::default();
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
