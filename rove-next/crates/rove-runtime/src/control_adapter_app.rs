//! Registry bridge for native control cartridges.
use crate::registry::{Registry, RegistryError, SignalEntry, SignalPorts, State};
use rove_audio::control_adapter::{Adapter, ControlKind};
use rove_core::{Parameter, Scale};
use rove_sdk::{
    app::{Category, Control, Descriptor, Update},
    signal::SignalProcessor,
};

const fn control(kind: ControlKind, index: usize) -> Control {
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
            smoothing_ms: 0.0,
        },
        update: Update::Live,
    }
}

const fn descriptor(kind: ControlKind, controls: &'static [Control]) -> Descriptor {
    Descriptor {
        id: kind.id(),
        name: kind.name(),
        version: 1,
        category: Category::Utility,
        note_input: false,
        audio_input: false,
        controls,
    }
}

macro_rules! entry {
    ($kind:ident, $($index:literal),+ $(,)?) => {
        (ControlKind::$kind, &descriptor(ControlKind::$kind, &[$(control(ControlKind::$kind, $index)),+]))
    };
}

static ENTRIES: &[(ControlKind, &Descriptor)] = &[
    entry!(Metro, 0),
    entry!(Divider, 0, 1),
    entry!(Euclid, 0, 1, 2),
    entry!(Timed, 0),
    entry!(Probability, 0),
    entry!(RandomHold, 0),
    entry!(Line, 0, 1),
    entry!(Jitter, 0, 1, 2),
    entry!(Counter, 0),
    entry!(Rungler, 0),
    entry!(Sequence, 0, 1),
    entry!(Ahr, 0, 1, 2),
    entry!(ExpAhr, 0, 1, 2),
    entry!(Swing, 0, 1),
    entry!(Pattern, 0, 1),
    entry!(KastleSeq, 0, 1),
    entry!(Traversal, 0, 1, 2),
    entry!(RandomArp, 0),
    entry!(Threshold, 0, 1),
    entry!(Switch, 0),
    entry!(Increment, 0),
    entry!(Glide, 0, 1),
    entry!(Curve, 0, 1),
    entry!(Track, 0),
    entry!(Smooth, 0, 1),
    entry!(Quantize, 0, 1, 2),
    entry!(Deadband, 0, 1),
    entry!(DualHold, 0),
    entry!(GateEdges, 0),
    entry!(DustPulse, 0, 1),
];

fn factory(state: &State) -> Option<Box<dyn SignalProcessor>> {
    let kind = ControlKind::from_id(state.descriptor().id)?;
    let mut adapter = Adapter::new(kind);
    for control in state.descriptor().controls {
        if !adapter.set_control(control.local_id, state.get(control.parameter.id)?) {
            return None;
        }
    }
    Some(Box::new(adapter))
}

pub fn register(registry: &mut Registry) -> Result<(), RegistryError> {
    for &(kind, descriptor) in ENTRIES {
        registry.register_signal(SignalEntry {
            descriptor,
            ports: SignalPorts {
                inputs: kind.inputs(),
                outputs: kind.outputs(),
            },
            factory,
        })?;
    }
    Ok(())
}
