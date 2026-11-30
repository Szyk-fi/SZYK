//! COLOSSUS on the wide canvas: every control is on a panel, the touch map is sound, a finger sets what it touches, the
//! old picture is still there as the Classic layout. Pictures: `COLOSSUS_PICS=<dir>` writes real 800 x 432 PNGs.

use super::tests::rig;
use super::wide::*;
use super::*;
use crate::ui_kit::wide_kit::{audit, Kind, Wd};

fn model_ws(a: &ColossusApp) -> Vec<Wd<Act>> {
    a.wide_ws()
}

fn view_of(panel: usize) -> i32 {
    SPEC.rest_offset(panel, 800) as i32
}

fn lit(px: &[u8]) -> usize {
    px.chunks_exact(4).filter(|p| p[0] > 24 || p[1] > 24 || p[2] > 24).count()
}

fn wide_rig() -> super::tests::Rig {
    let mut r = rig();
    r.a.wide_on = true;
    r
}

#[test]
fn every_control_is_on_a_panel() {
    let r = wide_rig();
    let ws = model_ws(&r.a);
    let mut seen = vec![false; N_PARAMS];
    for w in &ws {
        match (&w.kind, w.act) {
            (Kind::Slider { id, .. }, _) => seen[*id] = true,
            (_, Some(Act::Choice(p, _))) | (_, Some(Act::Cycle(p))) => seen[p] = true,
            _ => {}
        }
    }
    let missing: Vec<String> = (0..N_PARAMS).filter(|i| !seen[*i]).map(|i| format!("{} {}", i, defs()[i].label)).collect();
    assert!(missing.is_empty(), "controls with no slider or button on any panel: {missing:?}");
}

#[test]
fn the_touch_map_is_sound() {
    let r = wide_rig();
    let ws = model_ws(&r.a);
    let bad = audit(&ws, SPEC.count());
    assert!(bad.is_empty(), "{bad:#?}");
}

#[test]
fn every_panel_paints_and_differs() {
    let mut r = wide_rig();
    r.hold(&[48, 55, 60, 64], 100);
    let _ = r.render(30);
    let mut seen: Vec<Vec<u8>> = Vec::new();
    for p in 0..SPEC.count() {
        let px = r.a.paint_wide(view_of(p));
        assert_eq!(px.len(), 800 * 432 * 4);
        assert!(lit(&px) > 20_000, "panel {p} is nearly empty");
        assert!(!seen.contains(&px), "panel {p} repeats another");
        seen.push(px);
    }
}

/// A finger down on the middle of every slider of every panel sets that control near the middle of its range, then lifts.
#[test]
fn a_finger_sets_every_slider() {
    let mut r = wide_rig();
    let ws = model_ws(&r.a);
    let mut n = 0;
    for w in ws.iter().filter(|w| !w.fixed) {
        let Kind::Slider { id, steps, .. } = &w.kind else { continue };
        let panel = ((w.r.x + 48) as f32 / 720.0).floor() as usize;
        let view = view_of(panel);
        let (cx, cy) = w.r.center();
        // clear any double-tap memory
        r.a.secs += 1.0;
        r.a.sh.set(*id, 0.0);
        assert!(r.a.pointer_wide(cx - view as f32, cy, view as f32), "slider {id} did not take the press");
        // the press only selects: the value stays where it was
        assert!(r.a.sh.n(*id).abs() < 1e-3, "a tap moved slider {} {} to {}", id, defs()[*id].label, r.a.sh.n(*id));
        // a drag of half the track (half the step span on a stepped one) moves it to the middle
        let frac = if *steps > 1 { 0.5 * (*steps - 1) as f32 / *steps as f32 } else { 0.5 };
        r.a.pointer_wide(cx - view as f32 + w.r.w as f32 * frac, cy, view as f32);
        let v = r.a.sh.n(*id);
        r.a.pointer_wide(-1.0, -1.0, view as f32);
        assert!((v - 0.5).abs() < 0.12, "slider {} {} went to {v}", id, defs()[*id].label);
        n += 1;
    }
    assert!(n >= 80, "only {n} sliders");
}

