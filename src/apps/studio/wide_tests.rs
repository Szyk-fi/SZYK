//! The wide canvas: the panels paint, the touch map is sound, every control drives the Studio, the D-pad hops, the
//! project sheet opens and the classic views stay reachable. Pictures: `STUDIO_PICS=<dir>` writes real 800 x 432 PNGs.

use super::tests::app;
use super::wide::*;
use super::*;
use super::insert::{Key, Kind};
use super::modsrc::{ModDst, ModSrc};
use crate::note_bus::NoteBus;

fn wide_app() -> (StudioApp, Arc<AudioBus>, Arc<NoteBus>) {
    let (mut a, bus, _, notes) = app();
    a.wide.on = true;
    (a, bus, notes)
}

fn key(dx: i32) -> Input {
    Input { nav_x: dx, ..Default::default() }
}

fn lit(px: &[u8]) -> usize {
    px.chunks_exact(4).filter(|p| p[0] > 24 || p[1] > 24 || p[2] > 24).count()
}

#[test]
fn the_canvas_is_five_panels_loops_first_with_the_pan_pitch() {
    assert_eq!(SPEC.count(), 5);
    assert_eq!(SPEC.pitch(), 720.0);
    assert_eq!(SPEC.canvas_w(), 5 * 704 + 4 * 16);
    let names: Vec<&str> = SPEC.panels.iter().map(|p| p.name).collect();
    assert_eq!(names, ["SOURCE", "LOOPS", "FX", "MOD", "ARRANGE"]);
    let (mut a, _, _) = wide_app();
    assert!(a.wide().is_some());
    assert_eq!(a.focus_panel(), Some(P_LOOPS), "LOOPS opens first");
    assert_eq!(a.focus_panel(), None, "once");
}

#[test]
fn every_panel_paints_800_by_432_and_they_differ() {
    let (mut a, _, _) = wide_app();
    let mut seen: Vec<Vec<u8>> = Vec::new();
    for p in 0..5 {
        let px = a.paint_rest(p);
        assert_eq!(px.len(), 800 * 432 * 4, "panel {p}");
        assert!(lit(&px) > 4000, "panel {p} is nearly black");
        assert!(!seen.contains(&px), "panel {p} repeats another");
        seen.push(px);
    }
    // the shell's own composition (edge strips and slider) works on it too
    let ext = crate::ui_kit::pan::rest_picture(&mut a, P_FX).expect("wide");
    assert_eq!((ext.width, ext.height), (800, 432));
    // and a window between two panels paints (the pan is mid-move)
    let mid = a.paint_at(400);
    assert_eq!(mid.len(), 800 * 432 * 4);
}

#[test]
fn the_slint_picture_is_the_wide_rest_picture_and_classic_still_gives_the_daw_frame() {
    let (mut a, _, _) = wide_app();
    assert!(matches!(a.slint_extra(), SlintExtra::Screen(_)));
    a.wide.on = false;
    assert!(a.wide().is_none());
    assert!(matches!(a.slint_extra(), SlintExtra::Daw(_)));
}

#[test]
fn the_touch_map_has_no_overlaps_nothing_off_its_panel_and_targets_big_enough() {
    let (mut a, _, notes) = wide_app();
    // a busy state: clips, an insert with a key, a route
    for t in 0..3 {
        a.st.new_clip(t, 0);
    }
    a.st.add_insert(0, Kind::Squeeze);
    a.st.add_route(ModSrc::Lfo1, ModDst::Vol(1), 0.5);
    let _ = notes;
    for (fx_sel, mod_sel) in [(0, 0), (1, 3), (3, 4)] {
        a.wide.fx_sel = fx_sel;
        a.wide.mod_sel = mod_sel;
        let ws = a.widgets();
        let acting: Vec<&Wd> = ws.iter().filter(|w| w.act.is_some()).collect();
        for (i, x) in acting.iter().enumerate() {
            for y in &acting[i + 1..] {
                if x.fixed == y.fixed {
                    assert!(!x.r.overlaps(&y.r), "{:?} overlaps {:?}", x.act, y.act);
                }
            }
            let small = x.r.w.min(x.r.h);
            let floor = if matches!(x.act, Some(Act::ArrLane(_))) { 26 } else { 36 };
            assert!(small >= floor, "{:?} is {}x{}", x.act, x.r.w, x.r.h);
        }
        for w in &ws {
            if w.fixed {
                assert!(w.r.x >= 0 && w.r.y >= 0 && w.r.x + w.r.w <= W && w.r.y + w.r.h <= H, "{:?}", w.act);
            } else {
                let p = (w.r.x / (PANEL_W + GAP)) as usize;
                assert!(p < 5, "{:?}", w.act);
                assert!(w.r.x >= px(p) && w.r.x + w.r.w <= px(p) + PANEL_W, "{:?} leaves panel {p}: {:?}", w.act, w.r);
                assert!(w.r.y >= 52 && w.r.y + w.r.h <= 372, "{:?} leaves the content band: {:?}", w.act, w.r);
            }
        }
    }
}

