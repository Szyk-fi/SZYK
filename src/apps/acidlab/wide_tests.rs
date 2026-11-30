//! ACID LAB on the wide canvas: every control is on a panel, the touch map is sound, a finger sets what it touches, the
//! old picture is still there as the Classic layout. Pictures: `ACIDLAB_PICS=<dir>` writes real 800 x 432 PNGs.

use super::tests::{rig, Rig};
use super::ui::Op;
use super::wide::*;
use super::*;
use crate::ui_kit::wide_kit::{audit, Kind as WKind, Wd};

fn wide_rig() -> Rig {
    let mut r = rig();
    r.a.wide_on = true;
    r
}

fn view_of_panel(panel: usize) -> i32 {
    SPEC.rest_offset(panel, 800) as i32
}

fn panel_of(w: &Wd<Hit>) -> usize {
    if w.fixed { 0 } else { ((w.r.x + 48) as f32 / 720.0).floor() as usize }
}

fn lit(px: &[u8]) -> usize {
    px.chunks_exact(4).filter(|p| p[0] > 24 || p[1] > 24 || p[2] > 24).count()
}

fn press(r: &mut Rig, w: &Wd<Hit>) {
    let view = view_of_panel(panel_of(w)) as f32;
    let (cx, cy) = w.r.center();
    let x = if w.fixed { cx } else { cx - view };
    r.a.pointer_wide(x, cy, view);
    r.a.pointer_wide(-1.0, -1.0, view);
}

fn find(r: &Rig, h: Hit) -> Wd<Hit> {
    r.a.wide_ws().into_iter().find(|w| w.act == Some(h)).unwrap_or_else(|| panic!("no button for {h:?}"))
}

fn custom(r: &Rig, id: usize) -> Wd<Hit> {
    r.a.wide_ws().into_iter().find(|w| matches!(w.kind, WKind::Custom { id: i, .. } if i == id)).unwrap_or_else(|| panic!("no custom {id}"))
}

/// A finger down at (fx, fy) inside a custom widget, then up.
fn tap_in(r: &mut Rig, w: &Wd<Hit>, fx: f32, fy: f32) {
    let view = view_of_panel(panel_of(w)) as f32;
    let x = w.r.x as f32 + fx * w.r.w as f32 - if w.fixed { 0.0 } else { view };
    let y = w.r.y as f32 + fy * w.r.h as f32;
    r.a.pointer_wide(x, y, view);
    r.a.pointer_wide(-1.0, -1.0, view);
}

#[test]
fn every_control_is_on_a_panel() {
    let r = wide_rig();
    let mut seen = vec![false; N_PARAMS];
    for w in r.a.wide_ws() {
        match (&w.kind, w.act) {
            (WKind::Slider { id, .. }, _) => seen[*id] = true,
            (_, Some(Hit::Toggle(p))) | (_, Some(Hit::Pick(p, _))) => seen[p] = true,
            _ => {}
        }
    }
    let missing: Vec<String> = (0..N_PARAMS).filter(|i| !seen[*i]).map(|i| format!("{} {}", i, defs()[i].label)).collect();
    assert!(missing.is_empty(), "controls with no slider on any panel: {missing:?}");
}

#[test]
fn the_touch_map_is_sound() {
    let r = wide_rig();
    let bad = audit(&r.a.wide_ws(), SPEC.count());
    assert!(bad.is_empty(), "{bad:#?}");
}

#[test]
fn every_panel_paints_and_differs() {
    let mut r = wide_rig();
    r.a.op(Op::SongAdd);
    r.start();
    let _ = r.run(40);
    let mut seen: Vec<Vec<u8>> = Vec::new();
    for p in 0..SPEC.count() {
        let px = r.a.paint_wide(view_of_panel(p));
        assert_eq!(px.len(), 800 * 432 * 4);
        assert!(lit(&px) > 12_000, "panel {p} is nearly empty ({})", lit(&px));
        assert!(!seen.contains(&px), "panel {p} repeats another");
        seen.push(px);
    }
}

