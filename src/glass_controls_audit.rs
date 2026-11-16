//! The glass-panel apps (the ones built on `szyk_kit`: Membrane, Murmur, Bent, Graft, Plate, Throat, Flock, Kepler,
//! Strange, Monsoon, Biome, Tank, Gearbox, Terrain, Conductor, Duet, Gesture, Contour, Compare) and the controls the
//! Rove really has. The device has no knobs: a player has pads, a D-pad with SELECT in the middle, a stick, L1 / R1,
//! F1-F4, two hand sensors and a touch screen. Two checks, both over every such app with no per-app code:
//!
//! * nothing the player can read (a card, a hint, a menu row, the app's source text, the panel files, the manual's
//!   passages) names a physical knob;
//! * the D-pad alone reaches and changes every setting of every one of them, and SELECT puts it back.
/// True when `text` names a physical knob: the word "knob" or "knobs" (any case) on its own, so `knob1_press`
/// (an `Input` field the shell fills from SELECT) and "Knob Sensitivity" for MIDI hardware are not it.
/// Whole source lines (code included) can only be held to the bare word: `input.knob2` is a field name there.
pub(crate) fn names_a_knob_word(text: &str) -> bool {
    text.to_lowercase().split(|c: char| !c.is_alphanumeric() && c != '_').any(|w| w == "knob" || w == "knobs")
}

/// Text a player reads (strings, hints, panels, manual) is held to more: "KNOB1" and "knob2" name a knob too.
pub(crate) fn names_a_knob(text: &str) -> bool {
    text.to_lowercase().split(|c: char| !c.is_alphanumeric() && c != '_').any(|w| w == "knob" || w == "knobs" || w == "knob1" || w == "knob2")
}

#[cfg(test)]
mod tests {
    use super::{names_a_knob, names_a_knob_word};
    use crate::app::{App, Input, SlintExtra};
    use crate::modbus::ModBus;
    use crate::registry::{manifest_contract_tests::test_context, Registry};
    use std::sync::Arc;

    fn root(rel: &str) -> String {
        std::fs::read_to_string(format!("{}/{rel}", env!("CARGO_MANIFEST_DIR"))).unwrap_or_else(|e| panic!("{rel}: {e}"))
    }

    /// Every glass-panel app, built the way the shell builds it: (id, app).
    fn glass_apps() -> Vec<(String, Box<dyn App>)> {
        let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/apps"));
        let manifests: Vec<_> = crate::manifest::discover(dir).into_iter().filter(|m| !m.id.starts_with("oc")).collect();
        let registry = Registry::new(test_context(Arc::new(ModBus::new())));
        let built = registry.build(&manifests);
        let mut out = Vec::new();
        for (m, (_, mut app)) in manifests.iter().zip(built) {
            app.on_enter();
            for _ in 0..3 {
                app.tick(&Input::default());
            }
            if matches!(app.slint_extra(), SlintExtra::Szyk(_)) {
                out.push((m.id.clone(), app));
            }
        }
        out
    }

    const IDS: [&str; 23] = [
        "bent", "biome", "compare", "conductor", "contour", "duet", "flock", "gearbox", "gesture", "graft", "kepler", "membrane", "monsoon", "murmur", "plate",
        "strange", "tank", "terrain", "throat", "patina", "sweep", "skyveil", "constellation",
    ];

    #[test]
    fn the_glass_panel_family_is_all_there() {
        let _t = crate::instances::tests::TURN.lock().unwrap_or_else(|e| e.into_inner());
        let found: Vec<String> = glass_apps().into_iter().map(|(id, _)| id).collect();
        for id in IDS {
            assert!(found.iter().any(|f| f == id), "{id} is not a glass-panel app any more (found {found:?}); add its replacement to IDS");
        }
        let extra: Vec<_> = found.iter().filter(|f| !IDS.contains(&f.as_str())).collect();
        assert!(extra.is_empty(), "new glass-panel apps {extra:?}: add them to IDS so they are checked by name too");
    }

