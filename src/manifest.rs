//! Reads the on-disk `apps/` directory into a list of installed apps.
//!
//! Each entry is either:
//!   - a folder: `apps/<name>/manifest.toml`  (room to grow — icons, assets)
//!   - a single file: `apps/<name>.toml`      (nothing to an app but metadata)
//!
//! This is what makes the app list data on disk instead of a hardcoded Vec
//! in main.rs. It does not load *code* from disk — see registry.rs for why.

use serde::Deserialize;
use std::path::Path;

#[derive(Deserialize, Debug, Clone, Default)]
#[allow(dead_code)] // not used by the main binary
pub struct AppManifest {
    pub id: String,
    pub name: String,
    /// The code that runs it: a module in src/apps exporting
    /// `pub fn create(&AppContext, &str)` (see `apps::FACTORIES`). Defaults
    /// to the id. Several manifests can share one module -- the Collection
    /// apps do, and so can data-only "cartridges": a folder holding a
    /// manifest with `module = "atlas"` and a `data` patch file is a new
    /// instrument with no new code.
    #[serde(default)]
    pub module: Option<String>,
    /// Launcher section: instrument, effect, sequencer, library, utility,
    /// game or system.
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub description: String,
    /// What the Studio's SOURCE picker files the app under: one of `STUDIO_TAGS`. Only apps that are an
    /// instrument for a track carry one; every other app shows under ANY APP.
    #[serde(default)]
    pub studio_tag: Option<String>,
    /// The audio outputs it publishes on the AudioBus, by name.
    #[serde(default)]
    pub audio_outputs: Vec<String>,
    /// It takes an audio input from another app (an effect): `set_audio_input`
    /// answers true. Kept in step with the code by the registry's tests.
    #[serde(default)]
    pub audio_in: bool,
    /// Names of its audio inputs when it has more than one (Warps: carrier and modulator), port 0 first.
    /// Empty = one input. A cable names the port it enters (`Link::Audio.port`).
    #[serde(default)]
    pub audio_in_ports: Vec<String>,
    /// Other apps can play it: it appears as an instrument on the note bus
    /// (see note_bus.rs) and receives notes like a MIDI keyboard.
    #[serde(default)]
    pub notes_in: bool,
    /// The note outputs it can send to an instrument, by name.
    #[serde(default)]
    pub note_outputs: Vec<String>,
    /// The modulation inputs this app registers on the ModBus, by full
    /// name ("Plaits: Harmonics"). Declared at startup so every source can
    /// patch to them before the app has ever been opened. Kept in step
    /// with the code by `registry::manifest_contract_tests`.
    #[serde(default)]
    pub mod_inputs: Vec<String>,
    /// The modulation outputs this app publishes on the ModBus ("Marbles: X1"):
    /// what a dial's mod sheet can pick as its source. Declared at startup so
    /// they can be picked before the app has ever been opened.
    #[serde(default)]
    pub mod_outputs: Vec<String>,
    /// Which modulation ports are gates or triggers: `"Marbles: T1" = "gate"` (or `"trig"`), drawn as steps on the
    /// Patch map. Declared, never guessed from the port's name; every port not listed is a CV. Names are the
    /// ports' full names, as in `mod_inputs` / `mod_outputs` (`registry::port_kind_tests` keeps the two in step).
    #[serde(default)]
    pub port_kinds: std::collections::BTreeMap<String, String>,
    /// The name this app plays the shared grid under (grid_kit.rs). Declared
    /// at startup so the Grid app can hand the grid to it before it has ever
    /// been built; the grid then builds it.
    #[serde(default)]
    pub grid_client: Option<String>,
    /// A data file for the module (e.g. an Atlas patch), relative to the
    /// manifest's folder.
    #[serde(default)]
    pub data: Option<String>,
    /// A picture for the launcher: a path under the repo's `assets/` folder
    /// (`"mi_icons/braids.svg"`). Optional; an app without one shows a
    /// plain ring with its initial. The launcher draws it as a one-colour
    /// mask tinted with the accent, so the file only needs a shape (white or
    /// `currentColor` on transparent). A pre-rasterized `png/<name>.png` next
    /// to an SVG is preferred (tools/rasterize_mi_icons.py).
    #[serde(default)]
    pub icon: Option<String>,
    /// The firmwares of a Mutable Instruments module that has alternates, as the app's `Firmware` setting lists
    /// them, stock first (`["Stock", "Parasite"]`). Empty for every other app. Shown in the launcher's detail panel;
    /// `firmware_audit` keeps it in step with the app (same names, same order).
    #[serde(default)]
    pub firmware: Vec<String>,
    /// The folder the manifest was found in (set by `discover`).
    #[serde(skip)]
    pub dir: std::path::PathBuf,
    /// Set on the manifest of a runtime copy ("Plaits 2"): the installed app it is a copy of.
    #[serde(skip)]
    pub clone_of: Option<String>,
}

