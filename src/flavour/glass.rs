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
pub const APPS: &[&str] = &["foundry", "liquid_light", "milk", "psyche", "prism_3d", "scope", "tuner", "vector_filter", "atlas", "tessera", "dread", "membrane", "murmur", "bent", "graft", "plate", "throat", "flock", "kepler", "strange", "monsoon", "biome", "tank", "gearbox", "ostinato", "monolith", "terrain", "conductor", "duet", "gesture", "contour", "compare", "sweep", "patina", "skyveil", "constellation", "tidepool", "orrery", "dexed", "vantage", "chisel", "chipset", "phrase", "encore", "scribble", "etch", "fathom", "leviathan"];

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

/// Plate: pale sand on a dark steel plate, the pickup and the fingers in cold blue.
pub static PLATE: FlavourDef = FlavourDef {
    bg: 0x08090B, ink: 0xEEF0F2, dim: 0x858B94, panel: 0x14171C, panel_hi: 0x1E232A, panel_ink: 0xEEF0F2, panel_dim: 0x858B94,
    edge: 0x2A2E35, accent: 0xF2D9A0, accent2: 0x6FD6FF, signal: 0xF2D9A0, well: 0x050608, trace: 0xF2D9A0, material: 0x1E232A, chrome: 0x0D0F13,
    dial: 1, radius: 4, display_font: "Rajdhani", label_font: "Barlow Condensed", ..BASE
};

/// Throat: the tube in warm coral on plum-black glass, the pressure wave and the fingers in teal.
pub static THROAT: FlavourDef = FlavourDef {
    bg: 0x0C0709, ink: 0xF6ECEC, dim: 0x9A8488, panel: 0x1D1216, panel_hi: 0x2A1B20, panel_ink: 0xF6ECEC, panel_dim: 0x9A8488,
    edge: 0x33282B, accent: 0xFF8A7A, accent2: 0x7AE0D0, signal: 0xFF8A7A, well: 0x070405, trace: 0xFF8A7A, material: 0x2A1B20, chrome: 0x140B0E,
    dial: 1, radius: 4, display_font: "Rajdhani", label_font: "Barlow Condensed", ..BASE
};

/// Flock: birds in pale dusk blue on a night sky, the ones singing in sunset orange.
pub static FLOCK: FlavourDef = FlavourDef {
    bg: 0x06080F, ink: 0xEAEEF8, dim: 0x7E88A0, panel: 0x121727, panel_hi: 0x1B2238, panel_ink: 0xEAEEF8, panel_dim: 0x7E88A0,
    edge: 0x292D3A, accent: 0xB7C8FF, accent2: 0xFFB45E, signal: 0xB7C8FF, well: 0x04050B, trace: 0xB7C8FF, material: 0x1B2238, chrome: 0x0A0D18,
    dial: 1, radius: 4, display_font: "Rajdhani", label_font: "Barlow Condensed", ..BASE
};

/// Kepler: starlight trails on space black, suns and planets in gold.
pub static KEPLER: FlavourDef = FlavourDef {
    bg: 0x05060A, ink: 0xF0EEE8, dim: 0x8A8778, panel: 0x14141A, panel_hi: 0x1E1E26, panel_ink: 0xF0EEE8, panel_dim: 0x8A8778,
    edge: 0x2B2B31, accent: 0xE9E4D4, accent2: 0xFFB84D, signal: 0xE9E4D4, well: 0x030407, trace: 0xE9E4D4, material: 0x1E1E26, chrome: 0x0B0B10,
    dial: 1, radius: 4, display_font: "Rajdhani", label_font: "Barlow Condensed", ..BASE
};

/// Strange: a phosphor-green trace on scope glass, the newest stretch of it in magenta.
pub static STRANGE: FlavourDef = FlavourDef {
    bg: 0x050A07, ink: 0xE8F4EC, dim: 0x7A9584, panel: 0x101A14, panel_hi: 0x18261D, panel_ink: 0xE8F4EC, panel_dim: 0x7A9584,
    edge: 0x27322B, accent: 0x7CFF9E, accent2: 0xFF5FD2, signal: 0x7CFF9E, well: 0x030604, trace: 0x7CFF9E, material: 0x18261D, chrome: 0x0A120D,
    dial: 1, radius: 4, display_font: "Rajdhani", label_font: "Barlow Condensed", ..BASE
};

