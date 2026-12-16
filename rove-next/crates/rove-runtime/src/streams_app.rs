//! Native Control Flux signal cartridge.
use crate::registry::{Registry, RegistryError, SignalEntry, SignalPorts, State};
use rove_audio::control_flux::{ControlFlux, INPUTS, OUTPUTS};
use rove_core::{Parameter, Scale};
use rove_sdk::{
    app::{Category, Control, Descriptor, Update},
    signal::SignalProcessor,
};

pub const ID: &str = "streams_flux";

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
    name: "ROVE Control Flux",
    version: 1,
    category: Category::Utility,
    note_input: false,
    audio_input: false,
    controls: &[
        control(0, "mode", "Peak / Optical / Chaos", 0.0, 2.0, 0.0),
        control(1, "attack", "Attack (s)", 0.001, 5.0, 0.01),
        control(2, "release", "Release (s)", 0.001, 5.0, 0.25),
        control(3, "speed", "Chaos speed", 0.0, 1.0, 0.5),
        control(4, "depth", "Output depth", 0.0, 1.0, 1.0),
    ],
};

fn factory(state: &State) -> Option<Box<dyn SignalProcessor>> {
    let mut processor = ControlFlux::default();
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
