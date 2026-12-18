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
    Swing, "kastle_swing", "Kastle Swing", [
        spec("position", "Humanize / swing", 0.0, 1.0, 0.75, "linear"),
        spec("rate", "Expected clock (Hz)", 0.1, 50.0, 4.0, "Hz"),
    ];
    Pattern, "kastle_pattern", "Kastle Pattern", [
        spec("length", "Length", 2.0, 64.0, 16.0, "index"),
        spec("pulses", "Pulses", 0.0, 64.0, 5.0, "index"),
    ];
    KastleSeq, "kastle_sequencer", "Kastle Sequencer", [
        spec("trigger_feed", "Trigger feed", 0.0, 2.0, 0.0, "index"),
        spec("cv_feed", "CV feed", 0.0, 2.0, 0.0, "index"),
    ];
    Traversal, "plinky_traversal", "Plinky Traversal", [
        spec("start", "Start step", 0.0, 63.0, 0.0, "index"),
        spec("length", "Loop length", 1.0, 64.0, 8.0, "index"),
        spec("direction", "Direction", 0.0, 5.0, 0.0, "index"),
    ];
    RandomArp, "plinky_random_arp", "Plinky Random Slots", [
        spec("mask", "Enabled slot bitmask", 1.0, 255.0, 255.0, "index"),
    ];
    Threshold, "cv_threshold", "CV Threshold", [
        spec("threshold", "Threshold", -1.0, 1.0, 0.0, "linear"),
        spec("mode", "Rising / falling / either", 0.0, 2.0, 0.0, "index"),
    ];
    Switch, "trigger_switch", "Trigger Switch", [
        spec("amount", "Output scale", 0.0, 1.0, 1.0, "linear"),
    ];
    Increment, "signed_increment", "Signed Increment", [
        spec("step", "Step size", 0.01, 1.0, 0.125, "linear"),
    ];
    Glide, "quantized_glide", "Quantized Glide", [
        spec("glide", "Hold fraction", 0.0, 1.0, 0.5, "linear"),
        spec("amount", "Output scale", 0.0, 1.0, 1.0, "linear"),
    ];
    Curve, "exponential_cv_map", "Exponential CV Map", [
        spec("curve", "Concave / convex blend", -1.0, 1.0, 0.0, "linear"),
        spec("amount", "Output scale", 0.0, 1.0, 1.0, "linear"),
    ];
    Track, "cv_track_hold", "CV Track and Hold", [
        spec("amount", "Output scale", 0.0, 1.0, 1.0, "linear"),
    ];
    Smooth, "cv_portamento", "CV Portamento", [
        spec("half_time", "Half time (ms)", 0.0, 2000.0, 50.0, "ms"),
        spec("amount", "Output scale", 0.0, 1.0, 1.0, "linear"),
    ];
    Quantize, "cv_step_quantizer", "CV Step Quantizer", [
        spec("steps", "Steps", 2.0, 64.0, 8.0, "index"),
        spec("hysteresis", "Hysteresis", 0.0, 0.49, 0.1, "linear"),
        spec("amount", "Output scale", 0.0, 1.0, 1.0, "linear"),
    ];
    Deadband, "cv_deadband", "CV Deadband", [
        spec("threshold", "Deadband", 0.0, 0.5, 0.05, "linear"),
        spec("amount", "Output scale", 0.0, 1.0, 1.0, "linear"),
    ];
    DualHold, "cv_dual_hold", "CV Sample and Track Hold", [
        spec("amount", "Output scale", 0.0, 1.0, 1.0, "linear"),
    ];
    GateEdges, "gate_edge_detector", "Gate Edge Detector", [
        spec("invert", "Invert gate", 0.0, 1.0, 0.0, "index"),
    ];
    DustPulse, "daisy_dust_trigger", "Daisy Dust Trigger", [
        spec("rate", "Expected rate (Hz)", 0.1, 100.0, 4.0, "Hz"),
        spec("amount", "Amplitude scale", 0.0, 1.0, 1.0, "linear"),
    ];
}
