//! Family 2, part B: the eleven modules Kinks, Links, Blades, Blinds, Ears, Frames, Yarns, Shelves, Ripples, Beads and
//! Umbra. Each has its own colour world, material and layout (examples/slint_common/flavour_family_modular_b.slint);
//! this file holds their looks as data. The registry entries live in `modular.rs` (`ENTRIES`), which points at the
//! statics here; the geometry their pictures are built from is in `modular_b_geom.rs`.
//!
//! `bevel` carries the app's variant code (`VARIANT_*`, 41..=51): the one number the Slint body can read to know which
//! of the eleven it is drawing (a Flavour has no app id, and the kicker text is not unique). Nothing else reads `bevel`.
use super::*;

pub const VARIANT_KINKS: u8 = 41;
pub const VARIANT_LINKS: u8 = 42;
pub const VARIANT_BLADES: u8 = 43;
pub const VARIANT_BLINDS: u8 = 44;
pub const VARIANT_EARS: u8 = 45;
pub const VARIANT_FRAMES: u8 = 46;
pub const VARIANT_YARNS: u8 = 47;
pub const VARIANT_SHELVES: u8 = 48;
pub const VARIANT_RIPPLES: u8 = 49;
pub const VARIANT_BEADS: u8 = 50;
pub const VARIANT_BLACK_HOLE: u8 = 51;

/// The ids this file looks after, with their variant codes.
pub const IDS: [(&str, u8); 11] = [
    ("kinks", VARIANT_KINKS),
    ("links", VARIANT_LINKS),
    ("blades", VARIANT_BLADES),
    ("blinds", VARIANT_BLINDS),
    ("ears", VARIANT_EARS),
    ("frames", VARIANT_FRAMES),
    ("yarns", VARIANT_YARNS),
    ("shelves", VARIANT_SHELVES),
    ("ripples", VARIANT_RIPPLES),
    ("beads", VARIANT_BEADS),
    ("black_hole", VARIANT_BLACK_HOLE),
];

/// Everything but the colours and type (set in full per app, so another agent's change to `modular::BASE` cannot move them).
const B: FlavourDef = FlavourDef {
    family: Family::Modular,
    bg: 0x0E1011,
    ink: 0xE6E8E9,
    dim: 0x9BA1A5,
    panel: 0x1F2326,
    panel_hi: 0x292E32,
    panel_ink: 0xE6E8E9,
    panel_dim: 0xA0A6AA,
    edge: 0x454B50,
    accent: 0xFF4D2E,
    accent2: 0x4FD1C5,
    signal: 0x4CE16B,
    well: 0x07090A,
    trace: 0xE6E8E9,
    material: 0x3A3F43,
    chrome: 0x0A0C0D,
    backdrop: style::BACKDROP_GRID,
    dial: style::DIAL_KNURLED,
    header: style::HEADER_ENGRAVED,
    meter: style::METER_SEGMENTS,
    scope: style::SCOPE_GRATICULE,
    button: style::BUTTON_OUTLINE,
    anim: style::ANIM_NONE,
    radius: 3,
    bevel: 0,
    display_font: "Barlow Condensed",
    label_font: "Barlow Condensed",
    mono_font: "Share Tech Mono",
};

/// Kinks: slate-grey utility panel drawn like an engineering diagram. Amber for the positive lobes, ice blue for the negative.
pub static KINKS: FlavourDef = FlavourDef {
    bg: 0x14171B, ink: 0xE9EDF1, dim: 0xA3ABB4, panel: 0x232A31, panel_hi: 0x2D363E, panel_ink: 0xE9EDF1, panel_dim: 0xA9B1BA,
    edge: 0x4A5560, accent: 0xFFC233, accent2: 0x5CC8FF, signal: 0x7BE495, well: 0x0B0E11, trace: 0xF4F7FA, material: 0x2F3840, chrome: 0x0E1114,
    backdrop: style::BACKDROP_GRID, dial: style::DIAL_STEPPED, header: style::HEADER_PLATE, meter: style::METER_SEGMENTS, scope: style::SCOPE_GRATICULE, button: style::BUTTON_OUTLINE,
    radius: 2, bevel: VARIANT_KINKS, display_font: "Rajdhani", label_font: "Barlow Condensed", mono_font: "Share Tech Mono",
    ..B
};

