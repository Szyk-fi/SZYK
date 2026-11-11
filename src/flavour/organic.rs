//! Family 5: Generative and organic: soft light, growth, drifting dots. Twelve apps, twelve worlds.
//!
//! Each app has its own palette, type pairing and scene (see `flavour_family_organic.slint` and
//! `flavour_organic_scenes_*.slint`). The scene is chosen by `bevel`, which for this family carries the app's
//! scene code (1 Anemone, 2 Nebula, 3 Singularity, 4 Swarm, 5 Orbit, 6 Constellation, 7 Dream, 8 Vistas, 9 Wisp,
//! 10 Pam's Workout, 11 Natural Gate, 12 Turing Machine); the other style numbers still say what they say for the shared parts (buttons,
//! the hint row). Nothing outside this file and the organic .slint files needs to change.
use super::*;

/// The family's starting look: dark natural light, serif display type, soft round shapes.
pub const BASE: FlavourDef = FlavourDef {
    family: Family::Organic,
    bg: 0x0F1B14,
    ink: 0xFBE9EE,
    dim: 0xB5CBB9,
    panel: 0x1B3125,
    panel_hi: 0x25422F,
    panel_ink: 0xFBE9EE,
    panel_dim: 0xB5CBB9,
    edge: 0x4F7A5A,
    accent: 0xFF8FB1,
    accent2: 0xB7E08A,
    signal: 0xFFD4A8,
    well: 0x0C130F,
    trace: 0xFFB3C9,
    material: 0x2C5A3C,
    chrome: 0x0B140F,
    backdrop: 5,
    dial: 1,
    header: 0,
    meter: 0,
    scope: 3,
    button: 3,
    anim: 3,
    radius: 14,
    bevel: 0,
    display_font: "DM Serif Display",
    label_font: "Barlow",
    mono_font: "IBM Plex Mono",
};

/// Which apps are in this family (every shipped app is in exactly one family; a test checks it).
pub const APPS: &[&str] = &["bloom", "nebula", "singularity", "swarm", "orbit", "constellation", "dream", "vistas", "bebot", "pams", "natural_gate", "turing_machine", "colossus", "pomplemouse"];

/// Anemone: blush rings and glowing chord dots over night moss.
pub static ANEMONE: FlavourDef = FlavourDef { bevel: 1, ..BASE };

/// Nebula: violet gas, cyan wells, amber fire.
pub static NEBULA: FlavourDef = FlavourDef {
    bg: 0x090618, ink: 0xEFE8FF, dim: 0xB4A8DA, panel: 0x17102E, panel_hi: 0x231845, panel_ink: 0xEFE8FF, panel_dim: 0xB4A8DA,
    edge: 0x4B3A86, accent: 0xC9A6FF, accent2: 0x6FD4FF, signal: 0x8EF0C8, well: 0x05030F, trace: 0xD8C2FF, material: 0x2A1B5E, chrome: 0x06040F,
    button: 2, radius: 10, bevel: 2, display_font: "Rajdhani", label_font: "Rajdhani", mono_font: "Share Tech Mono", ..BASE
};

/// Singularity: dune light, umber and honey.
pub static SINGULARITY: FlavourDef = FlavourDef {
    bg: 0x24110A, ink: 0xFFE9C8, dim: 0xD9B98C, panel: 0x3A1E0F, panel_hi: 0x4A2812, panel_ink: 0xFFE9C8, panel_dim: 0xD9B98C,
    edge: 0x8A5A2C, accent: 0xF0B866, accent2: 0xFF8A4D, signal: 0xFFD99A, well: 0x1A0C06, trace: 0xFFD99A, material: 0x7A461C, chrome: 0x1B0C06,
    button: 0, radius: 12, bevel: 3, mono_font: "Space Mono", ..BASE
};

