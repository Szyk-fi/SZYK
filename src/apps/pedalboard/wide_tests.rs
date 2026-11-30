//! PEDALBOARD on the wide canvas: every control is on a panel, the touch map is sound, a finger sets what it touches, the
//! sound is the same with or without the picture. Pictures: `PEDALBOARD_PICS=<dir>` writes real 800 x 432 PNGs.

use super::wide::*;
use super::*;
use super::board_view as bv;
use crate::ui_kit::wide_kit::{audit, Kind as WKind, Wd};
use std::sync::atomic::AtomicUsize;

static M: AtomicUsize = AtomicUsize::new(0);

fn fresh() -> PedalboardApp {
    let dir = std::env::temp_dir().join(format!("pedalboard-wide-{}-{}", std::process::id(), M.fetch_add(1, Ordering::Relaxed)));
    let mut a = PedalboardApp::new(Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()), dir);
    a.sh.demo.store(true, Ordering::Relaxed);
    a.recall(0);
    a.ui.view = View::Board;
    a
}

fn wide_app() -> PedalboardApp {
    let mut a = fresh();
    a.wide_on = true;
    a
}

fn first_pedal(a: &PedalboardApp) -> usize {
    (0..SLOTS).find(|s| a.kind(*s) != EMPTY).expect("a scene with a pedal")
}

fn view_of_panel(panel: usize) -> i32 {
    SPEC.rest_offset(panel, 800) as i32
}

fn panel_of(w: &Wd<WAct>) -> usize {
    if w.fixed {
        0
    } else {
        ((w.r.x + 48) as f32 / 720.0).floor() as usize
    }
}

fn lit(px: &[u8]) -> usize {
    px.chunks_exact(4).filter(|p| p[0] > 24 || p[1] > 24 || p[2] > 24).count()
}

fn press(a: &mut PedalboardApp, w: &Wd<WAct>, frac: f32) {
    let view = view_of_panel(panel_of(w)) as f32;
    let (cx, cy) = w.r.center();
    let cx = w.r.x as f32 + w.r.w as f32 * frac + if frac == 0.5 { cx - (w.r.x as f32 + w.r.w as f32 * 0.5) } else { 0.0 };
    let x = if w.fixed { cx } else { cx - view };
    if frac == 0.5 {
        a.pointer_wide(x, cy, view);
    } else {
        // a press on a slider only selects it: land at the left end and draw the finger out to `frac`, so the
        // value moves up by about `frac` of the track from where it was
        let x0 = x - w.r.w as f32 * frac + 1.0;
        a.pointer_wide(x0, cy, view);
        a.pointer_wide(x, cy, view);
    }
    a.pointer_wide(-1.0, -1.0, view);
}

fn find(a: &PedalboardApp, act: WAct) -> Wd<WAct> {
    a.wide_ws().into_iter().find(|w| w.act == Some(act)).unwrap_or_else(|| panic!("no key for {act:?}"))
}

/// A drawn surface (the strip, the board, a dial, the footswitch).
fn surf(a: &PedalboardApp, id: usize) -> Wd<WAct> {
    a.wide_ws().into_iter().find(|w| matches!(w.kind, WKind::Custom { id: i, touch: true } if i == id)).unwrap_or_else(|| panic!("no surface {id}"))
}

/// A finger down at (fx, fy) of the widget, dragged to (tx, ty), and up. Fractions of its rectangle.
fn touch(a: &mut PedalboardApp, w: &Wd<WAct>, from: (f32, f32), to: (f32, f32)) {
    let view = view_of_panel(panel_of(w)) as f32;
    let at = |(fx, fy): (f32, f32)| (w.r.x as f32 + w.r.w as f32 * fx - view, w.r.y as f32 + w.r.h as f32 * fy);
    let (x, y) = at(from);
    a.pointer_wide(x, y, view);
    let (x, y) = at(to);
    a.pointer_wide(x, y, view);
    a.pointer_wide(-1.0, -1.0, view);
}

fn slider(a: &PedalboardApp, id: usize) -> Wd<WAct> {
    a.wide_ws().into_iter().find(|w| matches!(w.kind, WKind::Slider { id: i, .. } if i == id)).unwrap_or_else(|| panic!("no slider {id}"))
}

