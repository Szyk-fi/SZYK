//! Native four-channel frame morph schema.
use crate::registry::{Registry, RegistryError, SignalEntry, SignalPorts, State};
use rove_audio::frame_morph::{FrameMorph, INPUTS, OUTPUTS};
use rove_core::{Parameter, Scale};
use rove_sdk::{
    app::{Category, Control, Descriptor, Update},
    signal::SignalProcessor,
};

pub const ID: &str = "frames_morph";

const fn control(
    local_id: u32,
    id: &'static str,
    name: &'static str,
    range: (f32, f32, f32),
) -> Control {
    let (min, max, default) = range;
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
    name: "ROVE Frame Morph",
    version: 1,
    category: Category::Utility,
    note_input: false,
    audio_input: false,
    controls: &[
        control(0, "position", "Frame position", (0.0, 1.0, 0.0)),
        control(1, "count", "Active frames", (1.0, 8.0, 4.0)),
        control(2, "curve_a", "Curve A", (0.0, 5.0, 1.0)),
        control(3, "curve_b", "Curve B", (0.0, 5.0, 1.0)),
        control(4, "curve_c", "Curve C", (0.0, 5.0, 1.0)),
        control(5, "curve_d", "Curve D", (0.0, 5.0, 1.0)),
        control(6, "time1", "Frame 1 position", (0.0, 1.0, 0.0)),
        control(7, "a1", "Frame 1 A", (0.0, 1.0, 1.0)),
        control(8, "b1", "Frame 1 B", (0.0, 1.0, 0.0)),
        control(9, "c1", "Frame 1 C", (0.0, 1.0, 0.0)),
        control(10, "d1", "Frame 1 D", (0.0, 1.0, 0.0)),
        control(11, "time2", "Frame 2 position", (0.0, 1.0, 0.33333334)),
        control(12, "a2", "Frame 2 A", (0.0, 1.0, 0.0)),
        control(13, "b2", "Frame 2 B", (0.0, 1.0, 1.0)),
        control(14, "c2", "Frame 2 C", (0.0, 1.0, 0.0)),
        control(15, "d2", "Frame 2 D", (0.0, 1.0, 0.0)),
        control(16, "time3", "Frame 3 position", (0.0, 1.0, 0.6666667)),
        control(17, "a3", "Frame 3 A", (0.0, 1.0, 0.0)),
        control(18, "b3", "Frame 3 B", (0.0, 1.0, 0.0)),
        control(19, "c3", "Frame 3 C", (0.0, 1.0, 1.0)),
        control(20, "d3", "Frame 3 D", (0.0, 1.0, 0.0)),
        control(21, "time4", "Frame 4 position", (0.0, 1.0, 1.0)),
        control(22, "a4", "Frame 4 A", (0.0, 1.0, 0.0)),
        control(23, "b4", "Frame 4 B", (0.0, 1.0, 0.0)),
        control(24, "c4", "Frame 4 C", (0.0, 1.0, 0.0)),
        control(25, "d4", "Frame 4 D", (0.0, 1.0, 1.0)),
        control(26, "time5", "Frame 5 position", (0.0, 1.0, 0.5)),
        control(27, "a5", "Frame 5 A", (0.0, 1.0, 0.5)),
        control(28, "b5", "Frame 5 B", (0.0, 1.0, 0.5)),
        control(29, "c5", "Frame 5 C", (0.0, 1.0, 0.5)),
        control(30, "d5", "Frame 5 D", (0.0, 1.0, 0.5)),
        control(31, "time6", "Frame 6 position", (0.0, 1.0, 0.625)),
        control(32, "a6", "Frame 6 A", (0.0, 1.0, 0.5)),
        control(33, "b6", "Frame 6 B", (0.0, 1.0, 0.5)),
        control(34, "c6", "Frame 6 C", (0.0, 1.0, 0.5)),
        control(35, "d6", "Frame 6 D", (0.0, 1.0, 0.5)),
        control(36, "time7", "Frame 7 position", (0.0, 1.0, 0.75)),
        control(37, "a7", "Frame 7 A", (0.0, 1.0, 0.5)),
        control(38, "b7", "Frame 7 B", (0.0, 1.0, 0.5)),
        control(39, "c7", "Frame 7 C", (0.0, 1.0, 0.5)),
        control(40, "d7", "Frame 7 D", (0.0, 1.0, 0.5)),
        control(41, "time8", "Frame 8 position", (0.0, 1.0, 0.875)),
        control(42, "a8", "Frame 8 A", (0.0, 1.0, 0.5)),
        control(43, "b8", "Frame 8 B", (0.0, 1.0, 0.5)),
        control(44, "c8", "Frame 8 C", (0.0, 1.0, 0.5)),
        control(45, "d8", "Frame 8 D", (0.0, 1.0, 0.5)),
    ],
};

fn factory(state: &State) -> Option<Box<dyn SignalProcessor>> {
    let mut processor = FrameMorph::default();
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
