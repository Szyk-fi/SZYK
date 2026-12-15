//! Stable schema definitions, separated from processor construction.
use super::{
    ADD_ID, BASS_DRUM_ID, CHIP_ID, CHORD_ID, FM_ID, GRAIN_ID, HAT_ID, ID, MODAL_ID, NOISE_ID,
    PARTICLE_ID, PD_ID, PHYSICAL_STRING_ID, SIX_BASS_ID, SIX_KEYS_ID, SIX_TEXTURE_ID, SNARE_ID,
    SPEECH_ID, STRINGS_ID, SWARM_ID, TERRAIN_ID, VCF_ID, WS_ID, WT_ID,
};
use rove_audio::plaits_va::{BOUNDS, GAIN, HARMONICS, MORPH, TIMBRE};
use rove_core::{Parameter, Scale};
use rove_sdk::app::{Category, Control, Descriptor, Update};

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

const fn descriptor(
    id: &'static str,
    name: &'static str,
    controls: &'static [Control],
) -> Descriptor {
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

static DESCRIPTOR: Descriptor = descriptor(
    ID,
    "ROVE Analog",
    &[
        control(GAIN, "gain", "Gain"),
        control(HARMONICS, "harmonics", "Harmonics"),
        control(TIMBRE, "timbre", "Timbre"),
        control(MORPH, "morph", "Morph"),
    ],
);

static FM: Descriptor = descriptor(
    FM_ID,
    "ROVE Feedback FM",
    &[
        control(GAIN, "gain", "Gain"),
        control(HARMONICS, "harmonics", "Ratio"),
        control(TIMBRE, "timbre", "FM Amount"),
        control(MORPH, "morph", "Feedback"),
    ],
);

static PD: Descriptor = descriptor(
    PD_ID,
    "ROVE Phase Warp",
    &[
        control(GAIN, "gain", "Gain"),
        control(HARMONICS, "harmonics", "Ratio"),
        control(TIMBRE, "timbre", "Distortion"),
        control(MORPH, "morph", "Asymmetry"),
    ],
);

static WS: Descriptor = descriptor(
    WS_ID,
    "ROVE Wavefold",
    &[
        control(GAIN, "gain", "Gain"),
        control(HARMONICS, "harmonics", "Transfer Curve"),
        control(TIMBRE, "timbre", "Fold Amount"),
        control(MORPH, "morph", "Slope"),
    ],
);

static ADD: Descriptor = descriptor(
    ADD_ID,
    "ROVE Partials",
    &[
        control(GAIN, "gain", "Gain"),
        control(HARMONICS, "harmonics", "Harmonic Peaks"),
        control(TIMBRE, "timbre", "Centroid"),
        control(MORPH, "morph", "Spectral Slope"),
    ],
);

static GRAIN: Descriptor = descriptor(
    GRAIN_ID,
    "ROVE Grainlets",
    &[
        control(GAIN, "gain", "Gain"),
        control(HARMONICS, "harmonics", "Formant Ratio"),
        control(TIMBRE, "timbre", "Formant Frequency"),
        control(MORPH, "morph", "Grain Shape"),
    ],
);

static WT: Descriptor = descriptor(
    WT_ID,
    "ROVE Wave Atlas",
    &[
        control(GAIN, "gain", "Gain"),
        control(HARMONICS, "harmonics", "Bank Z"),
        control(TIMBRE, "timbre", "Wave X"),
        control(MORPH, "morph", "Wave Y"),
    ],
);

static CHORD: Descriptor = descriptor(
    CHORD_ID,
    "ROVE Chord",
    &[
        control(GAIN, "gain", "Gain"),
        control(HARMONICS, "harmonics", "Chord"),
        control(TIMBRE, "timbre", "Inversion"),
        control(MORPH, "morph", "Registration / Wave"),
    ],
);

static STRINGS: Descriptor = descriptor(
    STRINGS_ID,
    "ROVE String Machine",
    &[
        control(GAIN, "gain", "Gain"),
        control(HARMONICS, "harmonics", "Chord"),
        control(TIMBRE, "timbre", "Filter / Ensemble"),
        control(MORPH, "morph", "Registration"),
    ],
);

static CHIP: Descriptor = descriptor(
    CHIP_ID,
    "ROVE Chiptune",
    &[
        control(GAIN, "gain", "Gain"),
        control(HARMONICS, "harmonics", "Chord"),
        control(TIMBRE, "timbre", "Inversion"),
        control(MORPH, "morph", "Pulse Shape"),
    ],
);

static SWARM: Descriptor = descriptor(
    SWARM_ID,
    "ROVE Swarm",
    &[
        control(GAIN, "gain", "Gain"),
        control(HARMONICS, "harmonics", "Spread"),
        control(TIMBRE, "timbre", "Density"),
        control(MORPH, "morph", "Grain Size"),
    ],
);

static NOISE: Descriptor = descriptor(
    NOISE_ID,
    "ROVE Noise",
    &[
        control(GAIN, "gain", "Gain"),
        control(HARMONICS, "harmonics", "Filter Mode"),
        control(TIMBRE, "timbre", "Clock Rate"),
        control(MORPH, "morph", "Resonance"),
    ],
);

static PARTICLE: Descriptor = descriptor(
    PARTICLE_ID,
    "ROVE Particles",
    &[
        control(GAIN, "gain", "Gain"),
        control(HARMONICS, "harmonics", "Spread"),
        control(TIMBRE, "timbre", "Density"),
        control(MORPH, "morph", "Diffusion / Q"),
    ],
);

static MODAL: Descriptor = descriptor(
    MODAL_ID,
    "ROVE Resonator",
    &[
        control(GAIN, "gain", "Gain"),
        control(HARMONICS, "harmonics", "Structure"),
        control(TIMBRE, "timbre", "Brightness"),
        control(MORPH, "morph", "Damping"),
    ],
);

static PHYSICAL_STRING: Descriptor = descriptor(
    PHYSICAL_STRING_ID,
    "ROVE String Resonator",
    &[
        control(GAIN, "gain", "Gain"),
        control(HARMONICS, "harmonics", "Bridge / Dispersion"),
        control(TIMBRE, "timbre", "Brightness"),
        control(MORPH, "morph", "Damping"),
    ],
);

static BASS_DRUM: Descriptor = descriptor(
    BASS_DRUM_ID,
    "ROVE Bass Drum",
    &[
        control(GAIN, "gain", "Gain"),
        control(HARMONICS, "harmonics", "FM / Drive"),
        control(TIMBRE, "timbre", "Tone"),
        control(MORPH, "morph", "Decay"),
    ],
);

static SNARE: Descriptor = descriptor(
    SNARE_ID,
    "ROVE Snare Drum",
    &[
        control(GAIN, "gain", "Gain"),
        control(HARMONICS, "harmonics", "Snappy"),
        control(TIMBRE, "timbre", "Tone / FM"),
        control(MORPH, "morph", "Decay"),
    ],
);

static HAT: Descriptor = descriptor(
    HAT_ID,
    "ROVE Hi-Hat",
    &[
        control(GAIN, "gain", "Gain"),
        control(HARMONICS, "harmonics", "Noise"),
        control(TIMBRE, "timbre", "Metal Tone"),
        control(MORPH, "morph", "Decay"),
    ],
);

static VCF: Descriptor = descriptor(
    VCF_ID,
    "ROVE Analog VCF",
    &[
        control(GAIN, "gain", "Gain"),
        control(HARMONICS, "harmonics", "Resonance / Slope"),
        control(TIMBRE, "timbre", "Cutoff"),
        control(MORPH, "morph", "Wave / Sub"),
    ],
);

static TERRAIN: Descriptor = descriptor(
    TERRAIN_ID,
    "ROVE Wave Terrain",
    &[
        control(GAIN, "gain", "Gain"),
        control(HARMONICS, "harmonics", "Terrain"),
        control(TIMBRE, "timbre", "Radius"),
        control(MORPH, "morph", "Offset"),
    ],
);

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

pub(super) static ALL: [&Descriptor; 24] = [
    &DESCRIPTOR,
    &FM,
    &PD,
    &WS,
    &ADD,
    &GRAIN,
    &WT,
    &CHORD,
    &STRINGS,
    &CHIP,
    &SWARM,
    &NOISE,
    &PARTICLE,
    &MODAL,
    &PHYSICAL_STRING,
    &BASS_DRUM,
    &SNARE,
    &HAT,
    &VCF,
    &TERRAIN,
    &SPEECH,
    &SIX_BASS,
    &SIX_KEYS,
    &SIX_TEXTURE,
];