#[test]
fn the_sheet_covers_the_window_and_lists_only_fixed_widgets() {
    let (mut a, _, _) = wide_app();
    a.wide.sheet = Sheet::Root;
    assert!(a.wide_modal());
    let ws = a.widgets();
    assert!(ws.iter().all(|w| w.fixed));
    let acting: Vec<&Wd> = ws.iter().filter(|w| w.act.is_some()).collect();
    for (i, x) in acting.iter().enumerate() {
        for y in &acting[i + 1..] {
            assert!(!x.r.overlaps(&y.r), "{:?} overlaps {:?}", x.act, y.act);
        }
    }
    assert!(acting.iter().any(|w| w.act == Some(Act::P(Proj::Classic))));
    assert_eq!(a.paint_rest(P_LOOPS).len(), 800 * 432 * 4);
}

#[test]
fn a_long_press_on_the_title_opens_the_sheet_and_a_tap_does_not() {
    let (mut a, _, _) = wide_app();
    assert!(a.preview_tap(&Act::Title, P_LOOPS, true));
    a.tick(&Input::default());
    assert_eq!(a.wide.sheet, Sheet::None, "a tap is not a hold");
    assert!(a.preview_tap(&Act::Title, P_LOOPS, false));
    std::thread::sleep(std::time::Duration::from_millis(LONG_PRESS_MS as u64 + 100));
    a.tick(&Input::default());
    assert_eq!(a.wide.sheet, Sheet::Root);
    a.pointer_at(-1.0, -1.0, 0.0);
    // CLOSE closes it, OPEN lists the projects and BACK returns
    assert!(a.preview_tap(&Act::P(Proj::OpenList), P_LOOPS, true));
    assert_eq!(a.wide.sheet, Sheet::Open);
    assert!(a.preview_tap(&Act::P(Proj::Back), P_LOOPS, true));
    assert_eq!(a.wide.sheet, Sheet::Root);
    assert!(a.preview_tap(&Act::P(Proj::Close), P_LOOPS, true));
    assert_eq!(a.wide.sheet, Sheet::None);
}

#[test]
fn classic_view_is_one_button_away_and_r1_past_file_comes_back() {
    let (mut a, _, _) = wide_app();
    a.wide.sheet = Sheet::Root;
    assert!(a.preview_tap(&Act::P(Proj::Classic), P_LOOPS, true));
    assert!(!a.wide.on && a.wide().is_none());
    assert!(matches!(a.slint_extra(), SlintExtra::Daw(_)));
    // R1 steps the classic views; past FILE it returns to the wide canvas
    for _ in 0..4 {
        a.tick(&Input { shoulder_press: [false, true], ..Default::default() });
    }
    assert_eq!(a.ui.view, View::File);
    a.tick(&Input { shoulder_press: [false, true], ..Default::default() });
    assert!(a.wide.on);
    assert_eq!(a.focus_panel(), Some(P_LOOPS));
}

#[test]
fn project_functions_work_from_the_sheet() {
    let (mut a, _, _) = wide_app();
    a.st.p.name = "Wide Test".into();
    a.wide.sheet = Sheet::Root;
    assert!(a.preview_tap(&Act::P(Proj::New), P_LOOPS, true));
    assert_eq!(a.wide.sheet, Sheet::None);
    assert!(a.st.p.tracks.iter().all(|t| !t.has_clips()));
    a.wide.sheet = Sheet::Root;
    assert!(a.preview_tap(&Act::P(Proj::OpenList), P_LOOPS, true));
    assert_eq!(a.wide.sheet, Sheet::Open);
}

