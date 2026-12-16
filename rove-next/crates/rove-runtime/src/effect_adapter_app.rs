//! Trusted registry entries for the shared native stereo effect adapter.
use crate::registry::{Entry, Registry, RegistryError, State};
use rove_audio::effect_adapter::{Adapter, Effect};
use rove_core::{Parameter, Scale};
use rove_sdk::{
    app::{Category, Control, Descriptor, Update},
    Processor,
};

const fn control(effect: Effect, index: usize) -> Control {
    let spec = effect.specs()[index];
    Control {
        local_id: index as u32,
        name: spec.name,
        parameter: Parameter {
            id: spec.id,
            unit: spec.unit,
            min: spec.min,
            max: spec.max,
            default: spec.default,
            scale: Scale::Linear,
            smoothing_ms: 5.0,
        },
        update: Update::Live,
    }
}

const fn descriptor(effect: Effect, controls: &'static [Control]) -> Descriptor {
    Descriptor {
        id: effect.id(),
        name: effect.name(),
        version: 1,
        category: Category::Effect,
        note_input: false,
        audio_input: true,
        controls,
    }
}

macro_rules! descriptor_for {
    ($variant:ident, $($index:literal),+ $(,)?) => {
        descriptor(Effect::$variant, &[$(control(Effect::$variant, $index)),+])
    };
}

mod descriptors_generated;

fn factory(state: &State) -> Option<Box<dyn Processor>> {
    let effect = Effect::from_id(state.descriptor().id)?;
    let mut adapter = Adapter::new(effect);
    for control in state.descriptor().controls {
        if !adapter.set_parameter(control.local_id, state.get(control.parameter.id)?) {
            return None;
        }
    }
    Some(Box::new(adapter))
}

pub fn register(registry: &mut Registry) -> Result<(), RegistryError> {
    for descriptor in descriptors_generated::DESCRIPTORS {
        registry.register(Entry {
            descriptor,
            factory,
        })?;
    }
    Ok(())
}
