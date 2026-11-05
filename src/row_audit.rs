//! Registry-wide audit of the full-width settings menu: every adjustable numeric row must carry a slider
//! shape (`App::slint_row_shapes`): a slider fraction, or segments for a toggle or a pick from a fixed list. A numeric
//! row drawn `Plain` (a dim track) has no range behind it.
#[cfg(test)]
mod row_shape_tests {
    use crate::app::RowShape;
    use crate::modbus::ModBus;
    use crate::registry::{manifest_contract_tests::test_context, Registry};
    use std::sync::Arc;

    /// A value that is a plain number with an optional unit ("12 ms", "+3 st", "x1.00", "120 BPM", "1.00x"),
    /// not a name, a fraction ("1 of 4"), a note or a path.
    pub(super) fn numeric_looking(v: &str) -> bool {
        let t = v.trim().trim_start_matches(['+', '-', 'x', '\u{d7}']);
        let digits: usize = t.chars().take_while(|c| c.is_ascii_digit() || *c == '.').count();
        if digits == 0 { return false; }
        let rest = t[digits..].trim();
        rest.chars().count() <= 6 && !rest.chars().any(|c| c.is_ascii_digit()) && !rest.contains('/') && !rest.contains(' ')
    }

    /// Apps whose numeric rows still have no range to draw, with the reason. The test fails when an app
    /// NOT on this list has such a row, and when an app on it no longer does (so the list can only shrink).
    /// Empty: every adjustable numeric row of every app has a slider fraction or segments, and a number that
    /// is only shown (a count) is `RowShape::Readout`. A new entry needs a one-line reason why the row is text.
    const KNOWN_GAPS: &[(&str, &str)] = &[];

    pub(super) fn audit() -> (Vec<String>, Vec<String>) {
        let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/apps"));
        let manifests = crate::manifest::discover(dir);
        let registry = Registry::new(test_context(Arc::new(ModBus::new())));
        let mut apps = registry.build(&manifests);
        let (mut bad, mut gaps) = (Vec::new(), Vec::new());
        for (m, (_, app)) in manifests.iter().zip(apps.iter_mut()) {
            if m.id.starts_with("oc") { continue; }
            app.on_enter();
            for _ in 0..3 { app.tick(&crate::app::Input::default()); }
            let rows = app.slint_rows();
            let shapes = app.slint_row_shapes();
            if shapes.len() != rows.len() { bad.push(format!("{}: {} rows but {} shapes", m.id, rows.len(), shapes.len())); app.on_exit(); continue; }
            let mut missing = Vec::new();
            for ((label, value, group), shape) in rows.iter().zip(&shapes) {
                match shape {
                    RowShape::Group if !group => bad.push(format!("{}: {label} drawn as a group header", m.id)),
                    RowShape::Slider(f) if !f.is_finite() || !(0.0..=1.0).contains(f) => bad.push(format!("{}: {label} fill {f} is off the bar", m.id)),
                    RowShape::Choice(i, n) if i >= n => bad.push(format!("{}: {label} choice {i} of {n}", m.id)),
                    _ => {}
                }
                if !group && numeric_looking(value) && matches!(shape, RowShape::Plain) { missing.push(format!("{label}={value}")); }
            }
            if !missing.is_empty() { gaps.push(format!("{} [{}]: {}", m.id, missing.len(), missing.iter().take(80).cloned().collect::<Vec<_>>().join(" | "))); }
            app.on_exit();
        }
        (bad, gaps)
    }

    #[test]
    fn every_adjustable_numeric_row_has_a_slider_fraction() {
        let (bad, gaps) = audit();
        assert!(bad.is_empty(), "rows drawn wrongly:\n{}", bad.join("\n"));
        let lacking: Vec<&str> = gaps.iter().map(|g| g.split(' ').next().unwrap()).collect();
        let unlisted: Vec<_> = gaps.iter().filter(|g| !KNOWN_GAPS.iter().any(|(id, _)| g.starts_with(&format!("{id} ")))).collect();
        assert!(unlisted.is_empty(), "numeric rows without a slider fraction (give the app `slint_row_shapes`):\n{}", unlisted.iter().map(|s| s.as_str()).collect::<Vec<_>>().join("\n"));
        let healed: Vec<_> = KNOWN_GAPS.iter().filter(|(id, _)| !lacking.contains(id)).map(|(id, _)| *id).collect();
        assert!(healed.is_empty(), "these apps are fixed now, take them off KNOWN_GAPS: {healed:?}");
    }

    #[test]
    fn the_audit_catches_a_numeric_row_without_a_fraction() {
        assert!(numeric_looking("12 ms") && numeric_looking("+0 st") && numeric_looking("x1.00") && numeric_looking("120 BPM"));
        assert!(!numeric_looking("Csaw") && !numeric_looking("1 of 4") && !numeric_looking("C4") && !numeric_looking("--"));
        // a text-only row of the old kind is exactly what the default cannot place on a range:
        assert_eq!(RowShape::from_text("12 ms", false).fraction(), None);
        assert!(RowShape::from_text("50%", false).fraction().is_some());
    }