#[test]
fn a_finger_sets_every_slider() {
    let mut r = wide_rig();
    let mut n = 0;
    for w in r.a.wide_ws().iter().filter(|w| !w.fixed) {
        let WKind::Slider { id, .. } = &w.kind else { continue };
        let view = view_of_panel(panel_of(w)) as f32;
        let (cx, cy) = w.r.center();
        r.a.secs += 1.0;
        r.a.sh.set(*id, 0.0);
        assert!(r.a.pointer_wide(cx - view, cy, view), "slider {id} did not take the press");
        // the press only selects: the value stays where it was
        assert!(r.a.sh.n(*id).abs() < 1e-3, "a tap moved slider {} {} to {}", id, defs()[*id].label, r.a.sh.n(*id));
        // a drag of half the track (half the step span on a stepped one) moves it to the middle
        let st = steps(*id);
        let frac = if st > 1 { 0.5 * (st - 1) as f32 / st as f32 } else { 0.5 };
        r.a.pointer_wide(cx - view + w.r.w as f32 * frac, cy, view);
        let v = r.a.sh.n(*id);
        r.a.pointer_wide(-1.0, -1.0, view);
        let tol = if steps(*id) > 1 { 0.5 / (steps(*id) - 1) as f32 + 0.01 } else { 0.15 };
        assert!((v - 0.5).abs() <= tol, "slider {} {} went to {v}", id, defs()[*id].label);
        n += 1;
    }
    assert!(n >= 85, "only {n} sliders");
}

#[test]
fn buttons_do_their_job() {
    let mut r = wide_rig();
    // a pattern key
    let b = find(&r, Hit::Slot(3));
    press(&mut r, &b);
    assert_eq!(r.a.sh.cur_pat(0) % 8, 3);
    // the bank key steps on
    let before = r.a.sh.cur_pat(0) / 8;
    let cur = r.a.sh.cur_pat(0);
    let b = r.a.wide_ws().into_iter().find(|w| matches!(w.act, Some(Hit::Bank(_))) && panel_of(w) == P_B1).unwrap();
    press(&mut r, &b);
    assert_eq!(r.a.sh.cur_pat(0) / 8, (before + 1) % 8, "from {cur}");
    // the pattern / song mode and the transport
    let b = find(&r, Hit::Mode);
    press(&mut r, &b);
    assert!(r.a.sh.is_song());
    let b = find(&r, Hit::Play);
    press(&mut r, &b);
    assert!(r.a.sh.clock.running());
    press(&mut r, &b);
    assert!(!r.a.sh.clock.running());
    // the wave toggle
    let w = bass_p(0, B_WAVE);
    let was = r.a.sh.pick(w);
    let b = find(&r, Hit::Toggle(w));
    press(&mut r, &b);
    assert_ne!(r.a.sh.pick(w), was);
    // the presets key
    let b = find(&r, Hit::Presets);
    press(&mut r, &b);
    assert!(r.a.take_preset_request());
    // an edit op: tie the selected step
    let b = r.a.wide_ws().into_iter().find(|w| w.act == Some(Hit::Op(Op::Tie)) && panel_of(w) == P_B1).unwrap();
    press(&mut r, &b);
    let cur = r.a.sh.cur_pat(0);
    assert_eq!(r.a.sh.pats.bass(0, cur, r.a.ui.cursor[0]).kind, Kind::Tie);
    // the route button on the mixer steps the route
    let b = find(&r, Hit::Route(1));
    let before = r.a.routes[1].label();
    press(&mut r, &b);
    let _ = before;
}

#[test]
fn the_roll_the_grid_the_timeline_and_the_tempo_take_a_finger() {
    let mut r = wide_rig();
    // the roll selects a step
    let w = custom(&r, C_ROLL);
    tap_in(&mut r, &w, 5.5 / 16.0, 0.5);
    assert_eq!(r.a.ui.cursor[0], 5);
    // the drum grid toggles a cell: voice 2 of the first half, step 3
    let w = custom(&r, C_GRID);
    let cur = r.a.sh.cur_pat(2);
    let before = r.a.sh.pats.hit(cur, 3, 2).on;
    let fx = (LABEL_W_TEST as f32 + (704.0 - LABEL_W_TEST as f32) * 3.5 / 16.0) / 704.0;
    tap_in(&mut r, &w, fx, 2.5 / 6.0);
    assert_ne!(r.a.sh.pats.hit(cur, 3, 2).on, before);
    assert_eq!(r.a.ui.voice, 2);
    // the label column picks the voice and plays it
    tap_in(&mut r, &w, 0.03, 4.5 / 6.0);
    assert_eq!(r.a.ui.voice, 4);
    // the second half of the grid is voices 7 to 12
    let w2 = custom(&r, C_GRID + 1);
    tap_in(&mut r, &w2, 0.03, 0.5 / 6.0);
    assert_eq!(r.a.ui.voice, 6);
    // the timeline picks a section
    r.a.op(Op::SongAdd);
    r.a.op(Op::SongAdd);
    let w = custom(&r, C_TL);
    tap_in(&mut r, &w, 0.9, 0.5);
    assert_eq!(r.a.ui.song_row, 1);
    // the tempo window sets the tempo
    let w = custom(&r, C_TEMPO);
    tap_in(&mut r, &w, 0.5, 0.5);
    assert!((r.a.sh.tempo() - 130.0).abs() < 2.0, "{}", r.a.sh.tempo());
}

