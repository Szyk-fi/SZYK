//! Native control processor metadata shared with the registry.
#[derive(Clone, Copy)]
pub struct Spec {
    pub id: &'static str,
    pub name: &'static str,
    pub min: f32,
    pub max: f32,
    pub default: f32,
    pub unit: &'static str,
}

const fn spec(id: &'static str, name: &'static str, min: f32, max: f32, default: f32, unit: &'static str) -> Spec {
    Spec { id, name, min, max, default, unit }
}

macro_rules! define {
    ($($kind:ident, $id:literal, $name:literal, [$($spec:expr),+ $(,)?];)+) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum ControlKind { $($kind,)+ }

        impl ControlKind {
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
    Metro, "sndkit_metro", "Metro Clock", [
        spec("rate", "Rate (Hz)", 0.1, 50.0, 2.0, "Hz"),
    ];
    Divider, "trigger_divider", "Trigger Divider", [
        spec("division", "Division", 1.0, 32.0, 4.0, "index"),
        spec("offset", "Offset", 0.0, 31.0, 0.0, "index"),
    ];
    Euclid, "euclidean_rhythm", "Euclidean Rhythm", [
        spec("steps", "Steps", 1.0, 32.0, 16.0, "index"),
        spec("pulses", "Pulses", 0.0, 32.0, 5.0, "index"),
        spec("rotation", "Rotation", 0.0, 31.0, 0.0, "index"),
    ];
    Timed, "timed_gate", "Timed Gate", [
        spec("duration", "Duration (ms)", 1.0, 2000.0, 100.0, "ms"),
    ];
    Probability, "probability_gate", "Probability Gate", [
        spec("probability", "Probability", 0.0, 1.0, 0.5, "linear"),
    ];
    RandomHold, "trigger_random", "Triggered Random", [
        spec("amount", "Range", 0.0, 1.0, 1.0, "linear"),
    ];
    Line, "random_line", "Random Line", [
        spec("rate", "Rate (Hz)", 0.05, 30.0, 1.0, "Hz"),
        spec("amount", "Range", 0.0, 1.0, 1.0, "linear"),
    ];
    Jitter, "random_jitter", "Random Jitter", [
        spec("rate", "Maximum rate (Hz)", 0.1, 30.0, 5.0, "Hz"),
        spec("change", "Rate variation (Hz)", 0.05, 10.0, 0.5, "Hz"),
        spec("amount", "Range", 0.0, 1.0, 1.0, "linear"),
    ];
    Counter, "trigger_counter", "Trigger Counter", [
        spec("length", "Length", 2.0, 32.0, 8.0, "index"),
    ];
    Rungler, "kastle_rungler", "Kastle Rungler", [
        spec("feed", "Rotate / invert / random", 0.0, 2.0, 0.0, "index"),
    ];
    Sequence, "table_sequence", "Table Sequence", [
        spec("shuffle", "Shuffle", 0.0, 1.0, 0.0, "linear"),
        spec("amount", "Range", 0.0, 1.0, 1.0, "linear"),
    ];
    Ahr, "triggered_ahr", "Triggered AHR", [
        spec("attack", "Attack (ms)", 0.0, 2000.0, 10.0, "ms"),
        spec("hold", "Hold (ms)", 0.0, 2000.0, 50.0, "ms"),
        spec("release", "Release (ms)", 0.0, 4000.0, 200.0, "ms"),
    ];
    ExpAhr, "exponential_ahr", "Exponential AHR", [
        spec("attack", "Rise time (ms)", 1.0, 2000.0, 20.0, "ms"),
        spec("hold", "Rise duration (ms)", 1.0, 2000.0, 100.0, "ms"),
        spec("release", "Decay time (ms)", 1.0, 4000.0, 200.0, "ms"),
    ];
}
