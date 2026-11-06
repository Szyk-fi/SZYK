//! Family 8: Camera, AI and clinical glass: cool translucent panels, hairlines.
//!
//! Own this file to flavour the apps listed in `APPS`: give each a `pub static` (start from `..BASE`) and an
//! `Entry` below. Nothing outside this file (and `flavour_family_glass.slint`) needs to change.
use super::*;

/// The family's starting look: palette, material, type and styles every app in it can inherit.
pub const BASE: FlavourDef = FlavourDef {
    family: Family::Glass,
    bg: 0x091014,
    ink: 0xE8F1F5,
    dim: 0x8FA6B2,
    panel: 0x111B21,
    panel_hi: 0x182630,
    panel_ink: 0xE8F1F5,
    panel_dim: 0x93A9B5,
    edge: 0x2C4350,
    accent: 0x5CE1E6,
    accent2: 0xA78BFA,
    signal: 0x5CE1E6,
    well: 0x060B0E,
    trace: 0x5CE1E6,
    material: 0x1B2B35,
    chrome: 0x070C0F,
    backdrop: 7,
    dial: 7,
    header: 1,
    meter: 0,
    scope: 2,
    button: 2,
    anim: 3,
    radius: 10,
    bevel: 0,
    display_font: "Barlow",
    label_font: "Barlow",
    mono_font: "IBM Plex Mono",
};

/// Which apps are in this family (every shipped app is in exactly one family; a test checks it).
pub const APPS: &[&str] = &["color_motion", "crowd", "face", "gesture", "scope", "tuner", "vector_filter", "atlas"];


pub static TABLE: FamilyTable = FamilyTable {
    family: Family::Glass,
    apps: APPS,
    base: &BASE,
    entries: &[
    ],
};
