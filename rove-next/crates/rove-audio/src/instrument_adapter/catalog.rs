//! Shared native instrument metadata.
#[derive(Clone, Copy)]
pub struct Spec {
    pub id: &'static str,
    pub name: &'static str,
    pub min: f32,
    pub max: f32,
    pub default: f32,
    pub unit: &'static str,
}

const fn spec(
    id: &'static str,
    name: &'static str,
    min: f32,
    max: f32,
    default: f32,
    unit: &'static str,
) -> Spec {
    Spec {
        id,
        name,
        min,
        max,
        default,
        unit,
    }
}

macro_rules! define {
    ($($kind:ident, $id:literal, $name:literal, [$($spec:expr),+ $(,)?];)+) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum InstrumentKind { $($kind,)+ }
        impl InstrumentKind {
            pub const ALL: &'static [Self] = &[$(Self::$kind,)+];
            pub const fn id(self) -> &'static str {
                match self { $(Self::$kind => $id,)+ }
            }
            pub const fn name(self) -> &'static str {
                match self { $(Self::$kind => $name,)+ }
            }
            pub const fn specs(self) -> &'static [Spec] {
                match self {
                    $(Self::$kind => {
                        const SPECS: &[Spec] = &[$($spec,)+];
                        SPECS
                    },)+
                }
            }
            pub fn from_id(id: &str) -> Option<Self> {
                Self::ALL.iter().copied().find(|kind| kind.id() == id)
            }
        }
    };
}

define! {
    Additive, "harmonic_bank", "Harmonic Bank", [
        spec("gain", "Gain", 0.0, 1.0, 0.6, "linear"),
        spec("color", "Color (next note)", 0.0, 1.0, 0.5, "linear"),
        spec("shape", "Shape (next note)", 0.0, 1.0, 0.5, "linear"),
    ];
    Fm, "sndkit_fm_pair", "Sndkit FM Pair", [
        spec("gain", "Gain", 0.0, 1.0, 0.6, "linear"),
        spec("index", "FM index (next note)", 0.0, 8.0, 1.5, "linear"),
        spec("ratio", "Modulator ratio (next note)", 0.5, 4.0, 2.0, "linear"),
    ];
    Wavetable, "floating_wavetable", "Floating Wavetable", [
        spec("gain", "Gain", 0.0, 1.0, 0.6, "linear"),
        spec("color", "Color (next note)", 0.0, 1.0, 0.5, "linear"),
        spec("shape", "Shape (next note)", 0.0, 1.0, 0.5, "linear"),
    ];
    Glottis, "glottal_voice", "Glottal Voice", [
        spec("gain", "Gain", 0.0, 1.0, 0.6, "linear"),
        spec("color", "Color (next note)", 0.0, 1.0, 0.5, "linear"),
        spec("shape", "Shape (next note)", 0.0, 1.0, 0.5, "linear"),
    ];
    Tract, "oral_voice", "Oral Voice", [
        spec("gain", "Gain", 0.0, 1.0, 0.6, "linear"),
        spec("color", "Color (next note)", 0.0, 1.0, 0.5, "linear"),
        spec("shape", "Shape (next note)", 0.0, 1.0, 0.5, "linear"),
    ];
    Shaker, "collision_shaker", "Collision Shaker", [
        spec("gain", "Gain", 0.0, 1.0, 0.6, "linear"),
        spec("color", "Color (next note)", 0.0, 1.0, 0.5, "linear"),
        spec("shape", "Shape (next note)", 0.0, 1.0, 0.5, "linear"),
    ];
    Membrane, "struck_membrane", "Struck Membrane", [
        spec("gain", "Gain", 0.0, 1.0, 0.6, "linear"),
        spec("color", "Color (next note)", 0.0, 1.0, 0.5, "linear"),
        spec("shape", "Shape (next note)", 0.0, 1.0, 0.5, "linear"),
    ];
    Metal, "struck_metal_bar", "Struck Metal Bar", [
        spec("gain", "Gain", 0.0, 1.0, 0.6, "linear"),
        spec("color", "Color (next note)", 0.0, 1.0, 0.5, "linear"),
        spec("shape", "Shape (next note)", 0.0, 1.0, 0.5, "linear"),
    ];
    Drip, "water_drop", "Water Drop", [
        spec("gain", "Gain", 0.0, 1.0, 0.6, "linear"),
        spec("color", "Color (next note)", 0.0, 1.0, 0.5, "linear"),
        spec("shape", "Shape (next note)", 0.0, 1.0, 0.5, "linear"),
    ];
    Particle, "particle_cloud", "Particle Cloud", [
        spec("gain", "Gain", 0.0, 1.0, 0.6, "linear"),
        spec("color", "Color (next note)", 0.0, 1.0, 0.5, "linear"),
        spec("shape", "Shape (next note)", 0.0, 1.0, 0.5, "linear"),
    ];
    Bow, "bowed_string", "Bowed String", [
        spec("gain", "Gain", 0.0, 1.0, 0.6, "linear"),
        spec("speed", "Bow speed (next note)", 0.0, 1.0, 0.5, "linear"),
        spec("pressure", "Pressure / sustain (next note)", 0.0, 1.0, 0.5, "linear"),
    ];
    Reed, "reed_pipe", "Reed Pipe", [
        spec("gain", "Gain", 0.0, 1.0, 0.6, "linear"),
        spec("breath", "Breath (next note)", 0.0, 1.0, 0.5, "linear"),
        spec("stiffness", "Stiffness / sustain (next note)", 0.0, 1.0, 0.5, "linear"),
    ];
    GrainBank, "sample_grain_bank", "Sample Grain Bank", [
        spec("gain", "Gain", 0.0, 1.0, 0.6, "linear"),
        spec("color", "Source / timing (next note)", 0.0, 1.0, 0.5, "linear"),
        spec("shape", "Grain density / duration (next note)", 0.0, 1.0, 0.5, "linear"),
    ];
    LoopBank, "sample_loop_bank", "Sample Loop Bank", [
        spec("gain", "Gain", 0.0, 1.0, 0.6, "linear"),
        spec("color", "Source (next note)", 0.0, 1.0, 0.5, "linear"),
        spec("shape", "Seam overlap (next note)", 0.0, 1.0, 0.5, "linear"),
    ];
}