#[test]
fn buttons_do_their_job() {
    let mut r = wide_rig();
    let ws = model_ws(&r.a);
    let find = |a: Act| ws.iter().find(|w| w.act == Some(a)).unwrap_or_else(|| panic!("no button for {a:?}")).clone();
    let press = |r: &mut super::tests::Rig, w: &Wd<Act>| {
        let panel = if w.fixed { 0 } else { ((w.r.x + 48) as f32 / 720.0).floor() as usize };
        let view = view_of(panel);
        let (cx, cy) = w.r.center();
        let x = if w.fixed { cx } else { cx - view as f32 };
        r.a.pointer_wide(x, cy, view as f32);
        r.a.pointer_wide(-1.0, -1.0, view as f32);
    };
    // a voice key sets the layer
    let b = find(Act::Voice(1, 4));
    press(&mut r, &b);
    assert_eq!(r.a.voice[1].map(|v| v.0), Some(4));
    // a choice sets the stepped control
    let b = find(Act::Choice(lp(0, L_FEET), 3));
    press(&mut r, &b);
    assert_eq!(pick_of(FEET.len(), r.a.sh.n(lp(0, L_FEET))), 3);
    let b = find(Act::Choice(G_MODE, 1));
    press(&mut r, &b);
    assert_eq!(pick_of(MODES.len(), r.a.sh.n(G_MODE)), 1);
    // the cycle steps on
    let before = pick_of(OCTAVES.len(), r.a.sh.n(G_OCT));
    let b = find(Act::Cycle(G_OCT));
    press(&mut r, &b);
    assert_eq!(pick_of(OCTAVES.len(), r.a.sh.n(G_OCT)), (before + 1) % OCTAVES.len());
    // presets
    let b = find(Act::Presets);
    press(&mut r, &b);
    assert!(r.a.take_preset_request());
}

#[test]
fn the_ribbon_and_the_bend_play() {
    let mut r = wide_rig();
    let ws = model_ws(&r.a);
    let rib = ws.iter().find(|w| matches!(w.kind, Kind::Custom { id, .. } if id == C_RIBBON)).unwrap().clone();
    let view = view_of(P_PLAY);
    let (cx, cy) = rib.r.center();
    r.a.pointer_wide(cx - view as f32, cy, view as f32);
    assert!(r.a.sh.ribbon_on.load(Relaxed));
    assert!((r.a.sh.ribbon_x.get() - 0.5).abs() < 0.05);
    r.a.pointer_wide(-1.0, -1.0, view as f32);
    assert!(!r.a.sh.ribbon_on.load(Relaxed));
    let bend = ws.iter().find(|w| matches!(w.kind, Kind::Custom { id, .. } if id == C_BEND)).unwrap().clone();
    r.a.pointer_wide((bend.r.x + bend.r.w - 4 - view) as f32, bend.r.y as f32 + 20.0, view as f32);
    r.a.tick(&Input::default());
    assert!(r.a.sh.bend.get() > 0.5);
    r.a.pointer_wide(-1.0, -1.0, view as f32);
    r.a.tick(&Input::default());
    assert!(r.a.sh.bend.get().abs() < 0.01);
}

#[test]
fn double_tap_resets() {
    let mut r = wide_rig();
    let ws = model_ws(&r.a);
    let w = ws.iter().find(|w| matches!(&w.kind, Kind::Slider { id, .. } if *id == lp(0, L_RING))).unwrap().clone();
    let view = view_of(P_OSC);
    let (cx, cy) = w.r.center();
    r.a.sh.set(lp(0, L_RING), 0.9);
    r.a.pointer_wide(cx - view as f32, cy, view as f32);
    r.a.pointer_wide(-1.0, -1.0, view as f32);
    r.a.pointer_wide(cx - view as f32, cy, view as f32);
    r.a.pointer_wide(-1.0, -1.0, view as f32);
    assert!((r.a.sh.n(lp(0, L_RING)) - defs()[lp(0, L_RING)].def).abs() < 1e-4);
}

