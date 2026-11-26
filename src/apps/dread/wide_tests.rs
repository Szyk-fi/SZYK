//! DREAD on the wide canvas: every control is on a panel, the touch map is sound, a finger sets what it touches, the old
//! picture is still there as the Classic layout. Pictures: `DREAD_PICS=<dir>` writes real 800 x 432 PNGs.

use super::preset_tests::fresh;
use super::wide::*;
use super::*;
use crate::ui_kit::wide_kit::{audit, Kind as WKind, Wd};

fn wide_app() -> DreadApp {
    let mut a = fresh();
    a.wide_on = true;
    a
}

fn view_of_panel(panel: usize) -> i32 {
    SPEC.rest_offset(panel, 800) as i32
}

fn panel_of(w: &Wd<Act>) -> usize {
    if w.fixed {
        0
    } else {
        ((w.r.x + 48) as f32 / 720.0).floor() as usize
    }
}

fn lit(px: &[u8]) -> usize {
    px.chunks_exact(4).filter(|p| p[0] > 24 || p[1] > 24 || p[2] > 24).count()
}

fn press(a: &mut DreadApp, w: &Wd<Act>) {
    let view = view_of_panel(panel_of(w)) as f32;
    let (cx, cy) = w.r.center();
    let x = if w.fixed { cx } else { cx - view };
    a.secs += 1.0;
    a.pointer_wide(x, cy, view);
    a.pointer_wide(-1.0, -1.0, view);
}

fn find(a: &DreadApp, act: Act) -> Wd<Act> {
    a.wide_ws().into_iter().find(|w| w.act == Some(act)).unwrap_or_else(|| panic!("no button for {act:?}"))
}

fn slider_ids(a: &DreadApp) -> Vec<usize> {
    a.wide_ws()
        .iter()
        .filter_map(|w| match w.kind {
            WKind::Slider { id, .. } => Some(id),
            _ => None,
        })
        .collect()
}

#[test]
fn every_control_is_on_a_panel() {
    let a = wide_app();
    let ids = slider_ids(&a);
    for p in 0..N_PARAMS {
        assert!(ids.contains(&p), "control {} {} has no slider", p, defs()[p].label);
    }
    let ws = a.wide_ws();
    for i in 0..ui::CHAIN.len() {
        assert!(ws.iter().any(|w| w.act == Some(Act::Chain(i))), "no block for chain {i}");
    }
    for m in 0..viz::MODES.len() {
        assert!(ws.iter().any(|w| w.act == Some(Act::Viz(m))), "no key for view {m}");
    }
    for act in [Act::Arp, Act::Cmd(Cmd::Step(-1)), Act::Cmd(Cmd::Step(1)), Act::Cmd(Cmd::FavCur), Act::Cmd(Cmd::Random), Act::Cmd(Cmd::Init), Act::Cmd(Cmd::Sheet), Act::Cmd(Cmd::Audition), Act::Scroll(-1), Act::Scroll(1), Act::Goto(P_BROWSER)] {
        assert!(ws.iter().any(|w| w.act == Some(act)), "no key for {act:?}");
    }
    for k in 0..a.browse.n_chips().min(12) {
        assert!(ws.iter().any(|w| w.act == Some(Act::Cmd(Cmd::CatSet(k)))), "no chip {k}");
    }
    // the pictures the classic screen has
    for id in [C_ENV, C_ENV + 1, C_ENV + 2, C_RESP, C_TRANSFER, C_LFO, C_LFO + 1, C_LFO + 2, C_FORMANT, C_NOISE, C_SUB, C_METAL, C_LIMITER, C_FAN, C_FAN + 1, C_WINDOW, C_VIZ, C_METER] {
        assert!(ws.iter().any(|w| matches!(w.kind, WKind::Custom { id: i, .. } if i == id)), "no picture {id}");
        if id < C_VIZ {
            assert!(extra_of(id).is_some() == (id != C_VIZ && id != C_METER), "picture {id}");
        }
    }
}

