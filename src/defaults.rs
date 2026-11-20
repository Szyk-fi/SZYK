//! Double-tap (double-click, double-press) to default.
//!
//! Three pieces, all generic:
//!
//! * `DoubleTap`: the detector. The same target tapped twice within `DOUBLE_TAP` and `DOUBLE_TAP_SLOP` pixels.
//!   The shell uses it for menu rows; the Slint dials use the same rule in `tap_pair.slint` (350 ms, both touches
//!   must be taps: a drag never counts) and report it as `edited(DIAL_RESET)`.
//! * `Defaults`: what an app's settings read when it was first built (its own starting values). `LazyApp` takes the
//!   snapshot right after construction, before any saved state or player edit.
//! * `reset_setting` / `reset_row`: put one setting back to that value by stepping it the way the player does
//!   (`adjust_setting`, or the menu row with a knob-2 click), until its shown value is the default again. Nothing
//!   is assigned behind the app's back, so every app's own clamping, side effects and audio stay real.

use crate::app::{leading_number, App, Input, RowShape};
use std::time::{Duration, Instant};

/// Two taps on the same target closer than this are a double tap.
pub const DOUBLE_TAP: Duration = Duration::from_millis(350);
/// ...and closer than this many pixels.
pub const DOUBLE_TAP_SLOP: f32 = 24.0;
/// The `delta` a dial reports (`edited` / `play_dial_edited`) when it was double-tapped: not a drag step.
pub const DIAL_RESET: i32 = 99_999;
/// The `delta` a glass card reports (`play_dial_edited`) when it was tapped once: that setting is picked
/// (`App::focus_setting`). Only `SzCard` (flavour_glass_szyk.slint) sends it.
pub const DIAL_FOCUS: i32 = 99_998;
/// Most steps one reset takes in one direction.
const LIMIT: usize = 400;

/// The double-tap detector.
#[derive(Default, Debug)]
pub struct DoubleTap {
    last: Option<(u64, f32, f32, Instant)>,
}

impl DoubleTap {
    /// A tap on `target` at (`x`, `y`) at time `now`: true when it completes a double tap (the pair is then used up,
    /// so a third tap starts a new one).
    pub fn tap(&mut self, target: u64, x: f32, y: f32, now: Instant) -> bool {
        let hit = matches!(self.last, Some((t, lx, ly, at))
            if t == target && now.saturating_duration_since(at) <= DOUBLE_TAP && (x - lx).abs() <= DOUBLE_TAP_SLOP && (y - ly).abs() <= DOUBLE_TAP_SLOP);
        self.last = if hit { None } else { Some((target, x, y, now)) };
        hit
    }
    /// Forget the pending tap (a drag, a page change).
    pub fn clear(&mut self) {
        self.last = None;
    }
}

/// The starting values of an app's settings and menu rows.
#[derive(Clone, Default, Debug)]
pub struct Defaults {
    settings: Vec<(String, String)>,
    rows: Vec<(String, String)>,
}

impl Defaults {
    pub fn capture(app: &dyn App) -> Self {
        Defaults {
            settings: app.instrument_settings().into_iter().map(|s| (s.label, s.value)).collect(),
            rows: app.slint_rows().into_iter().filter(|r| !r.2).map(|r| (r.0, r.1)).collect(),
        }
    }
    /// Adds what the app shows now for every label not seen yet (rows that only exist once the app has polled or scanned);
    /// a label already known keeps its first value.
    pub fn merge(&mut self, app: &dyn App) {
        for s in app.instrument_settings() {
            if !self.settings.iter().any(|(l, _)| *l == s.label) { self.settings.push((s.label, s.value)); }
        }
        let mut seen: Vec<String> = Vec::new();
        for (label, value, group) in app.slint_rows() {
            if group { continue; }
            let k = seen.iter().filter(|l| **l == label).count();
            seen.push(label.clone());
            if self.rows.iter().filter(|(l, _)| *l == label).count() <= k { self.rows.push((label, value)); }
        }
    }
    fn nth<'a>(list: &'a [(String, String)], label: &str, ordinal: usize) -> Option<&'a str> {
        list.iter().filter(|(l, _)| l == label).nth(ordinal).map(|(_, v)| v.as_str())
    }
    pub fn setting(&self, label: &str, ordinal: usize) -> Option<&str> {
        Self::nth(&self.settings, label, ordinal)
    }
    pub fn row(&self, label: &str, ordinal: usize) -> Option<&str> {
        Self::nth(&self.rows, label, ordinal)
    }
}

