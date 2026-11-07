//! Family 11: Pedalboard. A dark stage floor with amber indicator lamps, under a screen the app paints itself:
//! each pedal brings its own enclosure and colourway, so the chrome stays graphite and out of the way.
//!
//! Own this file to flavour the apps listed in `APPS`. Nothing outside this file needs to change.
use super::*;

pub const BASE: FlavourDef = FlavourDef {
    family: Family::Pedalboard,
    bg: 0x14161B,
    ink: 0xEEF0F5,
    dim: 0xA7ADBC,
    panel: 0x1F222A,
    panel_hi: 0x2A2E39,
    panel_ink: 0xEEF0F5,
    panel_dim: 0xA7ADBC,
    edge: 0x3C4252,
    accent: 0xFFB02E,
    accent2: 0x4FD1C5,
    signal: 0x5CE08A,
    well: 0x0C0D10,
    trace: 0xFFB02E,
    material: 0x2A2E39,
    chrome: 0x101216,
    backdrop: style::BACKDROP_BRUSHED,
    dial: style::DIAL_ARC_GLOW,
    header: style::HEADER_PLATE,
    meter: style::METER_SEGMENTS,
    scope: style::SCOPE_CLEAN,
    button: style::BUTTON_RAISED,
    anim: style::ANIM_LEVEL_GLOW,
    radius: 10,
    bevel: 0,
    display_font: "Rajdhani",
    label_font: "Barlow Condensed",
    mono_font: "Share Tech Mono",
};

pub const APPS: &[&str] = &["pedalboard"];

/// Pedalboard: graphite floor, amber lamps; the pedals are drawn by the app (full screen) in their own colours.
pub static PEDALBOARD: FlavourDef = FlavourDef { ..BASE };

pub static TABLE: FamilyTable = FamilyTable {
    family: Family::Pedalboard,
    apps: APPS,
    base: &BASE,
    entries: &[Entry { id: "pedalboard", name: "Pedalboard", def: &PEDALBOARD }],
};
