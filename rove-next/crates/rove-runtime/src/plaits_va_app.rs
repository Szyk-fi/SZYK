//! Trusted runtime registration of the Plaits VA-derived instrument.
use crate::registry::{Entry, Registry, RegistryError, State};
use rove_audio::plaits_va::{Instrument, Model, BOUNDS, GAIN, HARMONICS, MORPH, TIMBRE};
use rove_core::{Parameter, Scale};
use rove_sdk::{
    app::{Category, Control, Descriptor, Update},
    Processor,
};

pub const ID: &str = "plaits_va";
pub const FM_ID: &str = "plaits_fm";
pub const PD_ID: &str = "plaits_pd";
pub const WS_ID: &str = "plaits_ws";
pub const ADD_ID: &str = "plaits_additive";
pub const GRAIN_ID: &str = "plaits_grain";
pub const WT_ID: &str = "plaits_wavetable";
pub const CHORD_ID: &str = "plaits_chord";
pub const STRINGS_ID: &str = "plaits_string_machine";
pub const CHIP_ID: &str = "plaits_chiptune";
pub const MODAL_ID: &str = "plaits_modal";
pub const PHYSICAL_STRING_ID: &str = "plaits_string";
pub const BASS_DRUM_ID: &str = "plaits_bass_drum";
pub const TERRAIN_ID: &str = "plaits_terrain";
pub const SPEECH_ID: &str = "plaits_speech";
pub const SIX_TEXTURE_ID: &str = "plaits_six_texture";
pub const SIX_KEYS_ID: &str = "plaits_six_keys";
pub const SIX_BASS_ID: &str = "plaits_six_bass";
pub const VCF_ID: &str = "plaits_vcf";
pub const HAT_ID: &str = "plaits_hi_hat";
pub const SNARE_ID: &str = "plaits_snare_drum";
pub const PARTICLE_ID: &str = "plaits_particle";
pub const NOISE_ID: &str = "plaits_noise";
pub const SWARM_ID: &str = "plaits_swarm";

const fn control(local_id: u32, id: &'static str, name: &'static str) -> Control {
    let (min, max, default) = BOUNDS[local_id as usize];
    Control {
        local_id,
        name,
        parameter: Parameter {
            id,
            unit: "linear",
            min,
            max,
            default,
            scale: Scale::Linear,
            smoothing_ms: 5.0,
        },
        update: Update::Live,
    }
}

const fn descriptor(id: &'static str, name: &'static str, controls: &'static [Control]) -> Descriptor {
    Descriptor {
        id,
        name,
        version: 1,
        category: Category::Instrument,
        note_input: true,
        audio_input: false,
        controls,
    }
}

static DESCRIPTOR: Descriptor = descriptor(ID, "ROVE Analog", &[
    control(GAIN, "gain", "Gain"),
    control(HARMONICS, "harmonics", "Harmonics"),
    control(TIMBRE, "timbre", "Timbre"),
    control(MORPH, "morph", "Morph"),
]);

static FM: Descriptor = descriptor(FM_ID, "ROVE Feedback FM", &[
    control(GAIN, "gain", "Gain"),
    control(HARMONICS, "harmonics", "Ratio"),
    control(TIMBRE, "timbre", "FM Amount"),
    control(MORPH, "morph", "Feedback"),
]);

static PD: Descriptor = descriptor(PD_ID, "ROVE Phase Warp", &[
    control(GAIN, "gain", "Gain"),
    control(HARMONICS, "harmonics", "Ratio"),
    control(TIMBRE, "timbre", "Distortion"),
    control(MORPH, "morph", "Asymmetry"),
]);

static WS: Descriptor = descriptor(WS_ID, "ROVE Wavefold", &[
    control(GAIN, "gain", "Gain"),
    control(HARMONICS, "harmonics", "Transfer Curve"),
    control(TIMBRE, "timbre", "Fold Amount"),
    control(MORPH, "morph", "Slope"),
]);

static ADD: Descriptor = descriptor(ADD_ID, "ROVE Partials", &[
    control(GAIN, "gain", "Gain"),
    control(HARMONICS, "harmonics", "Harmonic Peaks"),
    control(TIMBRE, "timbre", "Centroid"),
    control(MORPH, "morph", "Spectral Slope"),
]);

static GRAIN: Descriptor = descriptor(GRAIN_ID, "ROVE Grainlets", &[
    control(GAIN, "gain", "Gain"),
    control(HARMONICS, "harmonics", "Formant Ratio"),
    control(TIMBRE, "timbre", "Formant Frequency"),
    control(MORPH, "morph", "Grain Shape"),
]);

