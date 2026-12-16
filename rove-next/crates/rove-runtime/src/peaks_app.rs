//! Native dual LFO cartridge registration.
use crate::registry::{Registry, RegistryError, SignalEntry, SignalPorts, State};
use rove_audio::dual_lfo::{DualLfo, INPUTS, OUTPUTS};
use rove_core::{Parameter, Scale};
use rove_sdk::{
    app::{Category, Control, Descriptor, Update},
    signal::SignalProcessor,
};

pub const ID: &str = "peaks_dual_lfo";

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
    name: "ROVE Dual Motion",
    version: 1,
    category: Category::Utility,
    note_input: false,
    audio_input: false,
    controls: &[
        control(0, "rate_a", "Rate A", (0.0, 1.0, 0.5), "normalized"),
        control(1, "shape_a", "Shape A", (0.0, 4.0, 0.0), "index"),
        control(
            2,
            "parameter_a",
            "Shape parameter A",
            (-1.0, 1.0, 0.0),
            "linear",
        ),
        control(3, "phase_a", "Reset phase A", (0.0, 1.0, 0.0), "linear"),
        control(4, "level_a", "Level A", (0.0, 1.0, 1.0), "linear"),
        control(5, "rate_b", "Rate B", (0.0, 1.0, 0.35), "normalized"),
        control(6, "shape_b", "Shape B", (0.0, 4.0, 1.0), "index"),
        control(
            7,
            "parameter_b",
            "Shape parameter B",
            (-1.0, 1.0, 0.0),
            "linear",
        ),
        control(8, "phase_b", "Reset phase B", (0.0, 1.0, 0.0), "linear"),
        control(9, "level_b", "Level B", (0.0, 1.0, 1.0), "linear"),
    ],
};

fn factory(state: &State) -> Option<Box<dyn SignalProcessor>> {
    let mut processor = DualLfo::default();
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
