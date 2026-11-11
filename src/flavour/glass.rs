//! Family 8: clinical glass: cool translucent panels, hairlines.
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
pub const APPS: &[&str] = &["scope", "tuner", "vector_filter", "atlas", "tessera", "dread"];

/// Tessera: a wavetable polysynth on deep indigo glass, iris-violet accents and a mint trace.
pub static TESSERA: FlavourDef = FlavourDef {
    bg: 0x0A0A18, ink: 0xECEBFA, dim: 0x9894C0, panel: 0x131229, panel_hi: 0x1E1C3B, panel_ink: 0xECEBFA, panel_dim: 0x9C98C6,
    edge: 0x38356A, accent: 0xB69CFF, accent2: 0x5CE1C6, signal: 0x5CE1C6, well: 0x05050F, trace: 0x7EF0D2, material: 0x1E1C3B, chrome: 0x06060E,
    dial: 6, scope: 2, ..BASE
};

/// Dread: black glass and white hairlines, nothing else; the neon visualiser inside the app is the only colour.
pub static DREAD: FlavourDef = FlavourDef {
    bg: 0x000000, ink: 0xF0F0F0, dim: 0x9A9A9A, panel: 0x0A0A0A, panel_hi: 0x161616, panel_ink: 0xF0F0F0, panel_dim: 0x9A9A9A,
    edge: 0x4A4A4A, accent: 0xFFFFFF, accent2: 0xBBBBBB, signal: 0xFFFFFF, well: 0x000000, trace: 0xE8E8E8, material: 0x161616, chrome: 0x000000,
    dial: 5, scope: 1, radius: 2, ..BASE
};

/// Scope: a lab oscilloscope. Near-black green glass, phosphor trace, amber trigger accent, stepped timebase knobs.
pub static SCOPE: FlavourDef = FlavourDef {
    bg: 0x060A08, ink: 0xE6F5EE, dim: 0x8FB0A3, panel: 0x0E1713, panel_hi: 0x16241E, panel_ink: 0xE6F5EE, panel_dim: 0x93B4A7,
    edge: 0x2A4A3E, accent: 0xFFC857, accent2: 0x5CFF9A, signal: 0x5CFF9A, well: 0x020604, trace: 0x5CFF9A, material: 0x16241E, chrome: 0x040806,
    dial: 5, scope: 1, ..BASE
};

/// Vector Filter: an XY glass surface in cyan and magenta over the live response curve.
pub static VECTOR_FILTER: FlavourDef = FlavourDef {
    bg: 0x070A14, ink: 0xE8F1FF, dim: 0x8EA3C4, panel: 0x0E1426, panel_hi: 0x16203A, panel_ink: 0xE8F1FF, panel_dim: 0x94A9CB,
    edge: 0x2B3C63, accent: 0x4DD8FF, accent2: 0xFF5BDC, signal: 0x4DD8FF, well: 0x04070F, trace: 0x9FE8FF, material: 0x16203A, chrome: 0x04060E,
    dial: 1, scope: 0, ..BASE
};

/// Atlas: a violet timbre map; the point is the character and colour dials, its rings are motion and texture.
pub static ATLAS: FlavourDef = FlavourDef {
    bg: 0x0A0714, ink: 0xF0EAFF, dim: 0xA79BC9, panel: 0x151026, panel_hi: 0x211A3A, panel_ink: 0xF0EAFF, panel_dim: 0xB0A5D0,
    edge: 0x3B2F63, accent: 0xB58CFF, accent2: 0x4DE3C8, signal: 0x4DE3C8, well: 0x060410, trace: 0xD9C6FF, material: 0x211A3A, chrome: 0x070510,
    dial: 7, scope: 0, ..BASE
};

/// Tuner: a brass-plated strobe and needle tuner on warm black.
pub static TUNER: FlavourDef = FlavourDef {
    bg: 0x0B0805, ink: 0xFBF1DD, dim: 0xBFA77C, panel: 0x1B140B, panel_hi: 0x2B2012, panel_ink: 0xFBF1DD, panel_dim: 0xBFA77C,
    edge: 0x5A4522, accent: 0xE0B050, accent2: 0x6EE79A, signal: 0x6EE79A, well: 0x060402, trace: 0xF0CC7A, material: 0x2B2012, chrome: 0x070503,
    ..BASE
};

pub static TABLE: FamilyTable = FamilyTable {
    family: Family::Glass,
    apps: APPS,
    base: &BASE,
    entries: &[
        Entry { id: "tessera", name: "Tessera", def: &TESSERA },
        Entry { id: "dread", name: "Dread", def: &DREAD },
        Entry { id: "scope", name: "Scope", def: &SCOPE },
        Entry { id: "vector_filter", name: "Vector Filter", def: &VECTOR_FILTER },
        Entry { id: "atlas", name: "Atlas", def: &ATLAS },
        Entry { id: "tuner", name: "Tuner", def: &TUNER },
    ],
};
