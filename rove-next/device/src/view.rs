//! Snapshot views built on the render worker for the UI.
use crate::{
    messages::{ControlSlot, InsertView, SlotView},
    rack::{self, Rack},
};
use rove_runtime::{
    app_host::{Host, Id},
    cartridge::Icon,
    patch_app,
};

/// What a cartridge is for on the Rack.
pub fn kind(icon: Icon) -> &'static str {
    match icon {
        Icon::Synth => "synth",
        Icon::Delay | Icon::Reverb => "effect",
        Icon::Envelope => "modulator",
    }
}

/// A control's name, as the app's own patch names it when it has one.
pub fn label(host: &Host, id: Id, key: &str, fallback: &str) -> String {
    host.state(id)
        .map(patch_app::macro_labels)
        .and_then(|labels| labels.into_iter().find(|(k, _)| *k == key))
        .map_or_else(|| fallback.to_string(), |(_, label)| label)
}

fn title(host: &Host, id: Id) -> String {
    host.instances()
        .find(|i| i.0 == id)
        .map(|(_, package, ..)| crate::category::display_title(package.title()))
        .unwrap_or_default()
}

pub fn slots(host: &Host, rack: &Rack) -> Vec<SlotView> {
    rack.slots()
        .iter()
        .enumerate()
        .map(|(index, slot)| {
            let tail = slot.tail();
            let peak = host
                .instances()
                .find(|i| i.0 == tail)
                .map_or(0.0, |(.., peak)| peak);
            SlotView {
                source: slot.source,
                title: title(host, slot.source),
                macros: rack::macros(host, slot.source)
                    .iter()
                    .map(|c| ControlSlot {
                        label: label(host, slot.source, c.id, c.label),
                        value: format_value(c.value, c.unit),
                        normalized: c.normalized,
                    })
                    .collect(),
                inserts: slot
                    .inserts
                    .iter()
                    .map(|&id| InsertView {
                        id,
                        title: title(host, id),
                    })
                    .collect(),
                level: slot.level,
                mute: slot.mute,
                linked: slot.linked,
                selected: rack.selected() == Some(index),
                peak,
            }
        })
        .collect()
}

pub fn format_value(value: f32, unit: &str) -> String {
    let number = if value.abs() >= 100.0 {
        format!("{value:.0}")
    } else if value.abs() >= 10.0 {
        format!("{value:.1}")
    } else {
        format!("{value:.2}")
    };
    match unit {
        "" | "normalized" | "ratio" | "linear" => number,
        unit => format!("{number} {unit}"),
    }
}
