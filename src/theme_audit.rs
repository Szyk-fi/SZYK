//! Highlight-colour audit (docs/THEME.md): a hand-painted app takes its highlight from the theme, not from a number
//! of its own, so the owner's colour (Settings, or the COLOUR sheet in the app) reaches it.
//!
//! The rule for an app that paints itself (Etch, FATHOM, Scribble ...): its design colour is `NATIVE_ACCENT`, and
//! everything it draws with calls `accent()`, which is `theme::accent_for(NAME, NATIVE_ACCENT)`. A file that still
//! declares a plain `ACCENT: u32` constant of its own is a highlight the owner cannot change.

#[cfg(test)]
mod tests {
    use crate::theme::{self, Hsv, TEST_TABLE};

    fn rust_files(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                rust_files(&p, out);
            } else if p.extension().is_some_and(|x| x == "rs") {
                out.push(p);
            }
        }
    }

    fn apps_sources() -> Vec<(String, String)> {
        let mut files = Vec::new();
        rust_files(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/apps"), &mut files);
        files.sort();
        files.into_iter().map(|p| (p.display().to_string(), std::fs::read_to_string(&p).unwrap())).collect()
    }

    /// Apps whose own painting still names its highlight as a number, and why that is left (each is a
    /// `Rgb565` constant of the embedded-graphics device renderer, which does not read the theme at all today).
    /// Nothing may be added here without a reason; an app that moves to the theme comes off the list.
    const LEFT_ALONE: &[&str] = &[];

    #[test]
    fn no_app_paints_with_a_highlight_constant_of_its_own() {
        let mut bad = Vec::new();
        for (path, text) in apps_sources() {
            for (n, line) in text.lines().enumerate() {
                let t = line.trim_start();
                let declares = (t.starts_with("pub const ACCENT: u32") || t.starts_with("const ACCENT: u32") || t.starts_with("pub(crate) const ACCENT: u32")) && t.contains("0x");
                if declares && !LEFT_ALONE.iter().any(|a| path.ends_with(a)) {
                    bad.push(format!("{path}:{}: {}", n + 1, t));
                }
            }
        }
        assert!(bad.is_empty(), "highlight constants an owner cannot change (use NATIVE_ACCENT and accent(), see docs/THEME.md):\n{}", bad.join("\n"));
    }

    #[test]
    fn a_file_with_a_native_highlight_reads_it_through_the_theme() {
        let mut bad = Vec::new();
        let mut found = 0;
        for (path, text) in apps_sources() {
            if text.contains("pub const NATIVE_ACCENT") {
                found += 1;
                if !text.contains("theme::accent_for(") {
                    bad.push(path);
                }
            }
        }
        assert!(found >= 6, "Etch, FATHOM, Scribble, Phrase, Chisel and Vantage are on the theme; found {found}");
        assert!(bad.is_empty(), "a NATIVE_ACCENT that never reaches theme::accent_for: {bad:?}");
    }

    #[test]
    fn the_hand_painted_apps_follow_the_owners_colour_and_keep_their_own_by_default() {
        let _g = TEST_TABLE.lock().unwrap_or_else(|e| e.into_inner());
        theme::set_colours(theme::AppColours::default());
        let apps: [(&str, fn() -> u32, u32); 6] = [
            ("Etch", crate::apps::etch::model::accent, crate::apps::etch::model::NATIVE_ACCENT),
            ("Fathom", crate::apps::fathom::accent, crate::apps::fathom::NATIVE_ACCENT),
            ("Scribble", crate::apps::scribble::model::accent, crate::apps::scribble::model::NATIVE_ACCENT),
            ("Phrase", crate::apps::phrase::ui::accent, crate::apps::phrase::ui::NATIVE_ACCENT),
            ("Chisel", crate::apps::chisel::ui::accent, crate::apps::chisel::ui::NATIVE_ACCENT),
            ("Vantage", crate::apps::vantage::ui::accent, crate::apps::vantage::ui::NATIVE_ACCENT),
        ];
        for (name, accent, native) in apps {
            assert_eq!(accent(), native, "{name}: nothing chosen, nothing changes");
        }
        let blue = Hsv::new(220, 80, 100);
        for (name, accent, _) in apps {
            theme::set_app_override(name, Some(blue));
            assert_eq!(accent(), blue.rgb(), "{name} wears the colour chosen for it");
            for (other, other_accent, other_native) in apps {
                if other != name {
                    assert_eq!(other_accent(), other_native, "{other} is not touched by a colour chosen for {name}");
                }
            }
            theme::set_app_override(name, None);
        }
        theme::set_apps_follow_global(true);
        theme::publish_global(0x35E0B0);
        for (name, accent, _) in apps {
            assert_eq!(accent(), 0x35E0B0, "{name} follows the shared accent when apps are set to");
        }
        theme::set_apps_follow_global(false);
        theme::publish_global(0xFFDA8A);
        theme::set_colours(theme::AppColours::default());
    }
}
