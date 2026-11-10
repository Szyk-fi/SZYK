//! Family 3: Tape and analog studio: paper, reels, VU needles, brass.
//!
//! Each of the first eight apps has its own colour world and its own hero (see docs/APP_FLAVOURS.md):
//! Looper (reel-to-reel deck), Studio (warm console), Master (brass mastering desk), Memories (film archive),
//! Radio (valve-radio dial glass), Now Playing (record sleeve and vinyl), Field (canvas field recorder),
//! Projects (manila filing shelf); Rhodes (a Mark I suitcase piano) joins them on the generic body. `bevel` carries the variant code (61 to 68) the bodies branch on, as the
//! modular family does; nothing draws a bevel from it.
use super::*;

/// The family's starting look: palette, material, type and styles every app in it can inherit.
pub const BASE: FlavourDef = FlavourDef {
    family: Family::TapeStudio,
    bg: 0x1F1A14,
    ink: 0xEBDDC3,
    dim: 0xB0A48C,
    panel: 0xE8DFC9,
    panel_hi: 0xF3ECDA,
    panel_ink: 0x2B241B,
    panel_dim: 0x625640,
    edge: 0x8A7C60,
    accent: 0xE8673A,
    accent2: 0x2F7C6E,
    signal: 0x6FBF73,
    well: 0x2A241C,
    trace: 0xF0E2C4,
    material: 0x3A2F22,
    chrome: 0x17130E,
    backdrop: 4,
    dial: 6,
    header: 2,
    meter: 2,
    scope: 0,
    button: 1,
    anim: 2,
    radius: 4,
    bevel: 2,
    display_font: "DM Serif Display",
    label_font: "Barlow Condensed",
    mono_font: "Space Mono",
};

/// Which apps are in this family (every shipped app is in exactly one family; a test checks it).
pub const APPS: &[&str] = &["looper", "studio", "master", "memories", "radio", "now_playing", "field", "projects", "rhodes"];

/// Looper: a reel-to-reel deck. Oxide-brown cheeks, a warm aluminium deck plate, orange record lamp.
pub static LOOPER: FlavourDef = FlavourDef {
    bg: 0x1B130E,
    ink: 0xF1E3C8,
    dim: 0xC2B193,
    panel: 0xCFC6B4,
    panel_hi: 0xE2DACA,
    panel_ink: 0x241B12,
    panel_dim: 0x54483A,
    edge: 0x7E6F58,
    accent: 0xFF8A3D,
    accent2: 0x5BC0A8,
    signal: 0x7BD88A,
    well: 0x120C08,
    trace: 0xF2B27A,
    material: 0x4A3626,
    chrome: 0x120C08,
    backdrop: 2,
    dial: 6,
    header: 0,
    meter: 2,
    bevel: 61,
    display_font: "Barlow Condensed",
    label_font: "Barlow Condensed",
    mono_font: "Space Mono",
    ..BASE
};

/// Studio: a warm console. Maple wood, brass, cream keycaps, amber lamps.
pub static STUDIO: FlavourDef = FlavourDef {
    bg: 0x1E1712,
    ink: 0xF0E2C6,
    dim: 0xC0AE8E,
    panel: 0xD8BC8A,
    panel_hi: 0xE9D3A8,
    panel_ink: 0x2A1D10,
    panel_dim: 0x5E4A2D,
    edge: 0x8A7048,
    accent: 0xF5B14A,
    accent2: 0x4FB59C,
    signal: 0x7DD58B,
    well: 0x120D08,
    trace: 0xF5C677,
    material: 0x5A3A22,
    chrome: 0x140E09,
    backdrop: 2,
    dial: 4,
    header: 0,
    meter: 1,
    button: 1,
    bevel: 62,
    display_font: "Barlow",
    label_font: "Barlow Condensed",
    mono_font: "IBM Plex Mono",
    ..BASE
};

/// Master: a mastering desk in brass. Champagne-brass plate, black meter windows, lamp-yellow accent.
pub static MASTER: FlavourDef = FlavourDef {
    bg: 0x17130C,
    ink: 0xF2E6C8,
    dim: 0xC4B48E,
    panel: 0xC8A55A,
    panel_hi: 0xE0C47E,
    panel_ink: 0x20170A,
    panel_dim: 0x4F3C14,
    edge: 0x7A5F24,
    accent: 0xFFC857,
    accent2: 0x62C9B0,
    signal: 0x8CE08C,
    well: 0x0E0B06,
    trace: 0xFFD27A,
    material: 0x3A2C14,
    chrome: 0x100D07,
    backdrop: 1,
    dial: 2,
    header: 2,
    meter: 2,
    bevel: 63,
    display_font: "DM Serif Display",
    label_font: "Barlow Condensed",
    mono_font: "Share Tech Mono",
    ..BASE
};

/// Memories: a film archive. Dark film box, white-bordered prints, red grease-pencil accent.
pub static MEMORIES: FlavourDef = FlavourDef {
    bg: 0x211B17,
    ink: 0xF4EBDB,
    dim: 0xC7B9A3,
    panel: 0xF1EBDD,
    panel_hi: 0xFAF6EC,
    panel_ink: 0x2B241B,
    panel_dim: 0x6B5E4B,
    edge: 0x9A8C74,
    accent: 0xFF6A4D,
    accent2: 0x6FA8A0,
    signal: 0x8FCB8A,
    well: 0x2A231D,
    trace: 0xEFE3CA,
    material: 0x3B2F25,
    chrome: 0x171210,
    backdrop: 0,
    dial: 7,
    header: 2,
    meter: 0,
    bevel: 64,
    display_font: "DM Serif Display",
    label_font: "Barlow",
    mono_font: "Space Mono",
    ..BASE
};