#[test]
fn loops_launch_a_clip_a_scene_and_page_the_scenes() {
    let (mut a, _, _) = wide_app();
    assert!(a.st.p.clip(2, 0).is_none());
    assert!(a.preview_tap(&Act::Clip(2, 0), P_LOOPS, true));
    assert!(a.st.p.clip(2, 0).is_some(), "an empty note slot makes a clip");
    assert_eq!(a.st.sel, (2, 0));
    assert!(a.preview_tap(&Act::Scene(0), P_LOOPS, true));
    assert!(a.st.status.contains("Scene 1"), "{}", a.st.status);
    assert!(a.preview_tap(&Act::ScenePage, P_LOOPS, true));
    assert_eq!(a.wide.scene_page, 1);
    assert!(a.preview_tap(&Act::Clip(1, 5), P_LOOPS, true), "a scene of page two is on the grid");
    assert!(a.st.p.clip(1, 5).is_some());
    for _ in 0..3 {
        a.act(Act::ScenePage);
    }
    assert_eq!(a.wide.scene_page, 0, "the pages wrap");
    // a header picks the track, again stops it
    assert!(a.preview_tap(&Act::TrackHead(4), P_LOOPS, true));
    assert_eq!(a.st.sel.0, 4);
    assert!(a.preview_tap(&Act::TrackHead(4), P_LOOPS, true));
}

#[test]
fn source_lists_a_category_and_a_pick_sets_the_instrument_and_the_tap() {
    let (mut a, bus, notes) = wide_app();
    let idx = notes.declare_instrument("zz_wide_pl", "Wide Plaits").expect("slot");
    bus.declare("zz_wide_pl", "Wide Plaits");
    set_tag("zz_wide_pl", "synth");
    let drum = notes.declare_instrument("zz_wide_dr", "Wide Drums").expect("slot");
    bus.declare("zz_wide_dr", "Wide Drums");
    set_tag("zz_wide_dr", "drums");
    assert_eq!(tag_of("zz_wide_pl"), Some("synth"));
    set_tag("zz_wide_x", "not-a-tag");
    assert_eq!(tag_of("zz_wide_x"), None, "an unknown tag is ignored");
    let names = |a: &StudioApp, c: usize| a.sources(c).iter().map(|s| s.label()).collect::<Vec<_>>();
    assert!(names(&a, 2).contains(&"WIDE PLAITS".to_string()));
    assert!(!names(&a, 2).contains(&"WIDE DRUMS".to_string()), "the SYNTH list holds no drums");
    assert!(names(&a, 0).contains(&"WIDE DRUMS".to_string()));
    assert!(names(&a, 6).contains(&"WIDE PLAITS".to_string()) && names(&a, 6).contains(&"WIDE DRUMS".to_string()));
    assert_eq!(a.sources(2)[0], Src::Nothing);
    // pick it for track 1
    a.act(Act::Track(1));
    a.act(Act::Cat(2));
    let at = a.sources(2).iter().position(|s| matches!(s, Src::Inst { idx: i, .. } if *i == idx)).expect("listed");
    assert!(at < SRC_PAGE, "on the first page");
    assert!(a.preview_tap(&Act::Src(at as u8), P_SOURCE, true));
    assert_eq!(a.st.instrument_label(1), "Wide Plaits");
    assert_eq!(a.st.p.tracks[1].instrument.as_deref(), Some("Wide Plaits"));
    assert_eq!(a.st.p.tracks[1].tap.as_deref(), Some("Wide Plaits"), "the app is heard through its own output");
    // NOTHING clears it
    assert!(a.preview_tap(&Act::Src(0), P_SOURCE, true));
    assert_eq!(a.st.instrument_label(1), "no instrument");
    let _ = drum;
    // categories reset the page; pages wrap
    a.act(Act::SrcPage(1));
    a.act(Act::Cat(0));
    assert_eq!(a.wide.src_page, 0);
    a.act(Act::SrcPage(-1));
    assert_eq!(a.wide.src_page, 0, "one page wraps to itself");
}

