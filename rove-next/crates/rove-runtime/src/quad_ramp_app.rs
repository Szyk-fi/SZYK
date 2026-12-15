//! Quad Ramp control-cartridge schema and factory.
use crate::registry::{Registry, RegistryError, SignalEntry, SignalPorts, State};
use rove_audio::quad_ramp::{QuadRamp, INPUTS, OUTPUTS};
use rove_core::{Parameter, Scale};
use rove_sdk::{
    app::{Category, Control, Descriptor, Update},
    signal::SignalProcessor,
};

const fn control(local_id: u32, name: &'static str, parameter: Parameter) -> Control {
    Control {
        local_id,
        name,
        parameter,
        update: Update::Live,
    }
}

pub const ID: &str = "quad_ramp";
pub const SLOPE_ID: &str = "quad_slope";
static DESCRIPTOR: Descriptor = Descriptor {
    id: ID,
    name: "ROVE Quad Ramp",
    version: 1,
    category: Category::Utility,
    note_input: false,
    audio_input: false,
    controls: &[
        control(
            0,
            "Rate",
            Parameter {
                id: "rate_hz",
                unit: "Hz",
                min: 0.01,
                max: 100.0,
                default: 1.0,
                scale: Scale::Logarithmic,
                smoothing_ms: 0.0,
            },
        ),
        control(
            1,
            "Width",
            Parameter {
                id: "width",
                unit: "linear",
                min: 0.0,
                max: 1.0,
                default: 0.5,
                scale: Scale::Linear,
                smoothing_ms: 0.0,
            },
        ),
        control(
            2,
            "Ratio bank",
            Parameter {
                id: "ratio",
                unit: "index",
                min: 0.0,
                max: 20.0,
                default: 10.0,
                scale: Scale::Linear,
                smoothing_ms: 0.0,
            },
        ),
        control(
            3,
            "Mode (AD/Loop/AR)",
            Parameter {
                id: "mode",
                unit: "index",
                min: 0.0,
                max: 2.0,
                default: 1.0,
                scale: Scale::Linear,
                smoothing_ms: 0.0,
            },
        ),
    ],
};

static SLOPE: Descriptor = Descriptor {
    id: SLOPE_ID,
    name: "ROVE Quad Slope",
    version: 1,
    category: Category::Utility,
    note_input: false,
    audio_input: false,
    controls: &[
        control(
            0,
            "Rate",
            Parameter {
                id: "rate_hz",
                unit: "Hz",
                min: 0.01,
                max: 100.0,
                default: 1.0,
                scale: Scale::Logarithmic,
                smoothing_ms: 0.0,
            },
        ),
        control(
            1,
            "Width",
            Parameter {
                id: "width",
                unit: "linear",
                min: 0.0,
                max: 1.0,
                default: 0.5,
                scale: Scale::Linear,
                smoothing_ms: 0.0,
            },
        ),
        control(
            2,
            "Ratio bank",
            Parameter {
                id: "ratio",
                unit: "index",
                min: 0.0,
                max: 20.0,
                default: 10.0,
                scale: Scale::Linear,
                smoothing_ms: 0.0,
            },
        ),
        control(
            3,
            "Mode (AD/Loop/AR)",
            Parameter {
                id: "mode",
                unit: "index",
                min: 0.0,
                max: 2.0,
                default: 1.0,
                scale: Scale::Linear,
                smoothing_ms: 0.0,
            },
        ),
        control(
            4,
            "Shape",
            Parameter {
                id: "shape",
                unit: "linear",
                min: 0.0,
                max: 1.0,
                default: 0.5,
                scale: Scale::Linear,
                smoothing_ms: 0.0,
            },
        ),
        control(
            5,
            "Smooth / Fold",
            Parameter {
                id: "smoothness",
                unit: "linear",
                min: 0.0,
                max: 1.0,
                default: 0.5,
                scale: Scale::Linear,
                smoothing_ms: 0.0,
            },
        ),
    ],
};

fn factory(state: &State) -> Option<Box<dyn SignalProcessor>> {
    let mut processor = if state.descriptor().id == SLOPE_ID {
        QuadRamp::shaped()
    } else {
        QuadRamp::default()
    };
    for control in state.descriptor().controls {
        if !processor.set_control(control.local_id, state.get(control.parameter.id)?) {
            return None;
        }
    }
    Some(Box::new(processor))
}

pub fn register(registry: &mut Registry) -> Result<(), RegistryError> {
    for descriptor in [&DESCRIPTOR, &SLOPE] {
        registry.register_signal(SignalEntry {
            descriptor,
            ports: SignalPorts {
                inputs: &INPUTS,
                outputs: &OUTPUTS,
            },
            factory,
        })?;
    }
    Ok(())
}
