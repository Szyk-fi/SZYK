//! Trusted six-stage control cartridge.
use crate::registry::{Registry, RegistryError, SignalEntry, SignalPorts, State};
use rove_audio::segment_envelope::{SegmentEnvelope, INPUTS, OUTPUTS};
use rove_core::{Parameter, Scale};
use rove_sdk::{
    app::{Category, Control, Descriptor, Update},
    signal::SignalProcessor,
};

pub const ID: &str = "stages_segment";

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
    name: "ROVE Segment Lab",
    version: 1,
    category: Category::Utility,
    note_input: false,
    audio_input: false,
    controls: &[
        control(0, "count", "Segments", (1.0, 6.0, 4.0), "index"),
        control(1, "loop", "Loop", (0.0, 1.0, 0.0), "index"),
        control(2, "sustain", "Sustain segment", (0.0, 6.0, 3.0), "index"),
        control(3, "level1", "Stage 1 level", (-1.0, 1.0, 1.0), "CV"),
        control(4, "time1", "Stage 1 time", (0.001, 30.0, 0.1), "s"),
        control(5, "curve1", "Stage 1 curve", (0.0, 1.0, 0.5), "linear"),
        control(6, "kind1", "Stage 1 type", (0.0, 2.0, 0.0), "index"),
        control(7, "level2", "Stage 2 level", (-1.0, 1.0, 0.7), "CV"),
        control(8, "time2", "Stage 2 time", (0.001, 30.0, 0.2), "s"),
        control(9, "curve2", "Stage 2 curve", (0.0, 1.0, 0.5), "linear"),
        control(10, "kind2", "Stage 2 type", (0.0, 2.0, 0.0), "index"),
        control(11, "level3", "Stage 3 level", (-1.0, 1.0, 0.7), "CV"),
        control(12, "time3", "Stage 3 time", (0.001, 30.0, 0.1), "s"),
        control(13, "curve3", "Stage 3 curve", (0.0, 1.0, 0.5), "linear"),
        control(14, "kind3", "Stage 3 type", (0.0, 2.0, 1.0), "index"),
        control(15, "level4", "Stage 4 level", (-1.0, 1.0, 0.0), "CV"),
        control(16, "time4", "Stage 4 time", (0.001, 30.0, 0.5), "s"),
        control(17, "curve4", "Stage 4 curve", (0.0, 1.0, 0.5), "linear"),
        control(18, "kind4", "Stage 4 type", (0.0, 2.0, 0.0), "index"),
        control(19, "level5", "Stage 5 level", (-1.0, 1.0, 0.0), "CV"),
        control(20, "time5", "Stage 5 time", (0.001, 30.0, 0.1), "s"),
        control(21, "curve5", "Stage 5 curve", (0.0, 1.0, 0.5), "linear"),
        control(22, "kind5", "Stage 5 type", (0.0, 2.0, 0.0), "index"),
        control(23, "level6", "Stage 6 level", (-1.0, 1.0, 0.0), "CV"),
        control(24, "time6", "Stage 6 time", (0.001, 30.0, 0.1), "s"),
        control(25, "curve6", "Stage 6 curve", (0.0, 1.0, 0.5), "linear"),
        control(26, "kind6", "Stage 6 type", (0.0, 2.0, 0.0), "index"),
    ],
};

fn factory(state: &State) -> Option<Box<dyn SignalProcessor>> {
    let mut processor = SegmentEnvelope::default();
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
