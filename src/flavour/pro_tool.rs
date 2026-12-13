//! Family 9: Utility and pro tool: graphite, channel colour, meters. Exemplar: Mixer.
//!
//! Own this file to flavour the apps listed in `APPS`: give each a `pub static` (start from `..BASE`) and an
//! `Entry` below. Nothing outside this file (and `flavour_family_pro_tool.slint`) needs to change.
use super::*;

/// The family's starting look: palette, material, type and styles every app in it can inherit.
pub const BASE: FlavourDef = FlavourDef {
    family: Family::ProTool,
    bg: 0x0A0C0F,
    ink: 0xE8ECF2,
    dim: 0x8F99A8,
    panel: 0x14171C,
    panel_hi: 0x1C2128,
    panel_ink: 0xE8ECF2,
    panel_dim: 0x8F99A8,
    edge: 0x2A3039,
    accent: 0x35D0FF,
    accent2: 0xFF4D8D,
    signal: 0x36D27A,
    well: 0x07090B,
    trace: 0x35D0FF,
    material: 0x1A1E24,
    chrome: 0x0F1216,
    backdrop: 5,
    dial: 4,
    header: 1,
    meter: 1,
    scope: 2,
    button: 0,
    anim: 0,
    radius: 3,
    bevel: 1,
    display_font: "Rajdhani",
    label_font: "Rajdhani",
    mono_font: "IBM Plex Mono",
};

/// Which apps are in this family (every shipped app is in exactly one family; a test checks it).
pub const APPS: &[&str] = &["busker", "dj", "super_synth", "synth_host", "mixer", "settings", "controller", "adsr", "cv_out", "cv_tools", "scale_snap", "chance", "oc", "arp", "tempo", "grid", "arc", "arc_knobs", "trellis", "cairn", "runnel", "weave"];

pub static MIXER: FlavourDef = FlavourDef { ..BASE };

/// Arp: pattern lanes in hot pink over deep aubergine graphite, LED-arc cells.
pub static ARP: FlavourDef = FlavourDef {
    bg: 0x0E0C12, ink: 0xF3EEF6, dim: 0xA79DB3, panel: 0x181420, panel_hi: 0x241E2E, panel_ink: 0xF3EEF6, panel_dim: 0xB0A6BC,
    edge: 0x3A3347, accent: 0xFF4F9A, accent2: 0x8C6CFF, signal: 0xFF4F9A, well: 0x08060C, trace: 0xFF8CBF, material: 0x241E2E, chrome: 0x08060C,
    dial: 1, ..BASE
};

/// CV Tools: lane chips and a green identity on blue-black graphite, LED ring cells.
pub static CV_TOOLS: FlavourDef = FlavourDef {
    bg: 0x0A100E, ink: 0xEDF6F1, dim: 0x9AB2A6, panel: 0x121B17, panel_hi: 0x1B2923, panel_ink: 0xEDF6F1, panel_dim: 0xA1B8AC,
    edge: 0x2B4238, accent: 0x5CE08A, accent2: 0xFFD166, signal: 0x5CE08A, well: 0x060B09, trace: 0x7DF0A8, material: 0x1B2923, chrome: 0x060A08,
    dial: 3, ..BASE
};

/// O&C: a black OLED module, ice-white pixels, four CV tiles.
pub static OC: FlavourDef = FlavourDef {
    bg: 0x070709, ink: 0xF0F2FF, dim: 0x9DA3BF, panel: 0x111115, panel_hi: 0x1B1B22, panel_ink: 0xF0F2FF, panel_dim: 0xA4AAC4,
    edge: 0x2A2A33, accent: 0xE6EBFF, accent2: 0x8AA0FF, signal: 0xE6EBFF, well: 0x000000, trace: 0xE6EBFF, material: 0x1B1B22, chrome: 0x050507,
    dial: 7, scope: 0, ..BASE
};

