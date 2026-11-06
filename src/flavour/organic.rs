//! Family 5: Generative and organic: soft light, growth, drifting dots.
//!
//! Own this file to flavour the apps listed in `APPS`: give each a `pub static` (start from `..BASE`) and an
//! `Entry` below. Nothing outside this file (and `flavour_family_organic.slint`) needs to change.
use super::*;

/// The family's starting look: palette, material, type and styles every app in it can inherit.
pub const BASE: FlavourDef = FlavourDef {
    family: Family::Organic,
    bg: 0x0D1A13,
    ink: 0xE6F0DC,
    dim: 0x97B0A0,
    panel: 0x16271E,
    panel_hi: 0x1E3328,
    panel_ink: 0xE6F0DC,
    panel_dim: 0xA2BBAA,
    edge: 0x37574A,
    accent: 0xC8F26B,
    accent2: 0xFF9E7A,
    signal: 0x7BE0A5,
    well: 0x081109,
    trace: 0xC8F26B,
    material: 0x23402F,
    chrome: 0x09130E,
    backdrop: 5,
    dial: 7,
    header: 4,
    meter: 0,
    scope: 1,
    button: 3,
    anim: 3,
    radius: 14,
    bevel: 0,
    display_font: "DM Serif Display",
    label_font: "Barlow",
    mono_font: "Space Mono",
};

/// Which apps are in this family (every shipped app is in exactly one family; a test checks it).
pub const APPS: &[&str] = &["bloom", "nebula", "singularity", "swarm", "orbit", "constellation", "dream", "vistas", "bebot", "pams", "natural_gate", "turing_machine"];


pub static TABLE: FamilyTable = FamilyTable {
    family: Family::Organic,
    apps: APPS,
    base: &BASE,
    entries: &[
    ],
};