/// Monsoon: rain-blue ripples on wet slate, lightning and the buckets in a warm white.
pub static MONSOON: FlavourDef = FlavourDef {
    bg: 0x070A0D, ink: 0xE9EFF4, dim: 0x7D8B98, panel: 0x121920, panel_hi: 0x1B252E, panel_ink: 0xE9EFF4, panel_dim: 0x7D8B98,
    edge: 0x29313A, accent: 0x9FD8FF, accent2: 0xFFE9A8, signal: 0x9FD8FF, well: 0x04070A, trace: 0x9FD8FF, material: 0x1B252E, chrome: 0x0B1015,
    dial: 1, radius: 4, display_font: "Rajdhani", label_font: "Barlow Condensed", ..BASE
};

/// Biome: moss-green creatures on forest-floor black, the ones singing and the food in warm amber.
pub static BIOME: FlavourDef = FlavourDef {
    bg: 0x060A07, ink: 0xEAF3EA, dim: 0x7C937E, panel: 0x111A12, panel_hi: 0x1A271B, panel_ink: 0xEAF3EA, panel_dim: 0x7C937E,
    edge: 0x29322A, accent: 0xA8E6A1, accent2: 0xFFC38A, signal: 0xA8E6A1, well: 0x040704, trace: 0xA8E6A1, material: 0x1A271B, chrome: 0x0A120B,
    dial: 1, radius: 4, display_font: "Rajdhani", label_font: "Barlow Condensed", ..BASE
};

/// Tank: the water in pale aqua on deep teal-black, the wave makers, walls and microphones in warm sand.
pub static TANK: FlavourDef = FlavourDef {
    bg: 0x05090C, ink: 0xE6F1F5, dim: 0x78909A, panel: 0x0F181D, panel_hi: 0x17242B, panel_ink: 0xE6F1F5, panel_dim: 0x78909A,
    edge: 0x263038, accent: 0x7FE3FF, accent2: 0xFFD08A, signal: 0x7FE3FF, well: 0x03070A, trace: 0x7FE3FF, material: 0x17242B, chrome: 0x091116,
    dial: 1, radius: 4, display_font: "Rajdhani", label_font: "Barlow Condensed", ..BASE
};

/// Gearbox: brass gears on oiled black, the tooth that just struck in hot orange.
pub static GEARBOX: FlavourDef = FlavourDef {
    bg: 0x0C0A06, ink: 0xF4EFE4, dim: 0x988C74, panel: 0x1C1810, panel_hi: 0x29241A, panel_ink: 0xF4EFE4, panel_dim: 0x988C74,
    edge: 0x322D23, accent: 0xE8C070, accent2: 0xFF7A4A, signal: 0xE8C070, well: 0x070603, trace: 0xE8C070, material: 0x29241A, chrome: 0x14110B,
    dial: 1, radius: 4, display_font: "Rajdhani", label_font: "Barlow Condensed", ..BASE
};

/// Ostinato: the notes as pale green dots on night green, the chord of the moment in amber.
pub static OSTINATO: FlavourDef = FlavourDef {
    bg: 0x07110C, ink: 0xE6F3E8, dim: 0x7F9A87, panel: 0x0E1C14, panel_hi: 0x182B20, panel_ink: 0xE6F3E8, panel_dim: 0x7F9A87,
    edge: 0x1F3426, accent: 0x59D98F, accent2: 0xFFA24A, signal: 0x59D98F, well: 0x040A07, trace: 0x59D98F, material: 0x182B20, chrome: 0x0A140E,
    dial: 1, radius: 4, display_font: "Rajdhani", label_font: "Barlow Condensed", ..BASE
};

/// Monolith: a black slab on a horizon of ember orange, the blast in pale gold.
pub static MONOLITH: FlavourDef = FlavourDef {
    bg: 0x0A0908, ink: 0xF2ECE4, dim: 0x938A7E, panel: 0x14120F, panel_hi: 0x211E1A, panel_ink: 0xF2ECE4, panel_dim: 0x938A7E,
    edge: 0x2E2A25, accent: 0xFF7A2E, accent2: 0xFFD08A, signal: 0xFF7A2E, well: 0x060505, trace: 0xFF7A2E, material: 0x211E1A, chrome: 0x100E0C,
    dial: 1, radius: 4, display_font: "Rajdhani", label_font: "Barlow Condensed", ..BASE
};