#[test]
fn fx_add_edit_key_move_bypass_remove() {
    let (mut a, _, _) = wide_app();
    a.act(Act::Track(0));
    a.act(Act::FxSlot(0));
    assert!(a.preview_tap(&Act::FxAdd(0), P_FX, true));
    assert_eq!(a.st.p.tracks[0].fx.len(), 1);
    assert_eq!(a.st.p.tracks[0].fx[0].kind, Kind::Filter);
    // a slider: pressed in its middle, then dragged to the right end
    let w = a.widgets().into_iter().find(|w| w.act == Some(Act::FxPar(0))).expect("slider");
    let off = SPEC.rest_offset(P_FX, W);
    let (cx, cy) = w.r.center();
    a.pointer_at(cx - off, cy, off);
    assert!((a.st.p.tracks[0].fx[0].p[0] - 0.5).abs() < 0.05);
    a.pointer_at((w.r.x + w.r.w) as f32 - off + 40.0, cy, off + 300.0);
    assert!(a.st.p.tracks[0].fx[0].p[0] > 0.99, "the finger stays on the slider whatever the view does");
    a.pointer_at(-1.0, -1.0, off);
    // a second slot: SQUEEZE with a key
    a.act(Act::FxSlot(1));
    a.act(Act::FxAdd(4));
    assert_eq!(a.st.p.tracks[0].fx[1].kind, Kind::Squeeze);
    assert_eq!(a.st.p.tracks[0].fx[1].key, Key::Own);
    assert!(a.preview_tap(&Act::FxKey(1), P_FX, true));
    assert_eq!(a.st.p.tracks[0].fx[1].key, Key::Track(1), "the next key after OWN is track 2");
    assert!(a.preview_tap(&Act::FxKey(-1), P_FX, true));
    assert_eq!(a.st.p.tracks[0].fx[1].key, Key::Own);
    // bypass, move, remove
    assert!(a.preview_tap(&Act::FxOn, P_FX, true));
    assert!(!a.st.p.tracks[0].fx[1].on);
    assert!(a.preview_tap(&Act::FxMove(-1), P_FX, true));
    assert_eq!(a.st.p.tracks[0].fx[0].kind, Kind::Squeeze);
    assert_eq!(a.wide.fx_sel, 0, "the selection follows the insert");
    assert!(a.preview_tap(&Act::FxDel, P_FX, true));
    assert_eq!(a.st.p.tracks[0].fx.len(), 1);
    // the channel strip drives the track
    let before = a.st.p.tracks[0].vol;
    let w = a.widgets().into_iter().find(|w| w.act == Some(Act::Strip(0))).expect("strip");
    let (cx, cy) = w.r.center();
    a.pointer_at(cx - off, cy, off);
    a.pointer_at(-1.0, -1.0, off);
    assert!((a.st.p.tracks[0].vol - 0.625).abs() < 0.06 && a.st.p.tracks[0].vol != before);
    // a full chain offers no add
    for k in 0..4 {
        a.act(Act::FxSlot(k));
        a.act(Act::FxAdd(0));
    }
    assert_eq!(a.st.p.tracks[0].fx.len(), 4);
}