    #[test]
    fn the_knob_detector_knows_a_knob_when_it_sees_one() {
        assert!(names_a_knob("KNOB 1"));
        assert!(names_a_knob("Root C3 (knob 1)"));
        assert!(names_a_knob("press knob 2 to reset"));
        assert!(names_a_knob("the knobs turn the lit pair"));
        assert!(names_a_knob("KNOB1 -/+"));
        assert!(!names_a_knob("input.knob1_press"));
        assert!(!names_a_knob("SELECT resets it"));
        assert!(!names_a_knob("a drawn dial"));
    }

    #[test]
    fn no_text_a_glass_panel_shows_names_a_knob() {
        let _t = crate::instances::tests::TURN.lock().unwrap_or_else(|e| e.into_inner());
        let mut bad = Vec::new();
        for (id, mut app) in glass_apps() {
            for menu in [false, true] {
                if menu {
                    app.tick(&Input { shoulder_press: [false, true], ..Default::default() });
                }
                let mut seen: Vec<String> = vec![app.hint()];
                if let SlintExtra::Szyk(x) = app.slint_extra() {
                    seen.extend([x.title, x.kicker, x.status, x.hint, x.level_text]);
                    seen.extend(x.labels);
                    for d in x.dials {
                        seen.extend([d.label, d.setting, d.value, d.unit]);
                    }
                }
                for (label, value, _) in app.slint_rows() {
                    seen.extend([label, value]);
                }
                seen.extend(app.instrument_settings().into_iter().map(|s| s.label));
                for t in seen {
                    if names_a_knob(&t) {
                        bad.push(format!("{id} ({}): {t:?}", if menu { "menu" } else { "play screen" }));
                    }
                }
            }
        }
        assert!(bad.is_empty(), "glass-panel text names a physical knob the device does not have:\n{}", bad.join("\n"));
    }

    #[test]
    fn no_source_file_panel_or_manual_passage_of_a_glass_app_names_a_knob() {
        let mut files: Vec<String> = IDS.iter().map(|id| format!("src/apps/{id}.rs")).collect();
        files.extend(
            ["examples/slint_common/flavour_glass_szyk.slint", "examples/slint_common/flavour_glass_scene.slint"].map(String::from),
        );
        for panel in ["membrane", "murmur", "bent", "graft"] {
            files.push(format!("examples/slint_common/flavour_glass_{panel}.slint"));
        }
        let mut bad = Vec::new();
        for f in &files {
            for (n, line) in root(f).lines().enumerate() {
                if names_a_knob_word(line) {
                    bad.push(format!("{f}:{}: {}", n + 1, line.trim()));
                }
            }
        }
        // The shared kit's own text (its tests are not shown to a player but say the same words).
        let kit = root("src/apps/szyk_kit.rs");
        for (n, line) in kit.lines().enumerate() {
            if names_a_knob_word(line) {
                bad.push(format!("src/apps/szyk_kit.rs:{}: {}", n + 1, line.trim()));
            }
        }
        // The manual: the passages for these apps (3.16 to 3.22) and the CV tools (5.4).
        let manual = root("docs/USER_MANUAL.md");
        for (from, to) in [("### 3.16 ", "### 3.23 "), ("### 5.4 ", "## 6. ")] {
            let a = manual.find(from).unwrap_or_else(|| panic!("the manual has no {from:?}"));
            let b = manual[a..].find(to).map(|i| a + i).unwrap_or_else(|| panic!("the manual has no {to:?} after {from:?}"));
            for line in manual[a..b].lines().filter(|l| names_a_knob(l)) {
                bad.push(format!("docs/USER_MANUAL.md ({from}): {}", line.chars().take(110).collect::<String>()));
            }
        }
        assert!(bad.is_empty(), "text about the glass-panel apps names a physical knob:\n{}", bad.join("\n"));
    }

    fn values(app: &mut Box<dyn App>) -> Vec<String> {
        app.slint_rows().into_iter().map(|r| r.1).collect()
    }

    /// The D-pad as the shell sends it: up / down in `navigation_steps`, left / right in both `nav_x` and `knob2`.
    fn dpad(steps: i32, change: i32) -> Input {
        Input { navigation_steps: steps, nav_x: change, knob2: change, ..Default::default() }
    }

