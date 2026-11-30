//! POMPLEMOUSE on the wide canvas: every control is on a panel, the touch map is sound, a finger sets what it touches, the
//! old picture is still there as the Classic layout. Pictures: `POMPLE_PICS=<dir>` writes real 800 x 432 PNGs.

use super::tests::{rig, Rig};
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
    if w.fixed {
        0
    } else {
        ((w.r.x + 48) as f32 / 720.0).floor() as usize
    }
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

fn slider_ids(r: &Rig) -> Vec<usize> {
    r.a.wide_ws()
        .iter()
        .filter_map(|w| match w.kind {
            WKind::Slider { id, .. } => Some(id),
            _ => None,
        })
        .collect()
}

#[test]
fn every_control_is_on_a_panel() {
    let mut r = wide_rig();
    let ids = slider_ids(&r);
    for p in 0..PAT_NOTE {
        if p == SC_CUR || p == G_MODEL_A || p == G_MODEL_B {
            continue;
        }
        assert!(ids.contains(&p), "control {} {} has no slider", p, defs()[p].label);
    }
    // the model, the scene and the step controls are buttons
    let ws = r.a.wide_ws();
    for i in 0..N_MODELS {
        assert!(ws.iter().any(|w| w.act == Some(Hit::Model(i))), "no key for model {i}");
    }
    for i in 0..SCENES {
        assert!(ws.iter().any(|w| w.act == Some(Hit::Scene(i))), "no key for scene {i}");
    }
    for op in [StepOp::NoteDn, StepOp::NoteUp, StepOp::OctDn, StepOp::OctUp, StepOp::On, StepOp::Accent, StepOp::Slide, StepOp::Tie, StepOp::Ratchet, StepOp::Clear] {
        assert!(ws.iter().any(|w| w.act == Some(Hit::Op(op))), "no key for {op:?}");
    }
    assert!(ws.iter().any(|w| w.act == Some(Hit::Store)));
    assert!(ws.iter().any(|w| w.act == Some(Hit::Edit(0))) && ws.iter().any(|w| w.act == Some(Hit::Edit(1))));
    // every slot of every model, on both layers
    for m in 0..N_MODELS {
        for l in 0..2 {
            r.a.pick_model(l, m);
            let ids = slider_ids(&r);
            for s in 0..MODELS[m].spec.len().min(NP) {
                assert!(ids.contains(&panel(l, s)), "model {} layer {l} slot {s} has no slider", MODELS[m].name);
            }
        }
    }
    // the lanes and the steps take a finger everywhere
    for half in 0..2 {
        for row in 0..5 {
            for s in 0..16 {
                let fx = (LABEL_W_TEST as f32 + (704.0 - LABEL_W_TEST as f32) * (s as f32 + 0.5) / 16.0) / 704.0;
                let fy = (row as f32 + 0.5) / 5.0;
                let want = if row == 4 { Hit::AccCell(s) } else { Hit::Lane(half * 4 + row, s) };
                assert_eq!(touch_hit(C_LANES + half, fx, fy), Some(want));
            }
        }
    }
    for s in 0..16 {
        assert_eq!(touch_hit(C_STEPS, (s as f32 + 0.5) / 16.0, 0.5), Some(Hit::Step(s)));
    }
}

const LABEL_W_TEST: i32 = 56;

#[test]
fn the_touch_map_is_sound() {
    let mut r = wide_rig();
    let bad = audit(&r.a.wide_ws(), SPEC.count());
    assert!(bad.is_empty(), "{bad:#?}");
    // with every pair of models that has the most controls
    for (a, b) in [(0, 1), (8, 9), (6, 7), (10, 11), (3, 4), (2, 5)] {
        r.a.pick_model(0, a);
        r.a.pick_model(1, b);
        let bad = audit(&r.a.wide_ws(), SPEC.count());
        assert!(bad.is_empty(), "models {a} {b}: {bad:#?}");
    }
}

