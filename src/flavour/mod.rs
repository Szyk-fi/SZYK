//! FLAVOUR: every app's own visual identity, as data.
//!
//! The device chrome (top bar, hint row, F bar) keeps one geometry so every app can be navigated; what an
//! app *looks* like inside it (palette, material, type, dial style, meter, backdrop, header) is a
//! [`FlavourDef`] looked up here by app id. The Slint side (`examples/slint_common/flavour*.slint`) draws it.
//! docs/APP_FLAVOURS.md is the design brief, the family concept table for every app, and the how-to.
//!
//! Layout of this module (one file per family, so parallel agents never touch the same file):
//!   * `Family` / the style-number constants below: the vocabulary, shared;
//!   * `<family>.rs`: that family's `apps` (which app ids belong to it), its `BASE` look and its `ENTRIES`
//!     (the apps that have a finished flavour; only these are drawn flavoured, everyone else keeps the
//!     existing Rove look until their entry lands).
//!
//! Only the example front end (Slint) reads this; the main binary does not, hence `dead_code`.
#![allow(dead_code)]

pub mod games;
pub mod glass;
pub mod hardware_synth;
pub mod kids;
pub mod modular;
pub mod modular_b;
pub mod modular_b_geom;
pub mod organic;
pub mod pedalboard;
pub mod pro_tool;
pub mod retro_crt;
pub mod sampler;
pub mod tape_studio;

/// A layout family. The number is `Flavour.family` on the Slint side and selects the body drawn
/// (`flavour_screen.slint`); keep them in step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    HardwareSynth = 1,
    Modular = 2,
    TapeStudio = 3,
    RetroCrt = 4,
    Organic = 5,
    Sampler = 6,
    Kids = 7,
    Glass = 8,
    ProTool = 9,
    Games = 10,
    Pedalboard = 11,
}

impl Family {
    pub const ALL: [Family; 11] = [
        Family::HardwareSynth,
        Family::Modular,
        Family::TapeStudio,
        Family::RetroCrt,
        Family::Organic,
        Family::Sampler,
        Family::Kids,
        Family::Glass,
        Family::ProTool,
        Family::Games,
        Family::Pedalboard,
    ];
}

/// Style numbers, as `Flavour` documents them in flavour.slint.
pub mod style {
    pub const BACKDROP_FLAT: u8 = 0;
    pub const BACKDROP_BRUSHED: u8 = 1;
    pub const BACKDROP_WOOD: u8 = 2;
    pub const BACKDROP_GRID: u8 = 3;
    pub const BACKDROP_PAPER: u8 = 4;
    pub const BACKDROP_GRADIENT: u8 = 5;
    pub const BACKDROP_CRT: u8 = 6;
    pub const BACKDROP_GLASS: u8 = 7;
    pub const BACKDROPS: u8 = 8;

    pub const DIAL_KNURLED: u8 = 0;
    pub const DIAL_ARC_GLOW: u8 = 1;
    pub const DIAL_BAKELITE: u8 = 2;
    pub const DIAL_LED_RING: u8 = 3;
    pub const DIAL_FADER: u8 = 4;
    pub const DIAL_STEPPED: u8 = 5;
    pub const DIAL_REEL: u8 = 6;
    pub const DIAL_DOT: u8 = 7;
    pub const DIALS: u8 = 8;

    pub const HEADER_ENGRAVED: u8 = 0;
    pub const HEADER_TAB: u8 = 1;
    pub const HEADER_PLATE: u8 = 2;
    pub const HEADER_TERMINAL: u8 = 3;
    pub const HEADER_MARQUEE: u8 = 4;
    pub const HEADERS: u8 = 5;

    pub const METER_BAR: u8 = 0;
    pub const METER_SEGMENTS: u8 = 1;
    pub const METER_VU: u8 = 2;
    pub const METERS: u8 = 3;

    pub const SCOPE_CLEAN: u8 = 0;
    pub const SCOPE_PHOSPHOR: u8 = 1;
    pub const SCOPE_GRATICULE: u8 = 2;
    pub const SCOPE_SOLID: u8 = 3;
    pub const SCOPES: u8 = 4;

