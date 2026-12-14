//! Independent eight-lane Foundry kit. The original source-preview schema remains unchanged.
use crate::registry::{Entry, Registry, RegistryError, State};
use rove_audio::foundry::{kit, lanes::Lane, Source};
use rove_core::{Parameter, Scale};
use rove_sdk::{
    app::{Category, Control, Descriptor, Update},
    Processor,
};

const fn control(
    local_id: u32,
    id: &'static str,
    name: &'static str,
    max: f32,
    default: f32,
) -> Control {
    Control {
        local_id,
        name,
        parameter: Parameter {
            id,
            unit: "linear",
            min: 0.0,
            max,
            default,
            scale: Scale::Linear,
            smoothing_ms: if local_id == kit::GAIN || (local_id >= 32 && (local_id - 32) % 10 >= 6)
            {
                5.0
            } else {
                0.0
            },
        },
        update: Update::Live,
    }
}

pub(super) const LANE_CONTROLS: &[Control] = &[
        control(kit::GAIN, "gain", "Master Gain", 1.0, 0.7),
        control(32, "l1_source", "L1 Source", 10.0, 4.0),
        control(33, "l1_pitch", "L1 Pitch", 1.0, 0.5),
        control(34, "l1_material", "L1 Material", 1.0, 0.5),
        control(35, "l1_size", "L1 Size", 1.0, 0.5),
        control(36, "l1_damp", "L1 Damp", 1.0, 0.3),
        control(37, "l1_grit", "L1 Grit", 1.0, 0.2),
        control(38, "l1_level", "L1 Level", 1.0, 1.0),
        control(39, "l1_pan", "L1 Pan", 1.0, 0.5),
        control(40, "l1_mute", "L1 Mute", 1.0, 0.0),
        control(41, "l1_solo", "L1 Solo", 1.0, 0.0),
        control(42, "l2_source", "L2 Source", 10.0, 3.0),
        control(43, "l2_pitch", "L2 Pitch", 1.0, 0.5),
        control(44, "l2_material", "L2 Material", 1.0, 0.5),
        control(45, "l2_size", "L2 Size", 1.0, 0.5),
        control(46, "l2_damp", "L2 Damp", 1.0, 0.3),
        control(47, "l2_grit", "L2 Grit", 1.0, 0.2),
        control(48, "l2_level", "L2 Level", 1.0, 1.0),
        control(49, "l2_pan", "L2 Pan", 1.0, 0.5),
        control(50, "l2_mute", "L2 Mute", 1.0, 0.0),
        control(51, "l2_solo", "L2 Solo", 1.0, 0.0),
        control(52, "l3_source", "L3 Source", 10.0, 0.0),
        control(53, "l3_pitch", "L3 Pitch", 1.0, 0.5),
        control(54, "l3_material", "L3 Material", 1.0, 0.5),
        control(55, "l3_size", "L3 Size", 1.0, 0.5),
        control(56, "l3_damp", "L3 Damp", 1.0, 0.3),
        control(57, "l3_grit", "L3 Grit", 1.0, 0.2),
        control(58, "l3_level", "L3 Level", 1.0, 1.0),
        control(59, "l3_pan", "L3 Pan", 1.0, 0.5),
        control(60, "l3_mute", "L3 Mute", 1.0, 0.0),
        control(61, "l3_solo", "L3 Solo", 1.0, 0.0),
        control(62, "l4_source", "L4 Source", 10.0, 1.0),
        control(63, "l4_pitch", "L4 Pitch", 1.0, 0.5),
        control(64, "l4_material", "L4 Material", 1.0, 0.5),
        control(65, "l4_size", "L4 Size", 1.0, 0.5),
        control(66, "l4_damp", "L4 Damp", 1.0, 0.3),
        control(67, "l4_grit", "L4 Grit", 1.0, 0.2),
        control(68, "l4_level", "L4 Level", 1.0, 1.0),
        control(69, "l4_pan", "L4 Pan", 1.0, 0.5),
        control(70, "l4_mute", "L4 Mute", 1.0, 0.0),
        control(71, "l4_solo", "L4 Solo", 1.0, 0.0),
        control(72, "l5_source", "L5 Source", 10.0, 2.0),
        control(73, "l5_pitch", "L5 Pitch", 1.0, 0.5),
        control(74, "l5_material", "L5 Material", 1.0, 0.5),
        control(75, "l5_size", "L5 Size", 1.0, 0.5),
        control(76, "l5_damp", "L5 Damp", 1.0, 0.3),
        control(77, "l5_grit", "L5 Grit", 1.0, 0.2),
        control(78, "l5_level", "L5 Level", 1.0, 1.0),
        control(79, "l5_pan", "L5 Pan", 1.0, 0.5),
        control(80, "l5_mute", "L5 Mute", 1.0, 0.0),
        control(81, "l5_solo", "L5 Solo", 1.0, 0.0),
        control(82, "l6_source", "L6 Source", 10.0, 3.0),
        control(83, "l6_pitch", "L6 Pitch", 1.0, 0.5),
        control(84, "l6_material", "L6 Material", 1.0, 0.5),
        control(85, "l6_size", "L6 Size", 1.0, 0.5),
        control(86, "l6_damp", "L6 Damp", 1.0, 0.3),
        control(87, "l6_grit", "L6 Grit", 1.0, 0.2),
        control(88, "l6_level", "L6 Level", 1.0, 1.0),
        control(89, "l6_pan", "L6 Pan", 1.0, 0.5),
        control(90, "l6_mute", "L6 Mute", 1.0, 0.0),
        control(91, "l6_solo", "L6 Solo", 1.0, 0.0),
        control(92, "l7_source", "L7 Source", 10.0, 0.0),
        control(93, "l7_pitch", "L7 Pitch", 1.0, 0.5),
        control(94, "l7_material", "L7 Material", 1.0, 0.5),
        control(95, "l7_size", "L7 Size", 1.0, 0.5),
        control(96, "l7_damp", "L7 Damp", 1.0, 0.3),
        control(97, "l7_grit", "L7 Grit", 1.0, 0.2),
        control(98, "l7_level", "L7 Level", 1.0, 1.0),
        control(99, "l7_pan", "L7 Pan", 1.0, 0.5),
        control(100, "l7_mute", "L7 Mute", 1.0, 0.0),
        control(101, "l7_solo", "L7 Solo", 1.0, 0.0),
        control(102, "l8_source", "L8 Source", 10.0, 4.0),
        control(103, "l8_pitch", "L8 Pitch", 1.0, 0.5),
        control(104, "l8_material", "L8 Material", 1.0, 0.5),
        control(105, "l8_size", "L8 Size", 1.0, 0.5),
        control(106, "l8_damp", "L8 Damp", 1.0, 0.3),
        control(107, "l8_grit", "L8 Grit", 1.0, 0.2),
        control(108, "l8_level", "L8 Level", 1.0, 1.0),
        control(109, "l8_pan", "L8 Pan", 1.0, 0.5),
        control(110, "l8_mute", "L8 Mute", 1.0, 0.0),
        control(111, "l8_solo", "L8 Solo", 1.0, 0.0),
    ];

