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
pub const APPS: &[&str] = &["mixer", "settings", "controller", "adsr", "cv_out", "cv_tools", "scale_snap", "chance", "oc", "arp", "tempo", "grid", "arc", "arc_knobs"];

pub static MIXER: FlavourDef = FlavourDef { ..BASE };

pub static TABLE: FamilyTable = FamilyTable {
    family: Family::ProTool,
    apps: APPS,
    base: &BASE,
    entries: &[
        Entry { id: "mixer", name: "Mixer", def: &MIXER },
    ],
};