#[test]
fn mod_settings_learn_and_routes_from_the_panel() {
    let (mut a, _, _) = wide_app();
    // settings step through the modulators
    a.act(Act::ModSel(0));
    let shape = a.st.p.modm.cfg.lfo[0].shape;
    assert!(a.preview_tap(&Act::ModSet(0, 1), P_MOD, true));
    assert_eq!(a.st.p.modm.cfg.lfo[0].shape, (shape + 1) % 4);
    let hz = a.st.p.modm.cfg.lfo[0].hz;
    assert!(a.preview_tap(&Act::ModSet(1, 1), P_MOD, true));
    let l = a.st.p.modm.cfg.lfo[0];
    assert!(l.beats != 0.0 || l.hz != hz, "the rate stepped");
    a.act(Act::ModSel(3));
    let src = a.st.p.modm.cfg.env.src;
    assert!(a.preview_tap(&Act::ModSet(0, 1), P_MOD, true));
    assert_eq!(a.st.p.modm.cfg.env.src, (src + 1) % 8);
    for m in 0..5 {
        a.act(Act::ModSel(m));
        for k in 0..mod_settings(&a.st.p.modm.cfg, m as usize).len() {
            a.act(Act::ModSet(k as u8, 1));
            a.act(Act::ModSet(k as u8, -1));
            a.act(Act::ModSet(k as u8, -1));
        }
    }
    // LEARN: press it, move a fader, a route appears from that modulator
    a.act(Act::ModSel(0));
    assert!(a.preview_tap(&Act::ModLearn(0), P_MOD, true));
    assert!(a.st.learning());
    a.st.set_vol(2, 0.3);
    assert!(!a.st.learning(), "the first control that moves is taken");
    assert_eq!(a.st.p.modm.routes.len(), 1);
    assert_eq!(a.st.p.modm.routes[0].dst, ModDst::Vol(2));
    assert_eq!(a.st.p.modm.routes[0].src, ModSrc::Lfo1);
    // cancel by pressing LEARN twice
    a.act(Act::ModLearn(0));
    a.act(Act::ModLearn(0));
    assert!(!a.st.learning());
    // the route is listed on LFO 1 only; depth by finger; retarget; remove
    assert!(a.widgets().iter().any(|w| w.act == Some(Act::RouteDepth(0))));
    a.act(Act::ModSel(1));
    assert!(!a.widgets().iter().any(|w| w.act == Some(Act::RouteDepth(0))));
    a.act(Act::ModSel(0));
    let w = a.widgets().into_iter().find(|w| w.act == Some(Act::RouteDepth(0))).expect("depth slider");
    let off = SPEC.rest_offset(P_MOD, W);
    a.pointer_at(w.r.x as f32 + w.r.w as f32 * 0.9 - off, w.r.center().1, off);
    a.pointer_at(-1.0, -1.0, off);
    assert!(a.st.p.modm.routes[0].depth > 0.7, "{}", a.st.p.modm.routes[0].depth);
    assert!(a.preview_tap(&Act::RouteLearn(0), P_MOD, true));
    assert!(a.st.learning());
    a.st.set_pan(4, 0.5);
    assert_eq!(a.st.p.modm.routes[0].dst, ModDst::Pan(4), "the route moved to the new target");
    assert!(a.preview_tap(&Act::RouteDel(0), P_MOD, true));
    assert!(a.st.p.modm.routes.is_empty());
    // more routes than a page: paging works
    for t in 0..5u8 {
        a.st.add_route(ModSrc::Lfo1, ModDst::SendA(t), 0.2);
    }
    assert!(a.widgets().iter().any(|w| w.act == Some(Act::RoutePage)));
    a.act(Act::RoutePage);
    assert_eq!(a.wide.route_page, 1);
    assert!(a.widgets().iter().any(|w| w.act == Some(Act::RouteDepth(4))));
}

#[test]
fn arrange_zooms_scrolls_and_shows_what_is_on_the_arrangement() {
    let (mut a, _, _) = wide_app();
    a.st.new_clip(0, 0);
    assert!(a.st.arr_insert(0, 0, 0.0, 2));
    let plain = a.paint_rest(P_ARR);
    assert!(a.preview_tap(&Act::ArrZoom(1), P_ARR, true));
    assert_eq!(a.arr_bars(), 32.0);
    assert!(a.preview_tap(&Act::ArrScroll(1), P_ARR, true));
    assert!(a.wide.scroll > 0.0);
    assert!(a.preview_tap(&Act::ArrScroll(-1), P_ARR, true));
    assert_eq!(a.wide.scroll, 0.0);
    for _ in 0..5 {
        a.act(Act::ArrZoom(-1));
    }
    assert_eq!(a.arr_bars(), 8.0, "zoom stops at its end");
    assert_ne!(a.paint_rest(P_ARR), plain, "the zoom shows");
    assert!(a.preview_tap(&Act::ArrLane(3), P_ARR, true));
    assert_eq!(a.st.sel.0, 3);
    assert!(a.preview_tap(&Act::ArrLoop, P_ARR, true));
    assert!(a.st.p.loop_on);
    assert!(a.preview_tap(&Act::ArrRec, P_ARR, true));
    assert!(a.st.arr_rec);
    assert!(a.preview_tap(&Act::ArrRec, P_ARR, true));
    assert!(!a.st.arr_rec);
}

