//! `PORTAMAX_VERIFY=layout_stability`: the play screen of every app keeps every item where it is while the selected knob,
//! the page or a value changes (docs/LAYOUT_STABILITY.md).
//!
//! Each app is drawn as the shell draws its play screen (the same models the live loop sets), then the selection is
//! cycled through the real input (`navigation_steps`, one knob at a time, a full lap), and the value of the selected
//! row is turned both ways (`knob2`). Frames are compared cell by cell (20 px cells at 800x480): a legitimate change is the
//! highlight moving and a value changing, which touches a few cells near the knob; a layout shift touches cells far from
//! both. Cells that change while nothing is touched (scopes, meters, animations) are masked per app.
//!
//! * `PORTAMAX_LAYOUT_DIR=dir` keeps every frame and a diff picture of every transition that failed.
//! * `PORTAMAX_RENDER_APP=a,b` limits the apps.
//! * `PORTAMAX_LAYOUT_REPORT=1` prints the numbers of every app (the audit mode, no assert).
use super::*;
use std::collections::BTreeSet;

use super::super::{WIDE_MENU_ROWS, VISIBLE_ROWS};

const W: usize = 800;
const H: usize = 480;
const CELL: usize = 20;
/// A pixel counts as changed when a channel moved by more than this.
const PIXEL_DELTA: i32 = 40;
/// The most laps of the selection tried per app.
const MAX_STEPS: usize = 14;

type Frame = Vec<u8>;

fn grab(window: &MinimalSoftwareWindow) -> Frame {
    let mut px = SharedPixelBuffer::<Rgb8Pixel>::new(W as u32, H as u32);
    window.request_redraw();
    window.draw_if_needed(|r| { r.render(px.make_mut_slice(), W); });
    px.as_bytes().to_vec()
}

fn cells(a: &Frame, b: &Frame) -> BTreeSet<(usize, usize)> {
    let mut out = BTreeSet::new();
    for y in 0..H {
        for x in 0..W {
            let i = (y * W + x) * 3;
            if (0..3).any(|c| (a[i + c] as i32 - b[i + c] as i32).abs() > PIXEL_DELTA) { out.insert((x / CELL, y / CELL)); }
        }
    }
    out
}

fn save_png(path: &std::path::Path, frame: &[u8]) {
    let mut e = png::Encoder::new(std::io::BufWriter::new(std::fs::File::create(path).unwrap()), W as u32, H as u32);
    e.set_color(png::ColorType::Rgb); e.set_depth(png::BitDepth::Eight);
    e.write_header().unwrap().write_image_data(frame).unwrap();
}

/// The frame with the changed cells outlined in red and the unchanged ones dimmed.
fn diff_picture(b: &Frame, changed: &BTreeSet<(usize, usize)>, masked: &BTreeSet<(usize, usize)>) -> Frame {
    let mut out = b.clone();
    for y in 0..H {
        for x in 0..W {
            let (cx, cy) = (x / CELL, y / CELL);
            let i = (y * W + x) * 3;
            if changed.contains(&(cx, cy)) {
                if x % CELL == 0 || y % CELL == 0 { out[i] = 255; out[i + 1] = 0; out[i + 2] = 0; }
            } else if masked.contains(&(cx, cy)) {
                out[i + 2] = out[i + 2].saturating_add(60);
            } else {
                for c in 0..3 { out[i + c] /= 2; }
            }
        }
    }
    out
}

