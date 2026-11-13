//! Family 8: Camera, AI and clinical glass: cool translucent panels, hairlines.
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
pub const APPS: &[&str] = &["color_motion", "crowd", "face", "gesture", "scope", "tuner", "vector_filter", "atlas", "tessera", "membrane", "murmur", "bent", "graft"];

/// Tessera: a wavetable polysynth on deep indigo glass, iris-violet accents and a mint trace.
pub static TESSERA: FlavourDef = FlavourDef {
    bg: 0x0A0A18, ink: 0xECEBFA, dim: 0x9894C0, panel: 0x131229, panel_hi: 0x1E1C3B, panel_ink: 0xECEBFA, panel_dim: 0x9C98C6,
    edge: 0x38356A, accent: 0xB69CFF, accent2: 0x5CE1C6, signal: 0x5CE1C6, well: 0x05050F, trace: 0x7EF0D2, material: 0x1E1C3B, chrome: 0x06060E,
    dial: 6, scope: 2, ..BASE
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

/// Face: cool cyan glass HUD over a navy well, the landmark mesh in ice.
pub static FACE: FlavourDef = FlavourDef {
    bg: 0x050B14, ink: 0xE8F6FF, dim: 0x8FB0C6, panel: 0x0C1826, panel_hi: 0x14263A, panel_ink: 0xE8F6FF, panel_dim: 0x8FB0C6,
    edge: 0x234560, accent: 0x6EDCFF, accent2: 0xFF8FB8, signal: 0x6EDCFF, well: 0x03070D, trace: 0x9AE8FF, material: 0x14263A, chrome: 0x040910,
    ..BASE
};

/// Gesture: phosphor green skeleton on black-green glass, glowing trails.
pub static GESTURE: FlavourDef = FlavourDef {
    bg: 0x040D09, ink: 0xE6FAEE, dim: 0x8FB8A0, panel: 0x0B1A13, panel_hi: 0x12291E, panel_ink: 0xE6FAEE, panel_dim: 0x8FB8A0,
    edge: 0x245A40, accent: 0x78FFAA, accent2: 0xFFCD64, signal: 0x78FFAA, well: 0x020604, trace: 0xA8FFCB, material: 0x12291E, chrome: 0x030A06,
    ..BASE
};

/// Crowd: amber headcount plate on warm black glass.
pub static CROWD: FlavourDef = FlavourDef {
    bg: 0x0E0A05, ink: 0xFFF1DC, dim: 0xBBA27E, panel: 0x1A130A, panel_hi: 0x2A1F10, panel_ink: 0xFFF1DC, panel_dim: 0xBBA27E,
    edge: 0x5A4220, accent: 0xFFBE3C, accent2: 0x7CC4FF, signal: 0xFFBE3C, well: 0x070503, trace: 0xFFD98A, material: 0x2A1F10, chrome: 0x080603,
    ..BASE
};

/// Color/Motion: magenta spectrum chips and a motion heat map on violet glass.
pub static COLOR_MOTION: FlavourDef = FlavourDef {
    bg: 0x0B0812, ink: 0xF6EEFA, dim: 0xB0A2C4, panel: 0x171127, panel_hi: 0x241B3A, panel_ink: 0xF6EEFA, panel_dim: 0xB0A2C4,
    edge: 0x42335E, accent: 0xFF78C8, accent2: 0xFFD25A, signal: 0xFF78C8, well: 0x06040B, trace: 0xFFA6DC, material: 0x241B3A, chrome: 0x070509,
    ..BASE
};

/// Tuner: a brass-plated strobe and needle tuner on warm black.
pub static TUNER: FlavourDef = FlavourDef {
    bg: 0x0B0805, ink: 0xFBF1DD, dim: 0xBFA77C, panel: 0x1B140B, panel_hi: 0x2B2012, panel_ink: 0xFBF1DD, panel_dim: 0xBFA77C,
    edge: 0x5A4522, accent: 0xE0B050, accent2: 0x6EE79A, signal: 0x6EE79A, well: 0x060402, trace: 0xF0CC7A, material: 0x2B2012, chrome: 0x070503,
    ..BASE
};

/// Membrane: a spring surface under dark sea glass; a mint mesh and scan, violet pins where fingers hold it.
pub static MEMBRANE: FlavourDef = FlavourDef {
    bg: 0x06090E, ink: 0xE8EEF4, dim: 0x7C8A98, panel: 0x111A24, panel_hi: 0x1A2632, panel_ink: 0xE8EEF4, panel_dim: 0x7C8A98,
    edge: 0x29313B, accent: 0x5FF2C8, accent2: 0xC58BFF, signal: 0x5FF2C8, well: 0x04070B, trace: 0x5FF2C8, material: 0x1A2632, chrome: 0x0B1118,
    dial: 1, radius: 4, display_font: "Rajdhani", label_font: "Barlow Condensed", ..BASE
};

/// Murmur: a ring of partials in ice blue on midnight glass, the held bands in warm gold outside it.
pub static MURMUR: FlavourDef = FlavourDef {
    bg: 0x07080F, ink: 0xEAEDF7, dim: 0x7F869C, panel: 0x131627, panel_hi: 0x1C2038, panel_ink: 0xEAEDF7, panel_dim: 0x7F869C,
    edge: 0x2A2B35, accent: 0x8FB0FF, accent2: 0xFFD27A, signal: 0x8FB0FF, well: 0x04050B, trace: 0xA9C2FF, material: 0x1C2038, chrome: 0x0B0D18,
    dial: 1, radius: 4, display_font: "Rajdhani", label_font: "Barlow Condensed", ..BASE
};

/// Bent: a circuit board under smoked glass; acid-lime signal, solder-orange for whatever is being shorted.
pub static BENT: FlavourDef = FlavourDef {
    bg: 0x080A06, ink: 0xEEF2E6, dim: 0x868F78, panel: 0x151A10, panel_hi: 0x1F2717, panel_ink: 0xEEF2E6, panel_dim: 0x868F78,
    edge: 0x2B2D29, accent: 0xC8FF3D, accent2: 0xFF7A3D, signal: 0xC8FF3D, well: 0x050703, trace: 0xC8FF3D, material: 0x1F2717, chrome: 0x0D1009,
    dial: 1, radius: 4, display_font: "Rajdhani", label_font: "Barlow Condensed", ..BASE
};

/// Graft: two spectra on warm black glass; amber for profile A, rose for profile B, and the bars in their blend.
pub static GRAFT: FlavourDef = FlavourDef {
    bg: 0x0B0807, ink: 0xF5EFE8, dim: 0x9A8C7E, panel: 0x1C1511, panel_hi: 0x2A201A, panel_ink: 0xF5EFE8, panel_dim: 0x9A8C7E,
    edge: 0x2E2B2A, accent: 0xFFC857, accent2: 0xFF5C93, signal: 0xFFC857, well: 0x070504, trace: 0xFFC857, material: 0x2A201A, chrome: 0x120D0A,
    dial: 1, radius: 4, display_font: "Rajdhani", label_font: "Barlow Condensed", ..BASE
};

pub static TABLE: FamilyTable = FamilyTable {
    family: Family::Glass,
    apps: APPS,
    base: &BASE,
    entries: &[
        Entry { id: "tessera", name: "Tessera", def: &TESSERA },
        Entry { id: "scope", name: "Scope", def: &SCOPE },
        Entry { id: "vector_filter", name: "Vector Filter", def: &VECTOR_FILTER },
        Entry { id: "atlas", name: "Atlas", def: &ATLAS },
        Entry { id: "face", name: "Face", def: &FACE },
        Entry { id: "gesture", name: "Gesture", def: &GESTURE },
        Entry { id: "crowd", name: "Crowd", def: &CROWD },
        Entry { id: "color_motion", name: "Color Motion", def: &COLOR_MOTION },
        Entry { id: "tuner", name: "Tuner", def: &TUNER },
        Entry { id: "membrane", name: "Membrane", def: &MEMBRANE },
        Entry { id: "murmur", name: "Murmur", def: &MURMUR },
        Entry { id: "bent", name: "Bent", def: &BENT },
        Entry { id: "graft", name: "Graft", def: &GRAFT },
    ],
};
