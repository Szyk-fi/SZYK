//! Native Classic Tide control cartridge.
use crate::registry::{Registry, RegistryError, SignalEntry, SignalPorts, State};
use rove_audio::classic_tide::{ClassicTide, INPUTS, OUTPUTS};
use rove_core::{Parameter, Scale};
use rove_sdk::{
    app::{Category, Control, Descriptor, Update},
    signal::SignalProcessor,
};

pub const ID: &str = "tides_classic";

const fn control(
    local_id: u32,
    id: &'static str,
    name: &'static str,
    min: f32,
    max: f32,
    default: f32,
) -> Control {
    Control {
        local_id,
        name,
        parameter: Parameter {
            id,
            unit: "linear",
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
    name: "ROVE Classic Tide",
    version: 1,
    category: Category::Utility,
    note_input: false,
    audio_input: false,
    controls: &[
        control(0, "rate", "Rate (Hz)", 0.01, 100.0, 1.0),
        control(1, "width", "Slope", 0.0, 1.0, 0.5),
        control(2, "shape", "Shape", 0.0, 1.0, 0.5),
        control(3, "mode", "AD / Loop / AR", 0.0, 2.0, 1.0),
    ],
};

fn factory(state: &State) -> Option<Box<dyn SignalProcessor>> {
    let mut processor = ClassicTide::default();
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
