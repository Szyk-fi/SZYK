//! Family 1: Hardware synth: faceplates, knurled knobs, wood and aluminium. Exemplar: Plaits.
//!
//! Own this file to flavour the apps listed in `APPS`: give each a `pub static` (start from `..BASE`) and an
//! `Entry` below. Nothing outside this file (and `flavour_family_hardware_synth.slint`) needs to change.
//!
//! One body per app. `HardwareSynthBody` (flavour_family_hardware_synth.slint) picks the app's own body by
//! `bevel`, which in this family is the *variant code* and not a corner width (no body draws a bevel): 2 Plaits,
//! 3 Braids, 4 Elements, 5 June-60, 6 Rev2, 7 Dexed, 8 Hydra, 9 Analog Drums, 10 Keyboard, 11 Vocoder, 12 Starlab. A test
//! keeps the codes unique.
use super::*;

/// The family's starting look: palette, material, type and styles every app in it can inherit.
pub const BASE: FlavourDef = FlavourDef {
    family: Family::HardwareSynth,
    bg: 0x1A110B,
    ink: 0xF0E4CC,
    dim: 0xB3A68E,
    panel: 0xBCC1C7,
    panel_hi: 0xD8DCE0,
    panel_ink: 0x1C1F23,
    panel_dim: 0x474D55,
    edge: 0x7C838B,
    accent: 0xFF8A1F,
    accent2: 0x0E8F78,
    signal: 0x52E05A,
    well: 0x0A0B0C,
    trace: 0xFFAA3D,
    material: 0x84502D,
    chrome: 0x22150D,
    backdrop: 2,
    dial: 0,
    header: 0,
    meter: 2,
    scope: 1,
    button: 1,
    anim: 1,
    radius: 6,
    bevel: 2,
    display_font: "Barlow Condensed",
    label_font: "Barlow Condensed",
    mono_font: "IBM Plex Mono",
};

/// Which apps are in this family (every shipped app is in exactly one family; a test checks it).
pub const APPS: &[&str] = &["plaits", "braids", "elements", "june60", "prophet", "dexed", "hydra", "analog_drums", "keyboard", "vocoder", "starlab", "amp_neural"];

pub static PLAITS: FlavourDef = FlavourDef { ..BASE };

/// Braids (braids): black-oxide steel, copper legends, a red LED display and a pixel-matrix glass. Variant 3.
pub static BRAIDS: FlavourDef = FlavourDef {
    bg: 0x120F0D,
    ink: 0xF2E6D8,
    dim: 0xBBA797,
    panel: 0x24201E,
    panel_hi: 0x34302C,
    panel_ink: 0xF0E2D0,
    panel_dim: 0xB8A28F,
    edge: 0x57493F,
    accent: 0xE9944F,
    accent2: 0x4FC3B5,
    signal: 0x7CE38B,
    well: 0x080505,
    trace: 0xFF6A4A,
    material: 0x3A2A20,
    chrome: 0x0C0A09,
    backdrop: 1,
    dial: 3,
    meter: 1,
    scope: 0,
    button: 2,
    radius: 4,
    bevel: 3,
    display_font: "Share Tech Mono",
    label_font: "Rajdhani",
    mono_font: "Share Tech Mono",
    ..BASE
};

/// Elements (elements): pale ash, bronze, a struck bar; Bakelite pointers. Variant 4.
pub static ELEMENTS: FlavourDef = FlavourDef {
    bg: 0x1E1610,
    ink: 0xF3E6CC,
    dim: 0xC2AE8C,
    panel: 0xD6C29C,
    panel_hi: 0xE6D6B4,
    panel_ink: 0x2A1D10,
    panel_dim: 0x5A4630,
    edge: 0x8E7650,
    accent: 0xC8782A,
    accent2: 0x2F8A86,
    signal: 0x6CC070,
    well: 0x14110D,
    trace: 0xE8B65C,
    material: 0x7A5A36,
    chrome: 0x150F0A,
    backdrop: 4,
    dial: 2,
    meter: 2,
    scope: 0,
    button: 1,
    radius: 5,
    bevel: 4,
    display_font: "DM Serif Display",
    label_font: "Barlow Condensed",
    mono_font: "IBM Plex Mono",
    ..BASE
};

/// June-60 (june60): sage-green panel, cream legends, orange lit window, long faders. Variant 5.
pub static JUNE_60: FlavourDef = FlavourDef {
    bg: 0x13201A,
    ink: 0xF4EACB,
    dim: 0xB5C4A8,
    panel: 0x2F5D4A,
    panel_hi: 0x3B7260,
    panel_ink: 0xF6ECCD,
    panel_dim: 0xC8D9BE,
    edge: 0x1B3A2D,
    accent: 0xFF8B2B,
    accent2: 0xF4D35E,
    signal: 0x7BE08E,
    well: 0x0C130F,
    trace: 0xFFB45E,
    material: 0x1B3A2D,
    chrome: 0x0E1712,
    backdrop: 0,
    dial: 4,
    meter: 1,
    scope: 1,
    button: 1,
    radius: 5,
    bevel: 5,
    display_font: "Barlow",
    label_font: "Barlow Condensed",
    mono_font: "Share Tech Mono",
    ..BASE
};