#[test]
fn the_touch_map_is_sound() {
    let mut a = wide_app();
    let bad = audit(&a.wide_ws(), SPEC.count());
    assert!(bad.is_empty(), "{bad:#?}");
    // with the bank's whole list and with an empty one
    a.browse.refresh(&a.sh);
    a.sync_ui();
    assert!(a.ui.blist.len() > 3);
    for scroll in [0, 1, 7, 200] {
        a.bscroll = scroll;
        let bad = audit(&a.wide_ws(), SPEC.count());
        assert!(bad.is_empty(), "scroll {scroll}: {bad:#?}");
    }
    a.browse.set_cat(1);
    a.sync_ui();
    let bad = audit(&a.wide_ws(), SPEC.count());
    assert!(bad.is_empty(), "{bad:#?}");
}

#[test]
fn every_panel_paints_and_differs() {
    let mut a = wide_app();
    let mut seen: Vec<Vec<u8>> = Vec::new();
    for p in 0..SPEC.count() {
        a.secs += 0.5;
        let _ = a.paint_wide(view_of_panel(p));
        let px = a.paint_wide(view_of_panel(p));
        assert_eq!(px.len(), 800 * 432 * 4);
        assert!(lit(&px) > 9_000, "panel {p} is nearly empty ({})", lit(&px));
        assert!(!seen.contains(&px), "panel {p} repeats another");
        seen.push(px);
    }
}

#[test]
fn a_finger_sets_every_slider() {
    let mut a = wide_app();
    let mut n = 0;
    for w in a.wide_ws().iter().filter(|w| !w.fixed) {
        let WKind::Slider { id, steps, .. } = &w.kind else { continue };
        let view = view_of_panel(panel_of(w)) as f32;
        let (cx, cy) = w.r.center();
        a.secs += 1.0;
        a.sh.set(*id, 0.0);
        assert!(a.pointer_wide(cx - view, cy, view), "slider {id} did not take the press");
        let v = a.sh.n(*id);
        a.pointer_wide(-1.0, -1.0, view);
        let tol = if *steps > 1 && *steps <= 40 { 0.5 / (*steps - 1) as f32 + 0.02 } else { 0.15 };
        assert!((v - 0.5).abs() < tol, "slider {} {} went to {v}", id, defs()[*id].label);
        n += 1;
    }
    assert_eq!(n, N_PARAMS + 1, "one slider for every control, and the play mode on PERFORM and on VOICE");
}

