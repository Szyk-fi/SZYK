//! Family 2: Modular / eurorack panel: anodised panels, jacks, engraved legends.
//!
//! Own this file to flavour the apps listed in `APPS`: give each a `pub static` (start from `..BASE`) and an
//! `Entry` below. Nothing outside this file (and `flavour_family_modular.slint`) needs to change.
use super::*;

/// The family's starting look: palette, material, type and styles every app in it can inherit.
pub const BASE: FlavourDef = FlavourDef {
    family: Family::Modular,
    bg: 0x0E1011,
    ink: 0xE6E8E9,
    dim: 0x9BA1A5,
    panel: 0x1F2326,
    panel_hi: 0x292E32,
    panel_ink: 0xE6E8E9,
    panel_dim: 0xA0A6AA,
    edge: 0x454B50,
    accent: 0xFF4D2E,
    accent2: 0x4FD1C5,
    signal: 0x4CE16B,
    well: 0x07090A,
    trace: 0xE6E8E9,
    material: 0x3A3F43,
    chrome: 0x0A0C0D,
    backdrop: 3,
    dial: 0,
    header: 0,
    meter: 1,
    scope: 2,
    button: 2,
    anim: 0,
    radius: 3,
    bevel: 1,
    display_font: "Barlow Condensed",
    label_font: "Barlow Condensed",
    mono_font: "Share Tech Mono",
};

/// Which apps are in this family (every shipped app is in exactly one family; a test checks it).
pub const APPS: &[&str] = &["rings", "clouds", "warps", "tides", "tides1", "stages", "peaks", "marbles", "streams", "veils", "shades", "kinks", "links", "blades", "blinds", "ears", "frames", "yarns", "shelves", "ripples", "beads", "black_hole"];


pub static TABLE: FamilyTable = FamilyTable {
    family: Family::Modular,
    apps: APPS,
    base: &BASE,
    entries: &[
    ],
};