/// ADSR: warm graphite, an orange envelope drawn from the four sliders.
pub static ADSR: FlavourDef = FlavourDef {
    bg: 0x0E0D0B, ink: 0xF6F0E6, dim: 0xB0A592, panel: 0x181612, panel_hi: 0x25211A, panel_ink: 0xF6F0E6, panel_dim: 0xB7AC99,
    edge: 0x43392A, accent: 0xFF9F1A, accent2: 0x35C8FF, signal: 0xFF9F1A, well: 0x080706, trace: 0xFFB84D, material: 0x25211A, chrome: 0x080706,
    ..BASE
};

/// Chance: blue-violet graphite, two ivory dice and their A / B splits.
pub static CHANCE: FlavourDef = FlavourDef {
    bg: 0x0D0C14, ink: 0xF1EEFA, dim: 0xA6A0BE, panel: 0x16142A, panel_hi: 0x211E3A, panel_ink: 0xF1EEFA, panel_dim: 0xB0AAC8,
    edge: 0x38325C, accent: 0xA97BFF, accent2: 0x5CE08A, signal: 0xA97BFF, well: 0x08070F, trace: 0xC9B0FF, material: 0x211E3A, chrome: 0x07060D,
    ..BASE
};

/// Scale Snap: teal graphite, a piano octave with the scale lit.
pub static SCALE_SNAP: FlavourDef = FlavourDef {
    bg: 0x08100F, ink: 0xE9F6F4, dim: 0x98B4B0, panel: 0x101C1B, panel_hi: 0x192A28, panel_ink: 0xE9F6F4, panel_dim: 0xA0BBB7,
    edge: 0x28463F, accent: 0x2FD6C0, accent2: 0xFFB020, signal: 0x2FD6C0, well: 0x050A09, trace: 0x7FF0DF, material: 0x192A28, chrome: 0x050908,
    ..BASE
};

/// Settings: steel-blue browser tabs on cool graphite, the list in a rubber card.
pub static SETTINGS: FlavourDef = FlavourDef {
    bg: 0x090C11, ink: 0xE9EEF5, dim: 0x94A1B4, panel: 0x121820, panel_hi: 0x1B2430, panel_ink: 0xE9EEF5, panel_dim: 0x94A1B4,
    edge: 0x2C394A, accent: 0x8EC0FF, accent2: 0xFFB84D, signal: 0x8EC0FF, well: 0x05070A, trace: 0xB5D6FF, material: 0x1B2430, chrome: 0x06080C,
    ..BASE
};

/// Controller: lime lamps on a matte-black pad.
pub static CONTROLLER: FlavourDef = FlavourDef {
    bg: 0x0B0D08, ink: 0xF0F6E2, dim: 0xA3B087, panel: 0x151A0E, panel_hi: 0x202915, panel_ink: 0xF0F6E2, panel_dim: 0xA3B087,
    edge: 0x3A4724, accent: 0xC4F03C, accent2: 0x4CC8FF, signal: 0xC4F03C, well: 0x060804, trace: 0xDDF77E, material: 0x202915, chrome: 0x070905,
    ..BASE
};

/// CV Out: gold jack meters on warm graphite.
pub static CV_OUT: FlavourDef = FlavourDef {
    bg: 0x0F0D07, ink: 0xF8F1DC, dim: 0xB7A97E, panel: 0x1A170C, panel_hi: 0x292413, panel_ink: 0xF8F1DC, panel_dim: 0xB7A97E,
    edge: 0x524820, accent: 0xFFD23C, accent2: 0x4CC8FF, signal: 0xFFD23C, well: 0x070603, trace: 0xFFE384, material: 0x292413, chrome: 0x080703,
    ..BASE
};

/// Tempo: coral wheel on near-black, the beat marker circling the bar.
pub static TEMPO: FlavourDef = FlavourDef {
    bg: 0x0E0A0B, ink: 0xF8EEEE, dim: 0xB49E9E, panel: 0x1B1415, panel_hi: 0x2B2022, panel_ink: 0xF8EEEE, panel_dim: 0xB49E9E,
    edge: 0x4F3538, accent: 0xFF5A4A, accent2: 0xFFB84D, signal: 0xFF5A4A, well: 0x070405, trace: 0xFF9488, material: 0x2B2022, chrome: 0x080506,
    ..BASE
};

