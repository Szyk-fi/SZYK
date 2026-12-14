//! Spatial kit extension; earlier engine IDs and control schemas unchanged.
use crate::{
    foundry_lanes_app::{read_lanes, LANE_CONTROLS},
    registry::{Entry, Registry, RegistryError, State},
};
use rove_audio::foundry::{kit, space};
use rove_core::{Parameter, Scale};
use rove_sdk::{
    app::{Category, Control, Descriptor, Update},
    Processor,
};

const fn control(
    id: u32,
    key: &'static str,
    name: &'static str,
    default: f32,
    update: Update,
) -> Control {
    Control {
        local_id: id,
        name,
        parameter: Parameter {
            id: key,
            unit: "linear",
            min: 0.0,
            max: 1.0,
            default,
            scale: Scale::Linear,
            smoothing_ms: if matches!(update, Update::Live) {
                5.0
            } else {
                0.0
            },
        },
        update,
    }
}

const EXTRA: [Control; 22] = [
    control(200, "l1_send", "L1 Room Send", 0.0, Update::Live),
    control(201, "l1_reso", "L1 Resonator Send", 0.0, Update::Live),
    control(202, "l2_send", "L2 Room Send", 0.0, Update::Live),
    control(203, "l2_reso", "L2 Resonator Send", 0.0, Update::Live),
    control(204, "l3_send", "L3 Room Send", 0.0, Update::Live),
    control(205, "l3_reso", "L3 Resonator Send", 0.0, Update::Live),
    control(206, "l4_send", "L4 Room Send", 0.0, Update::Live),
    control(207, "l4_reso", "L4 Resonator Send", 0.0, Update::Live),
    control(208, "l5_send", "L5 Room Send", 0.0, Update::Live),
    control(209, "l5_reso", "L5 Resonator Send", 0.0, Update::Live),
    control(210, "l6_send", "L6 Room Send", 0.0, Update::Live),
    control(211, "l6_reso", "L6 Resonator Send", 0.0, Update::Live),
    control(212, "l7_send", "L7 Room Send", 0.0, Update::Live),
    control(213, "l7_reso", "L7 Resonator Send", 0.0, Update::Live),
    control(214, "l8_send", "L8 Room Send", 0.0, Update::Live),
    control(215, "l8_reso", "L8 Resonator Send", 0.0, Update::Live),
    control(space::ROOM, "room", "Room Size", 0.5, Update::Prepare),
    control(space::DECAY, "decay", "Room Decay", 0.4, Update::Prepare),
    control(space::TONE, "tone", "Room Tone", 0.5, Update::Prepare),
    control(space::RETURN, "space", "Room Return", 0.3, Update::Prepare),
    control(
        space::PITCH,
        "reso_pitch",
        "Resonator Pitch",
        0.5,
        Update::Prepare,
    ),
    control(
        space::FEEDBACK,
        "reso_fb",
        "Resonator Feedback",
        0.3,
        Update::Prepare,
    ),
];

const fn combine() -> [Control; 103] {
    let mut result = [EXTRA[0]; 103];
    let mut i = 0;
    while i < 81 {
        result[i] = LANE_CONTROLS[i];
        i += 1;
    }
    let mut j = 0;
    while j < EXTRA.len() {
        result[i + j] = EXTRA[j];
        j += 1;
    }
    result
}
static CONTROLS: [Control; 103] = combine();
static DESCRIPTOR: Descriptor = Descriptor {
    id: "foundry_spatial",
    name: "Foundry Spatial Kit (partial)",
    version: 1,
    category: Category::Instrument,
    note_input: true,
    audio_input: false,
    controls: &CONTROLS,
};

fn factory(state: &State) -> Option<Box<dyn Processor>> {
    let mut sends = [[0.0; 2]; kit::LANES];
    for (i, send) in sends.iter_mut().enumerate() {
        send[0] = state.get(&format!("l{}_send", i + 1))?;
        send[1] = state.get(&format!("l{}_reso", i + 1))?;
    }
    let settings = space::Settings {
        room: state.get("room")?,
        decay: state.get("decay")?,
        tone: state.get("tone")?,
        return_level: state.get("space")?,
        pitch: state.get("reso_pitch")?,
        feedback: state.get("reso_fb")?,
    };
    Some(Box::new(kit::Kit::with_space(
        state.get("gain")?,
        read_lanes(state)?,
        settings,
        sends,
    )?))
}

pub fn register(registry: &mut Registry) -> Result<(), RegistryError> {
    registry.register(Entry {
        descriptor: &DESCRIPTOR,
        factory,
    })
}
