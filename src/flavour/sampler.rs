//! Family 6: Sampler and MPC-style: rubber pads, LCD green, hard encoders.
//!
//! Own this file to flavour the apps listed in `APPS`: give each a `pub static` (start from `..BASE`) and an
//! `Entry` below. Nothing outside this file (and `flavour_family_sampler.slint`) needs to change.
use super::*;

/// The family's starting look: palette, material, type and styles every app in it can inherit.
pub const BASE: FlavourDef = FlavourDef {
    family: Family::Sampler,
    bg: 0x121212,
    ink: 0xF2F2F2,
    dim: 0xA4A4A4,
    panel: 0x1D1D1F,
    panel_hi: 0x28282B,
    panel_ink: 0xF2F2F2,
    panel_dim: 0xA8A8AC,
    edge: 0x4A4A50,
    accent: 0xFF5A36,
    accent2: 0x37D6FF,
    signal: 0x9BE564,
    well: 0x0C1510,
    trace: 0x9BE564,
    material: 0x2A2A2D,
    chrome: 0x0C0C0D,
    backdrop: 3,
    dial: 5,
    header: 2,
    meter: 1,
    scope: 2,
    button: 1,
    anim: 0,
    radius: 5,
    bevel: 2,
    display_font: "Rajdhani",
    label_font: "Rajdhani",
    mono_font: "IBM Plex Mono",
};

/// Which apps are in this family (every shipped app is in exactly one family; a test checks it).
pub const APPS: &[&str] = &["chop", "slicer", "sorter", "samples", "sample_hunter", "soundfont", "pads", "loom"];


pub static TABLE: FamilyTable = FamilyTable {
    family: Family::Sampler,
    apps: APPS,
    base: &BASE,
    entries: &[
    ],
};
