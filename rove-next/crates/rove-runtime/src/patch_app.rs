//! Instruments assembled from shared DSP blocks by a voice patch
//! (`rove_audio::voice_patch`). The descriptor has eight generic macro
//! slots; the patch names the ones it uses (`macro_labels`).
use crate::registry::{Entry, Registry, RegistryError, State};
use rove_audio::voice_patch::{Spec, VoicePatch, MAX_MACROS};
use rove_core::{Parameter, Scale};
use rove_sdk::{
    app::{Category, Control, Descriptor, Update},
    Processor,
};

pub const ID: &str = "voice_patch";
pub const DEFAULT_PATCH: &str = include_str!("../../../patches/rove_analog.patch");

const fn parameter(local_id: u32, key: &'static str, name: &'static str) -> Control {
    Control {
        local_id,
        name,
        update: Update::Live,
        parameter: Parameter {
            id: key,
            unit: "normalized",
            min: 0.0,
            max: 1.0,
            default: 0.5,
            scale: Scale::Linear,
            smoothing_ms: 5.0,
        },
    }
}

static DESCRIPTOR: Descriptor = Descriptor {
    id: ID,
    name: "Voice Patch",
    version: 1,
    category: Category::Instrument,
    note_input: true,
    audio_input: false,
    controls: &[
        parameter(0, "m0", "Macro 1"),
        parameter(1, "m1", "Macro 2"),
        parameter(2, "m2", "Macro 3"),
        parameter(3, "m3", "Macro 4"),
        parameter(4, "m4", "Macro 5"),
        parameter(5, "m5", "Macro 6"),
        parameter(6, "m6", "Macro 7"),
        parameter(7, "m7", "Macro 8"),
    ],
};

const _: () = assert!(MAX_MACROS == 8);

fn factory(state: &State) -> Option<Box<dyn Processor>> {
    let spec = Spec::decode(state.program_source()?).ok()?;
    let mut patch = VoicePatch::new(spec);
    for control in DESCRIPTOR.controls {
        if !patch.set_parameter(control.local_id, state.get(control.parameter.id)?) {
            return None;
        }
    }
    Some(Box::new(patch))
}

/// The patch's own names for the macro slots it uses, by control key
/// (`m0`..`m7`), in slot order.
pub fn macro_labels(state: &State) -> Vec<(&'static str, String)> {
    let Some(spec) = state
        .program_source()
        .filter(|_| state.descriptor().id == ID)
        .and_then(|s| Spec::decode(s).ok())
    else {
        return Vec::new();
    };
    let mut macros = spec.macros;
    macros.sort_by_key(|m| m.slot);
    macros
        .into_iter()
        .filter_map(|m| {
            let key = DESCRIPTOR.controls.get(m.slot)?.parameter.id;
            Some((key, m.label))
        })
        .collect()
}

/// The control keys a patch actually wires, which are the ones its
/// cartridge UI must show. `None` for any other engine.
pub fn used_controls(state: &State) -> Option<std::collections::BTreeSet<String>> {
    (state.descriptor().id == ID).then(|| {
        macro_labels(state)
            .into_iter()
            .map(|(key, _)| key.to_owned())
            .collect()
    })
}

pub(crate) fn register(registry: &mut Registry) -> Result<(), RegistryError> {
    registry.register(Entry {
        descriptor: &DESCRIPTOR,
        factory,
    })
}
