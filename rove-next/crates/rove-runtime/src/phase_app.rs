//! Trusted native phase-distortion instrument.
use crate::registry::{Entry, Registry, RegistryError, State};
use rove_audio::phase_instrument::{
    PhaseInstrument, ATTACK, BOUNDS, FOLD, GAIN, PM, RATIO, RELEASE, SHAPE, SPREAD,
};
use rove_core::{Parameter, Scale};
use rove_sdk::{
    app::{Category, Control, Descriptor, Update},
    Processor,
};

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
            scale: Scale::Linear,
            smoothing_ms: if matches!(local_id, ATTACK | RELEASE) {
                0.0
            } else {
                5.0
            },
        },
        update: Update::Live,
    }
}

static DESCRIPTOR: Descriptor = Descriptor {
    id: "phase_instrument",
    name: "ROVE Phase",
    version: 1,
    category: Category::Instrument,
    note_input: true,
    audio_input: false,
    controls: &[
        control(GAIN, "gain", "Gain", "linear"),
        control(SHAPE, "shape", "Phase Shape", "linear"),
        control(PM, "pm", "Phase Modulation", "linear"),
        control(RATIO, "ratio", "Modulator Ratio", "ratio"),
        control(FOLD, "fold", "Wavefold", "linear"),
        control(ATTACK, "attack", "Attack (new notes)", "ms"),
        control(RELEASE, "release", "Release (new notes)", "ms"),
        control(SPREAD, "spread", "Stereo Spread", "linear"),
    ],
};

fn factory(state: &State) -> Option<Box<dyn Processor>> {
    let mut synth = PhaseInstrument::default();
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
