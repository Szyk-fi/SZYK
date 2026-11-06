//! Family 3: Tape and analog studio: paper, reels, VU needles, brass.
//!
//! Own this file to flavour the apps listed in `APPS`: give each a `pub static` (start from `..BASE`) and an
//! `Entry` below. Nothing outside this file (and `flavour_family_tape_studio.slint`) needs to change.
use super::*;

/// The family's starting look: palette, material, type and styles every app in it can inherit.
pub const BASE: FlavourDef = FlavourDef {
    family: Family::TapeStudio,
    bg: 0x1F1A14,
    ink: 0xEBDDC3,
    dim: 0xB0A48C,
    panel: 0xE8DFC9,
    panel_hi: 0xF3ECDA,
    panel_ink: 0x2B241B,
    panel_dim: 0x625640,
    edge: 0x8A7C60,
    accent: 0xE8673A,
    accent2: 0x2F7C6E,
    signal: 0x6FBF73,
    well: 0x2A241C,
    trace: 0xF0E2C4,
    material: 0x3A2F22,
    chrome: 0x17130E,
    backdrop: 4,
    dial: 6,
    header: 2,
    meter: 2,
    scope: 0,
    button: 1,
    anim: 2,
    radius: 4,
    bevel: 2,
    display_font: "DM Serif Display",
    label_font: "Barlow Condensed",
    mono_font: "Space Mono",
};

/// Which apps are in this family (every shipped app is in exactly one family; a test checks it).
pub const APPS: &[&str] = &["looper", "studio", "master", "memories", "radio", "now_playing", "field", "projects"];


pub static TABLE: FamilyTable = FamilyTable {
    family: Family::TapeStudio,
    apps: APPS,
    base: &BASE,
    entries: &[
    ],
};