/// Rev2 (prophet): black panel between thick walnut cheeks, coloured-cap mini knobs, the keybed. Variant 6.
pub static REV2: FlavourDef = FlavourDef {
    bg: 0x120D09,
    ink: 0xF1E8D8,
    dim: 0xB7A894,
    panel: 0x1B1B1D,
    panel_hi: 0x28282B,
    panel_ink: 0xF1EBDD,
    panel_dim: 0xB0AAA0,
    edge: 0x44444A,
    accent: 0xFF9A1E,
    accent2: 0x3FB6E8,
    signal: 0x6BE070,
    well: 0x060607,
    trace: 0xFFB347,
    material: 0x6B3F22,
    chrome: 0x0D0907,
    backdrop: 2,
    dial: 0,
    meter: 1,
    scope: 1,
    button: 1,
    radius: 3,
    bevel: 6,
    display_font: "Rajdhani",
    label_font: "Rajdhani",
    mono_font: "Share Tech Mono",
    ..BASE
};

/// Dexed: beige-grey plastic, membrane keys, a cool-blue LCD with the six operators. Variant 7.
pub static DEXED: FlavourDef = FlavourDef {
    bg: 0x1B2024,
    ink: 0xE9EEF1,
    dim: 0xA7B3BB,
    panel: 0xCBC6B8,
    panel_hi: 0xDCD8CC,
    panel_ink: 0x1E2429,
    panel_dim: 0x4C5358,
    edge: 0x8C887C,
    accent: 0x6CC8FF,
    accent2: 0xE0554A,
    signal: 0x62D98A,
    well: 0x0A2442,
    trace: 0xB4E2FF,
    material: 0x3A3F44,
    chrome: 0x12161A,
    backdrop: 0,
    dial: 7,
    meter: 0,
    scope: 2,
    button: 1,
    radius: 4,
    bevel: 7,
    display_font: "Share Tech Mono",
    label_font: "Barlow",
    mono_font: "Share Tech Mono",
    ..BASE
};

/// Hydra (hydra): deep-blue anodised aluminium, a round water window, LED-ring dials. Variant 8.
pub static HYDRA: FlavourDef = FlavourDef {
    bg: 0x061628,
    ink: 0xE2F0FF,
    dim: 0x9DBBE0,
    panel: 0x0F2C52,
    panel_hi: 0x174074,
    panel_ink: 0xE6F2FF,
    panel_dim: 0xA6C3E6,
    edge: 0x2B5C9A,
    accent: 0x35D0FF,
    accent2: 0xFF9F4A,
    signal: 0x58F0B8,
    well: 0x030D1A,
    trace: 0x7FE7FF,
    material: 0x0A1F3A,
    chrome: 0x040F1E,
    backdrop: 1,
    dial: 3,
    meter: 1,
    scope: 1,
    button: 3,
    radius: 8,
    bevel: 8,
    display_font: "Rajdhani",
    label_font: "Rajdhani",
    mono_font: "Space Mono",
    ..BASE
};

/// Analog Drums: a charcoal-and-warm-grey case with red / orange / yellow / cream step keys. Variant 9.
pub static ANALOG_DRUMS: FlavourDef = FlavourDef {
    bg: 0x1B1815,
    ink: 0xF1EADF,
    dim: 0xB4ABA0,
    panel: 0x34302B,
    panel_hi: 0x45403A,
    panel_ink: 0xF1EADF,
    panel_dim: 0xBEB5A8,
    edge: 0x6E675C,
    accent: 0xFF5A36,
    accent2: 0xF2B33D,
    signal: 0x6BD67A,
    well: 0x15110E,
    trace: 0xFF8A4A,
    material: 0x3A342D,
    chrome: 0x131110,
    backdrop: 1,
    dial: 5,
    meter: 1,
    scope: 3,
    button: 1,
    radius: 3,
    bevel: 9,
    display_font: "Barlow Condensed",
    label_font: "Barlow Condensed",
    mono_font: "Space Mono",
    ..BASE
};

/// Keyboard: walnut and ivory, brass accents. Variant 10.
pub static KEYBOARD: FlavourDef = FlavourDef {
    bg: 0x24160D,
    ink: 0xF4EAD4,
    dim: 0xC1AE92,
    panel: 0xE9E0CB,
    panel_hi: 0xF4EEDF,
    panel_ink: 0x2A1B0F,
    panel_dim: 0x5B4733,
    edge: 0x8C6A45,
    accent: 0xD9A441,
    accent2: 0x2F8A86,
    signal: 0x6CC070,
    well: 0x120C07,
    trace: 0xF2C66B,
    material: 0x5A3418,
    chrome: 0x1A0F08,
    backdrop: 2,
    dial: 7,
    meter: 0,
    scope: 0,
    button: 1,
    radius: 5,
    bevel: 10,
    display_font: "DM Serif Display",
    label_font: "Barlow",
    mono_font: "IBM Plex Mono",
    ..BASE
};