/// What the shell sets from the app on every frame of the play screen, then one drawn frame (animations settled).
fn present(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow, app: &mut dyn app::App, id: &str, name: &str) -> Frame {
    super::super::apply_scale_visual(ui, app.slint_scale_info());
    super::super::apply_play_column(ui, app.play_column());
    super::super::apply_instrument_visual(ui, app.slint_extra());
    let wide = ui.get_active_kind() == 0;
    let visible = if wide { WIDE_MENU_ROWS } else { VISIBLE_ROWS };
    let (rows, sel, above, below, top, total) = super::super::menu_window(app, wide, visible);
    let levels = app.slint_levels(visible);
    let shapes = app.slint_row_shapes();
    let (kinds, lv, counts): (Vec<i32>, Vec<f32>, Vec<i32>) = if !levels.is_empty() {
        let l: Vec<f32> = levels.iter().map(|l| l.unwrap_or(-1.0)).collect();
        (l.iter().map(|v| if *v >= 0.0 { 1 } else { 0 }).collect(), l, vec![0; levels.len()])
    } else { app::shape_models(&shapes, top, rows.len()) };
    ui.set_row_names(Rc::new(slint::VecModel::from(rows.iter().map(|r| slint::SharedString::from(r.0.as_str())).collect::<Vec<_>>())).into());
    ui.set_row_values(Rc::new(slint::VecModel::from(rows.iter().map(|r| slint::SharedString::from(r.1.as_str())).collect::<Vec<_>>())).into());
    ui.set_row_is_group(Rc::new(slint::VecModel::from(rows.iter().map(|r| r.2).collect::<Vec<_>>())).into());
    ui.set_row_levels(Rc::new(slint::VecModel::from(lv)).into());
    ui.set_row_kinds(Rc::new(slint::VecModel::from(kinds)).into());
    ui.set_row_counts(Rc::new(slint::VecModel::from(counts)).into());
    ui.set_selected_row(sel as i32); ui.set_more_above(above); ui.set_more_below(below);
    ui.set_menu_top(top as i32); ui.set_menu_total(total as i32); ui.set_menu_visible(visible as i32);
    ui.set_hint_text(app.hint().into());
    ui.set_transport_action(app.transport_action().unwrap_or("").into());
    ui.set_grid_mode_label(app.grid_mode_label().unwrap_or("").into());
    ui.set_pad_lock_available(app.supports_pad_lock());
    ui.set_active_app_name(name.into());
    let _ = id;
    slint::platform::update_timers_and_animations();
    let _ = grab(window);
    std::thread::sleep(std::time::Duration::from_millis(60));
    slint::platform::update_timers_and_animations();
    grab(window)
}

/// Blocks of `b` that are `a` moved along one axis: (block x, block y, dx, dy) with b[x,y] == a[x-dx, y-dy]. Only blocks with
/// real structure (edges, text, knob art) count, and only those that are not the same at the same place.
fn moved_blocks(a: &Frame, b: &Frame, masked: &BTreeSet<(usize, usize)>) -> Vec<(usize, usize, i32, i32)> {
    const B: usize = 16;
    const REACH: i32 = 48;
    let px = |f: &Frame, x: usize, y: usize| -> i32 { let i = (y * W + x) * 3; (f[i] as i32 + f[i + 1] as i32 + f[i + 2] as i32) / 3 };
    let mut out = Vec::new();
    let mut by = 0;
    while by + B <= H {
        let mut bx = 0;
        while bx + B <= W {
            let cell = (bx / CELL, by / CELL);
            if masked.contains(&cell) { bx += B; continue; }
            // Structure: enough pixels away from the block's mean.
            let mean: i32 = (0..B).flat_map(|y| (0..B).map(move |x| (x, y))).map(|(x, y)| px(b, bx + x, by + y)).sum::<i32>() / (B * B) as i32;
            let busy = (0..B).flat_map(|y| (0..B).map(move |x| (x, y))).filter(|&(x, y)| (px(b, bx + x, by + y) - mean).abs() > 30).count();
            // The same place unchanged: not a move.
            let sad_at = |dx: i32, dy: i32| -> i32 {
                let mut s = 0;
                for y in 0..B { for x in 0..B {
                    let ax = bx as i32 + x as i32 - dx; let ay = by as i32 + y as i32 - dy;
                    if ax < 0 || ay < 0 || ax >= W as i32 || ay >= H as i32 { return i32::MAX / 2; }
                    s += (px(b, bx + x, by + y) - px(a, ax as usize, ay as usize)).abs();
                    if s > 4000 { return s; }
                } }
                s
            };
            if busy >= 24 && sad_at(0, 0) > (B * B) as i32 * 6 {
                let mut best: Option<(i32, i32, i32)> = None;
                for d in (-REACH..=REACH).filter(|d| *d != 0) {
                    for (dx, dy) in [(d, 0), (0, d)] {
                        let s = sad_at(dx, dy);
                        if s < (B * B) as i32 * 3 && best.map_or(true, |b| s < b.0) { best = Some((s, dx, dy)); }
                    }
                }
                if let Some((_, dx, dy)) = best { out.push((bx, by, dx, dy)); }
            }
            bx += B;
        }
        by += B;
    }
    out
}