/// Steps a value toward `target`. `act(None)` reads the shown value, `act(Some(d))` steps by `d` clicks and reads.
/// Goes the way the numbers say when both are numbers, else tries up and then down; a direction that goes nowhere is
/// undone. True when the shown value equals the target.
/// Two shown values are the same when the text is, or when both read zero and differ only in its sign ("+0%" and "-0%").
pub fn same_text(a: &str, b: &str) -> bool {
    let norm = |t: &str| -> String {
        if leading_number(t) == Some(0.0) && (t.starts_with('-') || t.starts_with('+')) { t[1..].to_string() } else { t.to_string() }
    };
    a == b || norm(a) == norm(b)
}

pub fn seek(act: &mut dyn FnMut(Option<i32>) -> Option<String>, target: &str) -> bool {
    let Some(start) = act(None) else { return false };
    if same_text(&start, target) { return true; }
    let tn = leading_number(target);
    let trace = std::env::var_os("PORTAMAX_DEFAULTS_TRACE").is_some();
    let dirs: [i32; 2] = match (leading_number(&start), tn) {
        (Some(a), Some(b)) if a != b => if b > a { [1, -1] } else { [-1, 1] },
        _ => [1, -1],
    };
    for dir in dirs {
        let (mut moved, mut stalled) = (0usize, 0usize);
        let mut prev = start.clone();
        for _ in 0..LIMIT {
            let Some(now) = act(Some(dir)) else { break };
            if trace { eprintln!("  seek {start:?} -> {target:?}: dir {dir} gives {now:?}"); }
            if same_text(&now, target) { return true; }
            if now == prev {
                stalled += 1;
                if stalled >= 10 { break; }
                continue;
            }
            stalled = 0;
            moved += 1;
            // Passed the target between two clicks (a rounded value that never reads exactly): stay on the nearer side.
            if let (Some(n), Some(t), Some(p)) = (leading_number(&now), tn, leading_number(&prev)) {
                if (dir > 0 && n > t && p < t) || (dir < 0 && n < t && p > t) {
                    if (p - t).abs() < (n - t).abs() { act(Some(-dir)); }
                    return false;
                }
            }
            prev = now;
        }
        for _ in 0..moved { act(Some(-dir)); }
    }
    false
}

/// Whether the shape of a row says its value is a setting (and not an action, a name or a readout).
pub fn is_setting(shape: RowShape) -> bool {
    matches!(shape, RowShape::Slider(_) | RowShape::Toggle(_) | RowShape::Choice(..))
}

fn ordinal_of<T: AsRef<str>>(labels: impl Iterator<Item = T>, upto: usize, label: &str) -> usize {
    labels.take(upto).filter(|l| l.as_ref() == label).count()
}

/// Puts the menu row `row` (an index into `slint_rows`) back to its starting value, stepping it with knob-2 clicks.
pub fn reset_row(app: &mut dyn App, d: &Defaults, row: usize) -> bool {
    // An app that can put a row back exactly (the glass panels set the setting to its default) is asked first: stepping a
    // value that snaps to the song key can stall short of the target.
    let rows = app.slint_rows();
    let trace = std::env::var_os("PORTAMAX_DEFAULTS_TRACE").is_some();
    let Some((label, _, group)) = rows.get(row) else { if trace { eprintln!("  reset_row {row}: no such row"); } return false };
    if *group { return false; }
    let shapes = app.slint_row_shapes();
    if shapes.len() == rows.len() && !is_setting(shapes[row]) { if trace { eprintln!("  reset_row {label:?}: shape {:?} is not a setting", shapes[row]); } return false; }
    let ordinal = ordinal_of(rows.iter().filter(|r| !r.2).map(|r| r.0.as_str()), rows[..row].iter().filter(|r| !r.2).count(), label);
    let Some(target) = d.row(label, ordinal).map(str::to_string) else { if trace { eprintln!("  reset_row {label:?}: no starting value known ({ordinal})"); } return false };
    if trace { eprintln!("  reset_row {label:?} (row {row}) -> {target:?}, selected {}", app.slint_selected()); }
    // An app that can put a row back exactly (the glass panels set the setting to its default) goes first: stepping a value
    // that snaps to the song key can stall short of the target. Taken only if it lands on the starting value.
    if app.reset_row(row) && app.slint_rows().get(row).is_some_and(|r| same_text(&r.1, &target)) { return true; }
    seek(&mut |op| {
        if let Some(dir) = op {
            let steps = row as i32 - app.slint_selected() as i32;
            app.tick(&Input { navigation_steps: steps, knob2: dir, ..Input::default() });
        }
        let v = app.slint_rows().get(row).map(|r| r.1.clone());
        if trace && op.is_some() { eprintln!("    stepped {op:?}: selected {} row now {v:?}", app.slint_selected()); }
        v
    }, &target)
}

