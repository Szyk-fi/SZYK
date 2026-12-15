//! Trusted native modal instrument descriptor and factory.
use crate::registry::{Entry, Registry, RegistryError, State};
use rove_audio::modal_instrument::{ModalInstrument, BRIGHTNESS_ID, GAIN_ID, MODEL_ID, SPREAD_ID};
use rove_core::{Parameter, Scale};
use rove_sdk::{
    app::{Category, Control, Descriptor, Update},
    Processor,
};

pub const ID: &str = "modal_instrument";

const fn control(local_id: u32, id: &'static str, name: &'static str, default: f32) -> Control {
    Control {
        local_id,
        name,
        parameter: Parameter {
            id,
            unit: if local_id == MODEL_ID {
                "index"
            } else {
                "linear"
            },
            min: 0.0,
            max: if local_id == MODEL_ID { 2.0 } else { 1.0 },
            default,
            scale: Scale::Linear,
            smoothing_ms: if local_id == MODEL_ID { 0.0 } else { 5.0 },
        },
        update: Update::Live,
    }
}

static DESCRIPTOR: Descriptor = Descriptor {
    id: ID,
    name: "ROVE Modal",
    version: 1,
    category: Category::Instrument,
    note_input: true,
    audio_input: false,
    controls: &[
        control(GAIN_ID, "gain", "Gain", 0.5),
        control(BRIGHTNESS_ID, "brightness", "Brightness", 0.7),
        control(SPREAD_ID, "spread", "Stereo Spread", 0.5),
        control(MODEL_ID, "model", "Model (0 Wood / 1 Metal / 2 Air)", 0.0),
    ],
};

fn factory(state: &State) -> Option<Box<dyn Processor>> {
    let mut synth = ModalInstrument::new(0x524f_5645)?;
    for control in DESCRIPTOR.controls {
        if !synth.set_parameter(control.local_id, state.get(control.parameter.id)?) {
            return None;
        }
    }
    Some(Box::new(synth))
}

pub fn register(registry: &mut Registry) -> Result<(), RegistryError> {
    registry.register(Entry {
        descriptor: &DESCRIPTOR,
        factory,
    })
}
