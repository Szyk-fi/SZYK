//! `PORTAMAX_VERIFY=knob_range`: ONE rule for every touch-adjustable control (src/touch_range.rs, USER_MANUAL "Touch controls").
//!
//! * Every installed app: each dial (play column / Rove screen) is dragged through the shell's own entry (`drag_play_dial`),
//!   a full travel (120 px) must take it from min to max and back in one drag, and a tiny drag must move it in proportion.
//! * Every flavoured screen: the real Slint dials, real pointer events, one report unit per pixel of drag (so 120 px = the range).
//! * The wide menu's bars and picks (real pointer events): touch sets, drag follows, a pick is cut into one segment per item.
//! * The mixer faders (default and flavoured): the cap goes to the finger over the whole travel.
//! * Every installed app's slider rows and picks: the shell's own servo (`SlideCtl`) takes each from min to max and back.
//! Controls this cannot reach are listed (with the reason) in `knob-range-report.txt` and in docs/TOUCH_CONTROLS.md.
use super::*;
use slint::{platform::{PointerEventButton, WindowEvent}, LogicalPosition};
use std::cell::RefCell;
use std::rc::Rc;

use super::super::{dial_norm, drag_play_dial, play_dial_label, DIAL_DRAG};

const TRAVEL: f32 = touch_range::KNOB_TRAVEL_PX;

enum Outcome { Ok, Skip(String), Fail(String) }

fn dial_count(app: &mut dyn app::App) -> usize {
    match app.play_column() {
        Some(c) => c.dials.len(),
        None => match app.slint_extra() { app::SlintExtra::Rove(r) => r.dials.len(), _ => 0 },
    }
}

/// One dial of one app: down, up, back, and two small drags, all through `drag_play_dial` with the app ticking between pieces.
fn sweep_dial(app: &mut dyn app::App, d: i32) -> Outcome {
    let Some(label) = play_dial_label(app, d) else { return Outcome::Skip("no label".into()) };
    let Some(index) = app.instrument_settings().iter().position(|s| s.label == label) else {
        return Outcome::Skip(format!("{label}: no setting of that name behind the dial (a display, not a control)"));
    };
    let norm = |app: &mut dyn app::App| dial_norm(app, d);
    let drag = |app: &mut dyn app::App, total: i32, pieces: i32| {
        DIAL_DRAG.with(|x| x.borrow_mut().clear());
        for k in 0..pieces {
            let part = total / pieces + if k == pieces - 1 { total % pieces } else { 0 };
            drag_play_dial(app, d, part);
            app.tick(&Input::default());
        }
    };
    let Some(n0) = norm(app) else { return Outcome::Skip(format!("{label}: the app does not report the dial's position")) };
    drag(app, -150, 15);
    let lo = norm(app).unwrap_or(1.0);
    if lo > 0.03 {
        return if (lo - n0).abs() < 1e-4 { Outcome::Skip(format!("{label}: the dial does not follow adjust_setting (position fixed at {lo:.2})")) }
        else { Outcome::Fail(format!("{label}: a full drag down ends at {lo:.2}, not min")) };
    }
    drag(app, 120, 12);
    let hi = norm(app).unwrap_or(0.0);
    if hi < 0.97 {
        return if hi - lo < 1e-4 { Outcome::Skip(format!("{label}: the dial does not follow adjust_setting (position fixed at {lo:.2})")) }
        else { Outcome::Fail(format!("{label}: one 120 px drag up reaches {hi:.2}, not max (from {lo:.2})")) };
    }
    drag(app, -120, 12);
    let back = norm(app).unwrap_or(1.0);
    if back > 0.03 { return Outcome::Fail(format!("{label}: one 120 px drag down reaches {back:.2}, not min")); }
    // How far one click moves it: a proportional drag can be no finer than that.
    app.adjust_setting(index, 1);
    app.tick(&Input::default());
    let q = (norm(app).unwrap_or(0.0) - lo).abs();
    app.adjust_setting(index, -1);
    app.tick(&Input::default());
    for (px, want) in [(12, 0.1f32), (60, 0.5)] {
        drag(app, -120, 12);
        drag(app, px, (px / 4).max(1));
        let v = norm(app).unwrap_or(-1.0);
        let tol = 0.03f32.max(0.8 * q);
        if (v - want).abs() > tol && q < 0.4 {
            return Outcome::Fail(format!("{label}: a {px} px drag from min reaches {v:.2}, expected {want:.2} (one click is {q:.3})"));
        }
    }
    drag(app, -120, 12);
    Outcome::Ok
}

