//! Partial Foundry source kit schema, not the complete legacy instrument.
use crate::registry::{Entry, Registry, RegistryError, State};
use rove_audio::foundry::{kit, Source};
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
    update: Update,
) -> Control {
    Control {
        local_id,
        name,
        parameter: Parameter {
            id,
            unit: if matches!(update, Update::Prepare) {
                "source_index"
            } else {
                "linear"
            },
            min: 0.0,
            max,
            default,
            scale: Scale::Linear,
            smoothing_ms: if local_id == kit::GAIN { 5.0 } else { 0.0 },
        },
        update,
    }
}

static DESCRIPTOR: Descriptor = Descriptor {
    id: "foundry_sources",
    name: "Foundry Sources (partial)",
    version: 1,
    category: Category::Instrument,
    note_input: true,
    audio_input: false,
    controls: &[
        control(kit::GAIN, "gain", "Gain", 1.0, 0.7, Update::Live),
        control(
            kit::MATERIAL,
            "material",
            "Material",
            1.0,
            0.5,
            Update::Live,
        ),
        control(kit::SIZE, "size", "Size", 1.0, 0.5, Update::Live),
        control(kit::DAMP, "damp", "Damp", 1.0, 0.3, Update::Live),
        control(kit::GRIT, "grit", "Grit", 1.0, 0.2, Update::Live),
        control(10, "lane_1", "Lane 1 Source", 10.0, 4.0, Update::Prepare),
        control(11, "lane_2", "Lane 2 Source", 10.0, 3.0, Update::Prepare),
        control(12, "lane_3", "Lane 3 Source", 10.0, 0.0, Update::Prepare),
        control(13, "lane_4", "Lane 4 Source", 10.0, 1.0, Update::Prepare),
        control(14, "lane_5", "Lane 5 Source", 10.0, 2.0, Update::Prepare),
        control(15, "lane_6", "Lane 6 Source", 10.0, 3.0, Update::Prepare),
        control(16, "lane_7", "Lane 7 Source", 10.0, 0.0, Update::Prepare),
        control(17, "lane_8", "Lane 8 Source", 10.0, 4.0, Update::Prepare),
    ],
};

fn factory(state: &State) -> Option<Box<dyn Processor>> {
    let mut settings = kit::Settings {
        gain: state.get("gain")?,
        material: state.get("material")?,
        size: state.get("size")?,
        damp: state.get("damp")?,
        grit: state.get("grit")?,
        ..kit::Settings::default()
    };
    for (index, key) in [
        "lane_1", "lane_2", "lane_3", "lane_4", "lane_5", "lane_6", "lane_7", "lane_8",
    ]
    .iter()
    .enumerate()
    {
        settings.sources[index] = Source::from_index(state.get(key)?.round() as usize)?;
    }
    Some(Box::new(kit::Kit::new(settings)?))
}

pub fn register(registry: &mut Registry) -> Result<(), RegistryError> {
    registry.register(Entry {
        descriptor: &DESCRIPTOR,
        factory,
    })
}