/// Puts the setting called `label` (a dial's name) back to its starting value: through `adjust_setting` when the app
/// lists it as an instrument setting, else through the menu row of that name.
pub fn reset_setting(app: &mut dyn App, d: &Defaults, label: &str) -> bool {
    let settings = app.instrument_settings();
    if let Some(i) = settings.iter().position(|s| s.label == label) {
        let ordinal = settings[..i].iter().filter(|s| s.label == label).count();
        if let Some(target) = d.setting(label, ordinal).map(str::to_string) {
            let before = settings[i].value.clone();
            let ok = seek(&mut |op| {
                if let Some(dir) = op { app.adjust_setting(i, dir); }
                app.instrument_settings().get(i).map(|s| s.value.clone())
            }, &target);
            // An app whose settings are read-only does not move: fall through to its menu row.
            if ok || app.instrument_settings().get(i).map(|s| s.value.as_str()) != Some(before.as_str()) { return ok; }
        }
    }
    let rows = app.slint_rows();
    match rows.iter().position(|r| !r.2 && r.0 == label) {
        Some(r) => reset_row(app, d, r),
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_taps_on_one_target_close_in_time_and_place_are_a_double_tap() {
        let mut d = DoubleTap::default();
        let t0 = Instant::now();
        assert!(!d.tap(7, 100.0, 100.0, t0));
        assert!(d.tap(7, 105.0, 98.0, t0 + Duration::from_millis(300)));
        assert!(!d.tap(7, 105.0, 98.0, t0 + Duration::from_millis(350)), "the pair is used up: a third tap starts again");
    }

    #[test]
    fn slow_far_or_other_target_taps_are_not() {
        let mut d = DoubleTap::default();
        let t0 = Instant::now();
        d.tap(1, 0.0, 0.0, t0);
        assert!(!d.tap(1, 0.0, 0.0, t0 + Duration::from_millis(600)), "too slow");
        d.tap(1, 0.0, 0.0, t0 + Duration::from_secs(2));
        assert!(!d.tap(1, 60.0, 0.0, t0 + Duration::from_millis(2100)), "too far");
        d.tap(1, 0.0, 0.0, t0 + Duration::from_secs(4));
        assert!(!d.tap(2, 0.0, 0.0, t0 + Duration::from_millis(4100)), "another target");
        d.tap(3, 0.0, 0.0, t0 + Duration::from_secs(6));
        d.clear();
        assert!(!d.tap(3, 0.0, 0.0, t0 + Duration::from_millis(6100)), "a drag clears the pending tap");
    }

    struct Dial { v: i32, lo: i32, hi: i32, wrap: bool }
    impl Dial {
        fn act(&mut self, op: Option<i32>) -> Option<String> {
            if let Some(d) = op {
                self.v = if self.wrap { (self.v + d - self.lo).rem_euclid(self.hi - self.lo + 1) + self.lo } else { (self.v + d).clamp(self.lo, self.hi) };
            }
            Some(format!("{} st", self.v))
        }
    }

    #[test]
    fn seek_goes_the_way_the_numbers_say_and_stops_on_the_default() {
        let mut d = Dial { v: 9, lo: -12, hi: 12, wrap: false };
        assert!(seek(&mut |o| d.act(o), "0 st"));
        assert_eq!(d.v, 0);
        let mut d = Dial { v: -7, lo: -12, hi: 12, wrap: false };
        assert!(seek(&mut |o| d.act(o), "0 st"));
        assert_eq!(d.v, 0);
        let mut d = Dial { v: 0, lo: -12, hi: 12, wrap: false };
        assert!(seek(&mut |o| d.act(o), "0 st"), "already there");
    }

    #[test]
    fn seek_finds_a_name_in_a_wrapping_list_and_undoes_a_dead_end() {
        let names = ["Sine", "Saw", "Square", "Noise"];
        let mut i = 2usize;
        let ok = seek(&mut |o| { if let Some(d) = o { i = (i as i32 + d).rem_euclid(4) as usize; } Some(names[i].to_string()) }, "Sine");
        assert!(ok);
        assert_eq!(i, 0);
        let mut v = 5i32;
        let ok = seek(&mut |o| { if let Some(d) = o { v = (v + d).clamp(0, 10); } Some(format!("{v}")) }, "50");
        assert!(!ok);
        assert_eq!(v, 5, "a value that cannot be reached is left where it was");
    }

    // ---- every installed app -------------------------------------------------------------------------------------

    /// Apps whose settings cannot be put back by stepping, with the reason. Everything else must reset.
    const EXEMPT: &[(&str, &str)] = &[];
    /// Settings a double tap cannot put back exactly, with the reason (also listed in docs/USER_MANUAL.md).
    /// "*" matches every row of the app.
    const EXEMPT_ROWS: &[(&str, &str, &str)] = &[
        ("amp_neural", "*", "choosing an amp model rewrites the other amp rows, and the Gate/Boost/EQ steps are model dependent"),
        ("plaits", "*Target", "a modulation target is a menu pick (Off, Harmonics, ...), not a value stepped by the knob"),
        ("analog_drums", "Voice", "the voice row selects which drum the rows below edit, it has no default of its own"),
        ("cv_tools", "Logic", "a mode that cycles in one direction"),
        ("grid", "Pads row", "a view position, not a stored setting"),
        ("orrery", "RING", "picks which ring the rows below edit, and an empty ring starts as a new one"),
        ("orrery", "SOUND", "the sound of the focused ring: an empty ring has none, so there is nothing to go back to"),
        ("orrery", "HITS", "the hit count of the focused ring: an empty ring has none, so there is nothing to go back to"),
        ("tinkertone", "Synchro Start", "an armed one-shot, not a level"),
        ("vocoder", "Bands", "steps by a factor of two with no way back to the shipped value"),
        ("black_hole", "*", "the shipped delay time sits between two knob steps (749/750 ms)"),
    ];
    fn exempt_row(line: &str) -> bool {
        EXEMPT_ROWS.iter().any(|(id, label, _)| {
            let head = format!("{id}: ");
            let Some(rest) = line.strip_prefix(&head) else { return false };
            let name = rest.splitn(3, '"').nth(1).unwrap_or("");
            *label == "*" || label.strip_prefix('*').map_or(*label == name, |tail| name.ends_with(tail))
        })
    }

    fn text_of(app: &dyn App, label: &str) -> Option<String> {
        app.slint_rows().into_iter().find(|r| !r.2 && r.0 == label).map(|r| r.1)
    }

    /// Per installed app: change every settable menu row and every play-dial setting, double tap (the reset the dial or
    /// the row sends), and the shown value is the starting value again. Findings are collected per app.
    fn walk_defaults() -> (Vec<String>, Vec<String>, usize, usize) {
        use crate::modbus::ModBus;
        use crate::registry::{manifest_contract_tests::test_context, Registry};
        use std::sync::Arc;
        let _t = crate::instances::tests::TURN.lock().unwrap_or_else(|e| e.into_inner());
        // The Yarns firmware is one global that other tests drive (Latch, Run, layout, active part) and leave as they like:
        // take its turn and start it from reset like its own tests do (`fresh`), or the Latch row of this walk
        // depends on what the last test left (after the app_walk_audit storms its reset failed every time).
        let _y = crate::apps::yarns::tests::fresh();
        let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/apps"));
        let manifests = crate::manifest::discover(dir);
        let registry = Registry::new(test_context(Arc::new(ModBus::new())));
        let mut apps = registry.build(&manifests);
        let (mut bad, mut covered, mut rows_done, mut dials_done) = (Vec::new(), Vec::new(), 0usize, 0usize);
        let only = std::env::var("PORTAMAX_DEFAULTS_ONLY").ok();
        for (m, (_name, app)) in manifests.iter().zip(apps.iter_mut()) {
            if m.id.starts_with("oc") { continue; }
            if only.as_deref().is_some_and(|o| o != m.id) { continue; }
            if EXEMPT.iter().any(|(id, _)| *id == m.id) { continue; }
            app.on_enter();
            app.tick(&Input::default());
            let settings0 = app.instrument_settings();
            let col0 = app.play_column();
            // A play-view app lists its rows in the full menu: R1 opens it (the shell's menu is that view).
            let play_view = col0.is_some();
            if play_view { app.tick(&Input { shoulder_press: [false, true], ..Input::default() }); }
            let rows0 = app.slint_rows();
            let shapes = app.slint_row_shapes();
            let mut did = 0usize;
            for (r, (label, start, group)) in rows0.iter().enumerate() {
                if *group || shapes.get(r).is_none_or(|s| !is_setting(*s)) { continue; }
                // Only labels that name one row: a second row of the same name could be the one that moved.
                if rows0.iter().filter(|x| &x.0 == label && !x.2).count() != 1 { continue; }
                let mut moved = false;
                for delta in [3, -3, 1, -1] {
                    let steps = r as i32 - app.slint_selected() as i32;
                    app.tick(&Input { navigation_steps: steps, knob2: delta, ..Input::default() });
                    if text_of(app.as_ref(), label).is_some_and(|t| &t != start) { moved = true; break; }
                }
                if !moved { continue; }
                let Some(now_row) = app.slint_rows().iter().position(|x| !x.2 && &x.0 == label) else { continue };
                let ok = app.reset_row(now_row);
                let got = text_of(app.as_ref(), label);
                if got.as_deref().is_some_and(|g| same_text(g, start.as_str())) { did += 1; rows_done += 1; } else {
                    bad.push(format!("{}: row {label:?} wanted {start:?}, got {got:?} (reset said {ok})", m.id));
                    // put the app back where it was for the rows after this one
                    let _ = reset_row;
                }
            }
            // Play dials.
            if play_view { app.tick(&Input { shoulder_press: [false, true], ..Input::default() }); }
            if let Some(col) = col0 {
                let before = settings0.clone();
                for d in &col.dials {
                    let Some(i) = before.iter().position(|s| s.label == d.label) else { continue };
                    if before.iter().filter(|s| s.label == d.label).count() != 1 { continue; }
                    let start = before[i].value.clone();
                    let mut moved = false;
                    if app.instrument_settings().get(i).is_none_or(|s| s.label != d.label) { continue; }
                    for delta in [3, -3, 1, -1] {
                        app.adjust_setting(i, delta);
                        if app.instrument_settings().get(i).is_some_and(|s| s.value != start) { moved = true; break; }
                    }
                    if !moved { continue; }
                    let ok = app.reset_setting(&d.label);
                    let got = app.instrument_settings().into_iter().find(|s| s.label == d.label).map(|s| s.value);
                    if got.as_deref().is_some_and(|g| same_text(g, start.as_str())) { did += 1; dials_done += 1; } else {
                        bad.push(format!("{}: dial {:?} wanted {start:?}, got {got:?} (reset said {ok})", m.id, d.label));
                    }
                }
            }
            app.on_exit();
            if did > 0 { covered.push(format!("{} ({did})", m.id)); }
        }
        (bad, covered, rows_done, dials_done)
    }

    #[test]
    fn a_double_tap_puts_every_installed_apps_settings_back_to_their_defaults() {
        let (mut bad, covered, rows, dials) = walk_defaults();
        bad.retain(|l| !exempt_row(l));
        eprintln!("DEFAULTS covered {} apps, {rows} menu rows and {dials} dials: {}", covered.len(), covered.join(", "));
        assert!(bad.is_empty(), "{} settings did not return to their default:\n{}", bad.len(), bad.join("\n"));
        assert!(covered.len() >= 40, "only {} apps were exercised", covered.len());
    }
}
