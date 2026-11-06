// Modular, part A: the eleven Mutable-style modules. Included by modular.rs (`include!`), so it shares that
// file's `use super::*` and `BASE`. Each module has its own colour world, type pairing and control language;
// the body that draws them is examples/slint_common/flavour_family_modular_a.slint (it picks the module from
// the screen's kicker line, which each of these apps already sends).

/// Rings: teal anodised plate, cream legends, brass; knurled knobs round a resonating bell window.
pub static RINGS: FlavourDef = FlavourDef {
    bg: 0x0B2A2D, ink: 0xF1E8CF, dim: 0xA9C4BF,
    panel: 0x1C6A6E, panel_hi: 0x1D7074, panel_ink: 0xF6EEDA, panel_dim: 0xCFE3DC,
    edge: 0x0A3B3E, accent: 0xF2B544, accent2: 0x7FE0D2, signal: 0x5CF0A0,
    well: 0x05181A, trace: 0x8FF5E4, material: 0xB48A3C, chrome: 0x07201F,
    backdrop: 1, dial: 0, header: 0, meter: 1, scope: 2, button: 1, anim: 1, radius: 6, bevel: 2,
    display_font: "Barlow Condensed", label_font: "Barlow Condensed", mono_font: "IBM Plex Mono",
    ..BASE
};

/// Clouds: frosted pale sky, a graphite control strip with cyan LED rings.
pub static CLOUDS: FlavourDef = FlavourDef {
    bg: 0xCFDDEA, ink: 0x12263A, dim: 0x3F5870,
    panel: 0xF3F7FB, panel_hi: 0xFFFFFF, panel_ink: 0x14283D, panel_dim: 0x4B6279,
    edge: 0x9DB3C6, accent: 0x1D55B8, accent2: 0x38B6E8, signal: 0x2BB673,
    well: 0xEAF2F9, trace: 0x1D55B8, material: 0xFFFFFF, chrome: 0xBBCFE0,
    backdrop: 7, dial: 3, header: 2, meter: 0, scope: 3, button: 3, anim: 1, radius: 10, bevel: 1,
    display_font: "Barlow", label_font: "Barlow", mono_font: "IBM Plex Mono",
    ..BASE
};

/// Warps: a red half and a black half, white legends, stepped algorithm switches.
pub static WARPS: FlavourDef = FlavourDef {
    bg: 0x0D0D10, ink: 0xF4F4F6, dim: 0xB8B8C0,
    panel: 0xC4202D, panel_hi: 0xDC2E3A, panel_ink: 0xFFFFFF, panel_dim: 0xFFE1E3,
    edge: 0x5A0F15, accent: 0xFF3B4A, accent2: 0x3DE0F0, signal: 0x47E58A,
    well: 0x08080A, trace: 0xF4F4F6, material: 0x1A1A1E, chrome: 0x000000,
    backdrop: 3, dial: 5, header: 0, meter: 1, scope: 3, button: 2, anim: 1, radius: 2, bevel: 1,
    display_font: "Rajdhani", label_font: "Rajdhani", mono_font: "Share Tech Mono",
    ..BASE
};

/// Tides: deep ocean teal, layered swells, horizontal tide-gauge bars.
pub static TIDES: FlavourDef = FlavourDef {
    bg: 0x04222B, ink: 0xE3F6F4, dim: 0x8FC4C4,
    panel: 0x0B4A57, panel_hi: 0x12667A, panel_ink: 0xE9FBF8, panel_dim: 0xA8DAD6,
    edge: 0x1E8A99, accent: 0x5BE3D0, accent2: 0xF2F9B0, signal: 0x7CF0B0,
    well: 0x031A21, trace: 0x6FEBDD, material: 0x0E7C8C, chrome: 0x021A20,
    backdrop: 5, dial: 1, header: 4, meter: 0, scope: 3, button: 3, anim: 1, radius: 8, bevel: 1,
    display_font: "Righteous", label_font: "Barlow", mono_font: "Space Mono",
    ..BASE
};

/// Tides 1: cream and olive 2013 panel, Bakelite pointers, a chart-recorder paper window.
pub static TIDES_1: FlavourDef = FlavourDef {
    bg: 0x2B2D14, ink: 0xF0E8CE, dim: 0xBDB88F,
    panel: 0xE9DFC2, panel_hi: 0xF4ECD4, panel_ink: 0x2B2A14, panel_dim: 0x5C5A34,
    edge: 0x8A8656, accent: 0xE3A13B, accent2: 0x7C9A2E, signal: 0x9BD14C,
    well: 0x1D2010, trace: 0xC9D86A, material: 0x5A6B2A, chrome: 0x20230F,
    backdrop: 4, dial: 2, header: 2, meter: 2, scope: 0, button: 1, anim: 0, radius: 4, bevel: 2,
    display_font: "DM Serif Display", label_font: "Barlow Condensed", mono_font: "IBM Plex Mono",
    ..BASE
};