#[test]
fn buttons_do_their_job() {
    let mut a = wide_app();
    // a chain block mutes and brings back
    let lvl = ix(P::ChoirLevel);
    a.sh.set(lvl, 0.6);
    let w = find(&a, Act::Chain(3));
    press(&mut a, &w);
    assert!(a.sh.n(lvl) < 0.01, "the choir is muted");
    press(&mut a, &w);
    assert!((a.sh.n(lvl) - 0.6).abs() < 0.01, "and comes back");
    // the filter block has no switch: it takes you to the filter
    let w = find(&a, Act::Chain(5));
    press(&mut a, &w);
    assert_eq!(a.core.take_focus(), Some(P_FILTER));
    // ARP and back
    let mode = ix(P::Mode);
    let before = a.sh.pick(mode);
    let w = find(&a, Act::Arp);
    press(&mut a, &w);
    assert_eq!(a.sh.pick(mode), 4);
    press(&mut a, &w);
    assert_eq!(a.sh.pick(mode), before);
    // the visualiser: the keys pick a view, a tap on the picture takes the next
    let w = find(&a, Act::Viz(3));
    press(&mut a, &w);
    assert_eq!(a.ui.viz_mode, 3);
    let w = a.wide_ws().into_iter().find(|w| matches!(w.kind, WKind::Custom { id, .. } if id == C_VIZ)).unwrap();
    press(&mut a, &w);
    assert_eq!(a.ui.viz_mode, 4);
    // the small window on PERFORM opens the big one
    let w = a.wide_ws().into_iter().find(|w| matches!(w.kind, WKind::Custom { id, .. } if id == C_WINDOW)).unwrap();
    press(&mut a, &w);
    assert_eq!(a.core.take_focus(), Some(P_VIZ));
    // the preset bar: next changes the preset, the name opens the browser, the star is kept
    let name = a.browse.name();
    let w = find(&a, Act::Cmd(Cmd::Step(1)));
    press(&mut a, &w);
    assert_ne!(a.browse.name(), name);
    let fav = a.browse.current_is_fav();
    let w = find(&a, Act::Cmd(Cmd::FavCur));
    press(&mut a, &w);
    assert_ne!(a.browse.current_is_fav(), fav);
    let w = find(&a, Act::Goto(P_BROWSER));
    press(&mut a, &w);
    assert_eq!(a.core.take_focus(), Some(P_BROWSER));
    // the browser: a chip filters, a row loads, the pages scroll
    a.browse.set_cat(0);
    a.sync_ui();
    let n = a.ui.blist.len();
    let w = find(&a, Act::Scroll(1));
    press(&mut a, &w);
    assert_eq!(a.bscroll, LIST_ROWS.min(n - LIST_ROWS));
    let w = find(&a, Act::Scroll(-1));
    press(&mut a, &w);
    assert_eq!(a.bscroll, 0);
    let target = a.ui.blist[a.bscroll + 1];
    let w = find(&a, Act::Cmd(Cmd::Load(target)));
    press(&mut a, &w);
    assert_eq!(a.browse.loaded(), Some(target));
    let w = find(&a, Act::Cmd(Cmd::Fav(target)));
    let was = a.browse.is_fav(target);
    press(&mut a, &w);
    assert_ne!(a.browse.is_fav(target), was);
    let w = find(&a, Act::Cmd(Cmd::CatSet(1)));
    press(&mut a, &w);
    assert_eq!(a.browse.cat, 1);
    let w = find(&a, Act::Cmd(Cmd::CatSet(0)));
    press(&mut a, &w);
    assert_eq!(a.browse.cat, 0);
    let w = find(&a, Act::Cmd(Cmd::Audition));
    let on = a.browse.audition();
    press(&mut a, &w);
    assert_ne!(a.browse.audition(), on);
    let w = find(&a, Act::Cmd(Cmd::Sheet));
    press(&mut a, &w);
    assert!(a.take_preset_request());
    let w = find(&a, Act::Cmd(Cmd::Init));
    press(&mut a, &w);
    assert_eq!(a.status, "INIT");
}

#[test]
fn double_tap_resets() {
    let mut a = wide_app();
    for p in [ix(P::Cutoff), ix(P::Level), mx(2, 2)] {
        let w = a.wide_ws().into_iter().find(|w| matches!(&w.kind, WKind::Slider { id, .. } if *id == p)).unwrap();
        let view = view_of_panel(panel_of(&w)) as f32;
        let (cx, cy) = w.r.center();
        a.sh.set(p, 0.9);
        for _ in 0..2 {
            a.secs += 0.1;
            a.pointer_wide(cx - view, cy, view);
            a.pointer_wide(-1.0, -1.0, view);
        }
        assert!((a.sh.n(p) - defs()[p].def).abs() < 1e-4, "{p}: {} vs {}", a.sh.n(p), defs()[p].def);
    }
}

