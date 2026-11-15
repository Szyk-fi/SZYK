//! Registry-wide pad order audit (docs/USER_MANUAL.md, "Pad order"): in every app whose play column names its pads
//! with notes, the bottom-left pad is the lowest and the top-right the highest, and each row rises left to right.
//! The labels are what the app itself shows on the pads (`PlayColumn::pad_labels`, physical order, row 0 on top),
//! so an app that plays one order and labels another still fails somewhere else (the per-app tests).

use crate::app::{App, Input};
use crate::instances::tests::TURN;
use crate::modbus::ModBus;
use crate::registry::manifest_contract_tests::test_context;
use crate::registry::Registry;
use std::sync::Arc;

/// "C3", "A#2", "F#-1" as a MIDI note, or None for any other label.
fn midi_of(label: &str) -> Option<i32> {
    let b = label.trim().as_bytes();
    let pc = match *b.first()? {
        b'C' => 0, b'D' => 2, b'E' => 4, b'F' => 5, b'G' => 7, b'A' => 9, b'B' => 11,
        _ => return None,
    };
    let (sharp, rest) = if b.get(1) == Some(&b'#') { (1, &label.trim()[2..]) } else { (0, &label.trim()[1..]) };
    let octave: i32 = rest.parse().ok()?;
    Some((octave + 1) * 12 + pc + sharp)
}

/// The note on each pad (physical order) when every label is a note name.
fn notes(labels: &[String]) -> Option<Vec<i32>> {
    if labels.len() != 16 { return None; }
    labels.iter().map(|l| midi_of(l)).collect()
}

/// Why the notes on the pads are not in pad order, if they are not.
fn order_problem(n: &[i32]) -> Option<String> {
    let (bl, tr) = (n[crate::pad_order::pad_of(0)], n[crate::pad_order::pad_of(15)]);
    if n.iter().any(|v| *v < bl) { return Some(format!("bottom left ({bl}) is not the lowest: {n:?}")); }
    if n.iter().any(|v| *v > tr) { return Some(format!("top right ({tr}) is not the highest: {n:?}")); }
    for row in 0..4 {
        let r = &n[row * 4..row * 4 + 4];
        if r.windows(2).any(|w| w[0] > w[1]) { return Some(format!("row {row} does not rise left to right: {n:?}")); }
    }
    if (0..3).any(|row| n[row * 4] < n[(row + 1) * 4]) { return Some(format!("a row is lower than the row below it: {n:?}")); }
    None
}

#[test]
fn the_pad_order_check_knows_a_wrong_order_from_a_right_one() {
    let right: Vec<i32> = (0..16).map(|p| 48 + crate::pad_order::rank(p) as i32).collect();
    assert!(order_problem(&right).is_none());
    let top_down: Vec<i32> = (0..16).map(|p| 48 + p as i32).collect();
    assert!(order_problem(&top_down).is_some(), "top-left lowest is the old, wrong order");
    assert_eq!(midi_of("C3"), Some(48));
    assert_eq!(midi_of("A#2"), Some(46));
    assert_eq!(midi_of("Kick"), None);
    assert_eq!(midi_of("+3"), None);
}

#[test]
fn every_app_that_labels_its_pads_with_notes_puts_the_lowest_bottom_left_and_the_highest_top_right() {
    let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/apps"));
    let manifests: Vec<_> = crate::manifest::discover(dir).into_iter().filter(|m| m.id != "oc").collect();
    let registry = Registry::new(test_context(Arc::new(ModBus::new())));
    let mut apps = registry.build(&manifests);
    let (mut bad, mut checked) = (Vec::new(), Vec::new());
    for (name, app) in apps.iter_mut() {
        app.on_enter();
        for _ in 0..6 { app.tick(&Input::default()); }
        let Some(col) = app.play_column() else { continue };
        let Some(n) = notes(&col.pad_labels) else { continue };
        checked.push(name.clone());
        if let Some(why) = order_problem(&n) { bad.push(format!("{name}: {why}")); }
        app.on_exit();
    }
    eprintln!("PAD ORDER checked {} apps with note-named pads: {}", checked.len(), checked.join(", "));
    assert!(bad.is_empty(), "pads out of order:\n{}", bad.join("\n"));
    assert!(checked.len() >= 8, "only {} apps label their pads with notes: {checked:?}", checked.len());
}