/// Stages: charcoal plate, four colour-coded lanes with long faders, a segment strip above.
pub static STAGES: FlavourDef = FlavourDef {
    bg: 0x121315, ink: 0xECEDEE, dim: 0xA2A6AB,
    panel: 0x25282C, panel_hi: 0x30343A, panel_ink: 0xECEDEE, panel_dim: 0xA9AEB4,
    edge: 0x4A4F56, accent: 0xFFC53D, accent2: 0x4FD1C5, signal: 0x5CE08A,
    well: 0x0A0B0C, trace: 0xFFC53D, material: 0x3A3E44, chrome: 0x0B0C0D,
    backdrop: 3, dial: 4, header: 1, meter: 1, scope: 2, button: 0, anim: 0, radius: 3, bevel: 1,
    display_font: "Share Tech Mono", label_font: "Barlow Condensed", mono_font: "Share Tech Mono",
    ..BASE
};

/// Peaks: compact slate with amber LCDs, two channel strips and dot dials.
pub static PEAKS: FlavourDef = FlavourDef {
    bg: 0x0F1013, ink: 0xF2E9D8, dim: 0xB3A98F,
    panel: 0x1D2026, panel_hi: 0x272B33, panel_ink: 0xF5ECDA, panel_dim: 0xB8AE96,
    edge: 0x4A4E58, accent: 0xFFB224, accent2: 0xFF6B2C, signal: 0x9BE25C,
    well: 0x060606, trace: 0xFFB224, material: 0x2E323A, chrome: 0x08090B,
    backdrop: 3, dial: 7, header: 2, meter: 1, scope: 3, button: 2, anim: 1, radius: 2, bevel: 1,
    display_font: "Rajdhani", label_font: "Rajdhani", mono_font: "Space Mono",
    ..BASE
};

/// Marbles: marbled violet-grey stone, a glass of probability and dice.
pub static MARBLES: FlavourDef = FlavourDef {
    bg: 0x1A1626, ink: 0xECE8F5, dim: 0xAFA8C4,
    panel: 0x3A3550, panel_hi: 0x4A4466, panel_ink: 0xF1EEFA, panel_dim: 0xC3BCDA,
    edge: 0x6C6590, accent: 0xFFD25E, accent2: 0x8FE3C8, signal: 0x7DEB9B,
    well: 0x0E0B18, trace: 0xD6CCFF, material: 0x5C5578, chrome: 0x100D1A,
    backdrop: 7, dial: 3, header: 0, meter: 0, scope: 0, button: 3, anim: 1, radius: 9, bevel: 1,
    display_font: "Barlow Condensed", label_font: "Barlow Condensed", mono_font: "Space Mono",
    ..BASE
};

/// Streams: petrol-green plate, two big dynamics meters with threshold ticks, arc-glow controls.
pub static STREAMS: FlavourDef = FlavourDef {
    bg: 0x062A2B, ink: 0xE4F4EF, dim: 0x92BDB5,
    panel: 0x0F4A4B, panel_hi: 0x17615F, panel_ink: 0xE9F7F2, panel_dim: 0xA7D2C8,
    edge: 0x2C8079, accent: 0xFF9F2E, accent2: 0x48E0C2, signal: 0x4CE28A,
    well: 0x021615, trace: 0x7CF0D2, material: 0x12625F, chrome: 0x031817,
    backdrop: 1, dial: 1, header: 0, meter: 1, scope: 2, button: 1, anim: 1, radius: 4, bevel: 2,
    display_font: "Barlow Condensed", label_font: "Barlow Condensed", mono_font: "Space Mono",
    ..BASE
};

/// Veils: pale lilac, four tall VCA faders each with a soft halo.
pub static VEILS: FlavourDef = FlavourDef {
    bg: 0xE3DDF0, ink: 0x20183A, dim: 0x55497A,
    panel: 0xF3EFFA, panel_hi: 0xFFFFFF, panel_ink: 0x231B3D, panel_dim: 0x54487A,
    edge: 0xB6ABD6, accent: 0x5A38B8, accent2: 0xB58CF0, signal: 0x3DBB8A,
    well: 0x1E1736, trace: 0xCDB9FF, material: 0xD6CCF0, chrome: 0xD2C9EA,
    backdrop: 5, dial: 4, header: 2, meter: 0, scope: 3, button: 3, anim: 1, radius: 10, bevel: 1,
    display_font: "Barlow", label_font: "Barlow", mono_font: "IBM Plex Mono",
    ..BASE
};

/// Shades: dusk-orange plate on plum, three bipolar attenuverter bars, knurled knobs.
pub static SHADES: FlavourDef = FlavourDef {
    bg: 0x2B1620, ink: 0xFFEBD6, dim: 0xD9A98E,
    panel: 0xE9783C, panel_hi: 0xF59150, panel_ink: 0x2A1208, panel_dim: 0x4A1D0A,
    edge: 0x8A3A18, accent: 0xFFD36B, accent2: 0x3FD0C0, signal: 0x8EF0A0,
    well: 0x1E0F14, trace: 0xFFB070, material: 0x7A3A24, chrome: 0x1A0B10,
    backdrop: 5, dial: 0, header: 0, meter: 0, scope: 3, button: 1, anim: 1, radius: 6, bevel: 2,
    display_font: "Righteous", label_font: "Barlow Condensed", mono_font: "IBM Plex Mono",
    ..BASE
};