static WT: Descriptor = descriptor(WT_ID, "ROVE Wave Atlas", &[
    control(GAIN, "gain", "Gain"),
    control(HARMONICS, "harmonics", "Bank Z"),
    control(TIMBRE, "timbre", "Wave X"),
    control(MORPH, "morph", "Wave Y"),
]);

static CHORD: Descriptor = descriptor(CHORD_ID, "ROVE Chord", &[
    control(GAIN, "gain", "Gain"),
    control(HARMONICS, "harmonics", "Chord"),
    control(TIMBRE, "timbre", "Inversion"),
    control(MORPH, "morph", "Registration / Wave"),
]);

static STRINGS: Descriptor = descriptor(STRINGS_ID, "ROVE String Machine", &[
    control(GAIN, "gain", "Gain"),
    control(HARMONICS, "harmonics", "Chord"),
    control(TIMBRE, "timbre", "Filter / Ensemble"),
    control(MORPH, "morph", "Registration"),
]);

static CHIP: Descriptor = descriptor(CHIP_ID, "ROVE Chiptune", &[
    control(GAIN, "gain", "Gain"),
    control(HARMONICS, "harmonics", "Chord"),
    control(TIMBRE, "timbre", "Inversion"),
    control(MORPH, "morph", "Pulse Shape"),
]);

static SWARM: Descriptor = descriptor(SWARM_ID, "ROVE Swarm", &[
    control(GAIN, "gain", "Gain"),
    control(HARMONICS, "harmonics", "Spread"),
    control(TIMBRE, "timbre", "Density"),
    control(MORPH, "morph", "Grain Size"),
]);

static NOISE: Descriptor = descriptor(NOISE_ID, "ROVE Noise", &[
    control(GAIN, "gain", "Gain"),
    control(HARMONICS, "harmonics", "Filter Mode"),
    control(TIMBRE, "timbre", "Clock Rate"),
    control(MORPH, "morph", "Resonance"),
]);

static PARTICLE: Descriptor = descriptor(PARTICLE_ID, "ROVE Particles", &[
    control(GAIN, "gain", "Gain"),
    control(HARMONICS, "harmonics", "Spread"),
    control(TIMBRE, "timbre", "Density"),
    control(MORPH, "morph", "Diffusion / Q"),
]);

static MODAL: Descriptor = descriptor(MODAL_ID, "ROVE Resonator", &[
    control(GAIN, "gain", "Gain"),
    control(HARMONICS, "harmonics", "Structure"),
    control(TIMBRE, "timbre", "Brightness"),
    control(MORPH, "morph", "Damping"),
]);

static PHYSICAL_STRING: Descriptor = descriptor(PHYSICAL_STRING_ID, "ROVE String Resonator", &[
    control(GAIN, "gain", "Gain"),
    control(HARMONICS, "harmonics", "Bridge / Dispersion"),
    control(TIMBRE, "timbre", "Brightness"),
    control(MORPH, "morph", "Damping"),
]);

static BASS_DRUM: Descriptor = descriptor(BASS_DRUM_ID, "ROVE Bass Drum", &[
    control(GAIN, "gain", "Gain"),
    control(HARMONICS, "harmonics", "FM / Drive"),
    control(TIMBRE, "timbre", "Tone"),
    control(MORPH, "morph", "Decay"),
]);

static SNARE: Descriptor = descriptor(SNARE_ID, "ROVE Snare Drum", &[
    control(GAIN, "gain", "Gain"),
    control(HARMONICS, "harmonics", "Snappy"),
    control(TIMBRE, "timbre", "Tone / FM"),
    control(MORPH, "morph", "Decay"),
]);

static HAT: Descriptor = descriptor(HAT_ID, "ROVE Hi-Hat", &[
    control(GAIN, "gain", "Gain"),
    control(HARMONICS, "harmonics", "Noise"),
    control(TIMBRE, "timbre", "Metal Tone"),
    control(MORPH, "morph", "Decay"),
]);

static VCF: Descriptor = descriptor(VCF_ID, "ROVE Analog VCF", &[
    control(GAIN, "gain", "Gain"),
    control(HARMONICS, "harmonics", "Resonance / Slope"),
    control(TIMBRE, "timbre", "Cutoff"),
    control(MORPH, "morph", "Wave / Sub"),
]);

