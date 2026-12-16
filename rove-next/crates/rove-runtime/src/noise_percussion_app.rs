//! Native ROVE Noise Percussion schema.
use crate::registry::{Entry, Registry, RegistryError, State};
use rove_audio::noise_percussion::{NoisePercussion};
use rove_core::{Parameter, Scale};
use rove_sdk::{
    app::{Category, Control, Descriptor, Update},
    Processor,
};

pub const ID: &str = "sndkit_noise_percussion";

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
            smoothing_ms: if local_id == 0 { 5.0 } else { 0.0 },
        },
        update: Update::Live,
    }
}

static DESCRIPTOR: Descriptor = Descriptor {
    id: ID,
    name: "ROVE Noise Percussion",
    version: 1,
    category: Category::Instrument,
    note_input: true,
    audio_input: false,
    controls: &[
        control(0, "gain", "Gain", (0.0, 1.0, 0.6), "linear"),
        control(1, "decay", "Tail duration", (20.0, 2000.0, 250.0), "ms"),
        control(2, "color", "Dust / Bit / Chaos", (0.0, 2.0, 0.0), "index"),
        control(3, "rate", "Noise clock", (100.0, 20000.0, 5000.0), "Hz"),
        control(4, "q", "Resonance Q", (0.5, 200.0, 45.0), "linear"),
        control(5, "body", "Resonator blend", (0.0, 1.0, 0.8), "linear"),
        control(6, "spread", "Stereo spread", (0.0, 1.0, 0.7), "linear"),
    ],
};

fn factory(state: &State) -> Option<Box<dyn Processor>> {
    let mut engine = NoisePercussion::default();
    for control in state.descriptor().controls {
        if !engine.set_parameter(control.local_id, state.get(control.parameter.id)?) {
            return None;
        }
    }
    Some(Box::new(engine))
}

pub fn register(registry: &mut Registry) -> Result<(), RegistryError> {
    registry.register(Entry {
        descriptor: &DESCRIPTOR,
        factory,
    })
}