/// Radio: a valve set. Walnut cabinet, glowing amber dial glass, Bakelite knobs.
pub static RADIO: FlavourDef = FlavourDef {
    bg: 0x1A0F0A,
    ink: 0xF6E3C0,
    dim: 0xCDB48E,
    panel: 0x3A2314,
    panel_hi: 0x4A2E1A,
    panel_ink: 0xF6E3C0,
    panel_dim: 0xCDB48E,
    edge: 0x8C5F34,
    accent: 0xFFA040,
    accent2: 0x7FD0B8,
    signal: 0x9BE08A,
    well: 0x24140B,
    trace: 0xFFD79A,
    material: 0x5A3418,
    chrome: 0x120A06,
    backdrop: 0,
    dial: 2,
    header: 4,
    meter: 2,
    bevel: 65,
    display_font: "Righteous",
    label_font: "Barlow Condensed",
    mono_font: "Space Mono",
    ..BASE
};

/// Now Playing: a record sleeve. Black vinyl, a teal label, album-card grid.
pub static NOW_PLAYING: FlavourDef = FlavourDef {
    bg: 0x0E0E12,
    ink: 0xF1EFEA,
    dim: 0xB4B2AC,
    panel: 0x1C1C22,
    panel_hi: 0x26262E,
    panel_ink: 0xF1EFEA,
    panel_dim: 0xB4B2AC,
    edge: 0x4A4A54,
    accent: 0x3CCDB8,
    accent2: 0xF2A65A,
    signal: 0x6EE08A,
    well: 0x08080A,
    trace: 0xE9E7E0,
    material: 0x2A2A32,
    chrome: 0x08080A,
    backdrop: 0,
    dial: 6,
    header: 2,
    meter: 1,
    bevel: 66,
    display_font: "Barlow",
    label_font: "Rajdhani",
    mono_font: "IBM Plex Mono",
    ..BASE
};

/// Field: a canvas-bound field recorder. Khaki canvas, graph paper, amber VU lamp.
pub static FIELD: FlavourDef = FlavourDef {
    bg: 0x221F14,
    ink: 0xEFE8CE,
    dim: 0xC1B895,
    panel: 0xCDBF94,
    panel_hi: 0xDDD0A8,
    panel_ink: 0x25200F,
    panel_dim: 0x4E4520,
    edge: 0x7C7248,
    accent: 0xF0A53A,
    accent2: 0x6FB089,
    signal: 0x8ED67C,
    well: 0x1A180F,
    trace: 0xE9DDB0,
    material: 0x4A4426,
    chrome: 0x191710,
    backdrop: 0,
    dial: 5,
    header: 0,
    meter: 2,
    scope: 2,
    bevel: 67,
    display_font: "Barlow Condensed",
    label_font: "Space Mono",
    mono_font: "Space Mono",
    ..BASE
};

/// Projects: a manila filing shelf. Desk-brown, manila folders, index tabs, a red stamp.
pub static PROJECTS: FlavourDef = FlavourDef {
    bg: 0x2A2118,
    ink: 0xF3E6CC,
    dim: 0xCDB993,
    panel: 0xE5C98E,
    panel_hi: 0xF0DAA8,
    panel_ink: 0x2B1F0E,
    panel_dim: 0x62491F,
    edge: 0x9A7C42,
    accent: 0xFF7A59,
    accent2: 0x5F9C94,
    signal: 0x8FCB8A,
    well: 0x1E170F,
    trace: 0xEBD7AA,
    material: 0x4A3A28,
    chrome: 0x1C150E,
    backdrop: 4,
    dial: 7,
    header: 1,
    meter: 0,
    bevel: 68,
    display_font: "DM Serif Display",
    label_font: "Barlow Condensed",
    mono_font: "Space Mono",
    ..BASE
};

/// Rhodes (rhodes): a Mark I suitcase, black vinyl under a silver-sparkle top, chrome legends and the orange badge.
/// The family's generic body carries it (variant 69 has no body of its own; only Looper 61 and Field 67 have).
pub static RHODES: FlavourDef = FlavourDef {
    bg: 0x111513,
    ink: 0xE8EFE6,
    dim: 0xA3AFA2,
    panel: 0xBCC3C4,
    panel_hi: 0xD6DCDD,
    panel_ink: 0x16191A,
    panel_dim: 0x454B4E,
    edge: 0x6E767A,
    accent: 0xFF9A2E,
    accent2: 0x4FB0A0,
    signal: 0x7CE38B,
    well: 0x070A09,
    trace: 0xB5D8C5,
    material: 0x1B1F1E,
    chrome: 0x0A0D0C,
    backdrop: 1,
    dial: 0,
    meter: 2,
    scope: 1,
    button: 1,
    radius: 5,
    bevel: 69,
    display_font: "Barlow Condensed",
    label_font: "Barlow Condensed",
    mono_font: "IBM Plex Mono",
    ..BASE
};

pub static TABLE: FamilyTable = FamilyTable {
    family: Family::TapeStudio,
    apps: APPS,
    base: &BASE,
    entries: &[
        Entry { id: "looper", name: "Looper", def: &LOOPER },
        Entry { id: "studio", name: "Studio", def: &STUDIO },
        Entry { id: "master", name: "Master", def: &MASTER },
        Entry { id: "memories", name: "Memories", def: &MEMORIES },
        Entry { id: "radio", name: "Radio", def: &RADIO },
        Entry { id: "now_playing", name: "Now Playing", def: &NOW_PLAYING },
        Entry { id: "field", name: "Field", def: &FIELD },
        Entry { id: "projects", name: "Projects", def: &PROJECTS },
        Entry { id: "rhodes", name: "Rhodes", def: &RHODES },
    ],
};