/// The Studio SOURCE categories an app can be tagged with (`studio_tag` in its manifest), in picker order.
pub const STUDIO_TAGS: [&str; 6] = ["drums", "bass", "synth", "sampler", "vocal", "audio-in"];

/// One switch for the factual "after <original module>" line the launcher's detail panel puts above an app's
/// description (module apps only). Set to false to drop the line everywhere; nothing else depends on it.
pub const SHOW_ORIGINAL_NOTE: bool = true;

/// The module an app is modelled on, as the launcher words it ("after Mutable Instruments Plaits"). Ids never change,
/// so this keys on the id; `None` for apps that are not a module.
pub fn original_note(id: &str) -> Option<String> {
    let module = match id {
        "plaits" => "Plaits", "braids" => "Braids", "elements" => "Elements", "rings" => "Rings", "clouds" => "Clouds",
        "beads" => "Beads", "warps" => "Warps", "marbles" => "Marbles", "streams" => "Streams", "stages" => "Stages",
        "peaks" => "Peaks", "tides" => "Tides 2", "tides1" => "Tides (2013)", "frames" => "Frames", "yarns" => "Yarns",
        "veils" => "Veils", "blinds" => "Blinds", "shades" => "Shades", "kinks" => "Kinks", "links" => "Links",
        "ripples" => "Ripples", "shelves" => "Shelves", "blades" => "Blades", "ears" => "Ears",
        _ => return None,
    };
    Some(format!("after Mutable Instruments {module}"))
}

impl AppManifest {
    /// The launcher picture as a file to load: `icon` under `assets/`, or the
    /// pre-rasterized `png/<stem>.png` beside it when that exists (one decode
    /// of a small PNG at start instead of parsing a 350 KB SVG). None when the
    /// manifest names no icon or the file is missing (the launcher then draws
    /// its neutral ring).
    #[allow(dead_code)] // the launcher example
    pub fn icon_file(&self) -> Option<std::path::PathBuf> {
        let rel = std::path::Path::new(self.icon.as_deref()?);
        let svg = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/assets")).join(rel);
        if let (Some(dir), Some(stem)) = (svg.parent(), svg.file_stem()) {
            let png = dir.join("png").join(stem).with_extension("png");
            if png.is_file() { return Some(png); }
        }
        svg.is_file().then_some(svg)
    }

    /// The launcher's preview of the app: a screenshot of its own play screen, `assets/app_previews/<id>.png`
    /// (tools/gen_app_previews.sh makes them). None when the file is missing; the launcher then shows the icon.
    #[allow(dead_code)] // the launcher example
    pub fn preview_file(&self) -> Option<std::path::PathBuf> {
        let f = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/app_previews")).join(format!("{}.png", self.id));
        f.is_file().then_some(f)
    }

    /// The description as the launcher's detail panel shows it: the manifest's text, then the firmwares to choose from
    /// when the app has alternates ("FIRMWARE  Stock / Parasite / Sheep").
    #[allow(dead_code)] // the launcher examples
    pub fn launcher_description(&self) -> String {
        let body = match original_note(&self.id) {
            Some(note) if SHOW_ORIGINAL_NOTE => format!("{note}\n{}", self.description),
            _ => self.description.clone(),
        };
        if self.firmware.len() < 2 { return body; }
        format!("{}\n\nFIRMWARE  {}", body, self.firmware.join(" / "))
    }