    #[test]
    fn the_dpad_reaches_and_changes_every_setting_of_every_glass_app_and_select_puts_it_back() {
        let _t = crate::instances::tests::TURN.lock().unwrap_or_else(|e| e.into_inner());
        let mut bad = Vec::new();
        let mut checked = 0;
        for (id, mut app) in glass_apps() {
            let n = app.slint_rows().len();
            if n < 2 {
                bad.push(format!("{id}: {n} settings"));
                continue;
            }
            let start = values(&mut app);
            let labels: Vec<String> = app.slint_rows().into_iter().map(|r| r.0).collect();
            for r in 0..n {
                // Pick row `r` with the D-pad only (the shortest way round, whichever way that is).
                let sel = app.slint_selected();
                let down = (r + n - sel) % n;
                let steps = if down <= n / 2 { down as i32 } else { down as i32 - n as i32 };
                app.tick(&dpad(steps, 0));
                if app.slint_selected() != r {
                    bad.push(format!("{id}: the D-pad could not pick {:?} (on {} after {steps})", labels[r], app.slint_selected()));
                    continue;
                }
                // The card that is lit is that setting's.
                if let SlintExtra::Szyk(x) = app.slint_extra() {
                    let lit: Vec<&str> = x.dials.iter().filter(|d| d.lit).map(|d| d.setting.as_str()).collect();
                    if lit != [labels[r].as_str()] {
                        bad.push(format!("{id}: picked {:?} but the lit card is {lit:?}", labels[r]));
                    }
                }
                // Change it: a few clicks right, or left if it is at the top of its range.
                let before = values(&mut app);
                let mut changed = false;
                for clicks in [3, -3, 12, -12] {
                    app.tick(&dpad(0, clicks));
                    let after = values(&mut app);
                    if after[r] != before[r] {
                        changed = true;
                        // A PRESET row (Skyveil) loads a whole sound: every other row moves with it, by design.
                        if labels[r] != "Preset" && (0..n).any(|o| o != r && after[o] != before[o]) {
                            bad.push(format!("{id}: changing {:?} also changed another setting", labels[r]));
                        }
                        break;
                    }
                }
                if !changed {
                    bad.push(format!("{id}: left / right does not change {:?} (stays {})", labels[r], before[r]));
                    continue;
                }
                // SELECT: back to where the app started, and nothing else moves.
                app.tick(&Input { knob1_press: true, ..Default::default() });
                let after = values(&mut app);
                if after[r] != start[r] {
                    bad.push(format!("{id}: SELECT left {:?} at {} (it started at {})", labels[r], after[r], start[r]));
                }
                checked += 1;
            }
            // The menu (R1) works the same way: the same pick, the same change.
            app.tick(&Input { shoulder_press: [false, true], ..Default::default() });
            app.tick(&dpad(1, 0));
            let row = app.slint_selected();
            let before = values(&mut app);
            let mut changed = false;
            for clicks in [3, -3, 12, -12] {
                app.tick(&dpad(0, clicks));
                if values(&mut app)[row] != before[row] {
                    changed = true;
                    break;
                }
            }
            if !changed {
                bad.push(format!("{id}: in the menu left / right does not change {:?}", labels[row]));
            }
        }
        assert!(bad.is_empty(), "the D-pad path is broken:\n{}", bad.join("\n"));
        assert!(checked >= 19 * 3, "only {checked} settings were walked");
    }

    #[test]
    fn a_tap_on_a_menu_row_selects_it_and_does_not_reset_it() {
        let _t = crate::instances::tests::TURN.lock().unwrap_or_else(|e| e.into_inner());
        for (id, app) in glass_apps() {
            assert!(!app.row_tap_presses_select(), "{id}: a tap on a menu row would press SELECT, which resets here");
        }
    }

    // ---------------------------------------------------------------------------------------------------------------
    // Every app, not only the glass family: no text a player can read names a physical knob.
    // ---------------------------------------------------------------------------------------------------------------

