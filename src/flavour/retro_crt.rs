//! Family 4: Retro computer and CRT: phosphor, scanlines, terminal type.
//!
//! Own this file to flavour the apps listed in `APPS`: give each a `pub static` (start from `..BASE`) and an
//! `Entry` below. Nothing outside this file (and `flavour_family_retro_crt.slint`) needs to change.
use super::*;

/// The family's starting look: palette, material, type and styles every app in it can inherit.
pub const BASE: FlavourDef = FlavourDef {
    family: Family::RetroCrt,
    bg: 0x040A05,
    ink: 0xA8F5B0,
    dim: 0x6CBF77,
    panel: 0x0A150C,
    panel_hi: 0x102016,
    panel_ink: 0xA8F5B0,
    panel_dim: 0x6CBF77,
    edge: 0x2E6B38,
    accent: 0xFFD23F,
    accent2: 0x4FE3FF,
    signal: 0x6CFF7A,
    well: 0x030803,
    trace: 0x7CFF8F,
    material: 0x0F2414,
    chrome: 0x061008,
    backdrop: 6,
    dial: 7,
    header: 3,
    meter: 1,
    scope: 1,
    button: 2,
    anim: 1,
    radius: 2,
    bevel: 0,
    display_font: "VT323",
    label_font: "VT323",
    mono_font: "VT323",
};

/// Which apps are in this family (every shipped app is in exactly one family; a test checks it).
pub const APPS: &[&str] = &["orca", "norns", "files", "midi_learn", "cards", "ledger"];


pub static TABLE: FamilyTable = FamilyTable {
    family: Family::RetroCrt,
    apps: APPS,
    base: &BASE,
    entries: &[
    ],
};