#[test]
fn the_header_plays_stops_and_sets_the_tempo() {
    let (mut a, _, _) = wide_app();
    let bpm = a.st.p.bpm;
    assert!(a.preview_tap(&Act::Bpm(1), P_LOOPS, true));
    assert_eq!(a.st.p.bpm, bpm + 1.0);
    assert!(a.preview_tap(&Act::Bpm(-1), P_FX, true), "the header is there on every panel");
    assert_eq!(a.st.p.bpm, bpm);
    assert!(!a.st.clock.running());
    assert!(a.preview_tap(&Act::Play, P_MOD, true));
    assert!(a.st.clock.running());
    assert!(a.preview_tap(&Act::StopAll, P_MOD, true));
    assert!(a.preview_tap(&Act::Play, P_MOD, true));
    assert!(!a.st.clock.running());
}

#[test]
fn the_dpad_turns_the_focused_dial_and_hops_only_at_its_end_or_with_none() {
    let (mut a, _, _) = wide_app();
    a.act(Act::Track(0));
    // nothing focused: left / right hop at once
    a.tick(&key(1));
    assert_eq!(a.take_panel_hop(), 1);
    a.tick(&key(-1));
    assert_eq!(a.take_panel_hop(), -1);
    assert_eq!(a.take_panel_hop(), 0, "once");
    // focus a slider by touching it
    a.act(Act::FxSlot(0));
    a.act(Act::FxAdd(0));
    let w = a.widgets().into_iter().find(|w| w.act == Some(Act::FxPar(1))).expect("slider");
    let off = SPEC.rest_offset(P_FX, W);
    a.pointer_at(w.r.x as f32 + w.r.w as f32 * 0.5 - off, w.r.center().1, off);
    a.pointer_at(-1.0, -1.0, off);
    assert_eq!(a.wide.dial, Some(Dial::Fx(1)));
    let v = a.st.p.tracks[0].fx[0].p[1];
    a.tick(&key(1));
    assert!(a.st.p.tracks[0].fx[0].p[1] > v, "right turns the dial up");
    assert_eq!(a.take_panel_hop(), 0, "it did not hop");
    a.tick(&key(-1));
    assert!((a.st.p.tracks[0].fx[0].p[1] - v).abs() < 1e-4);
    // at the end it hops
    a.st.set_insert_param(0, 0, 1, 1.0);
    a.tick(&key(1));
    assert_eq!(a.take_panel_hop(), 1, "at its end the dial lets the pan hop");
    assert_eq!(a.st.p.tracks[0].fx[0].p[1], 1.0);
    a.tick(&key(-1));
    assert_eq!(a.take_panel_hop(), 0, "the other way it still turns");
    // choosing something else drops the focus
    a.act(Act::FxSlot(2));
    assert_eq!(a.wide.dial, None);
    // UP / DOWN pick the track; L1 + left / right is the tempo
    a.tick(&Input { navigation_steps: 1, ..Default::default() });
    assert_eq!(a.st.sel.0, 1);
    a.tick(&Input { navigation_steps: -1, ..Default::default() });
    a.tick(&Input { navigation_steps: -1, ..Default::default() });
    assert_eq!(a.st.sel.0, 7, "the track wraps");
    let bpm = a.st.p.bpm;
    a.tick(&Input { nav_x: 1, shoulders: [true, false], ..Default::default() });
    assert_eq!(a.st.p.bpm, bpm + 1.0);
    assert_eq!(a.take_panel_hop(), 0);
}

#[test]
fn a_press_on_nothing_is_the_shells_and_a_modal_sheet_takes_every_touch() {
    let (mut a, _, _) = wide_app();
    // left of the LOOPS panel (the gap and the peek) nothing is hit: the shell pans
    let off = SPEC.rest_offset(P_LOOPS, W);
    assert!(!a.pointer_at(20.0, 200.0, off));
    a.pointer_at(-1.0, -1.0, off);
    a.wide.sheet = Sheet::Root;
    assert!(a.pointer_at(790.0, 420.0, 0.0), "the sheet is modal: no pan under it");
    a.pointer_at(-1.0, -1.0, 0.0);
}