#[test]
fn the_touch_map_is_sound() {
    let mut a = wide_app();
    let s = first_pedal(&a);
    a.ui.slot = s;
    for scroll in [0usize, 1, 4, 99] {
        a.ui.edit_scroll = scroll;
        for cat in 0..picker::NFILT {
            a.ui.cat = cat;
            a.ui.pick = 0;
            let bad = audit(&a.wide_ws(), SPEC.count());
            assert!(bad.is_empty(), "scroll {scroll} cat {cat}: {bad:#?}");
        }
    }
    // a source on every control, an empty slot, scene saving, the other lane
    for i in 0..MAXP {
        a.sh.slots[s].src[i].store(1, Ordering::Relaxed);
    }
    a.ui.edit_scroll = 0;
    let bad = audit(&a.wide_ws(), SPEC.count());
    assert!(bad.is_empty(), "{bad:#?}");
    a.ui.slot = (0..SLOTS).find(|q| a.kind(*q) == EMPTY).unwrap_or(9);
    a.ui.scene_save = true;
    a.sh.slots[a.ui.slot].kind.store(EMPTY, Ordering::Relaxed);
    let bad = audit(&a.wide_ws(), SPEC.count());
    assert!(bad.is_empty(), "{bad:#?}");
}

#[test]
fn every_control_is_on_a_panel() {
    let mut a = wide_app();
    let s = first_pedal(&a);
    a.ui.slot = s;
    let def = a.def(s).unwrap();
    let ids: Vec<usize> = a.wide_ws().iter().filter_map(|w| if let WKind::Slider { id, .. } = w.kind { Some(id) } else { None }).collect();
    let dials = bv::dial_ctls(def);
    let n = dials.len();
    for i in Ui::items(def) {
        let on_face = dials.contains(&i) && a.wide_ws().iter().any(|w| matches!(w.kind, WKind::Custom { id, touch: true } if id == bv::dial_id(n, i)));
        assert!(on_face || ids.contains(&i), "face control {i} is neither a dial nor a slider");
    }
    // the hidden layer: every row of EDIT turns up on some page
    let rows = Ui::edit_rows(def);
    let mut seen = Vec::new();
    for page in 0..=rows.len() / EDIT_ROWS {
        a.ui.edit_scroll = page * EDIT_ROWS;
        for w in a.wide_ws() {
            if let WKind::Slider { id, .. } = w.kind {
                if id <= RAMP && !seen.contains(&id) {
                    seen.push(id);
                }
            }
        }
    }
    for r in rows {
        assert!(seen.contains(&r), "edit row {r} is on no page");
    }
    for id in [S_IN, S_OUT, S_TEMPO, S_WET, S_BAL, S_WIDTH, S_PAN] {
        assert!(ids.contains(&id), "no slider {id}");
    }
    let ws = a.wide_ws();
    let mut acts = vec![Act::Boards, Act::Mute, Act::Tap, Act::Parallel(true), Act::Parallel(false), Act::CycleInput, Act::Split(true), Act::Split(false), Act::Prev, Act::Next, Act::Edit, Act::Swap, Act::Clear, Act::Back, Act::SceneMode(true), Act::SceneMode(false), Act::Source(true), Act::Source(false), Act::Bass, Act::Replay, Act::Page(1), Act::Page(-1), Act::Letter(1), Act::Letter(-1), Act::Foot(s)];
    acts.extend((0..SCENES).flat_map(|i| [Act::SceneQuick(i), Act::Scene(i)]));
    acts.extend((0..3).map(Act::OutMode));
    acts.extend((0..picker::NFILT).map(|i| Act::Cat(picker::ORDER[i])));
    acts.extend((0..picker::PER_PAGE).flat_map(|j| [Act::Pick(j), Act::Fav(j)]));
    for act in acts {
        assert!(ws.iter().any(|w| w.act == Some(WAct::Ui(act))), "no key for {act:?}");
    }
    for id in [bv::C_STRIP, bv::C_BOARD, bv::C_FOOT] {
        assert!(ws.iter().any(|w| matches!(w.kind, WKind::Custom { id: i, touch: true } if i == id)), "no surface {id}");
    }
    for act in [WAct::Move(-1), WAct::Move(1), WAct::A4(-1), WAct::A4(1), WAct::Scroll(-1), WAct::Scroll(1)] {
        assert!(ws.iter().any(|w| w.act == Some(act)), "no key for {act:?}");
    }
}