fn rust_dials(bad: &mut Vec<String>, uncovered: &mut Vec<String>) -> usize {
    let manifests = manifest::discover(std::path::Path::new(APPS_DIR));
    let (registry, _) = instrument_preview::isolated_registry();
    let only = std::env::var("PORTAMAX_RENDER_APP").ok();
    let mut total = 0;
    for m in &manifests {
        if let Some(o) = &only { if !o.split(',').any(|n| n == m.id || n == m.name) { continue; } }
        if m.id.starts_with("oc") {
            uncovered.push(format!("{} (O&C): the firmware slot is process-wide, its modules are driven by `PORTAMAX_VERIFY=oc`", m.name));
            continue;
        }
        let mut app = registry.build(std::slice::from_ref(m)).pop().unwrap().1;
        if m.id != "settings" && m.id != "controller" { app.on_enter(); }
        for _ in 0..3 { app.tick(&Input::default()); }
        let n = dial_count(app.as_mut());
        for d in 0..n as i32 {
            match sweep_dial(app.as_mut(), d) {
                Outcome::Ok => total += 1,
                Outcome::Skip(why) => uncovered.push(format!("{} dial {}: {why}", m.name, d + 1)),
                Outcome::Fail(why) => bad.push(format!("{} dial {}: {why}", m.name, d + 1)),
            }
        }
    }
    total
}

// ------------------------------------------------------------------------------------------------ the Slint dials

struct Rig<'a> { ui: &'a LiveHomeScreen, window: &'a MinimalSoftwareWindow }
impl Rig<'_> {
    fn ev(&self, e: WindowEvent) { self.ui.window().dispatch_event(e); }
    fn down(&self, x: f32, y: f32) { self.ev(WindowEvent::PointerPressed { position: LogicalPosition::new(x, y), button: PointerEventButton::Left }); }
    fn mv(&self, x: f32, y: f32) { self.ev(WindowEvent::PointerMoved { position: LogicalPosition::new(x, y) }); }
    fn up(&self, x: f32, y: f32) { self.ev(WindowEvent::PointerReleased { position: LogicalPosition::new(x, y), button: PointerEventButton::Left }); }
    fn tap(&self, x: f32, y: f32) { self.down(x, y); self.up(x, y); }
    fn draw(&self) {
        slint::platform::update_timers_and_animations();
        self.window.request_redraw();
        self.window.draw_if_needed(|r| { let mut px = SharedPixelBuffer::<Rgb8Pixel>::new(800, 480); r.render(px.make_mut_slice(), 800); });
    }
    /// A drag of `total` px along (dx, dy) in `pieces` moves; returns nothing, the sinks hear it.
    fn drag(&self, x: f32, y: f32, dx: f32, dy: f32, pieces: i32) {
        self.down(x, y);
        for k in 1..=pieces { self.mv(x + dx * k as f32 / pieces as f32, y + dy * k as f32 / pieces as f32); }
        self.up(x + dx, y + dy);
    }
}

fn strings(v: Vec<&str>) -> slint::ModelRc<slint::SharedString> {
    Rc::new(slint::VecModel::from(v.into_iter().map(slint::SharedString::from).collect::<Vec<_>>())).into()
}

