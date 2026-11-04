//! Registry-wide audit of the full-width settings menu: every adjustable numeric row must carry a slider
//! fraction (`App::slint_row_shapes`), so the bar is never missing for a value that has a range.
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
    /// NOT on this list has such a row, and when an app on it no longer does (so the list only shrinks).
    const KNOWN_GAPS: &[(&str, &str)] = &[
        ("analog_drums", "row ranges live inside the app and are not yet wired to slint_row_shapes"),
        ("bloom", "row ranges live inside the app and are not yet wired to slint_row_shapes"),
        ("arc", "row ranges live inside the app and are not yet wired to slint_row_shapes"),
        ("atlas", "row ranges live inside the app and are not yet wired to slint_row_shapes"),
        ("beads", "row ranges live inside the app and are not yet wired to slint_row_shapes"),
        ("braids", "stepped integer control: PlayHost does not expose the item count/range (octave, polyphony, bits)"),
        ("chop", "row ranges live inside the app and are not yet wired to slint_row_shapes"),
        ("clouds", "stepped integer control: PlayHost does not expose the item count/range (octave, polyphony, bits)"),
        ("constellation", "row ranges live inside the app and are not yet wired to slint_row_shapes"),
        ("cv_out", "row ranges live inside the app and are not yet wired to slint_row_shapes"),
        ("cv_tools", "row ranges live inside the app and are not yet wired to slint_row_shapes"),
        ("dexed", "row ranges live inside the app and are not yet wired to slint_row_shapes"),
        ("dream", "row ranges live inside the app and are not yet wired to slint_row_shapes"),
        ("field", "row ranges live inside the app and are not yet wired to slint_row_shapes"),
        ("grid", "row ranges live inside the app and are not yet wired to slint_row_shapes"),
        ("june60", "stepped integer control: PlayHost does not expose the item count/range (octave, polyphony, bits)"),
        ("keyboard", "row ranges live inside the app and are not yet wired to slint_row_shapes"),
        ("ledger", "stepped integer control: PlayHost does not expose the item count/range (octave, polyphony, bits)"),
        ("loom", "row ranges live inside the app and are not yet wired to slint_row_shapes"),
        ("marbles", "stepped integer control: PlayHost does not expose the item count/range (octave, polyphony, bits)"),
        ("master", "row ranges live inside the app and are not yet wired to slint_row_shapes"),
        ("memories", "row ranges live inside the app and are not yet wired to slint_row_shapes"),
        ("mouth_drums", "row ranges live inside the app and are not yet wired to slint_row_shapes"),
        ("natural_gate", "row ranges live inside the app and are not yet wired to slint_row_shapes"),
        ("nebula", "row ranges live inside the app and are not yet wired to slint_row_shapes"),
        ("orbit", "row ranges live inside the app and are not yet wired to slint_row_shapes"),
        ("pads", "row ranges live inside the app and are not yet wired to slint_row_shapes"),
        ("pams", "row ranges live inside the app and are not yet wired to slint_row_shapes"),
        ("plaits", "stepped integer control: PlayHost does not expose the item count/range (octave, polyphony, bits)"),
        ("radio", "row ranges live inside the app and are not yet wired to slint_row_shapes"),
        ("prophet", "row ranges live inside the app and are not yet wired to slint_row_shapes"),
        ("rings", "stepped integer control: PlayHost does not expose the item count/range (octave, polyphony, bits)"),
        ("sample_hunter", "row ranges live inside the app and are not yet wired to slint_row_shapes"),
        ("scope", "row ranges live inside the app and are not yet wired to slint_row_shapes"),
        ("settings", "row ranges live inside the app and are not yet wired to slint_row_shapes"),
        ("sorter", "row ranges live inside the app and are not yet wired to slint_row_shapes"),
        ("soundfont", "stepped integer control: PlayHost does not expose the item count/range (octave, polyphony, bits)"),
        ("stages", "row ranges live inside the app and are not yet wired to slint_row_shapes"),
        ("starlab", "stepped integer control: PlayHost does not expose the item count/range (octave, polyphony, bits)"),
        ("swarm", "row ranges live inside the app and are not yet wired to slint_row_shapes"),
        ("tinkertone", "row ranges live inside the app and are not yet wired to slint_row_shapes"),
        ("turing_machine", "stepped integer control: PlayHost does not expose the item count/range (octave, polyphony, bits)"),
        ("black_hole", "row ranges live inside the app and are not yet wired to slint_row_shapes"),
        ("vistas", "stepped integer control: PlayHost does not expose the item count/range (octave, polyphony, bits)"),
    ];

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
                if !group && numeric_looking(value) && shape.fraction().is_none() { missing.push(format!("{label}={value}")); }
            }
            if !missing.is_empty() { gaps.push(format!("{} [{}]: {}", m.id, missing.len(), missing.iter().take(6).cloned().collect::<Vec<_>>().join(" | "))); }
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
    fn print_gaps() {
        let (_, gaps) = audit();
        std::fs::write(concat!(env!("CARGO_MANIFEST_DIR"), "/target/gaps.txt"), gaps.join("\n")).unwrap();
    }
}