/// Swarm: fireflies over a black meadow.
pub static SWARM: FlavourDef = FlavourDef {
    bg: 0x020604, ink: 0xE6FFD0, dim: 0x9CC48A, panel: 0x0B1D10, panel_hi: 0x12301A, panel_ink: 0xE6FFD0, panel_dim: 0x9CC48A,
    edge: 0x2F6A3C, accent: 0xD6FF72, accent2: 0x6FE0A0, signal: 0xB6FF7A, well: 0x020604, trace: 0xD6FF72, material: 0x1D4D27, chrome: 0x010402,
    button: 2, radius: 8, bevel: 4, display_font: "Space Mono", label_font: "Space Mono", mono_font: "Space Mono", ..BASE
};

/// Orbit: gold lanes on indigo.
pub static ORBIT: FlavourDef = FlavourDef {
    bg: 0x0F1030, ink: 0xF6EBCB, dim: 0xB7B2E0, panel: 0x1A1A4A, panel_hi: 0x242266, panel_ink: 0xF6EBCB, panel_dim: 0xB7B2E0,
    edge: 0x5A52B0, accent: 0xF3C477, accent2: 0x9A8CFF, signal: 0xFFE2A0, well: 0x080920, trace: 0xF3C477, material: 0x3A3290, chrome: 0x0B0C26,
    button: 2, radius: 16, bevel: 5, display_font: "Barlow", label_font: "Barlow Condensed", mono_font: "Share Tech Mono", ..BASE
};

/// Constellation: a star chart in ink blue.
pub static CONSTELLATION: FlavourDef = FlavourDef {
    bg: 0x070B1C, ink: 0xE4ECFF, dim: 0xA3B5E0, panel: 0x101935, panel_hi: 0x182450, panel_ink: 0xE4ECFF, panel_dim: 0xA3B5E0,
    edge: 0x3A4E92, accent: 0xFFD98A, accent2: 0x7AA2FF, signal: 0xBFD4FF, well: 0x04060F, trace: 0xE4ECFF, material: 0x24336A, chrome: 0x050818,
    button: 2, radius: 4, bevel: 6, display_font: "Barlow Condensed", label_font: "Barlow Condensed", mono_font: "Share Tech Mono", ..BASE
};

/// Dream: pastel watercolour, the one daylight app of the family.
pub static DREAM: FlavourDef = FlavourDef {
    bg: 0xF4EAF7, ink: 0x34284A, dim: 0x5E4F7A, panel: 0xFFFFFF, panel_hi: 0xFFF6FB, panel_ink: 0x34284A, panel_dim: 0x5E4F7A,
    edge: 0xCDB8E0, accent: 0x6B3FA8, accent2: 0xD0558F, signal: 0x2E9E7A, well: 0x2B2140, trace: 0xFFC8E6, material: 0xE0CDF0, chrome: 0xEADCF2,
    button: 3, radius: 18, bevel: 7, display_font: "Righteous", label_font: "Barlow", mono_font: "Barlow", ..BASE
};

/// Vistas: a dusk landscape in five ridges.
pub static VISTAS: FlavourDef = FlavourDef {
    bg: 0x1B1540, ink: 0xFFE7D0, dim: 0xE2B8B0, panel: 0x2B2058, panel_hi: 0x3A2C70, panel_ink: 0xFFE7D0, panel_dim: 0xE2B8B0,
    edge: 0x8A4A78, accent: 0xFF9F6B, accent2: 0xF9C784, signal: 0xFFD79A, well: 0x120F2E, trace: 0xFFE9C8, material: 0x4A3070, chrome: 0x151034,
    button: 0, radius: 10, bevel: 8, display_font: "Barlow Condensed", label_font: "Barlow Condensed", mono_font: "IBM Plex Mono", ..BASE
};