    #[test]
    fn declared_ranges_place_a_value_on_its_bar() {
        use crate::app::{leading_number, Range};
        assert_eq!(leading_number("+3 st"), Some(3.0));
        assert_eq!(leading_number("-3.0 dB"), Some(-3.0));
        assert_eq!(leading_number("x1.00"), Some(1.0));
        assert_eq!(leading_number("1.00\u{d7}"), Some(1.0));
        assert_eq!(leading_number("C4"), None);
        // a continuous range is a slider at the true place
        assert_eq!(RowShape::in_range("150 ms", &Range::new("t", 100.0, 200.0, 0.0)), RowShape::Slider(0.5));
        // a short stepped range is a pick of its items (octave -2..2 is five items, 0 is the middle one)
        assert_eq!(RowShape::in_range("+0", &Range::new("o", -2.0, 2.0, 1.0)), RowShape::Choice(2, 5));
        // a long stepped range is still a slider
        assert!(matches!(RowShape::in_range("20", &Range::new("n", 1.0, 64.0, 1.0)), RowShape::Slider(_)));
        // a named pick finds its item by the shown name; an unknown name is plain
        let names = Range::pick("c", &["/2", "x1", "x2"]);
        assert_eq!(RowShape::in_range("x1", &names), RowShape::Choice(1, 3));
        assert_eq!(RowShape::in_range("??", &names), RowShape::Plain);
        // a value outside the declared range stays on the bar
        assert_eq!(RowShape::in_range("500", &Range::new("x", 0.0, 100.0, 0.0)), RowShape::Slider(1.0));
    }

    /// The instrument settings a sequencer lists under "Plays" travel with their ranges: one shape per setting.
    #[test]
    fn every_app_gives_one_shape_per_instrument_setting() {
        let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/apps"));
        let manifests = crate::manifest::discover(dir);
        let registry = Registry::new(test_context(Arc::new(ModBus::new())));
        let mut apps = registry.build(&manifests);
        let mut bad = Vec::new();
        for (m, (_, app)) in manifests.iter().zip(apps.iter_mut()) {
            if m.id.starts_with("oc") { continue; }
            app.on_enter();
            for _ in 0..3 { app.tick(&crate::app::Input::default()); }
            let (n, shapes) = (app.instrument_settings().len(), app.setting_shapes());
            if n != shapes.len() { bad.push(format!("{}: {n} settings but {} shapes", m.id, shapes.len())); }
            if shapes.iter().any(|s| matches!(s, RowShape::Group)) { bad.push(format!("{}: a setting drawn as a group", m.id)); }
            app.on_exit();
        }
        assert!(bad.is_empty(), "settings and their shapes disagree:\n{}", bad.join("\n"));
    }

    #[test]
    fn the_note_bus_carries_the_ranges_of_an_instruments_settings() {
        use crate::note_bus::NoteBus;
        let bus = NoteBus::new();
        assert!(bus.instrument_shapes(0).is_empty());
        bus.publish_setting_shapes(0, vec![RowShape::Slider(0.25), RowShape::Choice(1, 4)]);
        assert_eq!(bus.instrument_shapes(0), vec![RowShape::Slider(0.25), RowShape::Choice(1, 4)]);
        // the rows listed under Plays pick them up by their (indented) label, and an on/off stays a toggle
        let rows = vec![("Plays".to_string(), "Own".to_string(), false), ("  Cutoff".to_string(), "8 kHz".to_string(), false), ("  Mode".to_string(), "on".to_string(), false)];
        let mut shapes = crate::app::shapes_from_text(&rows);
        crate::app::place_route_shapes(&mut shapes, &rows, &[("  Cutoff".to_string(), RowShape::Slider(0.25)), ("  Mode".to_string(), RowShape::Choice(1, 4))]);
        assert_eq!(shapes, vec![RowShape::Plain, RowShape::Slider(0.25), RowShape::Toggle(true)]);
    }

    /// A survey for declaring named picks: rows drawn `Plain` whose value is a short name, per app, written to
    /// target/picks.txt. Read by a person (a file name or an action is not a pick); never probes an app.
    #[test]
    fn print_plain_named_rows() {
        let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/apps"));
        let manifests = crate::manifest::discover(dir);
        let registry = Registry::new(test_context(Arc::new(ModBus::new())));
        let mut apps = registry.build(&manifests);
        let mut out = Vec::new();
        for (m, (_, app)) in manifests.iter().zip(apps.iter_mut()) {
            if m.id.starts_with("oc") { continue; }
            app.on_enter();
            for _ in 0..3 { app.tick(&crate::app::Input::default()); }
            let (rows, shapes) = (app.slint_rows(), app.slint_row_shapes());
            let named: Vec<String> = rows.iter().zip(&shapes).filter(|((_, v, g), s)| !g && matches!(s, RowShape::Plain) && !v.trim().is_empty() && v.chars().count() <= 14 && v.chars().next().is_some_and(|c| c.is_alphabetic())).map(|((l, v, _), _)| format!("{}={}", l.trim(), v)).collect();
            if !named.is_empty() { out.push(format!("{} [{}]: {}", m.id, named.len(), named.join(" | "))); }
            app.on_exit();
        }
        std::fs::write(concat!(env!("CARGO_MANIFEST_DIR"), "/target/picks.txt"), out.join("\n")).unwrap();
    }

