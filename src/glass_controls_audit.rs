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
pub(crate) fn names_a_knob(text: &str) -> bool {
    text.to_lowercase().split(|c: char| !c.is_alphanumeric() && c != '_').any(|w| w == "knob" || w == "knobs")
}

#[cfg(test)]
mod tests {
    use super::names_a_knob;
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

    const IDS: [&str; 19] = [
        "bent", "biome", "compare", "conductor", "contour", "duet", "flock", "gearbox", "gesture", "graft", "kepler", "membrane", "monsoon", "murmur", "plate",
        "strange", "tank", "terrain", "throat",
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
                if names_a_knob(line) {
                    bad.push(format!("{f}:{}: {}", n + 1, line.trim()));
                }
            }
        }
        // The shared kit's own text (its tests are not shown to a player but say the same words).
        let kit = root("src/apps/szyk_kit.rs");
        for (n, line) in kit.lines().enumerate() {
            if names_a_knob(line) {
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
                        if (0..n).any(|o| o != r && after[o] != before[o]) {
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
}