    /// Text that may name a knob because the device it talks about really has one: (file, why). A whole file is listed
    /// only when everything in it is about that hardware.
    const EXTERNAL_HARDWARE: &[(&str, &str)] = &[
        ("src/push2.rs", "Ableton Push 2 is a connected device with real encoders (its own screen text)"),
        ("src/remote.rs", "the remote-play command grammar a connected controller sends over the network; never shown to a player"),
        ("src/bin/midi_poke.rs", "a developer tool that plays MIDI at the simulator; not part of the console"),
    ];

    /// Manual lines about external hardware (a connected Push 2 or MIDI controller named as such) may name its knobs.
    const MANUAL_EXTERNAL: &[&str] = &["Push 2", "MIDI controller", "MIDI keyboard", "Arc hardware", "connected Arc"];

    /// Names that contain the word on purpose: the app called "Arc Knobs" (kept by owner choice, docs/NAMING_AND_LICENCES.md; the
    /// Arc is a connected monome device) and a saved-patch file key that cannot change without breaking saved patches.
    const NAMES: &[&str] = &["arc knobs"];
    const FILE_KEYS: &[(&str, &str)] = &[("src/apps/circuits/library.rs", "knob")];

    /// `names_a_knob`, after the allowed names are taken out.
    fn shown_knob(text: &str) -> bool {
        let mut t = text.to_lowercase();
        for n in NAMES { t = t.replace(n, ""); }
        names_a_knob(&t)
    }

    /// Test-only files (their strings are assertion messages, never shown).
    fn is_test_file(path: &str) -> bool {
        let name = path.rsplit('/').next().unwrap_or(path).trim_end_matches(".rs");
        name == "tests" || name.starts_with("tests_") || name.ends_with("_tests") || name.ends_with("_test") || name.ends_with("_audit")
            || name.ends_with("_preset_tests") || name == "catalogue_dump" || name.starts_with("finish_tests") || path.contains("/tests/")
    }

    /// The string literals of a Rust source that are not in a `#[cfg(test)]` / `#[test]` item and not in a comment:
    /// (line, text). A small scanner (strings with escapes, raw strings, chars, line and block comments, braces).
    fn code_strings(src: &str) -> Vec<(usize, String)> {
        let b: Vec<char> = src.chars().collect();
        let (mut i, mut line, mut depth) = (0usize, 1usize, 0i32);
        let mut out = Vec::new();
        let mut test_attr = false;
        let mut skip_to: Option<i32> = None;
        while i < b.len() {
            let c = b[i];
            if c == '\n' { line += 1; i += 1; continue; }
            if c == '/' && b.get(i + 1) == Some(&'/') { while i < b.len() && b[i] != '\n' { i += 1; } continue; }
            if c == '/' && b.get(i + 1) == Some(&'*') {
                i += 2;
                while i + 1 < b.len() && !(b[i] == '*' && b[i + 1] == '/') { if b[i] == '\n' { line += 1; } i += 1; }
                i += 2;
                continue;
            }
            if c == '#' && b.get(i + 1) == Some(&'[') {
                let end = (i..b.len()).find(|&j| b[j] == ']').unwrap_or(b.len() - 1);
                let attr: String = b[i..=end].iter().collect();
                if attr.contains("cfg(test)") || attr.starts_with("#[test]") { test_attr = true; }
                i = end + 1;
                continue;
            }
            // raw string r"..." / r#"..."#
            if c == 'r' && matches!(b.get(i + 1), Some('"') | Some('#')) && (i == 0 || !(b[i - 1].is_alphanumeric() || b[i - 1] == '_')) {
                let mut j = i + 1;
                let mut hashes = 0;
                while b.get(j) == Some(&'#') { hashes += 1; j += 1; }
                if b.get(j) == Some(&'"') {
                    j += 1;
                    let start = j;
                    let closing: Vec<char> = std::iter::once('"').chain(std::iter::repeat('#').take(hashes)).collect();
                    while j < b.len() && b[j..].iter().take(closing.len()).ne(closing.iter()) { if b[j] == '\n' { line += 1; } j += 1; }
                    if skip_to.is_none() { out.push((line, b[start..j.min(b.len())].iter().collect())); }
                    i = j + closing.len();
                    continue;
                }
            }
            if c == '"' {
                let start_line = line;
                let mut j = i + 1;
                let mut s = String::new();
                while j < b.len() && b[j] != '"' {
                    if b[j] == '\\' { s.push(b[j]); j += 1; }
                    if b[j] == '\n' { line += 1; }
                    s.push(b[j]);
                    j += 1;
                }
                if skip_to.is_none() { out.push((start_line, s)); }
                i = j + 1;
                continue;
            }
            if c == '\'' {
                // a char literal ('x', '\n', '\u{..}') or a lifetime
                if b.get(i + 1) == Some(&'\\') {
                    let mut j = i + 2;
                    while j < b.len() && b[j] != '\'' { j += 1; }
                    i = j + 1;
                } else if b.get(i + 2) == Some(&'\'') {
                    i += 3;
                } else {
                    i += 1;
                }
                continue;
            }
            if c == '{' {
                depth += 1;
                if test_attr && skip_to.is_none() { skip_to = Some(depth - 1); }
                test_attr = false;
            } else if c == '}' {
                depth -= 1;
                if skip_to == Some(depth) { skip_to = None; }
            } else if c == ';' {
                test_attr = false; // `#[cfg(test)] mod x;` or a test-only `use`
            }
            i += 1;
        }
        out
    }