#[test]
fn every_panel_paints_and_differs() {
    let mut r = wide_rig();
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
        let WKind::Slider { id, steps, .. } = &w.kind else { continue };
        let view = view_of_panel(panel_of(w)) as f32;
        let (cx, cy) = w.r.center();
        r.a.secs += 1.0;
        r.a.sh.set(*id, 0.0);
        assert!(r.a.pointer_wide(cx - view, cy, view), "slider {id} did not take the press");
        // the press only selects: the value stays where it was
        assert!(r.a.sh.n(*id).abs() < 1e-3, "a tap moved slider {} {} to {}", id, defs()[*id].label, r.a.sh.n(*id));
        // a drag of half the track (half the step span on a stepped one) moves it to the middle
        let frac = if *steps > 1 { 0.5 * (*steps - 1) as f32 / *steps as f32 } else { 0.5 };
        r.a.pointer_wide(cx - view + w.r.w as f32 * frac, cy, view);
        let v = r.a.sh.n(*id);
        r.a.pointer_wide(-1.0, -1.0, view);
        let tol = if *steps > 1 && *steps <= 40 { 0.5 / (*steps - 1) as f32 + 0.02 } else { 0.15 };
        assert!((v - 0.5).abs() < tol, "slider {} {} went to {v}", id, defs()[*id].label);
        n += 1;
    }
    assert!(n >= 70, "only {n} sliders");
}

#[test]
fn buttons_do_their_job() {
    let mut r = wide_rig();
    // the transport
    let b = find(&r, Hit::Play);
    press(&mut r, &b);
    assert!(r.a.sh.transport.running());
    press(&mut r, &b);
    assert!(!r.a.sh.transport.running());
    let bpm = r.a.sh.transport.bpm();
    let b = find(&r, Hit::Tempo(1));
    press(&mut r, &b);
    assert!((r.a.sh.transport.bpm() - bpm - 1.0).abs() < 0.01);
    // the presets key
    let b = find(&r, Hit::Presets);
    press(&mut r, &b);
    assert!(r.a.take_preset_request());
    // a model key sets the model of the layer being edited; B turns the layers on
    let b = find(&r, Hit::Model(5));
    press(&mut r, &b);
    assert_eq!(r.a.models()[0], 5);
    let b = find(&r, Hit::Edit(1));
    press(&mut r, &b);
    assert_eq!(r.a.ui.edit, 1);
    assert!(r.a.sh.n(G_LAYERS) > 0.0);
    let b = find(&r, Hit::Model(2));
    press(&mut r, &b);
    assert_eq!(r.a.models()[1], 2);
    // a step is selected by a finger, the On key toggles it, the note keys move it
    let w = custom(&r, C_STEPS);
    tap_in(&mut r, &w, 5.5 / 16.0, 0.5);
    assert_eq!(r.a.ui.sel, 5);
    let before = r.a.step_value(5);
    let b = find(&r, Hit::Op(StepOp::On));
    press(&mut r, &b);
    assert_ne!(r.a.step_value(5).on, before.on);
    let b = find(&r, Hit::Op(StepOp::Accent));
    press(&mut r, &b);
    let b = find(&r, Hit::Op(StepOp::NoteUp));
    press(&mut r, &b);
    assert_ne!(r.a.step_value(5).note, before.note);
    // store a scene, change the sound, recall it
    let b = find(&r, Hit::Store);
    press(&mut r, &b);
    let b = find(&r, Hit::Scene(2));
    press(&mut r, &b);
    assert!(r.a.scenes.get(2).is_some());
    // the panic key
    let b = find(&r, Hit::Panic);
    press(&mut r, &b);
    assert!(r.a.sh.flush.load(Ordering::Relaxed));
}

#[test]
fn the_lanes_and_the_steps_take_a_finger() {
    let mut r = wide_rig();
    let fx = |s: usize| (LABEL_W_TEST as f32 + (704.0 - LABEL_W_TEST as f32) * (s as f32 + 0.5) / 16.0) / 704.0;
    let bit = |r: &Rig, p: usize, s: usize| real_k(PKind::Bits(65535), r.a.sh.n(p)) as u32 >> s & 1 != 0;
    // lane 1, step 3, on the first half
    let w = custom(&r, C_LANES);
    let was = bit(&r, DR_LANE + 1, 3);
    tap_in(&mut r, &w, fx(3), 1.5 / 5.0);
    assert_ne!(bit(&r, DR_LANE + 1, 3), was);
    // lane 6 on the second half
    let w = custom(&r, C_LANES + 1);
    let was = bit(&r, DR_LANE + 6, 9);
    tap_in(&mut r, &w, fx(9), 2.5 / 5.0);
    assert_ne!(bit(&r, DR_LANE + 6, 9), was);
    // the accent row
    let was = bit(&r, DR_ACC, 4);
    tap_in(&mut r, &w, fx(4), 4.5 / 5.0);
    assert_ne!(bit(&r, DR_ACC, 4), was);
    // the name column is not a button
    let before = r.a.sh.snapshot();
    tap_in(&mut r, &w, 0.03, 0.5 / 5.0);
    assert_eq!(before, r.a.sh.snapshot());
}

