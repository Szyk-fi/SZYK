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
pub const APPS: &[&str] = &["chop", "slicer", "sorter", "samples", "sample_hunter", "soundfont", "pads", "loom", "sampler"];

/// Chop: a cobalt waveform editor over rubber pads. Navy matte body, lavender waveform on a deep-blue LCD, amber playheads.
pub static CHOP: FlavourDef = FlavourDef {
    bg: 0x0B1022, ink: 0xE8EEFF, dim: 0x9AA6CC, panel: 0x161D38, panel_hi: 0x222B4E, panel_ink: 0xE8EEFF, panel_dim: 0xA6B2D8,
    edge: 0x3A4670, accent: 0xFFB02E, accent2: 0x5B8CFF, signal: 0x34E0B4, well: 0x070D22, trace: 0xA9B8FF, material: 0x1D2542, chrome: 0x070B18,
    backdrop: 3, dial: 5, header: 2, meter: 1, scope: 2, button: 1, anim: 1, radius: 5, bevel: 2,
    ..BASE
};

/// Sorter: sampler family, glass finish. A blue-black well, cyan accent, amber for locks, hairline edges.
pub static SORTER: FlavourDef = FlavourDef {
    bg: 0x070B12, ink: 0xEAF2FA, dim: 0x9DB0C4, panel: 0x101826, panel_hi: 0x1A2638, panel_ink: 0xEAF2FA, panel_dim: 0xA6B8CC,
    edge: 0x2C3C52, accent: 0x5CE1E6, accent2: 0xFFB84D, signal: 0x5CE1E6, well: 0x04070D, trace: 0x7CE7FF, material: 0x1A2638, chrome: 0x060910,
    backdrop: 7, dial: 5, header: 1, meter: 1, scope: 2, button: 1, anim: 0, radius: 10, bevel: 2,
    display_font: "Barlow Condensed", label_font: "Barlow Condensed", mono_font: "IBM Plex Mono",
    ..BASE
};

/// Sample Hunter: amber phosphor LCD, LED-ring encoders, a yellow take.
pub static SAMPLE_HUNTER: FlavourDef = FlavourDef {
    bg: 0x15120A, ink: 0xFFF3D0, dim: 0xC2B48A, panel: 0x211C10, panel_hi: 0x2E2716, panel_ink: 0xFFF3D0, panel_dim: 0xC9BB92,
    edge: 0x5A4D2A, accent: 0xFFD23A, accent2: 0x6CE0FF, signal: 0xFFD23A, well: 0x120E04, trace: 0xFFD23A, material: 0x3A2F12, chrome: 0x0D0B05,
    backdrop: 3, dial: 3, header: 2, meter: 1, scope: 1, button: 1, anim: 1, radius: 5, bevel: 2,
    ..BASE
};

/// SoundFont: warm stone strata, ochre accent, verdigris LCD, knurled knobs.
pub static SOUNDFONT: FlavourDef = FlavourDef {
    bg: 0x1A1612, ink: 0xF2E8D8, dim: 0xB6A58C, panel: 0x2B251D, panel_hi: 0x3A3227, panel_ink: 0xF2E8D8, panel_dim: 0xBBAA90,
    edge: 0x6B5D48, accent: 0xE8A850, accent2: 0x7FC8A9, signal: 0x8FE0C0, well: 0x0B100F, trace: 0x8FE0C0, material: 0x5A4A36, chrome: 0x120F0B,
    backdrop: 0, dial: 0, header: 2, meter: 1, scope: 2, button: 1, anim: 1, radius: 5, bevel: 2,
    ..BASE
};

/// Pads: red rubber pad sheet on near-black; the note each pad plays in its own colour.
pub static PADS: FlavourDef = FlavourDef {
    bg: 0x120C0C, ink: 0xF6ECE8, dim: 0xB4A19A, panel: 0x1E1514, panel_hi: 0x2E211F, panel_ink: 0xF6ECE8, panel_dim: 0xBCA8A1,
    edge: 0x4A3430, accent: 0xFF5A45, accent2: 0xFFC24D, signal: 0xFF5A45, well: 0x0A0505, trace: 0xFF9A85, material: 0x2E211F, chrome: 0x0B0707,
    backdrop: 0, dial: 5, ..BASE
};

