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
pub const APPS: &[&str] = &["rings", "clouds", "warps", "tides", "tides1", "stages", "peaks", "marbles", "streams", "veils", "shades", "kinks", "links", "blades", "blinds", "ears", "frames", "yarns", "shelves", "ripples", "beads", "black_hole", "circuits"];

/// Circuits: an anodised bench in green on black, a phosphor scope and stepped-switch dials. The picture is a bench,
/// not a recolour: solder-mask green is the signal colour, amber is the warning.
pub static CIRCUITS: FlavourDef = FlavourDef {
    bg: 0x0E1011, ink: 0xE6E8E9, dim: 0xB4BABE, panel: 0x1F2326, panel_hi: 0x2E343A, panel_ink: 0xE6E8E9, panel_dim: 0xB4BABE,
    edge: 0x454B50, accent: 0xFFB020, accent2: 0x4FD1C5, signal: 0x4CE16B, well: 0x07090A, trace: 0x4CE16B, material: 0x2E343A, chrome: 0x0A0C0D,
    dial: 5, scope: 1, ..BASE
};

// Part A (Rings, Clouds, Warps, Tides, Tides 1, Stages, Peaks, Marbles, Streams, Veils, Shades): modular_a_defs.rs.
include!("modular_a_defs.rs");

pub static TABLE: FamilyTable = FamilyTable {
    family: Family::Modular,
    apps: APPS,
    base: &BASE,
    entries: &[
        Entry { id: "rings", name: "Rings", def: &RINGS },
        Entry { id: "clouds", name: "Clouds", def: &CLOUDS },
        Entry { id: "warps", name: "Warps", def: &WARPS },
        Entry { id: "tides", name: "Tides", def: &TIDES },
        Entry { id: "tides1", name: "Tides 1", def: &TIDES_1 },
        Entry { id: "stages", name: "Stages", def: &STAGES },
        Entry { id: "peaks", name: "Peaks", def: &PEAKS },
        Entry { id: "marbles", name: "Marbles", def: &MARBLES },
        Entry { id: "streams", name: "Streams", def: &STREAMS },
        Entry { id: "veils", name: "Veils", def: &VEILS },
        Entry { id: "shades", name: "Shades", def: &SHADES },
        // Part B (Kinks ... Umbra): the looks are in modular_b.rs.
        Entry { id: "kinks", name: "Kinks", def: &super::modular_b::KINKS },
        Entry { id: "links", name: "Links", def: &super::modular_b::LINKS },
        Entry { id: "blades", name: "Blades", def: &super::modular_b::BLADES },
        Entry { id: "blinds", name: "Blinds", def: &super::modular_b::BLINDS },
        Entry { id: "ears", name: "Ears", def: &super::modular_b::EARS },
        Entry { id: "frames", name: "Frames", def: &super::modular_b::FRAMES },
        Entry { id: "yarns", name: "Yarns", def: &super::modular_b::YARNS },
        Entry { id: "shelves", name: "Shelves", def: &super::modular_b::SHELVES },
        Entry { id: "ripples", name: "Ripples", def: &super::modular_b::RIPPLES },
        Entry { id: "beads", name: "Beads", def: &super::modular_b::BEADS },
        Entry { id: "black_hole", name: "Umbra", def: &super::modular_b::BLACK_HOLE },
        Entry { id: "circuits", name: "Circuits", def: &CIRCUITS },
    ],
};