#[test]
fn every_panel_paints_and_differs() {
    let mut a = wide_app();
    a.pitch = Some(Pitch { hz: 110.0, note: 9, cents: -8.0, midi: 45 });
    a.cents = -8.0;
    let mut seen: Vec<Vec<u8>> = Vec::new();
    for p in 0..SPEC.count() {
        let px = a.paint_wide(view_of_panel(p));
        assert_eq!(px.len(), 800 * 432 * 4);
        assert!(lit(&px) > 9_000, "panel {p} is nearly empty ({})", lit(&px));
        assert!(!seen.contains(&px), "panel {p} repeats another");
        seen.push(px);
    }
}

#[test]
fn a_finger_sets_the_sliders() {
    let mut a = wide_app();
    let s = first_pedal(&a);
    a.ui.slot = s;
    // the board's own, near the right end of the track
    for (id, read) in [
        (S_IN, (|a: &PedalboardApp| a.sh.in_norm.get()) as fn(&PedalboardApp) -> f32),
        (S_OUT, |a| a.sh.out_norm.get()),
        (S_WET, |a| a.sh.wet.get()),
        (S_WIDTH, |a| a.sh.width.get()),
        (S_PAN, |a| a.sh.pan.get()),
    ] {
        let w = slider(&a, id);
        press(&mut a, &w, 0.92);
        assert!(read(&a) > 0.8, "slider {id} read {}", read(&a));
    }
    let w = slider(&a, S_TEMPO);
    press(&mut a, &w, 0.92);
    assert!(a.sh.bpm.get() > 240.0, "tempo {}", a.sh.bpm.get());
    // a dial of the pedal: a finger drawn up turns it up, down turns it down
    let def = a.def(s).unwrap();
    let n = bv::dial_ctls(def).len();
    let i = *bv::dial_ctls(def).iter().find(|i| Ui::ctl_switch(def, **i).is_none()).expect("a dial");
    a.sh.slots[s].set_pos(i, 0.0);
    let w = surf(&a, bv::dial_id(n, i));
    touch(&mut a, &w, (0.5, 0.95), (0.5, 0.05));
    assert!(a.sh.slots[s].pos(i) > 0.7, "dial {i} read {}", a.sh.slots[s].pos(i));
    touch(&mut a, &w, (0.5, 0.05), (0.5, 0.95));
    assert!(a.sh.slots[s].pos(i) < 0.2, "dial {i} read {}", a.sh.slots[s].pos(i));
    // far to the side it is finer: the same stroke moves it a quarter as far
    a.sh.slots[s].set_pos(i, 0.0);
    touch(&mut a, &w, (0.05, 0.95), (0.95, 0.05));
    let fine = a.sh.slots[s].pos(i);
    assert!(fine > 0.05 && fine < 0.5, "fine stroke moved it {fine}");
    // a switch: a tap takes it to the next position, and wraps at the end
    if let Some(sw) = bv::dial_ctls(def).into_iter().find(|i| Ui::ctl_switch(def, *i).is_some()) {
        let steps = Ui::ctl_switch(def, sw).unwrap() as i32;
        a.sh.slots[s].set_pos(sw, 0.0);
        let w = surf(&a, bv::dial_id(n, sw));
        for k in 1..=steps {
            touch(&mut a, &w, (0.5, 0.5), (0.5, 0.5));
            let cur = (a.sh.slots[s].pos(sw) * (steps - 1) as f32).round() as i32;
            assert_eq!(cur, k % steps, "switch {sw} after {k} taps");
        }
    }
}

