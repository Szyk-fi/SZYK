//! Initial native apps registered from the verified DSP library.
use crate::registry::{Entry, Registry, RegistryError, State};
use crate::signal_apps;
use rove_audio::{reference_synth::ReferenceSynth, reverb, stereo_delay};
use rove_core::{Parameter, Scale};
use rove_sdk::{
    app::{Category, Control, Descriptor, Update},
    Processor,
};

const fn control(
    local_id: u32,
    name: &'static str,
    parameter: Parameter,
    update: Update,
) -> Control {
    Control {
        local_id,
        name,
        parameter,
        update,
    }
}

static SYNTH: Descriptor = Descriptor {
    id: "reference_poly",
    name: "Reference Poly",
    version: 1,
    category: Category::Instrument,
    note_input: true,
    audio_input: false,
    controls: &[control(
        rove_audio::reference_synth::GAIN_ID,
        "Gain",
        Parameter {
            id: "gain",
            unit: "linear",
            min: 0.0,
            max: 1.0,
            default: 0.5,
            scale: Scale::Linear,
            smoothing_ms: 5.0,
        },
        Update::Live,
    )],
};

static DELAY: Descriptor = Descriptor {
    id: "stereo_delay",
    name: "Stereo Delay",
    version: 1,
    category: Category::Effect,
    note_input: false,
    audio_input: true,
    controls: &[
        control(
            stereo_delay::TIME_MS,
            "Time",
            Parameter {
                id: "time_ms",
                unit: "ms",
                min: 1.0,
                max: 2000.0,
                default: 250.0,
                scale: Scale::Logarithmic,
                smoothing_ms: 10.0,
            },
            Update::Live,
        ),
        control(
            stereo_delay::FEEDBACK,
            "Feedback",
            Parameter {
                id: "feedback",
                unit: "linear",
                min: -0.95,
                max: 0.95,
                default: 0.35,
                scale: Scale::Linear,
                smoothing_ms: 10.0,
            },
            Update::Live,
        ),
        control(
            stereo_delay::MIX,
            "Mix",
            Parameter {
                id: "mix",
                unit: "linear",
                min: 0.0,
                max: 1.0,
                default: 0.5,
                scale: Scale::Linear,
                smoothing_ms: 10.0,
            },
            Update::Live,
        ),
    ],
};

static REVERB: Descriptor = Descriptor {
    id: "stereo_reverb",
    name: "Stereo Reverb",
    version: 1,
    category: Category::Effect,
    note_input: false,
    audio_input: true,
    controls: &[
        control(
            1,
            "Decay",
            Parameter {
                id: "decay_seconds",
                unit: "s",
                min: 0.1,
                max: 10.0,
                default: 2.5,
                scale: Scale::Logarithmic,
                smoothing_ms: 0.0,
            },
            Update::Prepare,
        ),
        control(
            2,
            "Damping",
            Parameter {
                id: "damping",
                unit: "linear",
                min: 0.0,
                max: 0.95,
                default: 0.25,
                scale: Scale::Linear,
                smoothing_ms: 0.0,
            },
            Update::Prepare,
        ),
        control(
            reverb::MIX,
            "Mix",
            Parameter {
                id: "mix",
                unit: "linear",
                min: 0.0,
                max: 1.0,
                default: 0.4,
                scale: Scale::Linear,
                smoothing_ms: 10.0,
            },
            Update::Live,
        ),
    ],
};

fn synth(state: &State) -> Option<Box<dyn Processor>> {
    Some(Box::new(ReferenceSynth::with_gain(state.get("gain")?)?))
}

fn delay(state: &State) -> Option<Box<dyn Processor>> {
    Some(Box::new(stereo_delay::StereoDelay::new(
        state.get("time_ms")?,
        state.get("feedback")?,
        state.get("mix")?,
    )?))
}

fn reverb(state: &State) -> Option<Box<dyn Processor>> {
    Some(Box::new(reverb::StereoReverb::new(reverb::Settings {
        decay_seconds: state.get("decay_seconds")?,
        damping: state.get("damping")?,
        mix: state.get("mix")?,
    })))
}

pub fn registry() -> Result<Registry, RegistryError> {
    let mut registry = Registry::default();
    for entry in [
        Entry {
            descriptor: &SYNTH,
            factory: synth,
        },
        Entry {
            descriptor: &DELAY,
            factory: delay,
        },
        Entry {
            descriptor: &REVERB,
            factory: reverb,
        },
    ] {
        registry.register(entry)?;
    }
    signal_apps::register(&mut registry)?;
    crate::braids_app::register(&mut registry)?;
    crate::quad_ramp_app::register(&mut registry)?;
    crate::classic_tide_app::register(&mut registry)?;
    crate::streams_app::register(&mut registry)?;
    crate::yarns_app::register(&mut registry)?;
    crate::digital_texture_app::register(&mut registry)?;
    crate::ladder_app::register(&mut registry)?;
    crate::looper_app::register(&mut registry)?;
    crate::dj_app::register(&mut registry)?;
    crate::effect_adapter_app::register(&mut registry)?;
    crate::hold_lab_app::register(&mut registry)?;
    crate::clock_lens_app::register(&mut registry)?;
    crate::control_adapter_app::register(&mut registry)?;
    crate::noise_percussion_app::register(&mut registry)?;
    crate::instrument_adapter_app::register(&mut registry)?;
    crate::stages_app::register(&mut registry)?;
    crate::peaks_app::register(&mut registry)?;
    crate::frames_app::register(&mut registry)?;
    crate::marbles_app::register(&mut registry)?;
    crate::program_app::register(&mut registry)?;
    crate::patch_app::register(&mut registry)?;
    crate::foundry_app::register(&mut registry)?;
    crate::foundry_lanes_app::register(&mut registry)?;
    crate::foundry_spatial_app::register(&mut registry)?;
    crate::fm_app::register(&mut registry)?;
    crate::modal_app::register(&mut registry)?;
    crate::rings_app::register(&mut registry)?;
    crate::elements_app::register(&mut registry)?;
    crate::texture_app::register(&mut registry)?;
    crate::grain_app::register(&mut registry)?;
    crate::cross_mod_app::register(&mut registry)?;
    crate::phase_app::register(&mut registry)?;
    crate::plaits_va_app::register(&mut registry)?;
    crate::string_app::register(&mut registry)?;
    crate::spectral_app::register(&mut registry)?;
    crate::morph_app::register(&mut registry)?;
    Ok(registry)
}
