//! Trusted registry entries for the shared native stereo effect adapter.
use crate::registry::{Entry, Registry, RegistryError, State};
use rove_audio::effect_adapter::{Adapter, Effect};
use rove_core::{Parameter, Scale};
use rove_sdk::{
    app::{Category, Control, Descriptor, Update},
    Processor,
};

const fn control(effect: Effect, index: usize, unit: &'static str) -> Control {
    let spec = effect.specs()[index];
    Control {
        local_id: index as u32,
        name: spec.name,
        parameter: Parameter {
            id: spec.id,
            unit,
            min: spec.min,
            max: spec.max,
            default: spec.default,
            scale: Scale::Linear,
            smoothing_ms: 5.0,
        },
        update: Update::Live,
    }
}

const fn descriptor(
    id: &'static str,
    name: &'static str,
    controls: &'static [Control],
) -> Descriptor {
    Descriptor {
        id,
        name,
        version: 1,
        category: Category::Effect,
        note_input: false,
        audio_input: true,
        controls,
    }
}

static WIDTH: Descriptor = descriptor(
    "stereo_width",
    "Stereo Width",
    &[control(Effect::Width, 0, "linear")],
);
static CROSSFEED: Descriptor = descriptor(
    "stereo_crossfeed",
    "Stereo Crossfeed",
    &[
        control(Effect::Crossfeed, 0, "Hz"),
        control(Effect::Crossfeed, 1, "linear"),
    ],
);
static TRANSIENT: Descriptor = descriptor(
    "transient_shaper",
    "Transient Shaper",
    &[
        control(Effect::Transient, 0, "linear"),
        control(Effect::Transient, 1, "linear"),
    ],
);
static EXCITER: Descriptor = descriptor(
    "harmonic_exciter",
    "Harmonic Exciter",
    &[
        control(Effect::Exciter, 0, "Hz"),
        control(Effect::Exciter, 1, "linear"),
        control(Effect::Exciter, 2, "linear"),
        control(Effect::Exciter, 3, "linear"),
    ],
);

static MORPH: Descriptor = descriptor(
    "morph_filter",
    "Morph Filter",
    &[
        control(Effect::MorphFilter, 0, "Hz"),
        control(Effect::MorphFilter, 1, "linear"),
        control(Effect::MorphFilter, 2, "linear"),
        control(Effect::MorphFilter, 3, "linear"),
    ],
);
static GATE: Descriptor = descriptor(
    "noise_gate",
    "Noise Gate",
    &[
        control(Effect::Gate, 0, "linear"),
        control(Effect::Gate, 1, "linear"),
        control(Effect::Gate, 2, "ms"),
        control(Effect::Gate, 3, "linear"),
    ],
);
static EXPANDER: Descriptor = descriptor(
    "downward_expander",
    "Downward Expander",
    &[
        control(Effect::Expander, 0, "linear"),
        control(Effect::Expander, 1, "linear"),
        control(Effect::Expander, 2, "linear"),
        control(Effect::Expander, 3, "ms"),
    ],
);

static THREE_BAND: Descriptor = descriptor(
    "three_band_eq",
    "Three-band EQ",
    &[
        control(Effect::ThreeBand, 0, "linear"),
        control(Effect::ThreeBand, 1, "linear"),
        control(Effect::ThreeBand, 2, "linear"),
        control(Effect::ThreeBand, 3, "linear"),
    ],
);

static MULTIBAND_COMP: Descriptor = descriptor(
    "multiband_compressor",
    "Multiband Compressor",
    &[
        control(Effect::MultibandCompressor, 0, "linear"),
        control(Effect::MultibandCompressor, 1, "linear"),
        control(Effect::MultibandCompressor, 2, "linear"),
        control(Effect::MultibandCompressor, 3, "linear"),
    ],
);

static MULTIBAND_EXP: Descriptor = descriptor(
    "multiband_expander",
    "Multiband Expander",
    &[
        control(Effect::MultibandExpander, 0, "linear"),
        control(Effect::MultibandExpander, 1, "linear"),
        control(Effect::MultibandExpander, 2, "linear"),
        control(Effect::MultibandExpander, 3, "linear"),
    ],
);

fn factory(state: &State) -> Option<Box<dyn Processor>> {
    let effect = match state.descriptor().id {
        "stereo_width" => Effect::Width,
        "stereo_crossfeed" => Effect::Crossfeed,
        "transient_shaper" => Effect::Transient,
        "harmonic_exciter" => Effect::Exciter,
        "morph_filter" => Effect::MorphFilter,
        "noise_gate" => Effect::Gate,
        "downward_expander" => Effect::Expander,
        "three_band_eq" => Effect::ThreeBand,
        "multiband_compressor" => Effect::MultibandCompressor,
        "multiband_expander" => Effect::MultibandExpander,
        _ => return None,
    };
    let mut adapter = Adapter::new(effect);
    for control in state.descriptor().controls {
        if !adapter.set_parameter(control.local_id, state.get(control.parameter.id)?) {
            return None;
        }
    }
    Some(Box::new(adapter))
}

pub fn register(registry: &mut Registry) -> Result<(), RegistryError> {
    for descriptor in [
        &WIDTH,
        &CROSSFEED,
        &TRANSIENT,
        &EXCITER,
        &MORPH,
        &GATE,
        &EXPANDER,
        &THREE_BAND,
        &MULTIBAND_COMP,
        &MULTIBAND_EXP,
    ] {
        registry.register(Entry {
            descriptor,
            factory,
        })?;
    }
    Ok(())
}