    pub const BUTTON_FLAT: u8 = 0;
    pub const BUTTON_RAISED: u8 = 1;
    pub const BUTTON_OUTLINE: u8 = 2;
    pub const BUTTON_LAMP: u8 = 3;
    pub const BUTTONS: u8 = 4;

    pub const ANIM_NONE: u8 = 0;
    pub const ANIM_LEVEL_GLOW: u8 = 1;
    pub const ANIM_REEL: u8 = 2;
    pub const ANIM_BREATHE: u8 = 3;
    pub const ANIMS: u8 = 4;
}

/// Typefaces bundled in `assets/fonts` (imported by `flavour_fonts.slint`). A flavour may name only these.
pub const BUNDLED_FONTS: &[&str] = &[
    "Barlow Condensed",
    "Barlow",
    "IBM Plex Mono",
    "Rajdhani",
    "Space Mono",
    "VT323",
    "Press Start 2P",
    "Share Tech Mono",
    "DM Serif Display",
    "Righteous",
];

/// One app's look. Colours are 0xRRGGBB. See flavour.slint for what each field draws.
#[derive(Clone, Copy, Debug)]
pub struct FlavourDef {
    pub family: Family,
    /// Screen background and the text on it (also the chrome's text).
    pub bg: u32,
    pub ink: u32,
    pub dim: u32,
    /// A surface (faceplate, card, strip) and the text on it.
    pub panel: u32,
    pub panel_hi: u32,
    pub panel_ink: u32,
    pub panel_dim: u32,
    pub edge: u32,
    pub accent: u32,
    pub accent2: u32,
    pub signal: u32,
    /// Display well and the trace drawn on it.
    pub well: u32,
    pub trace: u32,
    /// Wood, leather, tape: whatever material the backdrop uses.
    pub material: u32,
    /// Top bar and F bar fill.
    pub chrome: u32,
    pub backdrop: u8,
    pub dial: u8,
    pub header: u8,
    pub meter: u8,
    pub scope: u8,
    pub button: u8,
    pub anim: u8,
    pub radius: u8,
    pub bevel: u8,
    pub display_font: &'static str,
    pub label_font: &'static str,
    pub mono_font: &'static str,
}

/// An app with a finished flavour.
#[derive(Clone, Copy, Debug)]
pub struct Entry {
    /// The manifest id (`apps/<id>/manifest.toml`).
    pub id: &'static str,
    /// The manifest display name (the shell keys its palette by this).
    pub name: &'static str,
    pub def: &'static FlavourDef,
}

/// One family's file: which apps it owns, its starting look, and the apps that have a finished flavour.
pub struct FamilyTable {
    pub family: Family,
    pub apps: &'static [&'static str],
    pub base: &'static FlavourDef,
    pub entries: &'static [Entry],
}

/// The existing Rove look (what an app without an entry keeps). Not drawn through the flavour path.
pub const DEFAULT: FlavourDef = FlavourDef {
    family: Family::ProTool,
    bg: 0x0B0B0C,
    ink: 0xEDEDED,
    dim: 0x9C9C9F,
    panel: 0x161618,
    panel_hi: 0x1E1E21,
    panel_ink: 0xEDEDED,
    panel_dim: 0x9C9C9F,
    edge: 0x3A3A3E,
    accent: 0xFF5A1F,
    accent2: 0x35E0B0,
    signal: 0x5CE08A,
    well: 0x0B0B0C,
    trace: 0xEDEDED,
    material: 0x2A2A2D,
    chrome: 0x0B0B0C,
    backdrop: style::BACKDROP_FLAT,
    dial: style::DIAL_ARC_GLOW,
    header: style::HEADER_ENGRAVED,
    meter: style::METER_SEGMENTS,
    scope: style::SCOPE_CLEAN,
    button: style::BUTTON_OUTLINE,
    anim: style::ANIM_NONE,
    radius: 6,
    bevel: 1,
    display_font: "Barlow Condensed",
    label_font: "Barlow Condensed",
    mono_font: "IBM Plex Mono",
};