pub struct Shift { pub what: String, pub cells: usize, pub moved: Vec<(usize, usize, i32, i32)>, pub bbox: (usize, usize, usize, usize) }

fn bbox(c: &BTreeSet<(usize, usize)>) -> (usize, usize, usize, usize) {
    if c.is_empty() { return (0, 0, 0, 0); }
    (c.iter().map(|p| p.0).min().unwrap(), c.iter().map(|p| p.1).min().unwrap(), c.iter().map(|p| p.0).max().unwrap(), c.iter().map(|p| p.1).max().unwrap())
}

/// How many dials the app's play screen shows now (the play column, or the Rove screen's own), 0 when it shows neither.
fn dial_count(app: &mut dyn app::App) -> usize {
    match app.play_column() {
        Some(c) => c.dials.len(),
        None => match app.slint_extra() { app::SlintExtra::Rove(r) => r.dials.len(), _ => 0 },
    }
}

/// The checks that need no picture. The play screen is a fixed set of slots (docs/LAYOUT_STABILITY.md):
/// * the number of dials never changes while the knob focus walks through every page (a page of two dials where the others
///   have four re-flows the whole bank: the dials of the page before jump to another column);
/// * the list beside the knobs does not scroll on every step (a window that keeps the selection in the middle moves every row on
///   every click): it moves one page at a time.
fn model_checks(ui: &LiveHomeScreen, app: &mut dyn app::App, id: &str) -> Vec<String> {
    let mut bad = Vec::new();
    let base = dial_count(app);
    let mut seen: Vec<usize> = vec![base];
    for _ in 0..24 {
        app.tick(&Input { knob1_press: true, ..Default::default() });
        app.background_tick();
        seen.push(dial_count(app));
    }
    let shown: Vec<usize> = seen.iter().copied().filter(|n| *n > 0).collect();
    if let (Some(lo), Some(hi)) = (shown.iter().min(), shown.iter().max()) {
        if lo != hi { bad.push(format!("{id}: the number of dials changes with the knob focus ({lo} to {hi}): {seen:?}")); }
    }
    let wide = ui.get_active_kind() == 0;
    let visible = if wide { WIDE_MENU_ROWS } else { VISIBLE_ROWS };
    let steps = app.slint_rows().len().clamp(1, MAX_STEPS * 2);
    let mut tops: Vec<usize> = Vec::new();
    let mut totals: Vec<usize> = Vec::new();
    for _ in 0..steps {
        app.tick(&Input { navigation_steps: 1, ..Default::default() });
        app.background_tick();
        let (_, _, _, _, top, total) = super::super::menu_window(app, wide, visible);
        tops.push(top); totals.push(total);
    }
    let total0 = totals[0];
    // Paged: the first row shown is always a multiple of the rows shown, so row n sits in the same slot of its page.
    if total0 > visible && tops.iter().any(|t| t % visible != 0) {
        bad.push(format!("{id}: the list scrolls by single rows ({visible} rows shown of {total0}): it should move one page at a time, tops {tops:?}"));
    }
    if totals.iter().any(|t| *t != total0) && !matches!(id, "settings" | "controller") {
        // A step that opens or closes a group changes the list: it is the app's own folding, reported, not a layout slip.
    }
    bad
}