    fn rust_files(dir: &std::path::Path, out: &mut Vec<String>, base: &std::path::Path) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        let mut entries: Vec<_> = rd.flatten().collect();
        entries.sort_by_key(|e| e.path());
        for e in entries {
            let p = e.path();
            if p.is_dir() {
                rust_files(&p, out, base);
            } else if p.extension().is_some_and(|x| x == "rs") {
                out.push(p.strip_prefix(base).unwrap().to_string_lossy().into_owned());
            }
        }
    }

    #[test]
    fn no_string_in_any_source_file_names_a_physical_knob() {
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut files = Vec::new();
        rust_files(&base.join("src"), &mut files, base);
        let mut bad = Vec::new();
        for f in &files {
            if is_test_file(f) || EXTERNAL_HARDWARE.iter().any(|(p, _)| f == p) { continue; }
            for (n, s) in code_strings(&root(f)) {
                if FILE_KEYS.iter().any(|(p, k)| p == f && *k == s) { continue; }
                if shown_knob(&s) { bad.push(format!("{f}:{n}: {}", s.chars().take(100).collect::<String>())); }
            }
        }
        assert!(bad.is_empty(), "{} strings name a physical knob (the console has none: use SELECT, the D-pad, the stick, L1 / R1 or a \"dial\" a finger turns):\n{}", bad.len(), bad.join("\n"));
    }

    #[test]
    fn no_panel_or_text_file_of_any_app_names_a_physical_knob() {
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut bad = Vec::new();
        // The Slint panels: text in quotes only (component and property names are not shown).
        let dir = base.join("examples/slint_common");
        let mut slints: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "slint")).collect();
        slints.sort();
        for p in slints {
            let text = std::fs::read_to_string(&p).unwrap();
            for (n, line) in text.lines().enumerate() {
                let code = line.split("//").next().unwrap_or("");
                let mut parts = code.split('"');
                parts.next();
                for (k, lit) in parts.enumerate() {
                    if k % 2 == 0 && shown_knob(lit) { bad.push(format!("{}:{}: {}", p.file_name().unwrap().to_string_lossy(), n + 1, lit)); }
                }
            }
        }
        // The manifests' descriptions (shown on the launcher card).
        for e in std::fs::read_dir(base.join("apps")).unwrap().flatten() {
            let m = e.path().join("manifest.toml");
            if let Ok(t) = std::fs::read_to_string(&m) {
                for (n, line) in t.lines().enumerate() {
                    if (line.starts_with("description") || line.starts_with("name")) && shown_knob(line) {
                        bad.push(format!("apps/{}/manifest.toml:{}: {}", e.file_name().to_string_lossy(), n + 1, line.chars().take(100).collect::<String>()));
                    }
                }
            }
        }
        // The manual: every line, except lines about a connected Push 2 / MIDI controller named as such.
        for (n, line) in root("docs/USER_MANUAL.md").lines().enumerate() {
            if shown_knob(line) && !MANUAL_EXTERNAL.iter().any(|k| line.contains(k)) {
                bad.push(format!("docs/USER_MANUAL.md:{}: {}", n + 1, line.chars().take(110).collect::<String>()));
            }
        }
        assert!(bad.is_empty(), "{} panel / manual lines name a physical knob:\n{}", bad.len(), bad.join("\n"));
    }

    #[test]
    fn the_scanner_reads_code_strings_and_skips_tests_and_comments() {
        let src = "fn a() { let _ = \"KNOB 1 MENU\"; } // \"knob in a comment\"\n#[cfg(test)]\nmod t { fn b() { assert!(true, \"knob 2 in a test\"); } }\nfn c() { let _ = r#\"the knobs\"#; let _ = 'k'; let _ = \"dial\"; }\n";
        let got: Vec<String> = code_strings(src).into_iter().map(|(_, s)| s).collect();
        assert_eq!(got, vec!["KNOB 1 MENU", "the knobs", "dial"]);
        assert!(is_test_file("src/apps/circuits/finish_tests.rs") && is_test_file("src/apps/pedalboard/tests.rs") && !is_test_file("src/apps/retro.rs"));
    }

    /// Everything an app puts on screen at run time (hint, rows, play dials), in the play view and in the menu.
    #[test]
    fn no_app_shows_a_physical_knob_at_run_time() {
        let _t = crate::instances::tests::TURN.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/apps"));
        let manifests: Vec<_> = crate::manifest::discover(dir).into_iter().filter(|m| !m.id.starts_with("oc")).collect();
        let registry = Registry::new(test_context(Arc::new(ModBus::new())));
        let built = registry.build(&manifests);
        let mut bad = Vec::new();
        for (m, (_, mut app)) in manifests.iter().zip(built) {
            app.on_enter();
            for _ in 0..3 { app.tick(&Input::default()); }
            for menu in [false, true] {
                if menu { app.tick(&Input { shoulder_press: [false, true], ..Default::default() }); app.tick(&Input::default()); }
                let mut seen: Vec<String> = vec![app.hint()];
                match app.slint_extra() {
                    SlintExtra::Szyk(x) => {
                        seen.extend([x.title, x.kicker, x.status, x.hint, x.level_text]);
                        seen.extend(x.labels);
                        for d in x.dials { seen.extend([d.label, d.setting, d.value, d.unit]); }
                    }
                    SlintExtra::Rove(x) => {
                        seen.extend([x.kicker, x.title, x.layer, x.tag_left, x.tag_right, x.footer, x.level_text]);
                        for d in x.dials { seen.extend([d.label, d.value]); }
                    }
                    _ => {}
                }
                for (label, value, _) in app.slint_rows() { seen.extend([label, value]); }
                seen.extend(app.instrument_settings().into_iter().map(|s| s.label));
                if let Some(c) = app.play_column() { seen.push(c.layer); for d in c.dials { seen.extend([d.label, d.value]); } }
                for t in seen {
                    if shown_knob(&t) { bad.push(format!("{} ({}): {t:?}", m.id, if menu { "menu" } else { "play screen" })); }
                }
            }
            app.on_exit();
        }
        assert!(bad.is_empty(), "apps show a physical knob:\n{}", bad.join("\n"));
    }

    /// The console has no knobs, so the second dial an app reads (`knob1`) is reachable from the real controls: L1 held
    /// and the D-pad's left / right. (A MIDI controller's first encoder still gives it too.)
    #[test]
    fn l1_and_the_dpad_are_the_consoles_second_dial() {
        let plain = Input { knob2: 1, ..Default::default() };
        assert_eq!((plain.dial1(), plain.dial2()), (0, 1), "D-pad right alone is the first dial");
        let shifted = Input { knob2: -1, shoulders: [true, false], ..Default::default() };
        assert_eq!((shifted.dial1(), shifted.dial2()), (-1, 0), "L1 + D-pad left is the second dial, and not the first as well");
        let encoder = Input { knob1: 2, ..Default::default() };
        assert_eq!(encoder.dial1(), 2, "a connected MIDI controller's first encoder");
    }
}