#[test]
fn r1_the_knobs_and_the_layout_row() {
    let mut a = wide_app();
    let mut i = Input::default();
    i.shoulder_press[1] = true;
    a.tick(&i);
    assert_eq!(a.take_panel_hop(), 1);
    // the D-pad walks the controls of the panel and hops when it runs off the end
    let mut a = wide_app();
    a.tick(&Input::default());
    let n = a.ui.layout.cells.len();
    assert!(n >= 6, "only {n} controls on the first panel");
    let down = Input { navigation_steps: 1, ..Default::default() };
    for _ in 0..n {
        a.tick(&down);
    }
    assert_eq!(a.take_panel_hop(), 1, "walked off the end of {n} controls");
    // K2 turns the one the D-pad stands on
    let mut a = wide_app();
    a.tick(&Input::default());
    let p = a.ui.focused_param().unwrap();
    let before = a.sh.n(p);
    a.tick(&Input { knob2: 3, ..Default::default() });
    assert_ne!(a.sh.n(p), before);
    a.tick(&Input { knob2_press: true, ..Default::default() });
    assert!((a.sh.n(p) - defs()[p].def).abs() < 1e-5);
    // K1 press brings the browser, the stick the visualiser
    a.tick(&Input { knob1_press: true, ..Default::default() });
    assert_eq!(a.core.take_focus(), Some(P_BROWSER));
    a.tick(&Input { stick_click: true, ..Default::default() });
    assert_eq!(a.core.take_focus(), Some(P_VIZ));
    // the Layout row switches back to the old picture, and the settings carry it
    let rows = a.slint_rows();
    assert_eq!(rows.len(), N_PARAMS + 5);
    assert_eq!(rows[N_PARAMS].0, "Layout");
    assert_eq!(rows[N_PARAMS + 1].0, "Pan: Turns per panel");
    a.adjust_setting(N_PARAMS, 1);
    assert!(a.wide().is_none());
    let saved = a.instance_params();
    let mut b = wide_app();
    b.restore_params(&saved);
    assert!(!b.wide_on);
    b.adjust_setting(N_PARAMS, 1);
    assert!(b.wide_on);
    assert_eq!(a.slint_row_shapes().len(), a.slint_rows().len());
    // Classic still draws its own picture and answers its own touch
    let c = fresh();
    assert!(c.wide().is_none());
}

#[test]
fn the_wide_picture_leaves_the_sound_alone() {
    let mut a = wide_app();
    let mut b = fresh();
    let mut pa = a.audio_processor().unwrap();
    let mut pb = b.audio_processor().unwrap();
    let keys = input_with(&[(48, 100), (55, 100)]);
    a.tick(&keys);
    b.tick(&keys);
    let ra = blocks(&mut pa, 30);
    let rb = blocks(&mut pb, 30);
    for k in 0..5 {
        a.secs += 0.1;
        a.paint_wide(view_of_panel(P_FILTER + k));
    }
    let ra2 = blocks(&mut pa, 30);
    let rb2 = blocks(&mut pb, 30);
    assert_eq!(ra, rb);
    assert_eq!(ra2, rb2);
}

fn input_with(notes: &[(u8, u8)]) -> Input {
    let mut i = Input::default();
    for (n, v) in notes {
        i.midi_keys.0[*n as usize] = *v;
    }
    i
}

fn blocks(p: &mut Box<dyn AudioProcessor>, n: usize) -> Vec<f32> {
    let mut out = Vec::new();
    let mut buf = vec![0.0f32; 1024];
    for _ in 0..n {
        p.process(&mut buf, 2, 48_000.0);
        out.extend_from_slice(&buf);
    }
    out
}

#[test]
fn pictures() {
    let Ok(dir) = std::env::var("DREAD_PICS") else { return };
    let mut a = wide_app();
    let mut p = a.audio_processor().unwrap();
    // a preset with some movement, a chord held, then every panel
    a.tick(&input_with(&[(48, 100), (55, 100), (60, 100)]));
    let names = ["perform", "voice", "chain", "osc-a", "osc-b", "texture", "filter", "drive", "envelopes", "lfo", "matrix", "matrix2", "space", "viz", "presets"];
    std::fs::create_dir_all(&dir).unwrap();
    for (i, name) in names.iter().enumerate() {
        let _ = blocks(&mut p, 24);
        for _ in 0..30 {
            a.secs += 1.0 / 60.0;
            let _ = a.paint_wide(view_of_panel(i));
        }
        let px = a.paint_wide(view_of_panel(i));
        let f = std::fs::File::create(std::path::Path::new(&dir).join(format!("dread-{:02}-{name}.png", i + 1))).unwrap();
        let mut enc = png::Encoder::new(std::io::BufWriter::new(f), 800, 432);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header().unwrap().write_image_data(&px).unwrap();
    }
}