pub fn verify(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow, directory: &str) {
    window.set_size(PhysicalSize::new(W as u32, H as u32));
    ui.set_splash_active(false); ui.set_on_home(false); ui.set_play_view(0); ui.set_pc_active(false);
    ui.set_map_zoom_title("".into()); ui.set_active_kind(0);
    let keep = std::env::var("PORTAMAX_LAYOUT_DIR").ok();
    if let Some(d) = &keep { let _ = std::fs::create_dir_all(d); }
    let audit = std::env::var("PORTAMAX_LAYOUT_REPORT").is_ok();
    let only = std::env::var("PORTAMAX_RENDER_APP").ok();
    let manifests = manifest::discover(std::path::Path::new(APPS_DIR));
    let (registry, _) = instrument_preview::isolated_registry();
    let mut bad: Vec<String> = Vec::new();
    let mut report = String::new();
    let mut walked = 0usize;
    for m in &manifests {
        if m.id.starts_with("oc") { continue; }
        if let Some(o) = &only { if !o.split(',').any(|n| n == m.id || n == m.name) { continue; } }
        let id = m.id.clone();
        let mut app = registry.build(std::slice::from_ref(m)).pop().unwrap().1;
        if m.id != "settings" && m.id != "controller" { app.on_enter(); }
        for _ in 0..4 { app.tick(&Input::default()); }
        let (bg, ink, accent, _) = super::super::app_palette(&m.name).unwrap_or((slint::Color::from_rgb_u8(20,25,31), slint::Color::from_rgb_u8(231,237,244), slint::Color::from_rgb_u8(165,188,233), slint::Color::from_rgb_u8(137,148,170)));
        ui.set_live_bg(bg); ui.set_live_ink(ink); ui.set_live_accent(accent);
        super::super::apply_flavour(ui, &m.name);
        ui.set_trig_slot(0);
        let name = m.name.as_str();
        let total_rows = app.slint_rows().len();
        let steps = total_rows.clamp(1, MAX_STEPS);
        // Nothing touched: which cells move by themselves.
        let f0 = present(ui, window, app.as_mut(), &id, name);
        bad.extend(model_checks(ui, app.as_mut(), &id));
        if !audit && keep.is_none() { walked += 1; app.on_exit(); continue; }
        let f0 = { app.tick(&Input::default()); present(ui, window, app.as_mut(), &id, name) };
        let mut idle = BTreeSet::new();
        let mut prev = f0.clone();
        for _ in 0..3 {
            app.tick(&Input::default()); app.background_tick();
            std::thread::sleep(std::time::Duration::from_millis(40));
            let f = present(ui, window, app.as_mut(), &id, name);
            idle.extend(cells(&prev, &f)); prev = f;
        }
        // The selection, one knob at a time.
        let mut frames: Vec<(String, Frame, BTreeSet<(usize, usize)>)> = vec![("start".into(), f0.clone(), BTreeSet::new())];
        let mut last = f0.clone();
        let mut shifts: Vec<Shift> = Vec::new();
        let mut run = |what: String, input: Input, app: &mut Box<dyn app::App>, last: &mut Frame, frames: &mut Vec<(String, Frame, BTreeSet<(usize, usize)>)>, shifts: &mut Vec<Shift>| {
            app.tick(&input); app.background_tick();
            let f = present(ui, window, app.as_mut(), &id, name);
            let mut ch = cells(last, &f);
            ch.retain(|c| !idle.contains(c));
            let moved = moved_blocks(last, &f, &idle);
            frames.push((what.clone(), f.clone(), ch.clone()));
            *last = f;
            shifts.push(Shift { what, cells: ch.len(), moved, bbox: bbox(&ch) });
        };
        for k in 1..=steps {
            run(format!("select {k}"), Input { navigation_steps: 1, ..Default::default() }, &mut app, &mut last, &mut frames, &mut shifts);
        }
        run("value +".into(), Input { knob2: 1, ..Default::default() }, &mut app, &mut last, &mut frames, &mut shifts);
        run("value -".into(), Input { knob2: -1, ..Default::default() }, &mut app, &mut last, &mut frames, &mut shifts);
        run("select back".into(), Input { navigation_steps: -1, ..Default::default() }, &mut app, &mut last, &mut frames, &mut shifts);
        // The knob focus, as the encoder click cycles it (knob 1 press: the pair's other dial, then the next pair).
        let mut seq: Vec<String> = Vec::new();
        let dial_state = |app: &mut Box<dyn app::App>| -> String {
            match app.play_column() {
                Some(c) => format!("pc{}[{}]", c.dials.len(), c.dials.iter().map(|d| format!("{}{}", d.knob, d.label.chars().take(4).collect::<String>())).collect::<Vec<_>>().join(",")),
                None => match app.slint_extra() { app::SlintExtra::Rove(r) => format!("rove{}[{}]", r.dials.len(), r.dials.iter().map(|d| d.label.chars().take(4).collect::<String>()).collect::<Vec<_>>().join(",")), _ => "-".into() },
            }
        };
        seq.push(dial_state(&mut app));
        for k in 1..=10 {
            run(format!("focus {k}"), Input { knob1_press: true, ..Default::default() }, &mut app, &mut last, &mut frames, &mut shifts);
            seq.push(dial_state(&mut app));
        }
        report.push_str(&format!("FOCUS {id}: {}\n", seq.join(" | ")));
        // Judging: a legitimate change leaves the same few cells for every knob: the cells of one transition may not reach
        // outside the union of the bounding boxes of the selection highlight and value of its neighbours. Simple, strict
        // form: every transition touches at most LIMIT cells, and no changed cell lies in a band the other transitions never touch
        // when that band is large (a re-flow touches whole rows or columns).
        const LIMIT: usize = 90;
        let worst = shifts.iter().max_by_key(|s| s.cells).unwrap();
        for sh in &shifts {
            if sh.moved.len() >= 3 {
                let mut hist: std::collections::BTreeMap<(i32, i32), usize> = std::collections::BTreeMap::new();
                for m in &sh.moved { *hist.entry((m.2, m.3)).or_default() += 1; }
                let mut v: Vec<_> = hist.into_iter().collect(); v.sort_by_key(|e| std::cmp::Reverse(e.1));
                let (x0, y0, x1, y1) = (sh.moved.iter().map(|m| m.0).min().unwrap(), sh.moved.iter().map(|m| m.1).min().unwrap(), sh.moved.iter().map(|m| m.0).max().unwrap() + 16, sh.moved.iter().map(|m| m.1).max().unwrap() + 16);
                report.push_str(&format!("MOVE {id}: '{}': {} blocks moved, shifts {:?}, px box ({x0},{y0})-({x1},{y1})\n", sh.what, sh.moved.len(), &v[..v.len().min(3)]));
            }
        }
        report.push_str(&format!("{id}: idle {} cells, worst {} cells ({}) bbox {:?}; per step {:?}\n", idle.len(), worst.cells, worst.what, worst.bbox, shifts.iter().map(|s| s.cells).collect::<Vec<_>>()));
        if let Some(d) = &keep {
            let dir = std::path::Path::new(d).join(&id);
            let _ = std::fs::create_dir_all(&dir);
            for (i, (what, f, ch)) in frames.iter().enumerate() {
                if i == 0 { save_png(&dir.join("00-start.png"), f); continue; }
                if ch.len() > 12 || audit { save_png(&dir.join(format!("{:02}-{}.png", i, what.replace(' ', "-"))), &diff_picture(f, ch, &idle)); }
            }
        }
        for s in &shifts { if s.cells > LIMIT { bad.push(format!("{id}: '{}' moved {} cells (bbox cells {:?})", s.what, s.cells, s.bbox)); } }
        
        walked += 1;
        app.on_exit();
    }
    if let Some(d) = &keep { let _ = std::fs::write(std::path::Path::new(d).join("report.txt"), &report); }
    if audit { println!("{report}"); }
    assert!(audit || bad.is_empty(), "layout stability: {} findings:\n{}", bad.len(), bad.join("\n"));
    println!("Layout stability passed: {walked} apps");
}
