//! Family 4: Retro computer and CRT: phosphor, scanlines, terminal type.
//!
//! Six apps, six different machines: Orca (green phosphor glyph terminal), Norns (matte greyscale OLED
//! with encoder rings), Files (amber file-manager terminal), MIDI Learn (blue DOS patchbay), Cards (a
//! punched-card rack) and Ledger (green-ledger tracker). `bevel` carries the variant code (71 to 76) the
//! bodies branch on, as the modular family does; nothing draws a bevel from it.
use super::*;

/// The family's starting look: palette, material, type and styles every app in it can inherit.
pub const BASE: FlavourDef = FlavourDef {
    family: Family::RetroCrt,
    bg: 0x040A05,
    ink: 0xA8F5B0,
    dim: 0x6CBF77,
    panel: 0x0A150C,
    panel_hi: 0x102016,
    panel_ink: 0xA8F5B0,
    panel_dim: 0x6CBF77,
    edge: 0x2E6B38,
    accent: 0xFFD23F,
    accent2: 0x4FE3FF,
    signal: 0x6CFF7A,
    well: 0x030803,
    trace: 0x7CFF8F,
    material: 0x0F2414,
    chrome: 0x061008,
    backdrop: 6,
    dial: 7,
    header: 3,
    meter: 1,
    scope: 1,
    button: 2,
    anim: 1,
    radius: 2,
    bevel: 0,
    display_font: "VT323",
    label_font: "VT323",
    mono_font: "VT323",
};

/// Which apps are in this family (every shipped app is in exactly one family; a test checks it).
pub const APPS: &[&str] = &["orca", "norns", "files", "midi_learn", "cards", "probe", "ledger", "emcee", "sylph", "acidlab"];

/// Orca: a green phosphor terminal. The glyph grid is the hero, in a curved-glass bezel.
pub static ORCA: FlavourDef = FlavourDef {
    bg: 0x040F08,
    ink: 0x9DFFB8,
    dim: 0x62C27E,
    panel: 0x07180E,
    panel_hi: 0x0C2416,
    panel_ink: 0xA8FFC0,
    panel_dim: 0x6FC98A,
    edge: 0x1F7A3E,
    accent: 0x38FF7A,
    accent2: 0xFFD23F,
    signal: 0x4DFF8C,
    well: 0x020905,
    trace: 0x4DFF8C,
    material: 0x0B2A16,
    chrome: 0x020804,
    bevel: 71,
    ..BASE
};

/// Norns: a matte grey bezel round a greyscale OLED and three encoders.
pub static NORNS: FlavourDef = FlavourDef {
    bg: 0x0E0E10,
    ink: 0xE8E8EA,
    dim: 0xA4A4AA,
    panel: 0x1C1C20,
    panel_hi: 0x26262B,
    panel_ink: 0xEDEDEF,
    panel_dim: 0xA4A4AA,
    edge: 0x44444C,
    accent: 0xF4F4F6,
    accent2: 0x8E8E96,
    signal: 0xF4F4F6,
    well: 0x000000,
    trace: 0xFFFFFF,
    material: 0x202024,
    chrome: 0x09090B,
    backdrop: 3,
    dial: 3,
    header: 0,
    meter: 0,
    scope: 0,
    button: 0,
    anim: 0,
    radius: 6,
    bevel: 72,
    display_font: "Rajdhani",
    label_font: "Rajdhani",
    mono_font: "Share Tech Mono",
    ..BASE
};

/// Files: an amber CRT file manager, block cursor and `ls -l` columns.
pub static FILES: FlavourDef = FlavourDef {
    bg: 0x120A00,
    ink: 0xFFC24A,
    dim: 0xC98F1C,
    panel: 0x1C1000,
    panel_hi: 0x2A1A02,
    panel_ink: 0xFFC24A,
    panel_dim: 0xD19A2A,
    edge: 0x7A5200,
    accent: 0xFFB000,
    accent2: 0x8CE0A8,
    signal: 0xFFB000,
    well: 0x0A0500,
    trace: 0xFFB800,
    material: 0x241600,
    chrome: 0x0A0500,
    bevel: 73,
    display_font: "Share Tech Mono",
    label_font: "Share Tech Mono",
    mono_font: "Share Tech Mono",
    ..BASE
};