/// Vocoder: silver rack panel, black-and-orange, a bank of band faders. Variant 11.
pub static VOCODER: FlavourDef = FlavourDef {
    bg: 0x14181C,
    ink: 0xE6EBEF,
    dim: 0xA3AEB8,
    panel: 0xB9C0C7,
    panel_hi: 0xD3D8DD,
    panel_ink: 0x16191C,
    panel_dim: 0x454C54,
    edge: 0x6F7780,
    accent: 0xFF7A2B,
    accent2: 0x2FD0C0,
    signal: 0x7CF0C4,
    well: 0x070B0D,
    trace: 0x7CF0C4,
    material: 0x2A3036,
    chrome: 0x0E1114,
    backdrop: 1,
    dial: 4,
    meter: 1,
    scope: 2,
    button: 1,
    radius: 3,
    bevel: 11,
    display_font: "Rajdhani",
    label_font: "Rajdhani",
    mono_font: "IBM Plex Mono",
    ..BASE
};

/// Starlab (starlab): indigo enamel with brass, a star chart for the tank's LFO, Bakelite dials. Variant 12.
pub static STARLAB: FlavourDef = FlavourDef {
    bg: 0x14123A,
    ink: 0xF1E8CE,
    dim: 0xB7B0D6,
    panel: 0x2B2A68,
    panel_hi: 0x3A398A,
    panel_ink: 0xF3E8C8,
    panel_dim: 0xC4BEE6,
    edge: 0x15133F,
    accent: 0xE0B85C,
    accent2: 0x7FB8FF,
    signal: 0x8CE8C0,
    well: 0x0A0924,
    trace: 0xF2EAFF,
    material: 0x4A3A1A,
    chrome: 0x0E0C2C,
    backdrop: 0,
    dial: 2,
    meter: 2,
    scope: 1,
    button: 1,
    radius: 6,
    bevel: 12,
    display_font: "DM Serif Display",
    label_font: "Barlow Condensed",
    mono_font: "IBM Plex Mono",
    ..BASE
};

/// Neural Amp (amp_neural): a black amp-head faceplate with cream legends, amber LED rings, a recessed screen. Variant 13.
pub static AMP_NEURAL: FlavourDef = FlavourDef {
    bg: 0x0B0B0D,
    ink: 0xEDE6D6,
    dim: 0xA8A292,
    panel: 0x1A1A1E,
    panel_hi: 0x2A2A30,
    panel_ink: 0xF1EBDD,
    panel_dim: 0xB5AFA0,
    edge: 0x3A3A40,
    accent: 0xFF8A1F,
    accent2: 0x3FD0FF,
    signal: 0x6CF08A,
    well: 0x050506,
    trace: 0x6CF08A,
    material: 0x2A2A2E,
    chrome: 0x101012,
    backdrop: 1,
    dial: 2,
    meter: 1,
    scope: 1,
    button: 1,
    radius: 4,
    bevel: 13,
    display_font: "Rajdhani",
    label_font: "Barlow Condensed",
    mono_font: "IBM Plex Mono",
    ..BASE
};

pub static TABLE: FamilyTable = FamilyTable {
    family: Family::HardwareSynth,
    apps: APPS,
    base: &BASE,
    entries: &[
        Entry { id: "plaits", name: "Plaits", def: &PLAITS },
        Entry { id: "braids", name: "Braids", def: &BRAIDS },
        Entry { id: "elements", name: "Elements", def: &ELEMENTS },
        Entry { id: "june60", name: "June-60", def: &JUNE_60 },
        Entry { id: "prophet", name: "Rev2", def: &REV2 },
        Entry { id: "dexed", name: "Dexed", def: &DEXED },
        Entry { id: "hydra", name: "Hydra", def: &HYDRA },
        Entry { id: "analog_drums", name: "Analog Drums", def: &ANALOG_DRUMS },
        Entry { id: "keyboard", name: "Keyboard", def: &KEYBOARD },
        Entry { id: "vocoder", name: "Vocoder", def: &VOCODER },
        Entry { id: "starlab", name: "Starlab", def: &STARLAB },
        Entry { id: "amp_neural", name: "Neural Amp", def: &AMP_NEURAL },
    ],
};

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn every_look_has_its_own_variant_code_and_its_own_colours() {
        let mut codes = BTreeSet::new();
        let mut looks = BTreeSet::new();
        for e in TABLE.entries {
            assert!(codes.insert(e.def.bevel), "{}: variant code {} is used twice", e.id, e.def.bevel);
            assert!((2..=13).contains(&e.def.bevel), "{}: variant code {} is outside 2..=13", e.id, e.def.bevel);
            assert!(looks.insert((e.def.panel, e.def.bg)), "{}: same panel and background as another app", e.id);
        }
        assert_eq!(codes.len(), APPS.len(), "every app in the family has a variant code");
    }
}