/// Terrain: the land in lilac on dusk black, the loop and the hills being raised in gold.
pub static TERRAIN: FlavourDef = FlavourDef {
    bg: 0x0A080C, ink: 0xF1ECF6, dim: 0x8F8699, panel: 0x18141D, panel_hi: 0x231D2A, panel_ink: 0xF1ECF6, panel_dim: 0x8F8699,
    edge: 0x2E2933, accent: 0xD9B8FF, accent2: 0xFFD27A, signal: 0xD9B8FF, well: 0x060508, trace: 0xD9B8FF, material: 0x231D2A, chrome: 0x110E15,
    dial: 1, radius: 4, display_font: "Rajdhani", label_font: "Barlow Condensed", ..BASE
};

/// Conductor: the score in coral on concert-hall black, the lead, the pulse and your hands in pale gold.
pub static CONDUCTOR: FlavourDef = FlavourDef {
    bg: 0x0C0707, ink: 0xF6ECEA, dim: 0x9A8480, panel: 0x1D1212, panel_hi: 0x2A1B1A, panel_ink: 0xF6ECEA, panel_dim: 0x9A8480,
    edge: 0x342625, accent: 0xFF9A8A, accent2: 0xF5E6B0, signal: 0xFF9A8A, well: 0x080404, trace: 0xFF9A8A, material: 0x2A1B1A, chrome: 0x150C0C,
    dial: 1, radius: 4, display_font: "Rajdhani", label_font: "Barlow Condensed", ..BASE
};

/// Duet: your phrase in mint on sea black, its answer in rose.
pub static DUET: FlavourDef = FlavourDef {
    bg: 0x060A0B, ink: 0xE8F4F1, dim: 0x7D9A94, panel: 0x101A1B, panel_hi: 0x182627, panel_ink: 0xE8F4F1, panel_dim: 0x7D9A94,
    edge: 0x243233, accent: 0x8AF0CF, accent2: 0xFFB3C7, signal: 0x8AF0CF, well: 0x030607, trace: 0x8AF0CF, material: 0x182627, chrome: 0x0A1213,
    dial: 1, radius: 4, display_font: "Rajdhani", label_font: "Barlow Condensed", ..BASE
};

/// Gesture: the recorded movement in lavender on ink black, the playhead and the recording in rose.
pub static GESTURE: FlavourDef = FlavourDef {
    bg: 0x08070C, ink: 0xEFEAF8, dim: 0x8A84A0, panel: 0x14121D, panel_hi: 0x1E1B2B, panel_ink: 0xEFEAF8, panel_dim: 0x8A84A0,
    edge: 0x2B2838, accent: 0xC9B6FF, accent2: 0xFF9DB0, signal: 0xC9B6FF, well: 0x050409, trace: 0xC9B6FF, material: 0x1E1B2B, chrome: 0x0E0C15,
    dial: 1, radius: 4, display_font: "Rajdhani", label_font: "Barlow Condensed", ..BASE
};

/// Contour: the shape in amber on brown-black, the point it has reached in orange.
pub static CONTOUR: FlavourDef = FlavourDef {
    bg: 0x0B0904, ink: 0xF6F1E2, dim: 0x9A917A, panel: 0x1A160C, panel_hi: 0x262014, panel_ink: 0xF6F1E2, panel_dim: 0x9A917A,
    edge: 0x322C20, accent: 0xFFD166, accent2: 0xFF8A5C, signal: 0xFFD166, well: 0x070502, trace: 0xFFD166, material: 0x262014, chrome: 0x130F08,
    dial: 1, radius: 4, display_font: "Rajdhani", label_font: "Barlow Condensed", ..BASE
};

/// Compare: the signal in sea green on blue-black, the threshold and the gate in amber.
pub static COMPARE: FlavourDef = FlavourDef {
    bg: 0x04090A, ink: 0xE6F3F1, dim: 0x78969A, panel: 0x0C1719, panel_hi: 0x122326, panel_ink: 0xE6F3F1, panel_dim: 0x78969A,
    edge: 0x1F3033, accent: 0x5EE6C8, accent2: 0xFFC46B, signal: 0x5EE6C8, well: 0x020607, trace: 0x5EE6C8, material: 0x122326, chrome: 0x081012,
    dial: 1, radius: 4, display_font: "Rajdhani", label_font: "Barlow Condensed", ..BASE
};