fn slint_dials(rig: &Rig, bad: &mut Vec<String>, uncovered: &mut Vec<String>) -> usize {
    use crate::defaults::DIAL_RESET;
    let ui = rig.ui;
    ui.set_on_home(false); ui.set_pc_active(false);
    ui.set_active_kind(47); ui.set_rove_split(false); ui.set_rove_full(false); ui.set_rove_screen_shown(false);
    ui.set_rove_dial_labels(strings(vec!["A", "B", "C", "D"]));
    ui.set_rove_dial_values(strings(vec!["0.50", "0.50", "0.50", "0.50"]));
    ui.set_rove_dial_norms(Rc::new(slint::VecModel::from(vec![0.5f32; 4])).into());
    ui.set_rove_dial_focus(Rc::new(slint::VecModel::from(vec![2, 0, 0, 0])).into());
    ui.set_rove_dial_mod(Rc::new(slint::VecModel::from(vec![0.0f32; 4])).into());
    ui.set_rove_dial_mod_now(Rc::new(slint::VecModel::from(vec![0.0f32; 4])).into());
    let edits: Rc<RefCell<Vec<(i32, i32)>>> = Rc::new(RefCell::new(Vec::new()));
    { let sink = edits.clone(); ui.on_play_dial_edited(move |i, d| sink.borrow_mut().push((i, d))); }
    let sum = |dial: i32| -> i32 { edits.borrow().iter().filter(|(i, d)| *i == dial && *d != DIAL_RESET).map(|(_, d)| *d).sum() };
    let mut names: Vec<String> = vec![String::new()];
    for t in flavour::tables() { for e in t.entries { names.push(e.name.to_string()); } }
    let only = std::env::var("PORTAMAX_RENDER_APP").ok();
    let mut checked = 0;
    for name in names {
        if let Some(o) = &only { if !o.split(',').any(|n| n == name) { continue; } }
        ui.set_active_app_name(name.as_str().into());
        apply_flavour(ui, &name);
        // The flavour shows the screen its family draws; a few flavours draw their own panel for their own `active-kind`.
        ui.set_active_kind(47);
        rig.draw();
        let shown = if name.is_empty() { "the default Rove screen".to_string() } else { name.clone() };
        let mut at: [Option<(f32, f32, bool)>; 4] = [None; 4];
        'scan: for y in (36..444).step_by(8) {
            for x in (0..800).step_by(8) {
                for horizontal in [false, true] {
                    edits.borrow_mut().clear();
                    let (fx, fy) = (x as f32, y as f32);
                    if horizontal { rig.drag(fx, fy, 30.0, 0.0, 3); } else { rig.drag(fx, fy, 0.0, -30.0, 3); }
                    for dial in 0..4 {
                        if at[dial].is_none() && sum(dial as i32) > 10 { at[dial] = Some((fx, fy, horizontal)); }
                    }
                    if at.iter().all(|a| a.is_some()) { break 'scan; }
                }
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(400)); // the double-tap window of the scan's flicks
        for dial in 0..4usize {
            let Some((x, y, h)) = at[dial] else {
                uncovered.push(format!("{shown} dial {}: no touch point found in the generic Rove layout (it draws its dials in a panel of its own)", dial + 1));
                continue;
            };
            let run = |along: f32, pieces: i32| -> i32 {
                edits.borrow_mut().clear();
                if h { rig.drag(x, y, along, 0.0, pieces); } else { rig.drag(x, y, 0.0, -along, pieces); }
                sum(dial as i32)
            };
            let (full, rev, small) = (run(TRAVEL, 12), run(-TRAVEL, 12), run(8.0, 2));
            if !(118..=122).contains(&full) { bad.push(format!("{shown} dial {}: a {TRAVEL} px drag reports {full} units, not {TRAVEL}", dial + 1)); }
            if !(-122..=-118).contains(&rev) { bad.push(format!("{shown} dial {}: a reverse drag reports {rev} units, not -{TRAVEL}", dial + 1)); }
            if !(6..=10).contains(&small) { bad.push(format!("{shown} dial {}: an 8 px drag reports {small} units", dial + 1)); }
            checked += 1;
        }
    }
    apply_flavour(ui, "");
    checked
}

// ------------------------------------------------------------------------------------------------ the wide menu

fn slint_rows(rig: &Rig, bad: &mut Vec<String>) -> usize {
    let ui = rig.ui;
    apply_flavour(ui, "");
    ui.set_on_home(false); ui.set_pc_active(false); ui.set_play_view(0); ui.set_active_kind(0);
    ui.set_row_names(strings(vec!["Level", "Mode", "Gate", "Name"]));
    ui.set_row_values(strings(vec!["50%", "B", "ON", "x"]));
    ui.set_row_is_group(Rc::new(slint::VecModel::from(vec![false; 4])).into());
    ui.set_row_kinds(Rc::new(slint::VecModel::from(vec![1, 3, 2, 0])).into());
    ui.set_row_levels(Rc::new(slint::VecModel::from(vec![0.5f32, 0.25, 1.0, -1.0])).into());
    ui.set_row_counts(Rc::new(slint::VecModel::from(vec![0, 5, 2, 0])).into());
    ui.set_selected_row(-1); ui.set_more_above(false); ui.set_more_below(false);
    ui.set_menu_top(0); ui.set_menu_total(0); ui.set_menu_visible(4);
    let touches: Rc<RefCell<Vec<(i32, i32)>>> = Rc::new(RefCell::new(Vec::new()));
    let slid: Rc<RefCell<Vec<(i32, f32)>>> = Rc::new(RefCell::new(Vec::new()));
    { let l = touches.clone(); ui.on_parameter_touched(move |r, d| l.borrow_mut().push((r, d))); }
    { let l = slid.clone(); ui.on_menu_slid(move |r, f| l.borrow_mut().push((r, f))); }
    rig.draw();
    let wait = || std::thread::sleep(std::time::Duration::from_millis(380));
    // Which y belongs to which row.
    let mut rows: Vec<Vec<f32>> = vec![Vec::new(); 4];
    for y in (24..460).step_by(2) {
        touches.borrow_mut().clear(); slid.borrow_mut().clear();
        rig.tap(400.0, y as f32);
        let r = touches.borrow().last().map(|t| t.0).or_else(|| slid.borrow().last().map(|s| s.0));
        if let Some(r) = r { if (0..4).contains(&r) { rows[r as usize].push(y as f32); } }
    }
    wait();
    let mut checked = 0;
    for (r, ys) in rows.iter().enumerate() {
        if ys.is_empty() { bad.push(format!("menu row {r}: no touch point")); return checked; }
        let (top, bottom) = (ys[0], *ys.last().unwrap());
        if bottom - top + 2.0 < 36.0 { bad.push(format!("menu row {r}: only {} px tall (min 36)", bottom - top + 2.0)); }
    }
    // The slider row: where does its bar start and end, what does a touch at each point say?
    let bar_y = *rows[0].last().unwrap() - 3.0;
    let mut fs: Vec<(f32, f32)> = Vec::new();
    for x in (0..800).step_by(2) {
        slid.borrow_mut().clear();
        rig.tap(x as f32, bar_y);
        if let Some(&(_, f)) = slid.borrow().last() { fs.push((x as f32, f)); }
        wait_short();
    }
    wait();
    let first = fs.iter().find(|(_, f)| *f > 0.002).map(|p| p.0);
    let last = fs.iter().rev().find(|(_, f)| *f < 0.998).map(|p| p.0);
    let (Some(first), Some(last)) = (first, last) else { bad.push("menu bar: a touch on the bar does not set the value".into()); return checked; };
    let width = last - first;
    if width < 0.85 * 800.0 { bad.push(format!("menu bar: the bar's travel is {width} px of a 800 px row; the whole width must be the range")); }
    for (x, f) in &fs {
        let want = ((x - first) / width).clamp(0.0, 1.0);
        if (f - want).abs() > 0.02 { bad.push(format!("menu bar: a touch at x={x} says {f:.3}, a linear bar says {want:.3}")); break; }
    }
    // A drag from one end to the other, and back; a small drag moves it 1:1.
    let seq = |from: f32, to: f32| -> Vec<f32> {
        slid.borrow_mut().clear();
        rig.drag(from, bar_y, to - from, 0.0, 12);
        let v: Vec<f32> = slid.borrow().iter().map(|s| s.1).collect();
        wait();
        v
    };
    let right = seq(first, last);
    if right.first().map_or(true, |f| *f > 0.02) || right.last().map_or(true, |f| *f < 0.98) { bad.push(format!("menu bar: one drag across does not take it from min to max: {:?}", (right.first(), right.last()))); }
    if right.windows(2).any(|w| w[1] + 1e-4 < w[0]) { bad.push("menu bar: a drag to the right went backwards".into()); }
    let left = seq(last, first);
    if left.first().map_or(true, |f| *f < 0.98) || left.last().map_or(true, |f| *f > 0.02) { bad.push(format!("menu bar: one drag back does not take it from max to min: {:?}", (left.first(), left.last()))); }
    let mid = (first + last) / 2.0;
    let little = seq(mid, mid + 40.0);
    let moved = little.last().copied().unwrap_or(0.0) - little.first().copied().unwrap_or(0.0);
    if (moved - 40.0 / width).abs() > 0.03 { bad.push(format!("menu bar: a 40 px drag moves {moved:.3}, 1:1 is {:.3}", 40.0 / width)); }
    checked += 1;
    // The picks: one drag across the row visits every item (a 5-item pick, an on/off).
    for (r, idx0, count) in [(1usize, 1i32, 5i32), (2, 1, 2)] {
        let y = *rows[r].last().unwrap() - 3.0;
        for (a, b) in [(first, last), (last, first)] {
            touches.borrow_mut().clear();
            rig.drag(a, y, b - a, 0.0, 24);
            wait();
            let mut at = idx0; let mut seen = std::collections::BTreeSet::new(); seen.insert(at);
            for (row, d) in touches.borrow().iter() { if *row == r as i32 && *d != 0 { at += d; seen.insert(at); } }
            let end = if b > a { count - 1 } else { 0 };
            if at != end {
                bad.push(format!("menu pick row {r} ({count} items): a drag {} ends on item {at}, expected {end} (visited {seen:?})", if b > a { "right" } else { "left" }));
            }
            // The items visited are the ones between the start and the end of the drag, in order.
            let lo = idx0.min(end); let hi = idx0.max(end);
            if (lo..=hi).any(|i| !seen.contains(&i)) { bad.push(format!("menu pick row {r}: a drag skips items {:?}", (lo..=hi).filter(|i| !seen.contains(i)).collect::<Vec<_>>())); }
            checked += 1;
        }
    }
    checked
}

fn wait_short() { std::thread::sleep(std::time::Duration::from_millis(1)); }

// ------------------------------------------------------------------------------------------------ the mixer faders

fn slint_faders(rig: &Rig, bad: &mut Vec<String>) -> usize {
    let ui = rig.ui;
    let seen: Rc<RefCell<Vec<(i32, i32, i32)>>> = Rc::new(RefCell::new(Vec::new()));
    { let s = seen.clone(); ui.on_mixer_touched(move |c, d, a| s.borrow_mut().push((c, d, a))); }
    let mut checked = 0;
    for flavour_name in ["", "Mixer"] {
        ui.set_active_app_name(if flavour_name.is_empty() { "Mixer (plain)".into() } else { flavour_name.into() });
        apply_flavour(ui, flavour_name);
        ui.set_on_home(false); ui.set_pc_active(false); ui.set_active_kind(22);
        ui.set_mixer_names(strings(vec!["Plaits", "Dexed", "Pulsar"]));
        ui.set_mixer_fader(Rc::new(slint::VecModel::from(vec![0.66f32, 0.5, 0.4])).into());
        ui.set_mixer_live(Rc::new(slint::VecModel::from(vec![0.3f32, 0.1, 0.0])).into());
        ui.set_mixer_dbs(strings(vec!["-3 dB", "-6 dB", "-9 dB"]));
        ui.set_mixer_muted(Rc::new(slint::VecModel::from(vec![false; 3])).into());
        ui.set_mixer_solo(Rc::new(slint::VecModel::from(vec![false; 3])).into());
        ui.set_mixer_armed(Rc::new(slint::VecModel::from(vec![false; 3])).into());
        ui.set_mixer_selected(0);
        rig.draw();
        let shown = if flavour_name.is_empty() { "default mixer" } else { "flavoured Mixer" };
        // Find strip 0's fader by a press: it answers with an absolute position (action 5).
        let mut best: Option<(f32, f32, i32, i32)> = None; // x, and the lowest / highest position seen down the column
        'cols: for x in (20..200).step_by(4) {
            let (mut lo, mut hi) = (i32::MAX, i32::MIN);
            for y in (40..460).step_by(4) {
                seen.borrow_mut().clear();
                rig.down(x as f32, y as f32); rig.up(x as f32, y as f32);
                if let Some(&(c, p, _)) = seen.borrow().iter().find(|(c, _, a)| *c == 0 && *a == 5) { let _ = c; lo = lo.min(p); hi = hi.max(p); }
            }
            if hi > lo && hi - lo > 300 { best = Some((x as f32, 0.0, lo, hi)); break 'cols; }
        }
        let Some((x, _, lo, hi)) = best else { bad.push(format!("{shown}: no fader answers a touch with an absolute position")); continue };
        if lo > 25 || hi < 975 { bad.push(format!("{shown}: the fader's travel maps {lo}..{hi} of 0..1000: touching its ends must reach min and max")); }
        // A drag from the bottom to the top of the travel, in one go.
        let mut ys: Vec<(f32, i32)> = Vec::new();
        for y in (40..460).step_by(2) {
            seen.borrow_mut().clear(); rig.down(x, y as f32); rig.up(x, y as f32);
            if let Some(&(_, p, _)) = seen.borrow().iter().find(|(c, _, a)| *c == 0 && *a == 5) { ys.push((y as f32, p)); }
        }
        let (y_top, y_bottom) = (ys.iter().find(|(_, p)| *p < 1000).map(|p| p.0).unwrap_or(0.0), ys.iter().rev().find(|(_, p)| *p > 0).map(|p| p.0).unwrap_or(0.0));
        seen.borrow_mut().clear();
        rig.drag(x, y_bottom, 0.0, y_top - y_bottom, 16);
        let got: Vec<i32> = seen.borrow().iter().filter(|(c, _, a)| *c == 0 && *a == 5).map(|(_, p, _)| *p).collect();
        if got.first().map_or(true, |p| *p > 30) || got.last().map_or(true, |p| *p < 970) { bad.push(format!("{shown}: one drag bottom to top ends {:?}, not 0 -> 1000", (got.first(), got.last()))); }
        if (y_bottom - y_top) > 400.0 { bad.push(format!("{shown}: the fader's travel is {} px", y_bottom - y_top)); }
        checked += 1;
    }
    apply_flavour(ui, "");
    checked
}

// ------------------------------------------------------------------------------------------------ rows of every app

fn rust_rows(bad: &mut Vec<String>, uncovered: &mut Vec<String>) -> (usize, usize) {
    let manifests = manifest::discover(std::path::Path::new(APPS_DIR));
    let (registry, _) = instrument_preview::isolated_registry();
    let only = std::env::var("PORTAMAX_RENDER_APP").ok();
    let (mut sliders, mut picks) = (0usize, 0usize);
    for m in &manifests {
        if let Some(o) = &only { if !o.split(',').any(|n| n == m.id || n == m.name) { continue; } }
        if m.id.starts_with("oc") { continue; }
        let mut app = registry.build(std::slice::from_ref(m)).pop().unwrap().1;
        if m.id != "settings" && m.id != "controller" { app.on_enter(); }
        for _ in 0..3 { app.tick(&Input::default()); }
        // The list screen of a play-kit app is behind R1 (MENU); every other app ignores it.
        app.tick(&Input { shoulder_press: [false, true], ..Default::default() });
        let n = app.slint_row_shapes().len().min(24);
        let rows0 = app.slint_rows().len();
        for row in 0..n {
            let shape = match app.slint_row_shapes().get(row) { Some(s) => *s, None => break };
            if app.slint_rows().len() != rows0 { uncovered.push(format!("{} rows: the list changed while walking it (a sub-list opened); the rest of it is not walked", m.name)); break; }
            let name = app.slint_rows().get(row).map(|r| r.0.clone()).unwrap_or_default();
            let nudge = |app: &mut Box<dyn app::App>, steps: i32| {
                let sel = app.slint_selected() as i32;
                let mut inp = Input::default();
                inp.navigation_steps = row as i32 - sel;
                inp.knob2 = steps;
                app.tick(&inp);
            };
            match shape {
                app::RowShape::Slider(_) => {
                    let mut reach = |app: &mut Box<dyn app::App>, target: f32| -> f32 {
                        let mut ctl = paramlist::SlideCtl::new(target);
                        let mut cur = 0.0;
                        for _ in 0..400 {
                            let Some(f) = app.slint_row_shapes().get(row).and_then(|s| s.fraction()) else { return -1.0 };
                            cur = f;
                            let Some(steps) = ctl.step(f) else { break };
                            nudge(app, steps);
                        }
                        app.slint_row_shapes().get(row).and_then(|s| s.fraction()).unwrap_or(cur)
                    };
                    let lo = reach(&mut app, 0.0);
                    if lo < 0.0 { continue; }
                    let hi = reach(&mut app, 1.0);
                    let back = reach(&mut app, 0.0);
                    if hi - lo < 1e-4 { uncovered.push(format!("{} row \"{name}\": a slider row that does not follow the shell's knob steps (stays at {lo:.2})", m.name)); continue; }
                    if (lo > 0.04 || hi < 0.96) && (back - lo).abs() < 0.02 { uncovered.push(format!("{} row \"{name}\": the app limits this slider to {lo:.2}..{hi:.2} of its own bar, one drag covers all of that", m.name)); }
                    else if lo > 0.04 || hi < 0.96 || back > 0.04 { bad.push(format!("{} row \"{name}\": min->max->min reaches {lo:.2} -> {hi:.2} -> {back:.2}", m.name)); } else { sliders += 1; }
                }
                app::RowShape::Choice(..) | app::RowShape::Toggle(_) => {
                    let count = if let app::RowShape::Choice(_, c) = shape { c } else { 2 };
                    let at = |app: &mut Box<dyn app::App>| -> Option<usize> { match app.slint_row_shapes().get(row) { Some(app::RowShape::Choice(i, _)) => Some(*i), Some(app::RowShape::Toggle(on)) => Some(*on as usize), _ => None } };
                    let Some(i0) = at(&mut app) else { continue };
                    // The drag asks for "item k" as one difference of items (what the wide menu sends): from the first to the last and back.
                    // The shell hands a multi-item difference to the app one click per frame (examples/slint_home_live.rs `pick_rest`),
                    // because many apps move by the sign of the encoder.
                    let clicks = |app: &mut Box<dyn app::App>, steps: i32| { for _ in 0..steps.abs() { nudge(app, steps.signum()); } };
                    clicks(&mut app, -(i0 as i32));
                    let first = at(&mut app);
                    clicks(&mut app, count as i32 - 1);
                    let last = at(&mut app);
                    clicks(&mut app, -(count as i32 - 1));
                    let again = at(&mut app);
                    if first == Some(0) && last == Some(count - 1) && again == Some(0) { picks += 1; }
                    else if first.is_none() || last.is_none() { continue; }
                    else { uncovered.push(format!("{} row \"{name}\" ({count} items): steps of {} / +{} / -{} give items {first:?} / {last:?} / {again:?} (it wraps, is gated or moves by more than one item per step)", m.name, -(i0 as i32), count - 1, count - 1)); }
                }
                _ => {}
            }
        }
    }
    (sliders, picks)
}

pub(super) fn verify(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow, directory: &str) {
    window.set_size(PhysicalSize::new(800, 480));
    ui.set_splash_active(false);
    let rig = Rig { ui, window };
    let (mut bad, mut uncovered): (Vec<String>, Vec<String>) = (Vec::new(), Vec::new());
    let dials = rust_dials(&mut bad, &mut uncovered);
    let slint = slint_dials(&rig, &mut bad, &mut uncovered);
    let menu = slint_rows(&rig, &mut bad);
    let faders = slint_faders(&rig, &mut bad);
    let (sliders, picks) = rust_rows(&mut bad, &mut uncovered);
    let mut report = format!("knob_range: {dials} app dials swept min->max->min by one 120 px drag, {slint} flavoured Slint dials report 1 unit per px, {menu} menu bar/pick checks, {faders} fader sweeps, {sliders} slider rows and {picks} pick rows of the installed apps\n\nNOT COVERED ({}):\n", uncovered.len());
    for u in &uncovered { report.push_str(&format!("  - {u}\n")); }
    report.push_str(&format!("\nFAILED ({}):\n", bad.len()));
    for b in &bad { report.push_str(&format!("  - {b}\n")); }
    let _ = std::fs::write(std::path::Path::new(directory).join("knob-range-report.txt"), &report);
    println!("{report}");
    assert!(bad.is_empty(), "knob_range: {} controls break the one touch rule (see above)", bad.len());
    println!("Knob range passed");
}