static DESCRIPTOR: Descriptor = Descriptor {
    id: "foundry_lanes",
    name: "Foundry Lane Kit (partial)",
    version: 1,
    category: Category::Instrument,
    note_input: true,
    audio_input: false,
    controls: LANE_CONTROLS,
};

pub(super) fn read_lanes(state: &State) -> Option<[Lane; kit::LANES]> {
    let mut lanes = kit::DEFAULT_SOURCES.map(Lane::new);
    for (i, lane) in lanes.iter_mut().enumerate() {
        let key = |field: &str| state.get(&format!("l{}_{field}", i + 1));
        *lane = Lane {
            source: Source::from_index(key("source")?.round() as usize)?,
            pitch: key("pitch")?,
            material: key("material")?,
            size: key("size")?,
            damp: key("damp")?,
            grit: key("grit")?,
            level: key("level")?,
            pan: key("pan")?,
            mute: key("mute")? >= 0.5,
            solo: key("solo")? >= 0.5,
        };
    }
    Some(lanes)
}

fn factory(state: &State) -> Option<Box<dyn Processor>> {
    Some(Box::new(kit::Kit::with_lanes(state.get("gain")?, read_lanes(state)?)?))
}

pub fn register(registry: &mut Registry) -> Result<(), RegistryError> {
    registry.register(Entry {
        descriptor: &DESCRIPTOR,
        factory,
    })
}
