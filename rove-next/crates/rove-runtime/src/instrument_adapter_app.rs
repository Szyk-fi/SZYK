//! Native MIDI instrument registry bridge.
use crate::registry::{Entry, Registry, RegistryError, State};
use rove_audio::instrument_adapter::{Adapter, InstrumentKind};
use rove_core::{Parameter, Scale};
use rove_sdk::{
    app::{Category, Control, Descriptor, Update},
    Processor,
};

const fn control(kind: InstrumentKind, index: usize) -> Control {
    let spec = kind.specs()[index];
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
            smoothing_ms: if index == 0 { 5.0 } else { 0.0 },
        },
        update: Update::Live,
    }
}

const fn descriptor(kind: InstrumentKind, controls: &'static [Control]) -> Descriptor {
    Descriptor {
        id: kind.id(),
        name: kind.name(),
        version: 1,
        category: Category::Instrument,
        note_input: true,
        audio_input: false,
        controls,
    }
}

macro_rules! entry {
    ($kind:ident) => {
        &descriptor(
            InstrumentKind::$kind,
            &[
                control(InstrumentKind::$kind, 0),
                control(InstrumentKind::$kind, 1),
                control(InstrumentKind::$kind, 2),
            ],
        )
    };
}

static ENTRIES: &[&Descriptor] = &[
    entry!(Additive),
    entry!(Fm),
    entry!(Wavetable),
    entry!(Glottis),
    entry!(Tract),
    entry!(Shaker),
    entry!(Membrane),
    entry!(Metal),
    entry!(Drip),
    entry!(Particle),
    entry!(Bow),
    entry!(Reed),
    entry!(GrainBank),
    entry!(LoopBank),
];

fn factory(state: &State) -> Option<Box<dyn Processor>> {
    let kind = InstrumentKind::from_id(state.descriptor().id)?;
    let mut adapter = Adapter::new(kind);
    for control in state.descriptor().controls {
        if !adapter.set_parameter(control.local_id, state.get(control.parameter.id)?) {
            return None;
        }
    }
    Some(Box::new(adapter))
}

pub fn register(registry: &mut Registry) -> Result<(), RegistryError> {
    for &descriptor in ENTRIES {
        registry.register(Entry {
            descriptor,
            factory,
        })?;
    }
    Ok(())
}
