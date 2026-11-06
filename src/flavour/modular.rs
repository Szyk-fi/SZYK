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

// Part A (Cove, Hail, Shear, Spate, Eddy, Tier, Ridge, Gust, Sluice, Mist, Ebb): modular_a_defs.rs.
include!("modular_a_defs.rs");

pub static TABLE: FamilyTable = FamilyTable {
    family: Family::Modular,
    apps: APPS,
    base: &BASE,
    entries: &[
        Entry { id: "rings", name: "Cove", def: &COVE },
        Entry { id: "clouds", name: "Hail", def: &HAIL },
        Entry { id: "warps", name: "Shear", def: &SHEAR },
        Entry { id: "tides", name: "Spate", def: &SPATE },
        Entry { id: "tides1", name: "Eddy", def: &EDDY },
        Entry { id: "stages", name: "Tier", def: &TIER },
        Entry { id: "peaks", name: "Ridge", def: &RIDGE },
        Entry { id: "marbles", name: "Gust", def: &GUST },
        Entry { id: "streams", name: "Sluice", def: &SLUICE },
        Entry { id: "veils", name: "Mist", def: &MIST },
        Entry { id: "shades", name: "Ebb", def: &EBB },
        // Part B (Shale ... Sinkhole): the looks are in modular_b.rs.
        Entry { id: "kinks", name: "Shale", def: &super::modular_b::KINKS },
        Entry { id: "links", name: "Fork", def: &super::modular_b::LINKS },
        Entry { id: "blades", name: "Ravine", def: &super::modular_b::BLADES },
        Entry { id: "blinds", name: "Lake", def: &super::modular_b::BLINDS },
        Entry { id: "ears", name: "Owl", def: &super::modular_b::EARS },
        Entry { id: "frames", name: "Trek", def: &super::modular_b::FRAMES },
        Entry { id: "yarns", name: "Ford", def: &super::modular_b::YARNS },
        Entry { id: "shelves", name: "Terrace", def: &super::modular_b::SHELVES },
        Entry { id: "ripples", name: "Strait", def: &super::modular_b::RIPPLES },
        Entry { id: "beads", name: "Mote", def: &super::modular_b::BEADS },
        Entry { id: "black_hole", name: "Sinkhole", def: &super::modular_b::BLACK_HOLE },
    ],
};