/// Sweep: the moves in ice blue on night blue, the ones held in hot pink.
pub static SWEEP: FlavourDef = FlavourDef {
    bg: 0x040812, ink: 0xE8F1FF, dim: 0x7C8FB0, panel: 0x0C1424, panel_hi: 0x142038, panel_ink: 0xE8F1FF, panel_dim: 0x7C8FB0,
    edge: 0x1F2D47, accent: 0x7CC4FF, accent2: 0xFF6FB5, signal: 0x7CC4FF, well: 0x02050C, trace: 0x7CC4FF, material: 0x142038, chrome: 0x08101E,
    dial: 1, radius: 4, display_font: "Rajdhani", label_font: "Barlow Condensed", ..BASE
};

/// Patina: worn tape in warm amber on dark brown, the second wear in rust.
pub static PATINA: FlavourDef = FlavourDef {
    bg: 0x0F0A06, ink: 0xF6EBD8, dim: 0xA38C6B, panel: 0x1A130C, panel_hi: 0x2A1F14, panel_ink: 0xF6EBD8, panel_dim: 0xA38C6B,
    edge: 0x3A2B1B, accent: 0xF2B45A, accent2: 0xE0693C, signal: 0xF2B45A, well: 0x080503, trace: 0xF2B45A, material: 0x2A1F14, chrome: 0x120D08,
    dial: 1, radius: 4, display_font: "Rajdhani", label_font: "Barlow Condensed", ..BASE
};

/// Skyveil: the northern lights, aurora green on a night sky with a purple lower edge and a red crown.
pub static SKYVEIL: FlavourDef = FlavourDef {
    bg: 0x02060C, ink: 0xE4FFF0, dim: 0x6FA391, panel: 0x07111B, panel_hi: 0x0E2230, panel_ink: 0xE4FFF0, panel_dim: 0x6FA391,
    edge: 0x15303A, accent: 0x4DFFA0, accent2: 0xB06CFF, signal: 0xFF4F6A, well: 0x01040A, trace: 0x4DFFA0, material: 0x0E2230, chrome: 0x050D16,
    dial: 1, radius: 4, display_font: "Rajdhani", label_font: "Barlow Condensed", ..BASE
};

/// Constellation: a star chart in ink blue, gold anchors, pale blue chord stars.
pub static CONSTELLATION: FlavourDef = FlavourDef {
    bg: 0x050914, ink: 0xE8F0FF, dim: 0x9DB0DC, panel: 0x0B1328, panel_hi: 0x142048, panel_ink: 0xE8F0FF, panel_dim: 0x9DB0DC,
    edge: 0x2C3E7A, accent: 0x8FC4FF, accent2: 0xFFCF85, signal: 0xFF9CC4, well: 0x03060E, trace: 0xBFD4FF, material: 0x182454, chrome: 0x070C1C,
    dial: 1, radius: 4, display_font: "Rajdhani", label_font: "Barlow Condensed", ..BASE
};

/// Vantage: a radar room, phosphor green on black with a warm amber for the second hand.
pub static VANTAGE: FlavourDef = FlavourDef {
    bg: 0x010503, ink: 0xDFFFE6, dim: 0x5FA074, panel: 0x061109, panel_hi: 0x0D2415, panel_ink: 0xDFFFE6, panel_dim: 0x5FA074,
    edge: 0x14381F, accent: 0x4DFF8A, accent2: 0xFFB84D, signal: 0xFF5A5A, well: 0x000302, trace: 0x4DFF8A, material: 0x0D2415, chrome: 0x040C07,
    dial: 1, radius: 4, display_font: "Rajdhani", label_font: "Barlow Condensed", ..BASE
};

