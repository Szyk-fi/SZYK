//! The third-party notices screen (Settings > About > Licences): every crate, emulator core, vendored C/C++ tree,
//! Mutable Instruments module and MAME-derived file the product contains, with its licence. The list is
//! `assets/third_party/licences.tsv`, written by `tools/gen_licences.py` from `cargo metadata`, `vendor/`,
//! `docs/MI_*.md` and `docs/RETRO.md`; the licence texts that must travel with a binary are in
//! `assets/third_party/NOTICES.txt`. The test at the bottom fails when a crate in Cargo.lock, a folder in
//! `vendor/` or a built Mutable Instruments module has no row, so nothing can be added without its licence.
use std::sync::OnceLock;

const DATA: &str = include_str!("../../assets/third_party/licences.tsv");

#[derive(Debug, Clone, PartialEq)]
pub struct Notice {
    /// `core` (an emulator), `mame`, `vendor`, `mi` or `crate`.
    pub kind: &'static str,
    pub name: &'static str,
    pub version: &'static str,
    pub licence: &'static str,
    pub holder: &'static str,
    pub source: &'static str,
    pub note: &'static str,
}

impl Notice {
    /// `name version`, as the list shows it.
    pub fn title(&self) -> String {
        if self.version.is_empty() {
            self.name.to_string()
        } else {
            format!("{} {}", self.name, self.version)
        }
    }

    /// The detail text under the list (kept short: the screen has a few lines).
    pub fn detail(&self) -> String {
        let mut s = format!("{}. ", self.licence);
        if !self.holder.is_empty() {
            s.push_str(&format!("(c) {}. ", self.holder));
        }
        if !self.note.is_empty() {
            s.push_str(self.note);
            s.push(' ');
        }
        s.push_str(self.source);
        if s.chars().count() > 260 {
            s = s.chars().take(257).collect::<String>() + "...";
        }
        s
    }
}

pub fn notices() -> &'static [Notice] {
    static LIST: OnceLock<Vec<Notice>> = OnceLock::new();
    LIST.get_or_init(|| {
        DATA.lines()
            .filter(|l| !l.trim().is_empty())
            .filter_map(|l| {
                let c: Vec<&'static str> = l.split('\t').collect();
                (c.len() == 7).then(|| Notice { kind: c[0], name: c[1], version: c[2], licence: c[3], holder: c[4], source: c[5], note: c[6] })
            })
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    const LOCK: &str = include_str!("../../Cargo.lock");

    fn lock_packages() -> Vec<(String, String)> {
        let mut out = Vec::new();
        let (mut name, mut ver) = (None::<String>, None::<String>);
        for line in LOCK.lines().chain(std::iter::once("[[package]]")) {
            if line.trim() == "[[package]]" {
                if let (Some(n), Some(v)) = (name.take(), ver.take()) {
                    out.push((n, v));
                }
            } else if let Some(v) = line.strip_prefix("name = \"") {
                name = Some(v.trim_end_matches('"').to_string());
            } else if let Some(v) = line.strip_prefix("version = \"") {
                ver = Some(v.trim_end_matches('"').to_string());
            }
        }
        out
    }

    #[test]
    fn every_line_of_the_list_has_seven_columns_and_a_licence() {
        let lines = DATA.lines().filter(|l| !l.trim().is_empty()).count();
        assert_eq!(lines, notices().len(), "a malformed row in assets/third_party/licences.tsv");
        for n in notices() {
            assert!(!n.name.is_empty() && !n.licence.is_empty(), "{n:?}");
            assert_ne!(n.licence, "UNKNOWN", "{} has no recorded licence: add it to tools/gen_licences.py (OVERRIDES) and regenerate", n.title());
            assert!(["core", "mame", "vendor", "mi", "crate"].contains(&n.kind), "{n:?}");
        }
    }

    #[test]
    fn every_crate_in_cargo_lock_has_a_recorded_licence() {
        let have: std::collections::HashSet<(&str, &str)> = notices().iter().filter(|n| n.kind == "crate" || n.kind == "core").map(|n| (n.name, n.version)).collect();
        let missing: Vec<String> = lock_packages().into_iter().filter(|(n, _)| n != "portamax-sim").filter(|(n, v)| !have.contains(&(n.as_str(), v.as_str()))).map(|(n, v)| format!("{n} {v}")).collect();
        assert!(missing.is_empty(), "dependencies without a licence row (run `python3 tools/gen_licences.py`): {missing:?}");
    }

    #[test]
    fn every_vendored_tree_and_built_mi_module_has_a_row() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        for entry in std::fs::read_dir(root.join("vendor")).unwrap().flatten() {
            if entry.path().is_dir() {
                let name = entry.file_name().to_string_lossy().to_string();
                assert!(notices().iter().any(|n| n.kind == "vendor" && n.name == name), "vendor/{name} has no licence row");
            }
        }
        // every app that ships eurorack-module firmware (or a model of a module) is listed under the name it ships as,
        // credited to the author by name (docs/MI_RENAME.md)
        let apps = crate::manifest::discover(&root.join("apps"));
        let module_apps: Vec<_> = apps.iter().filter(|m| m.description.contains("Emilie Gillet")).collect();
        assert!(module_apps.len() >= 24, "the module apps: {}", module_apps.len());
        for m in &module_apps {
            assert!(notices().iter().any(|n| n.kind == "mi" && n.name == m.name && n.holder.contains("Emilie Gillet")), "{} has no licence row", m.name);
        }
        for n in notices().iter().filter(|n| n.kind == "mi") {
            assert!(!n.name.contains("Mutable") && !n.name.contains("Elements"), "the brand and the module names are not product names: {}", n.name);
        }
        // and the doc table of built modules is complete: one row per ported or modelled module
        let built = include_str!("../../docs/MI_MODULES.md").lines().filter(|l| {
            let c: Vec<&str> = l.trim().trim_matches('|').split('|').map(str::trim).collect();
            c.len() >= 4 && (c[3].starts_with("ported") || c[3].starts_with("modelled"))
        }).count();
        assert_eq!(built, module_apps.len(), "docs/MI_MODULES.md and the manifests disagree about which modules are built");
    }

    #[test]
    fn the_emulator_cores_and_the_mame_files_are_listed_with_their_holders() {
        for core in ["tetanes-core", "super-sabicom", "phosphor-core", "rboy", "m68k", "z80", "ymfm-sys"] {
            let n = notices().iter().find(|n| n.kind == "core" && n.name == core).unwrap_or_else(|| panic!("{core} is not listed as a core"));
            assert!(!n.licence.contains("GPL") || n.licence.contains("LGPL"), "{core}: {}", n.licence);
        }
        let mame: Vec<_> = notices().iter().filter(|n| n.kind == "mame").collect();
        assert!(mame.len() >= 2 && mame.iter().all(|n| n.licence == "BSD-3-Clause" && !n.holder.is_empty()));
    }

    #[test]
    fn nothing_is_gpl_without_being_flagged_for_review() {
        for n in notices() {
            let gpl = n.licence.contains("GPL") && !n.licence.contains("LGPL") && !n.licence.contains("Classpath");
            let permissive_alt = n.licence.contains(" OR ") && !n.licence.starts_with("GPL");
            assert!(!gpl || permissive_alt || n.note.starts_with("REVIEW:"), "{} is {}: not allowed in a closed product without a review", n.title(), n.licence);
        }
    }

    #[test]
    fn the_details_fit_the_screen() {
        for n in notices() {
            assert!(n.detail().chars().count() <= 260);
            assert!(!n.title().is_empty());
        }
    }
}
