//! Family 7: Kids and playful: daylight, chunky shapes, round type.
//!
//! Own this file to flavour the apps listed in `APPS`: give each a `pub static` (start from `..BASE`) and an
//! `Entry` below. Nothing outside this file (and `flavour_family_kids.slint`) needs to change.
use super::*;

/// The family's starting look: palette, material, type and styles every app in it can inherit.
pub const BASE: FlavourDef = FlavourDef {
    family: Family::Kids,
    bg: 0xFFF1D0,
    ink: 0x2B1B4B,
    dim: 0x6B5A85,
    panel: 0xFFFFFF,
    panel_hi: 0xFFF8E6,
    panel_ink: 0x2B1B4B,
    panel_dim: 0x6B5A85,
    edge: 0xE0C98F,
    accent: 0xC21E6B,
    accent2: 0x1E7FC8,
    signal: 0x2DBE6C,
    well: 0x2B1B4B,
    trace: 0xFFE066,
    material: 0xFFD27A,
    chrome: 0xFFE3A3,
    backdrop: 5,
    dial: 1,
    header: 2,
    meter: 1,
    scope: 3,
    button: 3,
    anim: 3,
    radius: 16,
    bevel: 0,
    display_font: "Righteous",
    label_font: "Righteous",
    mono_font: "Barlow",
};

/// Which apps are in this family (every shipped app is in exactly one family; a test checks it).
pub const APPS: &[&str] = &["mouth_drums", "tinkertone", "chordsmith", "theremin"];


pub static TABLE: FamilyTable = FamilyTable {
    family: Family::Kids,
    apps: APPS,
    base: &BASE,
    entries: &[
    ],
};
