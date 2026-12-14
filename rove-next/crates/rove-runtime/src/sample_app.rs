//! Trusted sample-bank instrument; no arbitrary package filesystem paths.
use crate::{
    media_store::MediaStore,
    registry::{Entry, Registry, RegistryError, State},
    sample_bank::Bank,
};
use rove_audio::sample_player::GAIN_ID;
use rove_core::{Parameter, Scale};
use rove_sdk::{
    app::{Category, Control, Descriptor, Update},
    Processor,
};

pub const ID: &str = "sample_bank";
static DESCRIPTOR: Descriptor = Descriptor {
    id: ID,
    name: "Sample Bank",
    version: 1,
    category: Category::Instrument,
    note_input: true,
    audio_input: false,
    controls: &[Control {
        local_id: GAIN_ID,
        name: "Gain",
        parameter: Parameter {
            id: "gain",
            unit: "linear",
            min: 0.0,
            max: 1.0,
            default: 0.8,
            scale: Scale::Linear,
            smoothing_ms: 5.0,
        },
        update: Update::Live,
    }],
};

pub fn register(registry: &mut Registry) -> Result<(), RegistryError> {
    registry.register(Entry {
        descriptor: &DESCRIPTOR,
        factory: |_| None,
    })
}

pub fn instantiate(state: &State, store: &MediaStore) -> Option<Box<dyn Processor>> {
    let bank = Bank::decode(state.bank_source()?).ok()?;
    let mut player = bank.build(store).ok()?;
    if !player.set_parameter(GAIN_ID, state.get("gain")?) {
        return None;
    }
    Some(Box::new(player))
}
