//! Trusted native Elements-derived physical instrument descriptor.
use crate::registry::{Entry, Registry, RegistryError, State};
use rove_audio::elements_instrument::{
    Instrument, BLOW, BOW, BRIGHTNESS, DAMPING, DEFAULTS, GAIN, GEOMETRY, POSITION, SPREAD,
    STRIKE,
};
use rove_core::{Parameter, Scale};
use rove_sdk::{
    app::{Category, Control, Descriptor, Update},
    Processor,
};

pub const ID: &str = "elements_body";

const fn control(local_id: u32, name: &'static str, id: &'static str) -> Control {
    Control {
        local_id,
        name,
        parameter: Parameter {
            id,
            unit: "linear",
            min: 0.0,
            max: 1.0,
            default: DEFAULTS[local_id as usize],
            scale: Scale::Linear,
            smoothing_ms: if matches!(local_id, GAIN | BOW | BLOW | SPREAD) {
                5.0
            } else {
                0.0
            },
        },
        update: Update::Live,
    }
}

static DESCRIPTOR: Descriptor = Descriptor {
    id: ID,
    name: "ROVE Physical Body",
    version: 1,
    category: Category::Instrument,
    note_input: true,
    audio_input: false,
    controls: &[
        control(GAIN, "Gain", "gain"),
        control(BOW, "Bow", "bow"),
        control(BLOW, "Blow", "blow"),
        control(STRIKE, "Strike (next note)", "strike"),
        control(GEOMETRY, "Geometry (next note)", "geometry"),
        control(BRIGHTNESS, "Brightness (next note)", "brightness"),
        control(DAMPING, "Damping (next note)", "damping"),
        control(POSITION, "Position (next note)", "position"),
        control(SPREAD, "Stereo spread", "spread"),
    ],
};

fn factory(state: &State) -> Option<Box<dyn Processor>> {
    let mut instrument = Instrument::new()?;
    for control in state.descriptor().controls {
        if !instrument.set_parameter(control.local_id, state.get(control.parameter.id)?) {
            return None;
        }
    }
    Some(Box::new(instrument))
}

pub fn register(registry: &mut Registry) -> Result<(), RegistryError> {
    registry.register(Entry {
        descriptor: &DESCRIPTOR,
        factory,
    })
}