/// MIDI Learn: a blue DOS screen with a patchbay of wires and lamp pills.
pub static MIDI_LEARN: FlavourDef = FlavourDef {
    bg: 0x0A0A6E,
    ink: 0xFFFFFF,
    dim: 0xA8D0FF,
    panel: 0x1818A0,
    panel_hi: 0x2424B8,
    panel_ink: 0xFFFFFF,
    panel_dim: 0xB5D6FF,
    edge: 0x7A8CFF,
    accent: 0xFFFF55,
    accent2: 0x55FFFF,
    signal: 0x55FF55,
    well: 0x05054A,
    trace: 0x66FFFF,
    material: 0x10107E,
    chrome: 0x06064A,
    backdrop: 0,
    button: 3,
    anim: 0,
    radius: 0,
    bevel: 74,
    display_font: "IBM Plex Mono",
    label_font: "IBM Plex Mono",
    mono_font: "IBM Plex Mono",
    ..BASE
};

/// Cards: a punched-card slot rack. Cream cards in dark slots, one orange index corner.
pub static CARDS: FlavourDef = FlavourDef {
    bg: 0x16181C,
    ink: 0xECE5D0,
    dim: 0xB4AD99,
    panel: 0xEFE2B8,
    panel_hi: 0xF8EFD0,
    panel_ink: 0x25221A,
    panel_dim: 0x5E563F,
    edge: 0x6B6F78,
    accent: 0xFF6A3D,
    accent2: 0x62C9B8,
    signal: 0x7CE08A,
    well: 0x0F1114,
    trace: 0xECE5D0,
    material: 0x23262B,
    chrome: 0x101215,
    backdrop: 3,
    button: 1,
    anim: 0,
    radius: 3,
    bevel: 75,
    display_font: "Rajdhani",
    label_font: "Rajdhani",
    mono_font: "Share Tech Mono",
    ..BASE
};

/// Ledger: a ledger-green tracker. Pale ledger paper rules over dark baize, current row in inverse video.
pub static LEDGER: FlavourDef = FlavourDef {
    bg: 0x0C2418,
    ink: 0xDCEBCF,
    dim: 0xA6C2A0,
    panel: 0xDCE8C8,
    panel_hi: 0xEAF2DA,
    panel_ink: 0x10301E,
    panel_dim: 0x486A4C,
    edge: 0x3F7A58,
    accent: 0xFFD66B,
    accent2: 0x7FD6B0,
    signal: 0xB6F0B2,
    well: 0x081A11,
    trace: 0xB6F0B2,
    material: 0x123826,
    chrome: 0x071A10,
    backdrop: 3,
    dial: 4,
    header: 0,
    meter: 1,
    scope: 2,
    button: 1,
    anim: 0,
    radius: 2,
    bevel: 76,
    display_font: "DM Serif Display",
    label_font: "Barlow Condensed",
    mono_font: "IBM Plex Mono",
    ..BASE
};

pub static TABLE: FamilyTable = FamilyTable {
    family: Family::RetroCrt,
    apps: APPS,
    base: &BASE,
    entries: &[
        Entry { id: "orca", name: "Orca", def: &ORCA },
        Entry { id: "norns", name: "Norns", def: &NORNS },
        Entry { id: "files", name: "Files", def: &FILES },
        Entry { id: "midi_learn", name: "MIDI Learn", def: &MIDI_LEARN },
        Entry { id: "cards", name: "Cards", def: &CARDS },
        Entry { id: "ledger", name: "Ledger", def: &LEDGER },
    ],
};
