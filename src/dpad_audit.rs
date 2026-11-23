//! Registry-wide audit of the D-pad's vertical direction. The shell sends `Input::navigation_steps` as +1 for Down and
//! -1 for Up (`navigation-pressed` in `device_frame.slint`, the stick's push, the wheel, `ParamList::navigate_steps`),
//! and every menu that is a list of rows draws row 0 at the top. So Down must move a selection to a larger row index
//! and Up to a smaller one, in every app. Apps that keep their own focus outside the shared menu (the sheets of the
//! play-surface apps) have the same check in their own test files (`down_moves_*` in `apps/*/tests.rs`).
#[cfg(test)]
mod tests {
    use crate::app::{App, Input};
    use crate::modbus::ModBus;
    use crate::registry::{manifest_contract_tests::test_context, Registry};
    use std::sync::Arc;

    /// One D-pad press (+1 Down, -1 Up) and a quiet frame after it.
    fn press(app: &mut dyn App, steps: i32) {
        let mut i = Input::default();
        i.navigation_steps = steps;
        app.tick(&i);
        app.tick(&Input::default());
    }

    /// Every installed app whose menu is a list of rows: press Down twice and Up once, and say which way the selection
    /// went. Returns (apps checked, apps skipped because the D-pad does not move a menu there, wrong-way reports).
    fn audit() -> (usize, Vec<String>, Vec<String>) {
        let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/apps"));
        let manifests = crate::manifest::discover(dir);
        let registry = Registry::new(test_context(Arc::new(ModBus::new())));
        let mut apps = registry.build(&manifests);
        let (mut checked, mut skipped, mut wrong) = (0, Vec::new(), Vec::new());
        for (m, (_, app)) in manifests.iter().zip(apps.iter_mut()) {
            if m.id.starts_with("oc") { continue; }
            app.on_enter();
            for _ in 0..3 { app.tick(&Input::default()); }
            let rows = app.slint_rows().len();
            if rows < 5 { skipped.push(format!("{} (no menu rows: {rows})", m.id)); app.on_exit(); continue; }
            let s0 = app.slint_selected();
            press(app.as_mut(), 1);
            press(app.as_mut(), 1);
            let s2 = app.slint_selected();
            // the list moved at all, and not by wrapping round the end (start rows are 0 or the first leaf)
            if s2 == s0 || s0 + 3 >= rows { skipped.push(format!("{} (rows {rows}, selection {s0} then {s2})", m.id)); app.on_exit(); continue; }
            checked += 1;
            if s2 < s0 { wrong.push(format!("{}: Down moved the selection from row {s0} to row {s2}", m.id)); }
            press(app.as_mut(), -1);
            let s3 = app.slint_selected();
            if s3 >= s2 { wrong.push(format!("{}: Up moved the selection from row {s2} to row {s3}", m.id)); }
            app.on_exit();
        }
        (checked, skipped, wrong)
    }

    #[test]
    fn down_moves_every_menu_down_and_up_moves_it_up() {
        let (checked, skipped, wrong) = audit();
        eprintln!("D-pad audit: {checked} menus checked, {} skipped: {}", skipped.len(), skipped.join(", "));
        assert!(wrong.is_empty(), "the D-pad is inverted in:\n{}", wrong.join("\n"));
        assert!(checked >= 25, "only {checked} menus were checked ({} skipped): the audit is not reaching the apps", skipped.len());
    }

    /// Value edits where Up deliberately RAISES the value (the D-pad counts down the screen, so a raise is `-steps`): the only
    /// places a step count may be subtracted. A focus, row, mode or list index must add it, so Down goes down.
    const VALUE_EDITS: &[(&str, &str)] = &[
        ("play_kit.rs", "kit_edit("),
        ("cairn/mod.rs", "let d = -input.navigation_steps"),
        ("sorter/mod.rs", "self.walk(0.0, -input.navigation_steps"), // the map's y points up
        ("chisel/mod.rs", "self.adjust("),
        ("vantage/mod.rs", "self.adjust("),
        ("chipset/mod.rs", "self.adjust("),
        ("kria.rs", "let up = -input.navigation_steps"),
        ("arc_knobs.rs", "input.navigation_steps * -16"),
        ("norns/mod.rs", "let e2 = input.knob1 - input.navigation_steps"), // E2 on a norns: up turns it clockwise
    ];

    fn rust_files(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() { rust_files(&p, out); } else if p.extension().is_some_and(|x| x == "rs") { out.push(p); }
        }
    }

    #[test]
    fn no_app_subtracts_the_steps_to_move_a_focus_row_or_mode() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = Vec::new();
        rust_files(&root, &mut files);
        let mut bad = Vec::new();
        let mut allowed_hit = vec![false; VALUE_EDITS.len()];
        for f in files {
            let name = f.to_string_lossy().replace('\\', "/");
            let rel = name.rsplit("/src/").next().unwrap().to_string();
            if rel.ends_with("dpad_audit.rs") || rel.contains("test") { continue; }
            let text = std::fs::read_to_string(&f).unwrap();
            for (n, line) in text.lines().enumerate() {
                let code = line.split("//").next().unwrap_or("");
                let mut from = 0;
                while let Some(at) = code[from..].find("navigation_steps") {
                    let at = from + at;
                    from = at + "navigation_steps".len();
                    // the token before `input.` / `i.` / `self.input.`: walk back over the path to the operator
                    let before = code[..at].trim_end_matches(|c: char| c.is_alphanumeric() || c == '_' || c == '.').trim_end();
                    let negated_after = code[from..].trim_start().starts_with("* -");
                    let minus = before.ends_with('-') && !before.ends_with("->") || before.ends_with("* -") || negated_after;
                    // `x -= input.navigation_steps` and `.. = -1` assign, they do not subtract the steps from an index
                    let assign = before.ends_with("-=");
                    if !minus || assign { continue; }
                    match VALUE_EDITS.iter().position(|(file, frag)| name.ends_with(file) && code.contains(frag)) {
                        Some(i) => allowed_hit[i] = true,
                        None => bad.push(format!("{rel}:{}: {}", n + 1, line.trim())),
                    }
                }
            }
        }
        assert!(bad.is_empty(), "these subtract Input::navigation_steps (Down is +1, so Down would move UP); add it, or list a value edit in VALUE_EDITS with its reason:\n{}", bad.join("\n"));
        let stale: Vec<_> = VALUE_EDITS.iter().zip(&allowed_hit).filter(|(_, h)| !**h).map(|(v, _)| v.0).collect();
        assert!(stale.is_empty(), "VALUE_EDITS entries that match nothing any more: {stale:?}");
    }
}