    pub fn module(&self) -> &str {
        self.module.as_deref().unwrap_or(&self.id)
    }

    /// `data`, resolved against the manifest's folder.
    #[allow(dead_code)] // cartridge apps
    pub fn data_path(&self) -> Option<std::path::PathBuf> {
        self.data.as_ref().map(|d| self.dir.join(d))
    }
}

/// Scans `dir` for app manifests. Missing directory, unreadable entries, or
/// malformed TOML are logged and skipped rather than treated as fatal —
/// a broken app on the cartridge shouldn't take down the whole menu.
pub fn discover(dir: &Path) -> Vec<AppManifest> {
    let mut manifests = Vec::new();

    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) => {
            eprintln!("apps: couldn't read {}: {e}", dir.display());
            return manifests;
        }
    };

    for entry in entries.flatten() {
        let path = entry.path();
        let manifest_path = if path.is_dir() {
            path.join("manifest.toml")
        } else if path.extension().and_then(|e| e.to_str()) == Some("toml") {
            path.clone()
        } else {
            continue;
        };

        match load_one(&manifest_path) {
            Ok(mut manifest) => {
                manifest.dir = manifest_path.parent().map(|p| p.to_path_buf()).unwrap_or_default();
                manifests.push(manifest)
            }
            Err(e) => eprintln!("apps: skipping {}: {e}", manifest_path.display()),
        }
    }

    manifests.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then_with(|| a.id.cmp(&b.id)));
    manifests
}

fn load_one(path: &Path) -> Result<AppManifest, Box<dyn std::error::Error>> {
    let text = std::fs::read_to_string(path)?;
    let manifest: AppManifest = toml::from_str(&text)?;
    Ok(manifest)
}

/// Every manifest from several roots -- the built-in `apps/` and the SD
/// card's `apps/` folder. An id found twice keeps the first root's entry;
/// the combined catalog is sorted by visible name.
pub fn discover_all(dirs: &[&Path]) -> Vec<AppManifest> {
    let mut all = Vec::new();
    for d in dirs {
        if d.is_dir() {
            all.extend(discover(d));
        }
    }
    let mut seen = std::collections::HashSet::new();
    all.retain(|m| seen.insert(m.id.clone()));
    all.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then_with(|| a.id.cmp(&b.id)));
    all
}