#[test]
fn the_wide_hint_obeys_the_control_contract() {
    let (mut a, _, _) = wide_app();
    assert!(crate::contract::hint_problems(&a.hint()).is_empty(), "{:?}", crate::contract::hint_problems(&a.hint()));
    a.wide.sheet = Sheet::Root;
    assert!(crate::contract::hint_problems(&a.hint()).is_empty(), "{:?}", crate::contract::hint_problems(&a.hint()));
}

#[test]
fn the_wide_face_survives_a_session_with_the_engine_running() {
    let (mut a, _, _) = wide_app();
    let mut p = a.audio_processor().expect("processor");
    a.st.new_clip(0, 0);
    a.act(Act::FxSlot(0));
    a.act(Act::FxAdd(4));
    a.st.add_route(ModSrc::Lfo2, ModDst::Fx { t: 0, slot: 0, param: 0 }, 0.5);
    a.act(Act::Scene(0));
    let clock = Arc::clone(&a.st.clock);
    let mut buf = vec![0.0f32; 1024];
    for i in 0..40 {
        p.process(&mut buf, 2, 48_000.);
        assert!(buf.iter().all(|x| x.is_finite()));
        clock.end_block(512, 48_000.);
        a.tick(&Input::default());
        if i % 10 == 0 {
            for panel in 0..5 {
                assert_eq!(a.paint_rest(panel).len(), 800 * 432 * 4);
            }
        }
    }
    assert!(a.st.clock.running());
}

