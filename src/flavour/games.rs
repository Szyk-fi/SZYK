//! Family 10: Games and retro console: 8-bit type, saturated primaries, hard edges.
//!
//! Own this file to flavour the apps listed in `APPS`: give each a `pub static` (start from `..BASE`) and an
//! `Entry` below. Nothing outside this file (and `flavour_family_games.slint`) needs to change.
use super::*;

/// The family's starting look: palette, material, type and styles every app in it can inherit.
pub const BASE: FlavourDef = FlavourDef {
    family: Family::Games,
    bg: 0x0D0D2A,
    ink: 0xF4F4FF,
    dim: 0x9DA0E0,
    panel: 0x1A1A48,
    panel_hi: 0x25255F,
    panel_ink: 0xF4F4FF,
    panel_dim: 0xA3A6E8,
    edge: 0x4B4BA0,
    accent: 0xFFD60A,
    accent2: 0xFF4D6D,
    signal: 0x4CFF8F,
    well: 0x060616,
    trace: 0xFFD60A,
    material: 0x2A2A70,
    chrome: 0x090920,
    backdrop: 3,
    dial: 5,
    header: 0,
    meter: 1,
    scope: 3,
    button: 1,
    anim: 0,
    radius: 0,
    bevel: 2,
    display_font: "Press Start 2P",
    label_font: "Press Start 2P",
    mono_font: "Share Tech Mono",
};

/// Which apps are in this family (every shipped app is in exactly one family; a test checks it).
pub const APPS: &[&str] = &["retro"];


/// The console: a night-blue case, a yellow cartridge and a pink-red fire button, all hard-edged pixel type.
pub static RETRO: FlavourDef = FlavourDef {
    bg: 0x0E0E30,
    chrome: 0x08081E,
    well: 0x05051A,
    material: 0x2E2E78,
    accent2: 0xFF5C7A,
    signal: 0x5CFF9A,
    ..BASE
};

pub static TABLE: FamilyTable = FamilyTable {
    family: Family::Games,
    apps: APPS,
    base: &BASE,
    entries: &[
        Entry { id: "retro", name: "Retro", def: &RETRO },
    ],
};