/// Links: hazard yellow and black, a patch bay of jacks and cables.
pub static LINKS: FlavourDef = FlavourDef {
    bg: 0x121212, ink: 0xF1EFE4, dim: 0xAFAD9E, panel: 0x1F1F1D, panel_hi: 0x2A2A27, panel_ink: 0xF1EFE4, panel_dim: 0xB4B2A3,
    edge: 0x55524A, accent: 0xFFD100, accent2: 0xFF8A1F, signal: 0xFFD100, well: 0x0A0A0A, trace: 0xFFE566, material: 0x2B2A26, chrome: 0x0B0B0B,
    backdrop: style::BACKDROP_FLAT, dial: style::DIAL_DOT, header: style::HEADER_PLATE, meter: style::METER_SEGMENTS, scope: style::SCOPE_CLEAN, button: style::BUTTON_RAISED,
    radius: 2, bevel: VARIANT_LINKS, display_font: "Barlow Condensed", label_font: "Barlow Condensed", mono_font: "Space Mono",
    ..B
};

/// Blades: black with one red slash, two filter responses cut across it.
pub static BLADES: FlavourDef = FlavourDef {
    bg: 0x09090A, ink: 0xF4F4F5, dim: 0xA6A6AB, panel: 0x16161A, panel_hi: 0x202026, panel_ink: 0xF4F4F5, panel_dim: 0xA9A9AF,
    edge: 0x3C3C44, accent: 0xFF2D3D, accent2: 0xF4F4F5, signal: 0xFF2D3D, well: 0x050506, trace: 0xF4F4F5, material: 0x26262C, chrome: 0x050506,
    backdrop: style::BACKDROP_FLAT, dial: style::DIAL_LED_RING, header: style::HEADER_ENGRAVED, meter: style::METER_SEGMENTS, scope: style::SCOPE_CLEAN, button: style::BUTTON_FLAT,
    radius: 0, bevel: VARIANT_BLADES, display_font: "Rajdhani", label_font: "Barlow Condensed", mono_font: "Share Tech Mono",
    ..B
};

/// Blinds: deep lake blue, four louvred polarizer panels.
pub static BLINDS: FlavourDef = FlavourDef {
    bg: 0x061A2E, ink: 0xE4F3FF, dim: 0x93B4CE, panel: 0x0C2A47, panel_hi: 0x133A5E, panel_ink: 0xE4F3FF, panel_dim: 0x9DBDD6,
    edge: 0x2C5C86, accent: 0x7FDBFF, accent2: 0xFF8F6B, signal: 0x7FDBFF, well: 0x041423, trace: 0xBDEBFF, material: 0x0E3558, chrome: 0x041424,
    backdrop: style::BACKDROP_GRADIENT, dial: style::DIAL_FADER, header: style::HEADER_ENGRAVED, meter: style::METER_BAR, scope: style::SCOPE_CLEAN, button: style::BUTTON_LAMP,
    radius: 5, bevel: VARIANT_BLINDS, display_font: "Barlow Condensed", label_font: "Barlow Condensed", mono_font: "IBM Plex Mono",
    ..B
};

/// Ears: dark brown and amber, a listening waveform and three round gauges.
pub static EARS: FlavourDef = FlavourDef {
    bg: 0x1A110B, ink: 0xF6E8CF, dim: 0xC2A57C, panel: 0x2B1C11, panel_hi: 0x3A2717, panel_ink: 0xF6E8CF, panel_dim: 0xC8AB82,
    edge: 0x6A4A2B, accent: 0xFFB000, accent2: 0xE8D2A0, signal: 0xFFB000, well: 0x120B06, trace: 0xFFC845, material: 0x4A3220, chrome: 0x120B07,
    backdrop: style::BACKDROP_GRADIENT, dial: style::DIAL_DOT, header: style::HEADER_MARQUEE, meter: style::METER_VU, scope: style::SCOPE_PHOSPHOR, button: style::BUTTON_LAMP,
    radius: 8, bevel: VARIANT_EARS, display_font: "DM Serif Display", label_font: "Barlow", mono_font: "IBM Plex Mono",
    ..B
};

