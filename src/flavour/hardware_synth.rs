//! Family 1: Hardware synth: faceplates, knurled knobs, wood and aluminium. Exemplar: Oasis.
//!
//! Own this file to flavour the apps listed in `APPS`: give each a `pub static` (start from `..BASE`) and an
//! `Entry` below. Nothing outside this file (and `flavour_family_hardware_synth.slint`) needs to change.
use super::*;

/// The family's starting look: palette, material, type and styles every app in it can inherit.
pub const BASE: FlavourDef = FlavourDef {
    family: Family::HardwareSynth,
    bg: 0x1A110B,
    ink: 0xF0E4CC,
    dim: 0xB3A68E,
    panel: 0xBCC1C7,
    panel_hi: 0xD8DCE0,
    panel_ink: 0x1C1F23,
    panel_dim: 0x474D55,
    edge: 0x7C838B,
    accent: 0xFF8A1F,
    accent2: 0x0E8F78,
    signal: 0x52E05A,
    well: 0x0A0B0C,
    trace: 0xFFAA3D,
    material: 0x84502D,
    chrome: 0x22150D,
    backdrop: 2,
    dial: 0,
    header: 0,
    meter: 2,
    scope: 1,
    button: 1,
    anim: 1,
    radius: 6,
    bevel: 2,
    display_font: "Barlow Condensed",
    label_font: "Barlow Condensed",
    mono_font: "IBM Plex Mono",
};

/// Which apps are in this family (every shipped app is in exactly one family; a test checks it).
pub const APPS: &[&str] = &["plaits", "braids", "elements", "june60", "prophet", "dexed", "hydra", "analog_drums", "keyboard", "vocoder", "starlab"];

pub static OASIS: FlavourDef = FlavourDef { ..BASE };

pub static TABLE: FamilyTable = FamilyTable {
    family: Family::HardwareSynth,
    apps: APPS,
    base: &BASE,
    entries: &[
        Entry { id: "plaits", name: "Oasis", def: &OASIS },
    ],
};