/// Real pictures of the five panels, the sheet and LEARN: `STUDIO_PICS=<dir> cargo test studio_pictures`.
#[test]
fn studio_pictures() {
    let Ok(dir) = std::env::var("STUDIO_PICS") else { return };
    let (mut a, bus, notes) = wide_app();
    let reg = |notes: &Arc<NoteBus>, id: &str, name: &str, tag: &str| {
        notes.declare_instrument(id, name);
        bus.declare(id, name);
        set_tag(id, tag);
    };
    for (id, name, tag) in [
        ("pic_kit", "Analog Drums", "drums"),
        ("pic_gear", "Gearbox", "drums"),
        ("pic_orr", "Orrery", "drums"),
        ("pic_acid", "Acid Lab", "bass"),
        ("pic_bent", "Bent", "bass"),
        ("pic_pl", "Plaits", "synth"),
        ("pic_ri", "Rings", "synth"),
        ("pic_dx", "Dexed", "synth"),
        ("pic_el", "Elements", "synth"),
        ("pic_ch", "Chroma", "synth"),
        ("pic_sm", "Sampler", "sampler"),
        ("pic_ch2", "Chop", "sampler"),
    ] {
        reg(&notes, id, name, tag);
    }
    // a song: eight tracks, instruments, clips, a playing grid, an arrangement
    let picks = [("Analog Drums", "pic_kit"), ("Acid Lab", "pic_acid"), ("Plaits", "pic_pl"), ("Dexed", "pic_dx"), ("Rings", "pic_ri"), ("Sampler", "pic_sm")];
    for (t, (name, owner)) in picks.iter().enumerate() {
        let idx = notes.instrument_index(name).expect("registered");
        a.st.pick_source(t, Some(idx), bus.owned_indices(owner).first().map(|i| bus.source_name(*i)));
        a.st.p.tracks[t].name = ["KICK", "BASS", "PAD", "KEYS", "BELLS", "SAMPLE"][t].into();
    }
    for t in 0..6 {
        for s in 0..SCENES.min(8) {
            if (t + s) % 3 != 1 || s == 0 {
                a.st.new_clip(t, s);
            }
        }
        a.st.arr_insert(t, 0, (t * 4) as f64, 2 + (t as u32 % 3));
        a.st.arr_insert(t, 0, 16.0 + t as f64 * 2.0, 3);
    }
    for t in 0..6 {
        a.st.link.state[t][0].store(PLAYING, std::sync::atomic::Ordering::Relaxed);
        if t % 2 == 0 {
            a.st.link.state[t][1].store(QUEUED, std::sync::atomic::Ordering::Relaxed);
        }
    }
    a.st.link.state[3][2].store(RECORDING, std::sync::atomic::Ordering::Relaxed);
    a.st.p.name = "Night Drive".into();
    a.st.p.bpm = 122.0;
    // FX: a kick-keyed squeeze on the pad, an EQ and a limiter
    a.st.add_insert(2, Kind::Eq);
    let sq = a.st.add_insert(2, Kind::Squeeze).expect("slot");
    a.st.set_insert_key(2, sq, Key::Track(0));
    a.st.set_insert_param(2, sq, 0, 0.62);
    a.st.set_insert_param(2, sq, 1, 0.7);
    a.st.add_insert(2, Kind::Limit);
    a.st.sel = (2, 0);
    a.wide.fx_sel = sq;
    a.st.link.gr[2][sq].set(7.0);
    // MOD: LFO 1 on the pad's cutoff and the bells' pan, ENV on the pad's volume
    a.st.add_route(ModSrc::Lfo1, ModDst::Fx { t: 2, slot: 0, param: 0 }, 0.45);
    a.st.add_route(ModSrc::Lfo1, ModDst::Pan(4), 0.6);
    a.st.add_route(ModSrc::Lfo1, ModDst::SendA(3), -0.3);
    a.st.add_route(ModSrc::Env, ModDst::Vol(2), 0.5);
    a.st.link.mod_out[0].set(0.35);
    a.st.link.mod_out[1].set(-0.5);
    a.st.link.mod_out[2].set(0.8);
    a.st.link.mod_out[3].set(0.6);
    a.st.link.mod_out[4].set(0.25);
    a.wide.cat = 2;
    let shot = |a: &mut StudioApp, name: &str, panel: usize| {
        let e = crate::ui_kit::pan::rest_picture(a, panel).expect("wide");
        assert_eq!((e.width, e.height), (800, 432));
        let path = std::path::Path::new(&dir).join(format!("studio-v2-{name}.png"));
        std::fs::create_dir_all(&dir).unwrap();
        let f = std::fs::File::create(&path).unwrap();
        let mut enc = png::Encoder::new(std::io::BufWriter::new(f), e.width, e.height);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header().unwrap().write_image_data(&e.frame_rgba).unwrap();
    };
    a.st.sel = (2, 0);
    shot(&mut a, "1-source", P_SOURCE);
    shot(&mut a, "2-loops", P_LOOPS);
    shot(&mut a, "3-fx", P_FX);
    a.wide.mod_sel = 0;
    shot(&mut a, "4-mod", P_MOD);
    a.st.clock.start();
    shot(&mut a, "5-arrange", P_ARR);
    a.st.learn_start(ModSrc::Lfo1, None);
    shot(&mut a, "6-mod-learn", P_MOD);
    a.st.learn_cancel();
    a.wide.fx_sel = 3;
    shot(&mut a, "7-fx-empty-slot", P_FX);
    a.wide.sheet = Sheet::Root;
    shot(&mut a, "8-project-sheet", P_LOOPS);
}

#[test]
fn the_pan_settings_are_the_last_four_controller_rows_and_they_edit() {
    let (mut a, _, _) = wide_app();
    let rows = a.controller_settings().expect("rows");
    let labels: Vec<&str> = rows[rows.len() - 4..].iter().map(|r| r.label.as_str()).collect();
    assert_eq!(labels, [crate::ui_kit::pan::LABEL_TURNS, crate::ui_kit::pan::LABEL_DIR, crate::ui_kit::pan::LABEL_MOMENTUM, crate::ui_kit::pan::LABEL_DETENTS]);
    let was = a.pan_settings();
    a.controller_adjust(rows.len() - 2, -1);
    assert_ne!(a.pan_settings(), was, "momentum flipped");
    a.controller_select(rows.len() - 2);
    assert_eq!(a.pan_settings(), was, "SELECT resets the row");
    // the Studio's own rows still work
    let v = a.st.p.tracks[0].vol;
    a.st.sel.0 = 0;
    a.controller_adjust(1, 5);
    assert!(a.st.p.tracks[0].vol > v);
}