/// Frames: film-strip grey with sprocket holes; a keyframe timeline, leader-orange for the playhead.
pub static FRAMES: FlavourDef = FlavourDef {
    bg: 0x1B1C1E, ink: 0xEDEDEA, dim: 0xA8A9A6, panel: 0x2C2D30, panel_hi: 0x38393D, panel_ink: 0xEDEDEA, panel_dim: 0xB0B1AE,
    edge: 0x57585C, accent: 0xFF6B35, accent2: 0x7FD6E8, signal: 0xFF6B35, well: 0x0E0F10, trace: 0xF2F2EE, material: 0x3A3B3F, chrome: 0x111213,
    backdrop: style::BACKDROP_FLAT, dial: style::DIAL_FADER, header: style::HEADER_TAB, meter: style::METER_BAR, scope: style::SCOPE_CLEAN, button: style::BUTTON_OUTLINE,
    radius: 2, bevel: VARIANT_FRAMES, display_font: "Share Tech Mono", label_font: "Barlow Condensed", mono_font: "Share Tech Mono",
    ..B
};

/// Yarns: woven navy cloth, four coloured threads for four voices.
pub static YARNS: FlavourDef = FlavourDef {
    bg: 0x0D1A33, ink: 0xEAF0FB, dim: 0x9DB0D2, panel: 0x15294B, panel_hi: 0x1D3562, panel_ink: 0xEAF0FB, panel_dim: 0xA6B8D8,
    edge: 0x35508A, accent: 0xFFC23C, accent2: 0xFF7A6B, signal: 0x5EE0A0, well: 0x08122A, trace: 0xFFE29A, material: 0x1C3566, chrome: 0x091226,
    backdrop: style::BACKDROP_GRID, dial: style::DIAL_KNURLED, header: style::HEADER_ENGRAVED, meter: style::METER_BAR, scope: style::SCOPE_CLEAN, button: style::BUTTON_RAISED,
    radius: 4, bevel: VARIANT_YARNS, display_font: "Righteous", label_font: "Barlow", mono_font: "IBM Plex Mono",
    ..B
};

/// Shelves: umber ground and stacked sand-coloured terraces, a four-band EQ curve.
pub static SHELVES: FlavourDef = FlavourDef {
    bg: 0x231A13, ink: 0xF1E4CC, dim: 0xBBA583, panel: 0xD9C4A1, panel_hi: 0xE6D5B8, panel_ink: 0x2A1D12, panel_dim: 0x5A4630,
    edge: 0x7A6244, accent: 0xE5733C, accent2: 0x6FA58A, signal: 0xE5733C, well: 0x14100B, trace: 0xF1E4CC, material: 0xB89B6C, chrome: 0x170F0A,
    backdrop: style::BACKDROP_FLAT, dial: style::DIAL_ARC_GLOW, header: style::HEADER_ENGRAVED, meter: style::METER_BAR, scope: style::SCOPE_SOLID, button: style::BUTTON_FLAT,
    radius: 3, bevel: VARIANT_SHELVES, display_font: "Barlow Condensed", label_font: "Barlow Condensed", mono_font: "IBM Plex Mono",
    ..B
};