/// Chisel: a sculptor's bench, warm amber relief on black with a cool blue for the shadow side.
pub static CHISEL: FlavourDef = FlavourDef {
    bg: 0x050403, ink: 0xFFF1DC, dim: 0xA8906E, panel: 0x120D07, panel_hi: 0x261A0C, panel_ink: 0xFFF1DC, panel_dim: 0xA8906E,
    edge: 0x3F2C14, accent: 0xFFB347, accent2: 0x6FB8FF, signal: 0xFF4FA3, well: 0x020201, trace: 0xFFB347, material: 0x261A0C, chrome: 0x0A0705,
    dial: 1, radius: 4, display_font: "Rajdhani", label_font: "Barlow Condensed", ..BASE
};

/// Chipset: the plain look of its own picture (black, warm ink, flat dark tiles) with its one accent, a phosphor green.
pub static CHIPSET: FlavourDef = FlavourDef {
    bg: 0x000000, ink: 0xEDE8DF, dim: 0x8A857C, panel: 0x131313, panel_hi: 0x1E1E1E, panel_ink: 0xEDE8DF, panel_dim: 0x8A857C,
    edge: 0x2A2A2A, accent: 0x9BD67A, accent2: 0xEDE8DF, signal: 0x9BD67A, well: 0x000000, trace: 0x9BD67A, material: 0x1E1E1E, chrome: 0x0A0A0A,
    dial: 1, radius: 4, display_font: "Barlow Condensed", label_font: "Barlow", ..BASE
};

/// Encore: a dark stage, warm white ink, one colour per lane (coral, blue, violet, yellow) and a green for KEEP.
pub static ENCORE: FlavourDef = FlavourDef {
    bg: 0x000000, ink: 0xF2EEE6, dim: 0x8E897E, panel: 0x0C0C10, panel_hi: 0x1A1A22, panel_ink: 0xF2EEE6, panel_dim: 0x8E897E,
    edge: 0x30303A, accent: 0x7CFFB2, accent2: 0x5AB8FF, signal: 0xFF6B5A, well: 0x000000, trace: 0x7CFFB2, material: 0x1A1A22, chrome: 0x08080B,
    dial: 1, radius: 4, display_font: "Rajdhani", label_font: "Barlow Condensed", ..BASE
};

/// Phrase: the plain look of its own picture (black, warm ink, flat dark tiles) with its one accent, a mint green.
pub static PHRASE: FlavourDef = FlavourDef {
    bg: 0x000000, ink: 0xEDE8DF, dim: 0x8A857C, panel: 0x131313, panel_hi: 0x1E1E1E, panel_ink: 0xEDE8DF, panel_dim: 0x8A857C,
    edge: 0x2A2A2A, accent: 0x7FE0C0, accent2: 0xEDE8DF, signal: 0x7FE0C0, well: 0x000000, trace: 0x7FE0C0, material: 0x1E1E1E, chrome: 0x0A0A0A,
    dial: 1, radius: 4, display_font: "Barlow Condensed", label_font: "Barlow", ..BASE
};

/// Scribble: the plain look of its own picture (black, warm ink, flat dark tiles) with its one accent, the orange of
/// the platter's dot.
pub static SCRIBBLE: FlavourDef = FlavourDef {
    bg: 0x000000, ink: 0xEDE8DF, dim: 0x8A857C, panel: 0x131313, panel_hi: 0x1E1E1E, panel_ink: 0xEDE8DF, panel_dim: 0x8A857C,
    edge: 0x2A2A2A, accent: 0xE4572E, accent2: 0xEDE8DF, signal: 0xE4572E, well: 0x000000, trace: 0xE4572E, material: 0x1E1E1E, chrome: 0x0A0A0A,
    dial: 1, radius: 4, display_font: "Barlow Condensed", label_font: "Barlow", ..BASE
};

/// Etch: Scribble's plain black, with the red of its curve (a little lighter than the app's own #CC2C00, which is 3.93:1
/// under black text, so the shell's chips pass the 4.5:1 check).
pub static ETCH: FlavourDef = FlavourDef {
    bg: 0x000000, ink: 0xEDE8DF, dim: 0x8A857C, panel: 0x131313, panel_hi: 0x1E1E1E, panel_ink: 0xEDE8DF, panel_dim: 0x8A857C,
    edge: 0x2A2A2A, accent: 0xE03000, accent2: 0xEDE8DF, signal: 0xE03000, well: 0x000000, trace: 0xE03000, material: 0x1E1E1E, chrome: 0x0A0A0A,
    dial: 1, radius: 4, display_font: "Barlow Condensed", label_font: "Barlow", ..BASE
};

