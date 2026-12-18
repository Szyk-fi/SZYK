//! Snapshot views built on the render worker for the UI.
use crate::{
    messages::{ControlSlot, InsertView, SlotView},
    rack::{self, Rack},
};
use rove_runtime::{
    app_host::{Host, Id},
    cartridge::Icon,
};

/// What a cartridge is for on the Rack.
pub fn kind(icon: Icon) -> &'static str {
    match icon {
        Icon::Synth => "synth",
        Icon::Delay | Icon::Reverb => "effect",
        Icon::Envelope => "modulator",
    }
}

fn title(host: &Host, id: Id) -> String {
    host.instances()
        .find(|i| i.0 == id)
        .map(|(_, package, ..)| package.title().to_string())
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
                        label: c.label.to_string(),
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