#[test]
fn r1_and_the_dpad_move_the_canvas_and_layout_toggles() {
    let mut r = wide_rig();
    let mut i = Input::default();
    i.shoulder_press[1] = true;
    r.a.tick(&i);
    assert_eq!(r.a.take_panel_hop(), 1);
    assert!(r.a.wide().is_some());
    // the Layout row switches back to the old picture, and the settings carry it
    let own = r.a.own_rows();
    r.a.adjust_setting(own, 1);
    assert!(r.a.wide().is_none());
    let saved = r.a.instance_params();
    let mut b = wide_rig();
    b.a.restore_params(&saved);
    assert!(!b.a.wide_on);
    b.a.adjust_setting(own, 1);
    assert!(b.a.wide_on);
    // the four pan rows are the last four
    let rows = r.a.instrument_settings();
    assert_eq!(rows[rows.len() - 4].label, "Pan: Turns per panel");
    assert_eq!(r.a.setting_shapes().len(), rows.len());
}

#[test]
fn the_wide_picture_leaves_the_sound_alone() {
    let mut a = wide_rig();
    let mut b = rig();
    for r in [&a, &b] {
        r.sine(0);
        r.hold(&[57, 64], 100);
    }
    let (la, _) = a.render(20);
    let (lb, _) = b.render(20);
    for _ in 0..5 {
        a.a.paint_wide(view_of(P_FILTER));
    }
    let (la2, _) = a.render(20);
    let (lb2, _) = b.render(20);
    assert_eq!(la, lb);
    assert_eq!(la2, lb2);
}

#[test]
fn pictures() {
    let Ok(dir) = std::env::var("COLOSSUS_PICS") else { return };
    let mut r = wide_rig();
    r.a.set_voice(0, 0, 0);
    r.a.set_voice(1, 1, 0);
    r.hold(&[48, 55, 60, 64], 100);
    r.a.sh.ribbon_x.set(0.35);
    r.a.sh.ribbon_on.store(true, Relaxed);
    let _ = r.render(40);
    r.a.sh.ribbon_on.store(false, Relaxed);
    std::fs::create_dir_all(&dir).unwrap();
    for (i, name) in ["play", "osc", "filter", "f-env", "a-env", "touch", "global"].iter().enumerate() {
        r.a.secs = 3.0;
        let px = r.a.paint_wide(view_of(i));
        let f = std::fs::File::create(std::path::Path::new(&dir).join(format!("colossus-{}-{name}.png", i + 1))).unwrap();
        let mut enc = png::Encoder::new(std::io::BufWriter::new(f), 800, 432);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header().unwrap().write_image_data(&px).unwrap();
    }
}

#[test]
fn the_dpad_hops_only_when_no_dial_is_held() {
    for steps in [1, -1] {
        let mut r = wide_rig();
        let free = r.a.kit.knob2_control().is_none();
        let i = Input { navigation_steps: steps, ..Default::default() };
        r.a.tick(&i);
        let hop = r.a.take_panel_hop();
        assert_eq!(hop, if free { steps } else { 0 }, "free={free}");
    }
}

#[test]
fn a_hero_dial_pulls_its_panel_into_view() {
    let mut r = wide_rig();
    // a control moved by something other than a finger names its panel
    let p = lp(1, L_HPF);
    assert_eq!(r.a.panel_of(p), Some(P_FILTER));
    assert_eq!(r.a.panel_of(G_CMIX), Some(P_GLOBAL));
    r.a.follow(p);
    assert_eq!(r.a.take_focus_for_test(), Some(P_FILTER));
}