static DEFAULT_REF: FlavourDef = DEFAULT;

pub fn tables() -> [&'static FamilyTable; 11] {
    [
        &hardware_synth::TABLE,
        &modular::TABLE,
        &tape_studio::TABLE,
        &retro_crt::TABLE,
        &organic::TABLE,
        &sampler::TABLE,
        &kids::TABLE,
        &glass::TABLE,
        &pro_tool::TABLE,
        &games::TABLE,
        &pedalboard::TABLE,
    ]
}

/// The family an app belongs to (every shipped app has one).
pub fn family_of(id: &str) -> Option<Family> {
    let id = id.split('~').next().unwrap_or(id);
    tables().iter().find(|t| t.apps.contains(&id)).map(|t| t.family)
}

/// The app's finished flavour, if it has one. `None` means: keep the existing look.
pub fn lookup(id: &str) -> Option<&'static FlavourDef> {
    let id = id.split('~').next().unwrap_or(id);
    tables().iter().flat_map(|t| t.entries.iter()).find(|e| e.id == id).map(|e| e.def)
}

/// As `lookup`, by the manifest display name (what the shell's `active-app-name` carries).
pub fn lookup_by_name(name: &str) -> Option<&'static FlavourDef> {
    let find = |n: &str| tables().iter().flat_map(|t| t.entries.iter()).find(|e| e.name == n).map(|e| e.def);
    if let Some(d) = find(name) {
        return Some(d);
    }
    // A second copy of an app ("Peaks 2") wears the look of the original.
    let (base, n) = name.rsplit_once(' ')?;
    if n.parse::<usize>().ok().filter(|n| *n >= 2).is_some() { find(base) } else { None }
}

/// The look to use when one is needed for any app: its entry, else its family's base, else the default.
pub fn resolve(id: &str) -> &'static FlavourDef {
    if let Some(d) = lookup(id) {
        return d;
    }
    let id = id.split('~').next().unwrap_or(id);
    tables().iter().find(|t| t.apps.contains(&id)).map(|t| t.base).unwrap_or(&DEFAULT_REF)
}

