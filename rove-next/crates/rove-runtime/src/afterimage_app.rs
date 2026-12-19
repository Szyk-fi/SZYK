//! Afterimage descriptor and trusted processor factory.
use crate::registry::{Entry, Registry, RegistryError, State};
use rove_audio::afterimage::*;
use rove_core::{Parameter, Scale};
use rove_sdk::{
    app::{Category, Control, Descriptor, Update},
    Processor,
};

pub const ID: &str = "afterimage";

const fn control(
    index: usize,
    id: &'static str,
    name: &'static str,
    unit: &'static str,
) -> Control {
    let (min, max, default) = BOUNDS[index];
    Control {
        local_id: index as u32,
        name,
        parameter: Parameter {
            id,
            unit,
            min,
            max,
            default,
            scale: Scale::Linear,
            smoothing_ms: smoothing_ms(index),
        },
        update: Update::Live,
    }
}

static CONTROLS: [Control; BOUNDS.len()] = [
    control(SCENE, "scene", "Processing scene I-XI", "index"),
    control(COLOR, "variant", "Scene variation I-IV", "index"),
    control(ACTIVITY, "activity", "Activity", "linear"),
    control(REPEATS, "repeats", "Repeats", "linear"),
    control(BPM, "bpm", "Tempo", "BPM"),
    control(DIVISION, "division", "Rate division (0-5)", "index"),
    control(SHAPE, "shape", "Grain contour", "linear"),
    control(REVERSE, "reverse", "Reverse effect", "index"),
    control(HOLD, "hold", "Hold capture", "index"),
    control(SPREAD, "spread", "Stereo spread", "linear"),
    control(MOD_DEPTH, "mod_depth", "Pitch modulation depth", "linear"),
    control(MOD_RATE, "mod_rate", "Pitch modulation rate", "Hz"),
    control(FILTER, "filter", "Low-pass cutoff", "linear"),
    control(RESONANCE, "resonance", "Filter resonance", "linear"),
    control(SPACE, "space", "Reverb blend", "linear"),
    control(ROOM, "room", "Reverb character I-IV", "index"),
    control(MIX, "mix", "Dry / wet", "linear"),
    control(
        LOOP_COMMAND,
        "loop_command",
        "Loop transport command (0-6)",
        "index",
    ),
    control(LOOP_LEVEL, "loop_level", "Loop level", "linear"),
    control(LOOP_SPEED, "loop_speed", "Continuous loop speed", "ratio"),
    control(LOOP_REVERSE, "loop_reverse", "Reverse loop", "index"),
    control(LOOP_PRE, "loop_pre", "Loop before effect", "index"),
    control(QUANTIZE, "quantize", "Beat trim", "index"),
    control(LOOP_ONLY, "loop_only", "Loop only", "index"),
    control(BYPASS, "bypass", "Bypass effect", "index"),
    control(TRAILS, "trails", "Bypass trails", "index"),
    control(
        EFFECT_LEVEL,
        "effect_level",
        "Effect output level",
        "linear",
    ),
    control(LOOP_ENABLE, "loop_enable", "Looper active", "index"),
    control(LOOP_FADE, "loop_fade", "Loop fade time", "s"),
    control(LOOP_SHAPE, "loop_shape", "Loop fade direction", "index"),
    control(LOOP_BURST, "loop_burst", "Burst mode", "index"),
    control(LOOP_ORDER, "loop_order", "Record then overdub", "index"),
    control(SPEED_MODE, "speed_mode", "Stepped speed mode", "index"),
    control(
        STEPPED_SPEED,
        "stepped_speed",
        "Stepped loop ratio (0-4)",
        "index",
    ),
];

static DESCRIPTOR: Descriptor = Descriptor {
    id: ID,
    name: "ROVE Afterimage",
    version: 1,
    category: Category::Effect,
    note_input: false,
    audio_input: true,
    controls: &CONTROLS,
};

fn factory(state: &State) -> Option<Box<dyn Processor>> {
    let mut effect = Afterimage::default();
    for control in state.descriptor().controls {
        if !effect.set_parameter(control.local_id, state.get(control.parameter.id)?) {
            return None;
        }
    }
    Some(Box::new(effect))
}

pub fn register(registry: &mut Registry) -> Result<(), RegistryError> {
    registry.register(Entry {
        descriptor: &DESCRIPTOR,
        factory,
    })
}
