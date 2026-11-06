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


/// Mouth Drums: a sunny yellow room with a purple television, pink and blue lamps.
/// `bevel` carries the app's scene code for the kids body (21 Mouth Drums, 22 Tinkertone, 23 Chordsmith, 24 Theremin).
pub static MOUTH_DRUMS: FlavourDef = FlavourDef {
    bg: 0xFFD23F, ink: 0x3A1D5C, dim: 0x5A3A80, panel: 0xFFFFFF, panel_hi: 0xFFF6DD, panel_ink: 0x3A1D5C, panel_dim: 0x5A3A80,
    edge: 0x3A1D5C, accent: 0xB4125E, accent2: 0x1E6FD0, signal: 0x1FA86A, well: 0x3A1D5C, trace: 0xFFE066, material: 0x5A2F8A, chrome: 0xFFC420,
    bevel: 21, ..BASE
};

/// Chordsmith: a pastel brick wall, a cream keyboard plate, four toy bricks.
pub static CHORDSMITH: FlavourDef = FlavourDef {
    bg: 0xBFE6FF, ink: 0x2B1B4B, dim: 0x3B4A78, panel: 0xFFF6DF, panel_hi: 0xFFFFFF, panel_ink: 0x2B1B4B, panel_dim: 0x3B4A78,
    edge: 0x2B1B4B, accent: 0x1B4FA8, accent2: 0xC21E6B, signal: 0x1FA86A, well: 0x2B1B4B, trace: 0xFFE066, material: 0xFFB3C7, chrome: 0xA8D8F8,
    bevel: 23, ..BASE
};

/// Tinkertone (Tinkertone): a toy piano in warm wood with pastel keys.
pub static TINKERTONE: FlavourDef = FlavourDef {
    bg: 0xF6E3C4, ink: 0x3B2314, dim: 0x6B4A33, panel: 0xFFF3DC, panel_hi: 0xFFFFFF, panel_ink: 0x3B2314, panel_dim: 0x6B4A33,
    edge: 0x8A4B2A, accent: 0xB3261E, accent2: 0x1F7A8C, signal: 0x2E9E5A, well: 0x3B2314, trace: 0xFFE08A, material: 0x8A4B2A, chrome: 0xEBCFA0,
    bevel: 22, ..BASE
};

/// Theremin: a night sky with two orbs on rainbow ribbons (drawn by the app itself, full screen; the entry carries the
/// palette for the shell's chrome and the menu).
pub static THEREMIN: FlavourDef = FlavourDef {
    bg: 0x140C3A, ink: 0xF4ECFF, dim: 0xB8AEE0, panel: 0x281E58, panel_hi: 0x3A2C78, panel_ink: 0xF4ECFF, panel_dim: 0xB8AEE0,
    edge: 0x6A52C0, accent: 0xFFD678, accent2: 0xFF78C8, signal: 0x78E6FF, well: 0x0C0624, trace: 0xFFD678, material: 0x42186A, chrome: 0x0E0830,
    backdrop: 7, bevel: 24, ..BASE
};

pub static TABLE: FamilyTable = FamilyTable {
    family: Family::Kids,
    apps: APPS,
    base: &BASE,
    entries: &[
        Entry { id: "mouth_drums", name: "Mouth Drums", def: &MOUTH_DRUMS },
        Entry { id: "tinkertone", name: "Tinkertone", def: &TINKERTONE },
        Entry { id: "chordsmith", name: "Chordsmith", def: &CHORDSMITH },
        Entry { id: "theremin", name: "Theremin", def: &THEREMIN },
    ],
};