/// Wisp: a bioluminescent will-o-the-wisp.
pub static WISP: FlavourDef = FlavourDef {
    bg: 0x02080C, ink: 0xDFFFF8, dim: 0x8CD8CC, panel: 0x07242B, panel_hi: 0x0B343C, panel_ink: 0xDFFFF8, panel_dim: 0x8CD8CC,
    edge: 0x2C7F86, accent: 0x67F0DC, accent2: 0xFFB86B, signal: 0x7FF5E3, well: 0x02101A, trace: 0x67F0DC, material: 0x0E3A40, chrome: 0x01060A,
    button: 3, radius: 12, bevel: 9, display_font: "Barlow", label_font: "Barlow", mono_font: "IBM Plex Mono", ..BASE
};

/// Pam's Workout: streams of light across dark teal water.
pub static PAMS_WORKOUT: FlavourDef = FlavourDef {
    bg: 0x04202A, ink: 0xD8FFFA, dim: 0x8FD0CC, panel: 0x083540, panel_hi: 0x0C4552, panel_ink: 0xD8FFFA, panel_dim: 0x8FD0CC,
    edge: 0x2E8A96, accent: 0xFFE08A, accent2: 0x3FB7C4, signal: 0x7EF0F0, well: 0x021218, trace: 0xC8FFFA, material: 0x0B5A66, chrome: 0x03161E,
    button: 0, radius: 12, bevel: 10, display_font: "Rajdhani", label_font: "Rajdhani", mono_font: "IBM Plex Mono", ..BASE
};

/// Natural Gate: dressed stone and two gated channels.
pub static NATURAL_GATE: FlavourDef = FlavourDef {
    bg: 0x14272A, ink: 0xE2FBF6, dim: 0x9CC8C2, panel: 0x1F3A3E, panel_hi: 0x2A4B50, panel_ink: 0xE2FBF6, panel_dim: 0x9CC8C2,
    edge: 0x4F8A88, accent: 0xFFD278, accent2: 0x3FD0C4, signal: 0xBDFFF2, well: 0x0C2630, trace: 0xBDFFF2, material: 0x2C4A48, chrome: 0x0F1E21,
    button: 2, radius: 4, bevel: 11, display_font: "Barlow Condensed", label_font: "Barlow Condensed", mono_font: "IBM Plex Mono", ..BASE
};

/// Turing Machine: a vintage shift-register panel, brass on racing green.
pub static TURING_MACHINE: FlavourDef = FlavourDef {
    bg: 0x16251D, ink: 0xF3E6C4, dim: 0xB7C4A6, panel: 0x1F3328, panel_hi: 0x2A4434, panel_ink: 0xF3E6C4, panel_dim: 0xB7C4A6,
    edge: 0xC29A52, accent: 0xFFB23A, accent2: 0x7FF09A, signal: 0x7FF09A, well: 0x0B110D, trace: 0xFFB23A, material: 0x5C4520, chrome: 0x0F1912,
    button: 1, radius: 4, bevel: 12, display_font: "Share Tech Mono", label_font: "Barlow Condensed", mono_font: "Share Tech Mono", ..BASE
};

pub static TABLE: FamilyTable = FamilyTable {
    family: Family::Organic,
    apps: APPS,
    base: &BASE,
    entries: &[
        Entry { id: "bloom", name: "Anemone", def: &ANEMONE },
        Entry { id: "nebula", name: "Nebula", def: &NEBULA },
        Entry { id: "singularity", name: "Singularity", def: &SINGULARITY },
        Entry { id: "swarm", name: "Swarm", def: &SWARM },
        Entry { id: "orbit", name: "Orbit", def: &ORBIT },
        Entry { id: "constellation", name: "Constellation", def: &CONSTELLATION },
        Entry { id: "dream", name: "Dream", def: &DREAM },
        Entry { id: "vistas", name: "Vistas", def: &VISTAS },
        Entry { id: "bebot", name: "Wisp", def: &WISP },
        Entry { id: "pams", name: "Pam's Workout", def: &PAMS_WORKOUT },
        Entry { id: "natural_gate", name: "Natural Gate", def: &NATURAL_GATE },
        Entry { id: "turing_machine", name: "Turing Machine", def: &TURING_MACHINE },
    ],
};