#[test]
fn double_tap_resets() {
    let mut r = wide_rig();
    for p in [G_LEVEL_A, panel(0, 1)] {
        let w = r.a.wide_ws().into_iter().find(|w| matches!(&w.kind, WKind::Slider { id, .. } if *id == p)).unwrap();
        let view = view_of_panel(panel_of(&w)) as f32;
        let (cx, cy) = w.r.center();
        r.a.sh.set(p, 0.9);
        for _ in 0..2 {
            r.a.pointer_wide(cx - view, cy, view);
            r.a.pointer_wide(-1.0, -1.0, view);
        }
        let want = if p >= PANEL_A { panel_default(r.a.models()[0], p - PANEL_A) } else { defs()[p].def };
        assert!((r.a.sh.n(p) - want).abs() < 1e-4, "{p}: {} vs {want}", r.a.sh.n(p));
    }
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
    assert!(n >= 10, "only {n} items on the first panel");
    let down = Input { navigation_steps: 1, ..Default::default() };
    for _ in 0..n {
        r.a.tick(&down);
    }
    assert_eq!(r.a.take_panel_hop(), 1, "walked off the end of {n} items");
    assert_eq!(r.a.ui.view, wide::view_of(P_MODELS));
    // the Layout row switches back to the old picture, and the settings carry it
    let rows = r.a.slint_rows();
    let idx = rows.len() - 5;
    assert_eq!(rows[idx].0, "Layout");
    assert_eq!(rows[rows.len() - 4].0, "Pan: Turns per panel");
    r.a.adjust_setting(idx, 1);
    assert!(r.a.wide().is_none());
    let saved = r.a.instance_params();
    let mut b = wide_rig();
    b.a.restore_params(&saved);
    assert!(!b.a.wide_on);
    b.a.adjust_setting(idx, 1);
    assert!(b.a.wide_on);
    assert_eq!(r.a.slint_row_shapes().len(), r.a.slint_rows().len());
}

#[test]
fn the_wide_picture_leaves_the_sound_alone() {
    let mut a = wide_rig();
    let mut b = rig();
    a.start();
    b.start();
    let ra = a.run(30);
    let rb = b.run(30);
    for _ in 0..5 {
        a.a.paint_wide(view_of_panel(P_A));
    }
    let ra2 = a.run(30);
    let rb2 = b.run(30);
    assert_eq!(ra, rb);
    assert_eq!(ra2, rb2);
}

#[test]
fn pictures() {
    let Ok(dir) = std::env::var("POMPLE_PICS") else { return };
    let mut r = wide_rig();
    r.a.pick_model(0, 6);
    r.a.pick_model(1, 0);
    r.a.sh.set(G_LAYERS, pick_norm(LAYER_MODES.len(), 1));
    r.pick(A_MODE, 3);
    r.pick(S_ON, 1);
    for (s, n) in [(0usize, 48u8), (2, 51), (4, 55), (5, 58), (8, 48), (11, 60)] {
        r.a.put_step(s, Step { note: n, on: true, accent: s % 4 == 0, slide: s == 5, tie: false, ratchet: 1 });
    }
    for l in [0usize, 2, 4, 6] {
        r.a.sh.set(DR_LANE + l, norm_of(PKind::Bits(65535), (0x1111 << (l / 2)) as f32 % 65535.0));
    }
    r.a.store_scene(0);
    r.a.store_scene(2);
    r.start();
    r.key(60, 100);
    r.key(64, 100);
    let _ = r.run(80);
    r.a.ui.sel = 5;
    std::fs::create_dir_all(&dir).unwrap();
    for (i, name) in ["models", "a", "b", "arp", "seq", "drums", "drums2", "echo", "space", "master", "scenes"].iter().enumerate() {
        r.a.secs += 0.5;
        let _ = r.run(6);
        let _ = r.a.paint_wide(view_of_panel(i));
        let px = r.a.paint_wide(view_of_panel(i));
        let f = std::fs::File::create(std::path::Path::new(&dir).join(format!("pomplemouse-{:02}-{name}.png", i + 1))).unwrap();
        let mut enc = png::Encoder::new(std::io::BufWriter::new(f), 800, 432);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header().unwrap().write_image_data(&px).unwrap();
    }
}