/// Fathom: the same black and red as Etch.
pub static FATHOM: FlavourDef = FlavourDef {
    bg: 0x000000, ink: 0xEDE8DF, dim: 0x8A857C, panel: 0x131313, panel_hi: 0x1E1E1E, panel_ink: 0xEDE8DF, panel_dim: 0x8A857C,
    edge: 0x2A2A2A, accent: 0xE03000, accent2: 0xEDE8DF, signal: 0xE03000, well: 0x000000, trace: 0xE03000, material: 0x1E1E1E, chrome: 0x0A0A0A,
    dial: 1, radius: 4, display_font: "Barlow Condensed", label_font: "Barlow", ..BASE
};

/// Leviathan: abyssal blue-black with a bioluminescent teal, as its slide.
pub static LEVIATHAN: FlavourDef = FlavourDef {
    bg: 0x05080C, ink: 0xE8EEF2, dim: 0x8593A0, panel: 0x0B1219, panel_hi: 0x15202B, panel_ink: 0xE8EEF2, panel_dim: 0x8593A0,
    edge: 0x18222C, accent: 0x2FB3A6, accent2: 0xE8603F, signal: 0x2FB3A6, well: 0x05080C, trace: 0x2FB3A6, material: 0x15202B, chrome: 0x070B10,
    dial: 1, radius: 4, display_font: "Barlow Condensed", label_font: "Barlow", ..BASE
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
        Entry { id: "atlas", name: "Synth", def: &ATLAS },
        Entry { id: "tuner", name: "Tuner", def: &TUNER },
        Entry { id: "membrane", name: "Membrane", def: &MEMBRANE },
        Entry { id: "murmur", name: "Murmur", def: &MURMUR },
        Entry { id: "bent", name: "Bent", def: &BENT },
        Entry { id: "graft", name: "Graft", def: &GRAFT },
        Entry { id: "plate", name: "Plate", def: &PLATE },
        Entry { id: "throat", name: "Throat", def: &THROAT },
        Entry { id: "flock", name: "Flock", def: &FLOCK },
        Entry { id: "kepler", name: "Kepler", def: &KEPLER },
        Entry { id: "strange", name: "Strange", def: &STRANGE },
        Entry { id: "monsoon", name: "Monsoon", def: &MONSOON },
        Entry { id: "biome", name: "Biome", def: &BIOME },
        Entry { id: "tank", name: "Tank", def: &TANK },
        Entry { id: "gearbox", name: "Gearbox", def: &GEARBOX },
        Entry { id: "ostinato", name: "Ostinato", def: &OSTINATO },
        Entry { id: "monolith", name: "Monolith", def: &MONOLITH },
        Entry { id: "terrain", name: "Terrain", def: &TERRAIN },
        Entry { id: "conductor", name: "Conductor", def: &CONDUCTOR },
        Entry { id: "duet", name: "Duet", def: &DUET },
        Entry { id: "gesture", name: "Gesture", def: &GESTURE },
        Entry { id: "contour", name: "Contour", def: &CONTOUR },
        Entry { id: "compare", name: "Compare", def: &COMPARE },
        Entry { id: "sweep", name: "Sweep", def: &SWEEP },
        Entry { id: "patina", name: "Patina", def: &PATINA },
        Entry { id: "skyveil", name: "Skyveil", def: &SKYVEIL },
        Entry { id: "constellation", name: "Constellation", def: &CONSTELLATION },
        Entry { id: "vantage", name: "Vantage", def: &VANTAGE },
        Entry { id: "chisel", name: "Chisel", def: &CHISEL },
        Entry { id: "chipset", name: "Chipset", def: &CHIPSET },
        Entry { id: "phrase", name: "Phrase", def: &PHRASE },
        Entry { id: "encore", name: "Encore", def: &ENCORE },
        Entry { id: "scribble", name: "Scribble", def: &SCRIBBLE },
        Entry { id: "etch", name: "Etch", def: &ETCH },
        Entry { id: "fathom", name: "Fathom", def: &FATHOM },
        Entry { id: "leviathan", name: "Leviathan", def: &LEVIATHAN },
    ],
};