/// Samples: a cool library cabinet, cyan file cards and amber folder tabs.
pub static SAMPLES: FlavourDef = FlavourDef {
    bg: 0x0A1216, ink: 0xE8F4F8, dim: 0x98B2BC, panel: 0x111C22, panel_hi: 0x1A2A33, panel_ink: 0xE8F4F8, panel_dim: 0xA0B9C2,
    edge: 0x2B424D, accent: 0x37D6FF, accent2: 0xFFB84D, signal: 0x37D6FF, well: 0x060C10, trace: 0x7CE7FF, material: 0x1A2A33, chrome: 0x070C0F,
    backdrop: 0, dial: 5, ..BASE
};

/// Slicer: burnt-orange cut lines on a warm near-black bench; slices are columns, notes are slice blocks.
pub static SLICER: FlavourDef = FlavourDef {
    bg: 0x120E0A, ink: 0xF6EEE4, dim: 0xB9A894, panel: 0x1D1712, panel_hi: 0x2B2218, panel_ink: 0xF6EEE4, panel_dim: 0xC0AF9A,
    edge: 0x4A3A28, accent: 0xFF7A1A, accent2: 0xFFC24D, signal: 0xFF7A1A, well: 0x0A0705, trace: 0xFF9A4D, material: 0x2B2218, chrome: 0x0B0805,
    backdrop: 0, dial: 5, ..BASE
};

/// Loom: linen-gold and indigo; a woven step grid with coloured threads and a shuttle for the playhead.
pub static LOOM: FlavourDef = FlavourDef {
    bg: 0x10131C, ink: 0xF0ECE0, dim: 0xA8ABBF, panel: 0x181C2A, panel_hi: 0x232940, panel_ink: 0xF0ECE0, panel_dim: 0xB0B3C6,
    edge: 0x3A4260, accent: 0xE8D8A8, accent2: 0x6FA8FF, signal: 0x7FE0B0, well: 0x0A0C14, trace: 0xE8D8A8, material: 0x232940, chrome: 0x0A0C14,
    backdrop: 0, dial: 5, ..BASE
};

/// Sampler (sampler): a warm sampler rack. Near-black brown plate, amber display and the zone colours.
pub static SAMPLER: FlavourDef = FlavourDef {
    bg: 0x16100A, ink: 0xF4E9D3, dim: 0xB9A88C, panel: 0x2A2118, panel_hi: 0x3A2E21, panel_ink: 0xF4E9D3, panel_dim: 0xBEAC8E,
    edge: 0x6E5B42, accent: 0xFFB02E, accent2: 0x3FB6A8, signal: 0x9BE564, well: 0x0C0905, trace: 0xFFB02E, material: 0x4A3A28, chrome: 0x0F0B07,
    backdrop: 3, dial: 5, header: 2, meter: 1, scope: 2, button: 1, anim: 0, radius: 5, bevel: 2,
    ..BASE
};

pub static TABLE: FamilyTable = FamilyTable {
    family: Family::Sampler,
    apps: APPS,
    base: &BASE,
    entries: &[
        Entry { id: "chop", name: "Chop", def: &CHOP },
        Entry { id: "sorter", name: "Sorter", def: &SORTER },
        Entry { id: "sample_hunter", name: "Sample Hunter", def: &SAMPLE_HUNTER },
        Entry { id: "soundfont", name: "SoundFont", def: &SOUNDFONT },
        Entry { id: "pads", name: "Pads", def: &PADS },
        Entry { id: "slicer", name: "Slicer", def: &SLICER },
        Entry { id: "loom", name: "Loom", def: &LOOM },
        Entry { id: "samples", name: "Samples", def: &SAMPLES },
        Entry { id: "sampler", name: "Sampler", def: &SAMPLER },
    ],
};
