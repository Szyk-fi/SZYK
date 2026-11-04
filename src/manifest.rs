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
    /// (`"mi_symbols/logo/braids.svg"`). Optional; an app without one shows a
    /// plain ring with its initial. The launcher draws it as a one-colour
    /// mask tinted with the accent, so the file only needs a shape (white or
    /// `currentColor` on transparent). A pre-rasterized `png/<name>.png` next
    /// to an SVG is preferred (tools/rasterize_mi_symbols.py).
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

    /// The description as the launcher's detail panel shows it: the manifest's text, then the firmwares to choose from
    /// when the app has alternates ("FIRMWARE  Stock / Parasite / Sheep").
    #[allow(dead_code)] // the launcher examples
    pub fn launcher_description(&self) -> String {
        if self.firmware.len() < 2 { return self.description.clone(); }
        format!("{}\n\nFIRMWARE  {}", self.description, self.firmware.join(" / "))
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
    std::env::var_os("PORTAMAX_SD_APPS").map(std::path::PathBuf::from).unwrap_or_else(|| std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/saves/apps")))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rev2_is_sorted_under_its_visible_name() {
        let apps = discover(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/apps")));
        let rev = apps.iter().position(|m| m.id == "prophet").unwrap();
        assert_eq!(apps[rev].name, "Rev2");
        assert!(apps[..rev].iter().all(|m| m.name.to_lowercase() <= "rev2".to_string()));
        assert!(apps[rev+1..].iter().all(|m| m.name.to_lowercase() >= "rev2".to_string()));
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
            assert!(file.to_string_lossy().ends_with(".png"), "{}: run tools/rasterize_mi_symbols.py (no png for {icon})", m.id);
        }
        // Every Mutable Instruments module that has an app here gets its logo tile (assets/mi_symbols/logo/),
        // with the small row variant beside the detail PNG (tools/rasterize_mi_symbols.py).
        for (id, tile) in [("beads", "beads"), ("braids", "braids"), ("clouds", "clouds"), ("elements", "elements"), ("marbles", "marbles"),
                           ("rings", "rings"), ("tides", "tides_2018"), ("plaits", "plaits"), ("warps", "warps"), ("peaks", "peaks"),
                           ("streams", "streams"), ("stages", "stages")] {
            let m = apps.iter().find(|m| m.id == id).unwrap();
            assert_eq!(m.icon.as_deref(), Some(format!("mi_symbols/logo/{tile}.svg").as_str()), "{id}");
            let big = m.icon_file().unwrap();
            assert!(big.with_file_name(format!("{tile}_s.png")).is_file(), "{id}: no small row PNG");
        }
        for id in ["keyboard", "orca", "pads", "settings"] {
            assert!(apps.iter().find(|m| m.id == id).unwrap().icon.is_none(), "{id} is not a module: neutral ring");
        }
    }
}