/// Grid: anodised graphite with warm-white varibright keys.
pub static GRID: FlavourDef = FlavourDef {
    bg: 0x0B0C0A, ink: 0xF6F2E4, dim: 0xB1AD9A, panel: 0x161814, panel_hi: 0x22251F, panel_ink: 0xF6F2E4, panel_dim: 0xB1AD9A,
    edge: 0x3C4036, accent: 0xFFE9B0, accent2: 0x62D6FF, signal: 0xFFE9B0, well: 0x060705, trace: 0xFFF2CC, material: 0x22251F, chrome: 0x070806,
    ..BASE
};

/// Arc: cut-ring discs with ice-blue LEDs.
pub static ARC: FlavourDef = FlavourDef {
    bg: 0x080D10, ink: 0xE6F4FA, dim: 0x90AEBC, panel: 0x101B21, panel_hi: 0x18292F, panel_ink: 0xE6F4FA, panel_dim: 0x90AEBC,
    edge: 0x2A4650, accent: 0x62D6FF, accent2: 0xFFB84D, signal: 0x62D6FF, well: 0x04080A, trace: 0x9BE6FF, material: 0x18292F, chrome: 0x05090B,
    ..BASE
};

/// Arc Knobs: sixteen round knobs with amber pointers.
pub static ARC_KNOBS: FlavourDef = FlavourDef {
    bg: 0x100C06, ink: 0xFAF0DC, dim: 0xBCA67C, panel: 0x1D160A, panel_hi: 0x2D2210, panel_ink: 0xFAF0DC, panel_dim: 0xBCA67C,
    edge: 0x5A4420, accent: 0xFFB52E, accent2: 0x62D6FF, signal: 0xFFB52E, well: 0x080603, trace: 0xFFD27A, material: 0x2D2210, chrome: 0x090703,
    ..BASE
};

/// Trellis: deep spruce graphite with an amber chord readout and a lit key strip.
pub static TRELLIS: FlavourDef = FlavourDef {
    bg: 0x07100F, ink: 0xF2F4EA, dim: 0x9DB3AA, panel: 0x0F1C1A, panel_hi: 0x182A27, panel_ink: 0xF2F4EA, panel_dim: 0xA6BCB3,
    edge: 0x2C4741, accent: 0xFFB347, accent2: 0x4FE0A0, signal: 0x4FE0A0, well: 0x050B0A, trace: 0xFFC978, material: 0x182A27, chrome: 0x040908,
    dial: 3, ..BASE
};

pub static TABLE: FamilyTable = FamilyTable {
    family: Family::ProTool,
    apps: APPS,
    base: &BASE,
    entries: &[
        Entry { id: "mixer", name: "Mixer", def: &MIXER },
        Entry { id: "arp", name: "ARP", def: &ARP },
        Entry { id: "cv_tools", name: "CV Tools", def: &CV_TOOLS },
        Entry { id: "oc", name: "O&C", def: &OC },
        Entry { id: "adsr", name: "ADSR", def: &ADSR },
        Entry { id: "chance", name: "Chance", def: &CHANCE },
        Entry { id: "scale_snap", name: "Scale Snap", def: &SCALE_SNAP },
        Entry { id: "settings", name: "Settings", def: &SETTINGS },
        Entry { id: "controller", name: "Controller", def: &CONTROLLER },
        Entry { id: "cv_out", name: "CV Out", def: &CV_OUT },
        Entry { id: "tempo", name: "Tempo", def: &TEMPO },
        Entry { id: "grid", name: "Grid", def: &GRID },
        Entry { id: "arc", name: "Arc", def: &ARC },
        Entry { id: "arc_knobs", name: "Arc Knobs", def: &ARC_KNOBS },
        Entry { id: "trellis", name: "Trellis", def: &TRELLIS },
    ],
};
