//! Native Yarns-derived arpeggiator cartridge.
use crate::registry::{Registry, RegistryError, SignalEntry, SignalPorts, State};
use rove_audio::chord_motion::{ChordMotion, DEFAULTS, INPUTS, OUTPUTS};
use rove_core::{Parameter, Scale};
use rove_sdk::{
    app::{Category, Control, Descriptor, Update},
    signal::SignalProcessor,
};

pub const ID: &str = "yarns_chord";

const fn control(
    local_id: u32,
    id: &'static str,
    name: &'static str,
    min: f32,
    max: f32,
) -> Control {
    Control {
        local_id,
        name,
        parameter: Parameter {
            id,
            unit: "linear",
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
    name: "ROVE Chord Motion",
    version: 1,
    category: Category::Utility,
    note_input: false,
    audio_input: false,
    controls: &[
        control(0, "rate", "Clock rate (Hz)", 0.1, 100.0),
        control(1, "external", "External clock", 0.0, 1.0),
        control(2, "direction", "Direction", 0.0, 4.0),
        control(3, "octaves", "Octaves", 1.0, 4.0),
        control(4, "pattern", "Rhythm pattern", 0.0, 21.0),
        control(5, "gate_ms", "Gate duration (ms)", 1.0, 1000.0),
        control(6, "count", "Chord size", 1.0, 8.0),
        control(7, "velocity", "Velocity", 1.0, 127.0),
        control(8, "note1", "Note 1 (MIDI key)", 0.0, 127.0),
        control(9, "note2", "Note 2 (MIDI key)", 0.0, 127.0),
        control(10, "note3", "Note 3 (MIDI key)", 0.0, 127.0),
        control(11, "note4", "Note 4 (MIDI key)", 0.0, 127.0),
        control(12, "note5", "Note 5 (MIDI key)", 0.0, 127.0),
        control(13, "note6", "Note 6 (MIDI key)", 0.0, 127.0),
        control(14, "note7", "Note 7 (MIDI key)", 0.0, 127.0),
        control(15, "note8", "Note 8 (MIDI key)", 0.0, 127.0),
    ],
};

fn factory(state: &State) -> Option<Box<dyn SignalProcessor>> {
    let mut processor = ChordMotion::default();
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