/// WCAG relative luminance of 0xRRGGBB.
pub fn luminance(c: u32) -> f64 {
    let f = |v: u32| {
        let s = v as f64 / 255.0;
        if s <= 0.03928 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * f((c >> 16) & 255) + 0.7152 * f((c >> 8) & 255) + 0.0722 * f(c & 255)
}

/// WCAG contrast ratio between two colours (1 to 21).
pub fn contrast(a: u32, b: u32) -> f64 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

#[cfg(test)]
mod tests {
    #[test]
    fn copies_of_an_app_wear_the_original_look() {
        let base = lookup_by_name("Peaks").expect("Peaks has a flavour");
        assert!(std::ptr::eq(base, lookup_by_name("Peaks 2").expect("copy")));
        assert!(std::ptr::eq(base, lookup_by_name("Peaks 7").expect("copy")));
        assert!(lookup_by_name("Peaks 1").is_none());
        assert!(std::ptr::eq(lookup("peaks").unwrap(), lookup("peaks~2").unwrap()));
        assert_eq!(family_of("peaks"), family_of("peaks~3"));
    }

    use super::*;
    use std::collections::BTreeSet;

    fn app_ids() -> BTreeSet<String> {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/apps");
        std::fs::read_dir(dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.path().join("manifest.toml").is_file())
            .map(|e| e.file_name().to_string_lossy().to_string())
            .collect()
    }

    fn manifest_name(id: &str) -> String {
        let text = std::fs::read_to_string(format!("{}/apps/{id}/manifest.toml", env!("CARGO_MANIFEST_DIR"))).unwrap();
        text.lines()
            .find_map(|l| l.strip_prefix("name = ").map(|v| v.trim().trim_matches('"').to_string()))
            .unwrap_or_default()
    }

    fn every_def() -> Vec<(String, &'static FlavourDef)> {
        let mut v = vec![("default".to_string(), &DEFAULT_REF)];
        for t in tables() {
            v.push((format!("{:?} base", t.family), t.base));
            for e in t.entries {
                v.push((e.id.to_string(), e.def));
            }
        }
        v
    }

    #[test]
    fn every_app_belongs_to_exactly_one_family_and_has_a_look() {
        let ids = app_ids();
        let mut seen = BTreeSet::new();
        for t in tables() {
            for a in t.apps {
                assert!(ids.contains(*a), "{a} is assigned to {:?} but has no apps/{a}/manifest.toml", t.family);
                assert!(seen.insert(a.to_string()), "{a} is assigned to two families");
            }
        }
        for id in &ids {
            assert!(seen.contains(id), "app {id} is in no family: add it to one src/flavour/<family>.rs `apps` list");
            assert!(family_of(id).is_some());
            let _ = resolve(id);
        }
    }

    #[test]
    fn entries_are_in_their_family_and_match_the_manifest() {
        let mut seen = BTreeSet::new();
        for t in tables() {
            for e in t.entries {
                assert!(t.apps.contains(&e.id), "{} has an entry in {:?} but is not in its `apps` list", e.id, t.family);
                assert!(seen.insert(e.id), "{} has two entries", e.id);
                assert_eq!(manifest_name(e.id), e.name, "{}: entry name differs from the manifest", e.id);
                assert_eq!(e.def.family, t.family, "{}: def.family is not its table's family", e.id);
            }
        }
    }

    #[test]
    fn text_is_legible_on_every_surface_it_sits_on() {
        for (who, d) in every_def() {
            let check = |what: &str, fg: u32, bgc: u32, min: f64| {
                let c = contrast(fg, bgc);
                assert!(c >= min, "{who}: {what} {fg:06X} on {bgc:06X} is {c:.2}:1, needs {min}:1");
            };
            check("ink on bg", d.ink, d.bg, 4.5);
            check("dim on bg", d.dim, d.bg, 4.5);
            check("ink on chrome", d.ink, d.chrome, 4.5);
            check("dim on chrome", d.dim, d.chrome, 4.5);
            check("panel_ink on panel", d.panel_ink, d.panel, 4.5);
            check("panel_ink on panel_hi", d.panel_ink, d.panel_hi, 4.5);
            check("panel_dim on panel", d.panel_dim, d.panel, 4.5);
            check("bg on accent (the focused F key and chips)", d.bg, d.accent, 4.5);
            check("trace on well", d.trace, d.well, 4.5);
            check("accent on bg", d.accent, d.bg, 3.0);
        }
    }

    #[test]
    fn styles_and_fonts_exist() {
        for (who, d) in every_def() {
            assert!(d.backdrop < style::BACKDROPS && d.dial < style::DIALS && d.header < style::HEADERS, "{who}: style out of range");
            assert!(d.meter < style::METERS && d.scope < style::SCOPES && d.button < style::BUTTONS && d.anim < style::ANIMS, "{who}: style out of range");
            for f in [d.display_font, d.label_font, d.mono_font] {
                assert!(BUNDLED_FONTS.contains(&f), "{who}: font {f:?} is not bundled (assets/fonts, flavour_fonts.slint)");
            }
        }
    }

    #[test]
    fn the_registry_answers_by_id_and_by_name() {
        assert!(lookup("plaits").is_some() && lookup_by_name("Plaits").is_some());
        assert!(lookup("mixer").is_some() && lookup_by_name("Mixer").is_some());
        assert!(lookup("no_such_app").is_none());
        assert_eq!(family_of("plaits"), Some(Family::HardwareSynth));
        assert_eq!(family_of("mixer"), Some(Family::ProTool));
    }

    #[test]
    fn contrast_maths_is_right() {
        assert!((contrast(0xFFFFFF, 0x000000) - 21.0).abs() < 0.01);
        assert!((contrast(0x777777, 0x777777) - 1.0).abs() < 0.001);
    }
}