/// Where cartridges dropped on the SD card live (in the sim, `saves/apps`).
pub fn sd_apps_dir() -> std::path::PathBuf {
    std::env::var_os("PORTAMAX_SD_APPS").map(std::path::PathBuf::from).unwrap_or_else(|| crate::util::saves_dir().join("apps"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_instrument_has_a_valid_studio_tag_and_every_category_is_used() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("apps");
        let apps = discover(&dir);
        assert!(apps.len() > 100);
        let mut used = std::collections::BTreeSet::new();
        for a in &apps {
            if let Some(t) = &a.studio_tag {
                assert!(STUDIO_TAGS.contains(&t.as_str()), "{}: unknown studio_tag {t:?}", a.id);
                assert!(!a.audio_outputs.is_empty(), "{} is tagged for the Studio but makes no sound", a.id);
                used.insert(t.clone());
            } else if a.category == "instrument" {
                assert!(a.audio_outputs.is_empty(), "instrument {} makes sound but has no studio_tag", a.id);
            }
        }
        for t in STUDIO_TAGS {
            assert!(used.contains(t), "no app is tagged {t}");
        }
    }
    #[test]
    fn rev2_is_sorted_under_its_visible_name() {
        let apps = discover(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/apps")));
        let rev = apps.iter().position(|m| m.id == "prophet").unwrap();
        assert_eq!(apps[rev].name, "Rev2");
        assert!(apps[..rev].iter().all(|m| m.name.to_lowercase() <= "rev2".to_string()));
        assert!(apps[rev+1..].iter().all(|m| m.name.to_lowercase() >= "rev2".to_string()));
    }

    /// The apps that began as eurorack-module firmware (or a model of a module), with the name they ship under.
    /// docs/MI_RENAME.md has the reasons; ids never change (saves and patches use them).
    const MODULE_APPS: &[(&str, &str)] = &[
        ("plaits", "Plaits"), ("braids", "Braids"), ("elements", "Elements"), ("rings", "Rings"), ("clouds", "Clouds"), ("beads", "Beads"),
        ("warps", "Warps"), ("marbles", "Marbles"), ("streams", "Streams"), ("stages", "Stages"), ("peaks", "Peaks"), ("tides", "Tides"),
        ("tides1", "Tides 1"), ("frames", "Frames"), ("yarns", "Yarns"), ("veils", "Veils"), ("blinds", "Blinds"), ("shades", "Shades"),
        ("kinks", "Kinks"), ("links", "Links"), ("ripples", "Ripples"), ("shelves", "Shelves"), ("blades", "Blades"), ("ears", "Ears"),
    ];

    /// The shipped names are the original ones again (the owner reverted every name on 2026-11-06, docs/MI_RENAME.md),
    /// and the description of each of these apps still credits the author of the firmware or hardware design by name.
    #[test]
    fn module_apps_ship_under_their_original_names_with_the_author_credited() {
        let apps = discover(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/apps")));
        let mut names = std::collections::HashSet::new();
        for (id, name) in MODULE_APPS {
            let m = apps.iter().find(|m| m.id == *id).unwrap_or_else(|| panic!("{id}: no manifest"));
            assert_eq!(m.name, *name, "{id}");
            assert!(names.insert(m.name.clone()), "{name} is used twice");
            assert!(m.description.contains("Emilie Gillet"), "{id}: the licence asks for the author to be credited");
        }
        // none of the interim names of the renamed era (2026-11-05) is a name any more
        for interim in ["Oasis", "Fount", "Spring", "Ore", "Reed", "Cove", "Hail", "Mote", "Shear", "Gust", "Sluice", "Tier", "Ridge", "Spate", "Eddy", "Trek", "Ford", "Mist", "Lake",
                        "Ebb", "Shale", "Fork", "Strait", "Terrace", "Ravine", "Owl", "Sinkhole", "Basin", "Heath", "Furrow", "Weir", "Lichen", "Rill", "Butte", "Quicksand", "Quarry",
                        "Vale", "Hearth", "Oxbow", "Sedge", "Squall", "Backwater", "Rune"] {
            assert!(apps.iter().all(|m| m.name != interim), "{interim} is an interim name that was reverted");
        }
        // every app, by name, is unique: the launcher, the patch files and the mixer find an app by it
        let mut all = std::collections::HashSet::new();
        for m in &apps { assert!(all.insert(m.name.to_lowercase()), "two apps are called {}", m.name); }
    }

    /// The launcher's detail text opens with a factual "after <original module>" line for every module app (and only
    /// for those), behind the one `SHOW_ORIGINAL_NOTE` switch; the firmware list still comes last.
    #[test]
    fn module_apps_say_what_they_are_after_in_the_launcher() {
        let apps = discover(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/apps")));
        assert!(SHOW_ORIGINAL_NOTE, "the line is on by default");
        for (id, _) in MODULE_APPS {
            let m = apps.iter().find(|m| m.id == *id).unwrap();
            let d = m.launcher_description();
            let first = d.lines().next().unwrap();
            assert!(first.starts_with("after Mutable Instruments "), "{id}: {first}");
            assert!(d.contains(&m.description), "{id}: the description follows the line");
        }
        let plaits = apps.iter().find(|m| m.id == "plaits").unwrap().launcher_description();
        assert!(plaits.starts_with("after Mutable Instruments Plaits\n") && plaits.trim_end().ends_with("Stock / Palette"));
        for m in apps.iter().filter(|m| !MODULE_APPS.iter().any(|(id, _)| *id == m.id)) {
            assert!(original_note(&m.id).is_none(), "{}: not a module", m.id);
        }
    }

    /// Every app has the screenshot the launcher shows for it (assets/app_previews/<id>.png, 400x240, made by
    /// tools/gen_app_previews.sh), or is named in ALLOWED_MISSING; no file is left over for an app that is gone;
    /// and the files are tracked by git (an untracked preview works here and is missing on every other checkout).
    #[test]
    fn every_app_has_a_tracked_launcher_preview() {
        const ALLOWED_MISSING: &[&str] = &[];
        let root = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/app_previews"));
        let apps = discover(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/apps")));
        for m in &apps {
            if ALLOWED_MISSING.contains(&m.id.as_str()) { continue; }
            let f = m.preview_file().unwrap_or_else(|| panic!("{}: no assets/app_previews/{}.png (run tools/gen_app_previews.sh {})", m.id, m.id, m.id));
            let head = std::fs::read(&f).unwrap();
            assert!(head.starts_with(b"\x89PNG") && head.len() > 24, "{}: not a PNG", m.id);
            let (w, h) = (u32::from_be_bytes(head[16..20].try_into().unwrap()), u32::from_be_bytes(head[20..24].try_into().unwrap()));
            assert_eq!((w, h), (400, 240), "{}: preview must be 400x240", m.id);
            assert!(head.len() < 60_000, "{}: preview is {} bytes; keep them palette-quantised", m.id, head.len());
        }
        for e in std::fs::read_dir(root).expect("assets/app_previews") {
            let name = e.unwrap().file_name().to_string_lossy().into_owned();
            let id = name.strip_suffix(".png").unwrap_or_else(|| panic!("{name}: only <id>.png files belong in assets/app_previews"));
            assert!(apps.iter().any(|m| m.id == id), "{name}: no app has this id any more");
        }
        // Tracked? Only checkable inside a git checkout with git installed; otherwise skipped.
        if let Ok(out) = std::process::Command::new("git").args(["ls-files", "--", "assets/app_previews"]).current_dir(env!("CARGO_MANIFEST_DIR")).output() {
            if out.status.success() && !out.stdout.is_empty() {
                let tracked = String::from_utf8_lossy(&out.stdout).into_owned();
                for m in &apps {
                    if ALLOWED_MISSING.contains(&m.id.as_str()) { continue; }
                    assert!(tracked.lines().any(|l| l == format!("assets/app_previews/{}.png", m.id)), "{}: preview exists but is not tracked: git add assets/app_previews/{}.png", m.id, m.id);
                }
            }
        }
    }

    /// Every `icon` a manifest names is a real file under assets/ (with a
    /// pre-rasterized PNG), and the twelve module symbols are wired to the
    /// apps that are those modules. The ids below are the apps that exist.
    #[test]
    fn manifest_icons_exist_and_the_symbols_are_assigned() {
        let apps = discover(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/apps")));
        for m in &apps {
            let Some(icon) = &m.icon else { continue };
            assert!(!icon.starts_with('/') && !icon.contains(".."), "{}: icon must stay under assets/", m.id);
            let file = m.icon_file().unwrap_or_else(|| panic!("{}: icon {icon} is not a file under assets/", m.id));
            assert!(file.to_string_lossy().ends_with(".png"), "{}: run tools/rasterize_mi_icons.py (no png for {icon})", m.id);
        }
        // Every app that began as eurorack-module firmware has its own icon in assets/mi_icons/ (drawn for this
        // project, see docs/MI_RENAME.md), with the small row variant beside the detail PNG
        // (tools/make_mi_icons.py, tools/rasterize_mi_icons.py). No manifest may point at the retired tiles.
        for (id, _) in MODULE_APPS {
            let m = apps.iter().find(|m| m.id == *id).unwrap();
            assert_eq!(m.icon.as_deref(), Some(format!("mi_icons/{id}.svg").as_str()), "{id}");
            let big = m.icon_file().unwrap();
            assert!(big.with_file_name(format!("{id}_s.png")).is_file(), "{id}: no small row PNG");
        }
        assert!(apps.iter().all(|m| !m.icon.as_deref().unwrap_or("").contains("mi_symbols")), "the CC BY-SA tiles are retired");
        for id in ["keyboard", "pads", "settings"] {
            assert!(apps.iter().find(|m| m.id == id).unwrap().icon.is_none(), "{id} is not a module: neutral ring");
        }
    }
}