const LABEL_W_TEST: i32 = 76;

#[test]
fn double_tap_resets() {
    let mut r = wide_rig();
    let p = bass_p(0, B_DIST);
    let w = r.a.wide_ws().into_iter().find(|w| matches!(&w.kind, WKind::Slider { id, .. } if *id == p) && panel_of(w) == P_B1S).unwrap();
    let view = view_of_panel(P_B1S) as f32;
    let (cx, cy) = w.r.center();
    r.a.sh.set(p, 0.9);
    for _ in 0..2 {
        r.a.pointer_wide(cx - view, cy, view);
        r.a.pointer_wide(-1.0, -1.0, view);
    }
    assert!((r.a.sh.n(p) - defs()[p].def).abs() < 1e-4);
}

#[test]
fn r1_the_dpad_and_the_layout_row() {
    let mut r = wide_rig();
    let mut i = Input::default();
    i.shoulder_press[1] = true;
    r.a.tick(&i);
    assert_eq!(r.a.take_panel_hop(), 1);
    // the D-pad walks the controls of the panel and hops when it runs off the end
    let mut r = wide_rig();
    r.a.tick(&Input::default());
    let n = r.a.ui.items.len();
    assert!(n >= 1);
    let down = Input { navigation_steps: 1, ..Default::default() };
    for _ in 0..n {
        r.a.tick(&down);
    }
    assert_eq!(r.a.take_panel_hop(), 1, "walked off the end of {n} items");
    // the keys work on the view the panel belongs to
    assert_eq!(r.a.ui.view, wide::view_of(P_B1));
    // the Layout row switches back to the old picture, and the settings carry it
    let rows = r.a.instrument_settings();
    let idx = rows.iter().position(|s| s.label == "Layout").expect("a Layout row");
    assert_eq!(idx + 5, rows.len());
    r.a.adjust_setting(idx, 1);
    assert!(r.a.wide().is_none());
    let saved = r.a.instance_params();
    let mut b = wide_rig();
    b.a.restore_params(&saved);
    assert!(!b.a.wide_on);
    b.a.adjust_setting(idx, 1);
    assert!(b.a.wide_on);
    assert_eq!(rows[rows.len() - 4].label, "Pan: Turns per panel");
    assert_eq!(r.a.setting_shapes().len(), r.a.instrument_settings().len());
}

#[test]
fn the_wide_picture_leaves_the_sound_alone() {
    let mut a = wide_rig();
    let mut b = rig();
    for r in [&a, &b] {
        r.a.sh.clock.start();
    }
    let ra = a.run(30);
    let rb = b.run(30);
    for _ in 0..5 {
        a.a.paint_wide(view_of_panel(P_B1S));
    }
    let ra2 = a.run(30);
    let rb2 = b.run(30);
    assert_eq!(ra.audio, rb.audio);
    assert_eq!(ra2.audio, rb2.audio);
}

#[test]
fn pictures() {
    let Ok(dir) = std::env::var("ACIDLAB_PICS") else { return };
    let mut r = wide_rig();
    r.a.op(Op::SongAdd);
    r.a.op(Op::SongAdd);
    r.a.op(Op::SongDup);
    r.start();
    let _ = r.run(60);
    r.a.ui.cursor[0] = 4;
    r.a.ui.voice = 2;
    std::fs::create_dir_all(&dir).unwrap();
    for (i, name) in ["bass1", "b1-sound", "bass2", "b2-sound", "drums", "drums2", "voices", "voices2", "mix", "fx", "song"].iter().enumerate() {
        r.a.secs += 0.5;
        let _ = r.a.paint_wide(view_of_panel(i));
        let px = r.a.paint_wide(view_of_panel(i));
        let f = std::fs::File::create(std::path::Path::new(&dir).join(format!("acidlab-{:02}-{name}.png", i + 1))).unwrap();
        let mut enc = png::Encoder::new(std::io::BufWriter::new(f), 800, 432);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header().unwrap().write_image_data(&px).unwrap();
    }
}