#[test]
fn the_strip_and_the_board_answer_a_finger() {
    let mut a = wide_app();
    let s = first_pedal(&a);
    a.ui.slot = s;
    let pos = a.pos_of(s);
    // tap a pedal on the strip: it is the one worked on
    let strip = surf(&a, bv::C_STRIP);
    let other = (0..SLOTS).find(|p| *p != pos && a.kind(a.slot_at(*p)) != EMPTY).expect("two pedals");
    let fx = |p: usize| (bv::strip_x(p) + bv::TILE_W / 2) as f32 / 704.0;
    touch(&mut a, &strip, (fx(other), 0.5), (fx(other), 0.5));
    assert_eq!(a.ui.slot, a.slot_at(other));
    assert_eq!(a.ui.view, View::Face);
    // drag one along the strip: it moves in the chain
    let slot = a.slot_at(other);
    let to = if other + 1 < SLOTS { other + 1 } else { other - 1 };
    touch(&mut a, &strip, (fx(other), 0.5), (fx(to), 0.5));
    assert_eq!(a.pos_of(slot), to);
    // a footswitch tap on the board toggles it; a tap on the body opens it
    let board = surf(&a, bv::C_BOARD);
    let p = a.pos_of(slot);
    let (bx, by) = bv::board_rect(p);
    let before = a.sh.slots[slot].bypass.load(Ordering::Relaxed);
    touch(&mut a, &board, ((bx + 60) as f32 / 704.0, (by + bv::BT_H - 20) as f32 / bv::BOARD_H as f32), ((bx + 60) as f32 / 704.0, (by + bv::BT_H - 20) as f32 / bv::BOARD_H as f32));
    assert_ne!(a.sh.slots[slot].bypass.load(Ordering::Relaxed), before);
    a.ui.view = View::Board;
    a.ui.slot = s;
    touch(&mut a, &board, ((bx + 60) as f32 / 704.0, (by + 12) as f32 / bv::BOARD_H as f32), ((bx + 60) as f32 / 704.0, (by + 12) as f32 / bv::BOARD_H as f32));
    assert_eq!(a.ui.slot, slot);
    assert_eq!(a.ui.view, View::Face);
    // drag a tile to the other row
    let from = a.pos_of(slot);
    let dest = (from + 5) % SLOTS;
    let (fx0, fy0) = bv::board_rect(from);
    let (dx, dy) = bv::board_rect(dest);
    touch(&mut a, &board, ((fx0 + 60) as f32 / 704.0, (fy0 + 12) as f32 / bv::BOARD_H as f32), ((dx + bv::BT_W / 2) as f32 / 704.0, (dy + bv::BT_H / 2) as f32 / bv::BOARD_H as f32));
    assert_eq!(a.pos_of(slot), dest);
    // the footswitch on the PEDAL panel
    let foot = surf(&a, bv::C_FOOT);
    let before = a.sh.slots[slot].bypass.load(Ordering::Relaxed);
    touch(&mut a, &foot, (0.8, 0.5), (0.8, 0.5));
    assert_ne!(a.sh.slots[slot].bypass.load(Ordering::Relaxed), before);
}

#[test]
fn buttons_do_their_job() {
    let mut a = wide_app();
    let s = first_pedal(&a);
    a.ui.slot = s;
    // the footswitch
    let before = a.sh.slots[s].bypass.load(Ordering::Relaxed);
    let w = find(&a, WAct::Ui(Act::Foot(s)));
    press(&mut a, &w, 0.5);
    assert_ne!(a.sh.slots[s].bypass.load(Ordering::Relaxed), before);
    // MUTE in the header
    let w = find(&a, WAct::Ui(Act::Mute));
    press(&mut a, &w, 0.5);
    assert!(a.sh.mute.load(Ordering::Relaxed));
    // a pedal opens and the PEDAL panel comes into view
    let pos = a.pos_of(s);
    a.ui.view = View::Board;
    a.wide_act(WAct::Ui(Act::Tile(pos)));
    assert_eq!(a.ui.view, View::Face);
    assert_eq!(a.ui.slot, s);
    assert_eq!(a.core.take_focus(), Some(P_PEDAL));
    // MOVE > pushes it one place along the chain
    let w = find(&a, WAct::Move(1));
    press(&mut a, &w, 0.5);
    assert_eq!(a.pos_of(s), (pos + 1).min(SLOTS - 1));
    // EDIT opens the hidden layer, DONE returns
    let w = find(&a, WAct::Ui(Act::Edit));
    press(&mut a, &w, 0.5);
    assert_eq!(a.ui.view, View::Edit);
    // PG DN moves the rows (when there are more than a page of them)
    let n = Ui::edit_rows(a.def(s).unwrap()).len();
    let w = find(&a, WAct::Scroll(1));
    press(&mut a, &w, 0.5);
    assert_eq!(a.ui.edit_scroll, if n > EDIT_ROWS { EDIT_ROWS.min(n - EDIT_ROWS) } else { 0 });
    // a scene from the strip
    let w = find(&a, WAct::Ui(Act::SceneQuick(1)));
    press(&mut a, &w, 0.5);
    assert_eq!(a.cur_scene, Some(1));
    // the reference pitch
    let w = find(&a, WAct::A4(1));
    press(&mut a, &w, 0.5);
    assert_eq!(a.a4, 441.0);
    // the board's name chip asks for the preset sheet
    let w = find(&a, WAct::Ui(Act::Boards));
    press(&mut a, &w, 0.5);
    assert!(a.take_preset_request());
}