    #[test]
    fn print_gaps() {
        let (_, gaps) = audit();
        std::fs::write(concat!(env!("CARGO_MANIFEST_DIR"), "/target/gaps.txt"), gaps.join("\n")).unwrap();
    }
}

#[cfg(test)]
mod named_pick_tests {
    use crate::app::RowShape;
    use crate::modbus::ModBus;
    use crate::registry::{manifest_contract_tests::test_context, Registry};
    use std::sync::Arc;

    /// A stepped choice with a name ("Poly", "Triangle") draws as segments because its app DECLARED the items
    /// (`Range::pick`); nothing is probed.
    #[test]
    fn named_picks_the_apps_declare_are_segments() {
        let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/apps"));
        let manifests = crate::manifest::discover(dir);
        let registry = Registry::new(test_context(Arc::new(ModBus::new())));
        let mut apps = registry.build(&manifests);
        let want: &[(&str, &[(&str, usize)])] = &[
            ("plaits", &[("Voice Mode", 2), ("Envelope", 2), ("Chord Type", 7), ("Root note", 12), ("Type", 4), ("Pattern", 4)]),
            ("starlab", &[("LFO Target", 3), ("LFO Shape", 6), ("Glimmer Band", 2)]),
            ("warps", &[("Osc Waveform", 3)]),
            ("natural_gate", &[("Material", 3)]),
        ];
        for (id, rows_wanted) in want {
            let i = manifests.iter().position(|m| m.id == *id).unwrap();
            let app = &mut apps[i].1;
            app.on_enter();
            for _ in 0..3 { app.tick(&crate::app::Input::default()); }
            let (rows, shapes) = (app.slint_rows(), app.slint_row_shapes());
            for (label, n) in *rows_wanted {
                let found: Vec<&RowShape> = rows.iter().zip(&shapes).filter(|((l, _, _), _)| l.trim() == *label).map(|(_, s)| s).collect();
                assert!(!found.is_empty(), "{id}: no row {label}");
                for s in found { assert!(matches!(s, RowShape::Choice(i, c) if c == n && i < c), "{id}: {label} is {s:?}, wanted {n} segments"); }
            }
            app.on_exit();
        }
    }
}

#[cfg(test)]
mod transport_row_tests {
    use crate::app::RowShape;
    use crate::modbus::ModBus;
    use crate::registry::{manifest_contract_tests::test_context, Registry};
    use std::sync::Arc;

    /// Every app that lists a Transport row (Own / Follow) draws it as a pick of segments, defaults to Own, and the
    /// apps that make sound from a pattern all have one. The row is also in the settings the patch page zooms into.
    #[test]
    fn every_transport_row_is_a_segment_pick_that_starts_on_own() {
        let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/apps"));
        let manifests = crate::manifest::discover(dir);
        let registry = Registry::new(test_context(Arc::new(ModBus::new())));
        let mut apps = registry.build(&manifests);
        let mut with_row = Vec::new();
        for (m, (_, app)) in manifests.iter().zip(apps.iter_mut()) {
            if m.id.starts_with("oc") { continue; }
            app.on_enter();
            for _ in 0..3 { app.tick(&crate::app::Input::default()); }
            let mut seen = false;
            // the full-width menu, and the zoomed settings
            let rows = app.slint_rows();
            let shapes = app.slint_row_shapes();
            for ((label, value, group), shape) in rows.iter().zip(&shapes) {
                if !group && label.trim() == crate::clock::TRANSPORT_LABEL {
                    seen = true;
                    assert!(matches!(shape, RowShape::Choice(_, n) if *n >= 2), "{}: Transport={value} is drawn {shape:?}", m.id);
                    assert_eq!(value, "Own", "{}: a new app starts on Own", m.id);
                }
            }
            let settings = app.instrument_settings();
            let setting_shapes = app.setting_shapes();
            if settings.len() == setting_shapes.len() {
                for (s, shape) in settings.iter().zip(&setting_shapes) {
                    if s.label.trim() == crate::clock::TRANSPORT_LABEL {
                        seen = true;
                        assert!(matches!(shape, RowShape::Choice(_, n) if *n >= 2), "{}: setting Transport={} is drawn {shape:?}", m.id, s.value);
                        assert_eq!(s.value, "Own", "{}", m.id);
                    }
                }
            }
            if seen { with_row.push(m.id.clone()); }
            app.on_exit();
        }
        // (Kria and Skins are not registered apps; Rev2 lists it on its Performance page: their own tests cover them)
        for id in ["ledger", "orca", "analog_drums"] {
            assert!(with_row.iter().any(|w| w.contains(id)), "{id} has no Transport row (apps with one: {with_row:?})");
        }
    }
}
