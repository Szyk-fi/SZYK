//! Native cross-modulation cartridge registration.
use crate::registry::{Entry, Registry, RegistryError, State};
use rove_audio::cross_mod::{
    CrossMod, ALGORITHM, AUX, BOUNDS, CARRIER, DRIVE_A, DRIVE_B, FREQUENCY, MIX, TIMBRE,
};
use rove_core::{Parameter, Scale};
use rove_sdk::{
    app::{Category, Control, Descriptor, Update},
    Processor,
};

pub const ID: &str = "warps_cross";

const fn control(
    local_id: u32,
    id: &'static str,
    name: &'static str,
    unit: &'static str,
) -> Control {
    let (min, max, default) = BOUNDS[local_id as usize];
    Control {
        local_id,
        name,
        parameter: Parameter {
            id,
            unit,
            min,
            max,
            default,
            scale: if local_id == FREQUENCY {
                Scale::Logarithmic
            } else {
                Scale::Linear
            },
            smoothing_ms: 5.0,
        },
        update: Update::Live,
    }
}

static DESCRIPTOR: Descriptor = Descriptor {
    id: ID,
    name: "ROVE Cross Mod",
    version: 1,
    category: Category::Effect,
    note_input: false,
    audio_input: true,
    controls: &[
        control(ALGORITHM, "algorithm", "Algorithm morph", "index"),
        control(TIMBRE, "timbre", "Timbre", "linear"),
        control(
            CARRIER,
            "carrier",
            "Carrier (external / sine / triangle)",
            "index",
        ),
        control(FREQUENCY, "frequency", "Carrier frequency", "Hz"),
        control(DRIVE_A, "drive_a", "Carrier drive", "linear"),
        control(DRIVE_B, "drive_b", "Modulator drive", "linear"),
        control(MIX, "mix", "Dry / wet", "linear"),
        control(AUX, "aux", "Right output raw blend", "linear"),
    ],
};

fn factory(state: &State) -> Option<Box<dyn Processor>> {
    let mut effect = CrossMod::default();
    for control in state.descriptor().controls {
        if !effect.set_parameter(control.local_id, state.get(control.parameter.id)?) {
            return None;
        }
    }
    Some(Box::new(effect))
}

pub fn register(registry: &mut Registry) -> Result<(), RegistryError> {
    registry.register(Entry {
        descriptor: &DESCRIPTOR,
        factory,
    })
}