/// Ripples: sea-green anodised panel, a filter response on water with ripples spreading from its peak.
pub static RIPPLES: FlavourDef = FlavourDef {
    bg: 0x04201F, ink: 0xDFFAF3, dim: 0x8FC4B8, panel: 0x0B3B38, panel_hi: 0x115049, panel_ink: 0xDFFAF3, panel_dim: 0x9ACFC2,
    edge: 0x2C7A70, accent: 0x3DF2C0, accent2: 0xFFC857, signal: 0x3DF2C0, well: 0x03171A, trace: 0x9CFBE3, material: 0x0E4B45, chrome: 0x031817,
    backdrop: style::BACKDROP_BRUSHED, dial: style::DIAL_KNURLED, header: style::HEADER_ENGRAVED, meter: style::METER_SEGMENTS, scope: style::SCOPE_PHOSPHOR, button: style::BUTTON_RAISED,
    radius: 4, bevel: VARIANT_RIPPLES, display_font: "Rajdhani", label_font: "Barlow Condensed", mono_font: "Space Mono",
    ..B
};

/// Beads: pale dust, an airy light panel; grains as beads on a thread.
pub static BEADS: FlavourDef = FlavourDef {
    bg: 0xE8E4DC, ink: 0x25221E, dim: 0x5E5850, panel: 0xF4F1EB, panel_hi: 0xFFFFFF, panel_ink: 0x25221E, panel_dim: 0x5E5850,
    edge: 0xB5AEA2, accent: 0x4B3FCF, accent2: 0xD0572B, signal: 0x4B3FCF, well: 0xDAD5CB, trace: 0x25221E, material: 0xCFC9BD, chrome: 0xDCD7CD,
    backdrop: style::BACKDROP_PAPER, dial: style::DIAL_LED_RING, header: style::HEADER_TAB, meter: style::METER_BAR, scope: style::SCOPE_CLEAN, button: style::BUTTON_LAMP,
    radius: 10, bevel: VARIANT_BEADS, display_font: "Barlow", label_font: "Barlow", mono_font: "Space Mono",
    ..B
};

/// Umbra: black with a violet event horizon; the output bent into a ring around a dark well.
pub static BLACK_HOLE: FlavourDef = FlavourDef {
    bg: 0x050309, ink: 0xEDE8F7, dim: 0xA79BC0, panel: 0x120C1E, panel_hi: 0x1B1230, panel_ink: 0xEDE8F7, panel_dim: 0xA99DC4,
    edge: 0x3C2A5E, accent: 0xB36BFF, accent2: 0xFF7AD9, signal: 0xB36BFF, well: 0x020104, trace: 0xD9B8FF, material: 0x1B1230,
    chrome: 0x030206,
    backdrop: style::BACKDROP_GRADIENT, dial: style::DIAL_DOT, header: style::HEADER_MARQUEE, meter: style::METER_BAR, scope: style::SCOPE_PHOSPHOR, button: style::BUTTON_LAMP,
    radius: 12, bevel: VARIANT_BLACK_HOLE, display_font: "Rajdhani", label_font: "Barlow Condensed", mono_font: "Share Tech Mono",
    ..B
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_look_carries_its_variant_code_and_the_ids_agree() {
        let looks: [(&str, &FlavourDef); 11] = [("kinks", &KINKS), ("links", &LINKS), ("blades", &BLADES), ("blinds", &BLINDS), ("ears", &EARS), ("frames", &FRAMES), ("yarns", &YARNS), ("shelves", &SHELVES), ("ripples", &RIPPLES), ("beads", &BEADS), ("black_hole", &BLACK_HOLE)];
        for (id, d) in looks {
            let code = IDS.iter().find(|(i, _)| *i == id).unwrap().1;
            assert_eq!(d.bevel, code, "{id}");
            assert_eq!(d.family, Family::Modular);
        }
        let mut codes: Vec<u8> = IDS.iter().map(|(_, c)| *c).collect();
        codes.sort();
        codes.dedup();
        assert_eq!(codes.len(), 11, "variant codes are unique");
    }

    #[test]
    fn the_eleven_are_distinct_worlds() {
        let all = [&KINKS, &LINKS, &BLADES, &BLINDS, &EARS, &FRAMES, &YARNS, &SHELVES, &RIPPLES, &BEADS, &BLACK_HOLE];
        for (i, a) in all.iter().enumerate() {
            for b in &all[i + 1..] {
                assert!(a.bg != b.bg && a.accent != b.accent, "two modules share a background or an accent");
            }
        }
    }
}