#[test]
fn r1_swipes_and_the_layout_row() {
    let mut a = wide_app();
    let mut input = Input::default();
    input.shoulder_press[1] = true;
    a.tick(&input);
    // the view follows the panel once it has arrived
    for _ in 0..90 {
        a.tick(&Input::default());
    }
    // (the shell does the scrolling, so here the panels and the views are checked against each other)
    for p in 0..SPEC.count() {
        assert_eq!(panel_of_view(view_of(p)), p);
    }
    // the settings rows: Layout, then the four pan rows, equal in number to their shapes
    let rows = a.slint_rows();
    assert_eq!(rows.len(), a.slint_row_shapes().len());
    assert_eq!(rows[rows.len() - 5].0, "Layout");
    assert_eq!(rows[rows.len() - 5].1, "Wide");
    let at = rows.len() - 5;
    a.adjust_setting(at, 1);
    assert!(!a.wide_on);
    assert_eq!(a.slint_rows()[at].1, "Classic");
    let saved = a.instance_params();
    a.adjust_setting(at, 1);
    assert!(a.wide_on);
    a.restore_params(&saved);
    assert!(!a.wide_on);
}

#[test]
fn the_wide_picture_leaves_the_sound_alone() {
    let run = |paint: bool| -> Vec<f32> {
        let mut a = wide_app();
        let mut p = a.audio_processor().unwrap();
        let mut out = Vec::new();
        let mut buf = vec![0.0f32; 1024];
        for k in 0..40 {
            if paint {
                let _ = a.paint_wide(view_of_panel(k % SPEC.count()));
                a.tick(&Input::default());
            }
            buf.fill(0.0);
            p.process(&mut buf, 2, 48_000.0);
            out.extend(buf.iter().copied());
        }
        out
    };
    let (x, y) = (run(false), run(true));
    assert!(x.iter().any(|v| v.abs() > 0.01), "the board is silent");
    assert_eq!(x, y);
}

#[test]
fn classic_is_still_the_default_of_new() {
    let a = fresh();
    assert!(!a.wide_on);
    assert!(a.wide().is_none());
}

#[test]
fn pictures() {
    let Ok(dir) = std::env::var("PEDALBOARD_PICS") else { return };
    let mut a = wide_app();
    let mut p = a.audio_processor().unwrap();
    let s = first_pedal(&a);
    a.ui.slot = s;
    // a source on the first control so the other end shows
    let def = a.def(s).unwrap();
    let first = Ui::edit_rows(def)[0];
    a.sh.slots[s].src[first].store(1, Ordering::Relaxed);
    a.pitch = Some(Pitch { hz: 110.0, note: 9, cents: -8.0, midi: 45 });
    a.cents = -8.0;
    a.ui.cat = 3;
    let names = ["board", "pedal", "edit", "add", "scenes", "setup", "tuner"];
    std::fs::create_dir_all(&dir).unwrap();
    let write = |px: &[u8], file: String| {
        let f = std::fs::File::create(std::path::Path::new(&dir).join(file)).unwrap();
        let mut enc = png::Encoder::new(std::io::BufWriter::new(f), 800, 432);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header().unwrap().write_image_data(px).unwrap();
    };
    let mut buf = vec![0.0f32; 1024];
    for (i, name) in names.iter().enumerate() {
        for _ in 0..30 {
            buf.fill(0.0);
            p.process(&mut buf, 2, 48_000.0);
            let _ = a.paint_wide(view_of_panel(i));
        }
        let px = a.paint_wide(view_of_panel(i));
        write(&px, format!("pedalboard-{:02}-{name}.png", i + 1));
    }
    // the pedal panel in each family's enclosure, the first pedal of the family in the slot
    for cat in super::defs::Cat::ALL {
        let Some(di) = all().iter().position(|d| d.cat == cat) else { continue };
        a.sh.load(s, di, true);
        a.sh.slots[s].bypass.store(false, Ordering::Relaxed);
        a.ui.ctl = Ui::items(all()[di])[0];
        let px = a.paint_wide(view_of_panel(P_PEDAL));
        write(&px, format!("pedalboard-family-{}.png", cat.name().to_lowercase().replace(' ', "-").replace('&', "and")));
    }
}