static TERRAIN: Descriptor = descriptor(TERRAIN_ID, "ROVE Wave Terrain", &[
    control(GAIN, "gain", "Gain"),
    control(HARMONICS, "harmonics", "Terrain"),
    control(TIMBRE, "timbre", "Radius"),
    control(MORPH, "morph", "Offset"),
]);

static SPEECH: Descriptor = descriptor(
    SPEECH_ID,
    "ROVE Phonemes",
    &[
        control(GAIN, "gain", "Gain"),
        control(HARMONICS, "harmonics", "Speech Model"),
        control(TIMBRE, "timbre", "Vocal Register"),
        control(MORPH, "morph", "Phoneme"),
    ],
);

static SIX_BASS: Descriptor = descriptor(
    SIX_BASS_ID,
    "ROVE FM Bass",
    &[
        control(GAIN, "gain", "Gain"),
        control(HARMONICS, "harmonics", "Patch (Next Note)"),
        control(TIMBRE, "timbre", "Brightness"),
        control(MORPH, "morph", "Envelope Time"),
    ],
);

static SIX_KEYS: Descriptor = descriptor(
    SIX_KEYS_ID,
    "ROVE FM Keys",
    &[
        control(GAIN, "gain", "Gain"),
        control(HARMONICS, "harmonics", "Patch (Next Note)"),
        control(TIMBRE, "timbre", "Brightness"),
        control(MORPH, "morph", "Envelope Time"),
    ],
);

static SIX_TEXTURE: Descriptor = descriptor(
    SIX_TEXTURE_ID,
    "ROVE FM Texture",
    &[
        control(GAIN, "gain", "Gain"),
        control(HARMONICS, "harmonics", "Patch (Next Note)"),
        control(TIMBRE, "timbre", "Brightness"),
        control(MORPH, "morph", "Envelope Time"),
    ],
);

pub(crate) fn model_for_id(id: &str) -> Option<Model> {
    Some(match id {
        ID => Model::Analog,
        FM_ID => Model::FeedbackFm,
        PD_ID => Model::PhaseDistortion,
        WS_ID => Model::Waveshaping,
        ADD_ID => Model::Additive,
        GRAIN_ID => Model::Grain,
        WT_ID => Model::Wavetable,
        CHORD_ID => Model::Chord,
        STRINGS_ID => Model::StringMachine,
        CHIP_ID => Model::Chiptune,
        PARTICLE_ID => Model::Particles,
        NOISE_ID => Model::Noise,
        SWARM_ID => Model::Swarm,
        MODAL_ID => Model::Modal,
        PHYSICAL_STRING_ID => Model::PhysicalString,
        BASS_DRUM_ID => Model::BassDrum,
        TERRAIN_ID => Model::WaveTerrain,
        SPEECH_ID => Model::Speech,
        SIX_TEXTURE_ID => Model::SixOpTexture,
        SIX_KEYS_ID => Model::SixOpKeys,
        SIX_BASS_ID => Model::SixOpBass,
        VCF_ID => Model::AnalogVcf,
        HAT_ID => Model::HiHat,
        SNARE_ID => Model::SnareDrum,
        _ => return None,
    })
}

fn factory(state: &State) -> Option<Box<dyn Processor>> {
    let mut synth = Instrument::with_model(model_for_id(state.descriptor().id)?);
    if let Some(bank) = state.bank_source() {
        let accepted = if let Some(kind) = crate::wave_asset::Kind::for_engine(state.descriptor().id) {
            kind.apply(&mut synth, bank).is_some()
        } else if crate::speech_word::supports(state.descriptor().id) {
            synth.set_speech_word(&crate::speech_word::decode(bank)?)
        } else {
            synth.set_fm_bank(&crate::fm_bank::decode(bank)?)
        };
        if !accepted {
            return None;
        }
    }
    for control in state.descriptor().controls {
        if !synth.set_parameter(control.local_id, state.get(control.parameter.id)?) {
            return None;
        }
    }
    Some(Box::new(synth))
}

pub fn register(registry: &mut Registry) -> Result<(), RegistryError> {
    for descriptor in [
        &DESCRIPTOR, &FM, &PD, &WS, &ADD, &GRAIN, &WT, &CHORD, &STRINGS, &CHIP, &SWARM,
        &NOISE, &PARTICLE, &MODAL, &PHYSICAL_STRING, &BASS_DRUM, &SNARE, &HAT, &VCF,
        &TERRAIN, &SPEECH, &SIX_BASS, &SIX_KEYS, &SIX_TEXTURE,
    ] {
        registry.register(Entry {
            descriptor,
            factory,
        })?;
    }
    Ok(())
}
