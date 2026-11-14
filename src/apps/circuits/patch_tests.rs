//! The PATCH canvas: the layout is data, so these tests assert where the cards, jacks and cables are, that everything
//! fits the 800x480 screen with finger-sized zones, and that every action can be reached by touch.
use super::blocks::{spec, Class, Kind, KINDS, MAXI, MAXO};
use super::collections;
use super::graph::{Patch, MAX_BLOCKS};
use super::params::*;
use super::patch_view::*;
use super::tests::{blocks, fresh, tap, tap_zone, zone};
use super::ui::*;
use super::CircuitsApp;
use crate::app::{App, Input};
use crate::apps::pedalboard::canvas::text_w;

/// KEYS, then filters in a row, then OUT: as long a signal path as a patch can have.
fn chain(n: usize) -> Patch {
    let mut p = Patch::default();
    p.add(Kind::Keys);
    let mut last = p.add(Kind::CoreSaw);
    for _ in 0..n - 3 {
        let f = p.add(Kind::Svf);
        p.wire(last, 0, f, 0);
        last = f;
    }
    let out = p.add(Kind::Out);
    p.wire(last, 0, out, 0);
    p
}
/// Blocks with no cables at all: everything wants the first column.
fn loose(n: usize) -> Patch {
    let mut p = Patch::default();
    for _ in 0..n {
        p.add(Kind::Svf);
    }
    p
}
/// Four voices side by side into one mixer: wide rather than long, with a loop from the output of the mixer back in.
fn fan() -> Patch {
    let mut p = Patch::default();
    p.add(Kind::Keys);
    let m = p.add(Kind::MixOpamp);
    for i in 0..4 {
        let (o, e, v) = (p.add(Kind::CoreSaw), p.add(Kind::Adsr), p.add(Kind::VcaOta));
        p.wire(o, 0, v, 0);
        p.wire(e, 0, v, 1);
        p.wire(v, 0, m, i);
    }
    let f = p.add(Kind::Ladder4);
    let out = p.add(Kind::Out);
    p.wire(m, 0, f, 0);
    p.wire(f, 0, out, 0);
    p.wire(f, 0, 2, 1);
    p
}
fn patches() -> Vec<(String, Patch)> {
    let mut v: Vec<(String, Patch)> = (0..collections::count()).map(|i| (collections::NAMES[i].to_string(), collections::build(i))).collect();
    v.push(("chain of 24".into(), chain(MAX_BLOCKS)));
    v.push(("24 loose".into(), loose(MAX_BLOCKS)));
    v.push(("fan".into(), fan()));
    v
}
fn with_patch(p: Patch) -> CircuitsApp {
    let mut a = fresh();
    a.ui.patch = p;
    a.ui.dirty = true;
    a.tick(&Input::default());
    assert!(a.ui.status.is_empty(), "{}", a.ui.status);
    a.ui.goto(Page::Patch);
    a.ui.select(0);
    a
}

#[test]
fn every_card_has_its_own_place_and_fits_the_canvas_at_every_scroll_position() {
    let fixed: Vec<(Hit, Rect)> = build(Page::Patch).into_iter().filter(|(h, _)| !matches!(h, Hit::Block(_))).collect();
    let slots: Vec<Rect> = build(Page::Patch).into_iter().filter_map(|(h, r)| matches!(h, Hit::Block(_)).then_some(r)).collect();
    assert_eq!(slots.len(), COLS * ROWS);
    for (name, p) in patches() {
        let lay = layout(&p);
        assert_eq!(lay.cell.len(), p.nodes.len());
        let mut seen = std::collections::BTreeSet::new();
        for (b, cell) in lay.cell.iter().enumerate() {
            assert!(cell.1 < ROWS && cell.0 < lay.cols, "{name}: block {b} at {cell:?}");
            assert!(seen.insert(*cell), "{name}: two blocks share {cell:?}");
        }
        for scroll in 0..=lay.max_scroll() {
            let on: Vec<Rect> = lay.cell.iter().filter_map(|c| card_rect(*c, scroll)).collect();
            assert!(!on.is_empty(), "{name}: nothing on screen at scroll {scroll}");
            for r in &on {
                assert!(slots.contains(r), "{name}: a card is off the eighteen places: {r:?}");
                assert!(r.w >= MIN_ZONE && r.h >= MIN_ZONE);
                assert!(r.x >= CANVAS.x && r.y >= CANVAS.y && r.x + r.w <= CANVAS.x + CANVAS.w && r.y + r.h <= CANVAS.y + CANVAS.h, "{name}: {r:?} leaves the canvas");
                for (h, z) in &fixed {
                    assert!(r.gap(z) >= MIN_GAP, "{name}: a card is {} px from {h:?}", r.gap(z));
                }
            }
            for i in 0..on.len() {
                for j in i + 1..on.len() {
                    assert!(on[i].gap(&on[j]) >= MIN_GAP, "{name}: two cards {} px apart", on[i].gap(&on[j]));
                }
            }
        }
        // every block can be brought on screen
        for b in 0..p.nodes.len() {
            let s = lay.reveal(b, 0);
            assert!(s <= lay.max_scroll() && card_rect(lay.cell[b], s).is_some(), "{name}: block {b} cannot be shown");
        }
    }
    assert!(layout(&chain(MAX_BLOCKS)).cols > COLS, "a long chain needs the scroll");
    assert_eq!(layout(&loose(MAX_BLOCKS)).cols, MAX_BLOCKS / ROWS, "a full column spills into the next");
}

#[test]
fn the_signal_runs_from_left_to_right_and_only_a_loop_runs_back() {
    for i in 0..collections::count() {
        let p = collections::build(i);
        let lay = layout(&p);
        for (c, cb) in p.cables.iter().enumerate() {
            assert!(!lay.feedback[c], "{}: no collection has a loop", collections::NAMES[i]);
            assert!(lay.cell[cb.from].0 < lay.cell[cb.to].0, "{}: cable {cb:?} runs backwards", collections::NAMES[i]);
        }
        let keys = p.nodes.iter().position(|n| n.kind == Kind::Keys).unwrap();
        let out = p.nodes.iter().position(|n| n.kind == Kind::Out).unwrap();
        // SAMPLE STEPS only lets the key open its envelope (a normalled cable), so KEYS sits next to that envelope
        if collections::NAMES[i] != "SAMPLE STEPS" {
            assert_eq!(lay.cell[keys].0, 0, "{}: KEYS starts the patch ({:?})", collections::NAMES[i], lay.cell);
        }
        assert_eq!(lay.cell[out].0, lay.cols - 1, "OUT ends it");
        assert!(lay.cols <= COLS, "{}: a starter patch fits the screen without scrolling ({} columns)", collections::NAMES[i], lay.cols);
    }
    // a loop: exactly one cable is marked, and it is the one that runs back
    let p = fan();
    let lay = layout(&p);
    let back: Vec<usize> = (0..p.cables.len()).filter(|c| lay.feedback[*c]).collect();
    assert_eq!(back.len(), 1, "{back:?}");
    for (c, cb) in p.cables.iter().enumerate() {
        assert_eq!(lay.cell[cb.from].0 >= lay.cell[cb.to].0, lay.feedback[c], "{cb:?}");
    }
    // an envelope sits next to what it drives, not in the first column
    let lead = collections::build(1);
    let lay = layout(&lead);
    for cb in lead.cables.iter().filter(|cb| lead.nodes[cb.from].kind == Kind::Adsr) {
        assert_eq!(lay.cell[cb.from].0 + 1, lay.cell[cb.to].0, "the envelope is one column before its target");
    }
}

#[test]
fn jacks_sit_on_the_card_edges_inside_the_card_and_apart() {
    let card = card_at((1, 1), 0);
    for k in KINDS {
        let s = spec(k);
        assert!(s.ins.len() <= MAXI && s.outs.len() <= MAXO);
        for (output, n) in [(false, s.ins.len()), (true, s.outs.len())] {
            for j in 0..n {
                let (x, y) = port(card, output, j);
                assert_eq!(x as i32, if output { card.x + card.w } else { card.x }, "{} jack {j} is on its edge", s.name);
                assert!(y - PORT_R >= card.y as f32 + 20.0 && y + PORT_R <= (card.y + card.h) as f32, "{} jack {j} is inside the card, under the name", s.name);
                if j > 0 {
                    assert!(y - port(card, output, j - 1).1 >= 2.0 * PORT_R + 2.0, "jacks do not touch");
                }
            }
        }
    }
    assert!(COL_GAP as f32 >= 4.0 * PORT_R + 8.0, "room for the cables between two columns of jacks");
    assert!(CANVAS.x as f32 <= card_at((0, 0), 0).x as f32 - PORT_R, "the first column's jacks are on the canvas");
}

#[test]
fn the_four_kinds_of_cable_differ_by_more_than_colour_and_are_painted() {
    let styles = [cable_style(Class::Audio, false), cable_style(Class::Cv, false), cable_style(Class::Gate, false), cable_style(Class::Audio, true)];
    for i in 0..styles.len() {
        for j in i + 1..styles.len() {
            let (a, b) = (styles[i], styles[j]);
            assert!(a.width != b.width || (a.on, a.off) != (b.on, b.off), "styles {i} and {j} differ only by colour");
        }
    }
    assert!(styles[3].width < styles[1].width && styles[1].width < styles[0].width, "normalled is the faintest, audio the heaviest");
    // a cable arrives where it is sent and leaves horizontally
    let pts = cable_points((100.0, 50.0), (200.0, 120.0));
    assert_eq!((pts[0], pts[CABLE_SEGS]), ((100.0, 50.0), (200.0, 120.0)));
    assert!((pts[1].1 - 50.0).abs() < 1.0 && (pts[CABLE_SEGS - 1].1 - 120.0).abs() < 1.0);
    // on the screen: the mono lead has audio cables (teal) and control cables (amber) inside the canvas
    let mut a = with_patch(collections::build(1));
    a.paint();
    let count = |col: u32| {
        let c = &a.canvas;
        (CANVAS.y..CANVAS.y + CANVAS.h).flat_map(|y| (CANVAS.x..CANVAS.x + CANVAS.w).map(move |x| (x, y))).filter(|(x, y)| c.get(*x, *y) & 0xFF_FFFF == col).count()
    };
    assert!(count(TEAL) > 300, "audio cables: {} px", count(TEAL));
    assert!(count(AMBER) > 100, "control cables: {} px", count(AMBER));
}

#[test]
fn every_block_jack_and_action_of_a_full_patch_is_reachable_by_touch() {
    let mut a = with_patch(chain(MAX_BLOCKS));
    let has = |a: &CircuitsApp, h: Hit| a.ui.zones().iter().any(|(z, _)| *z == h);
    for b in (0..MAX_BLOCKS).chain((0..MAX_BLOCKS).rev()) {
        let mut taps = 0;
        while !has(&a, Hit::Block(b)) {
            let col = layout(&a.ui.patch).cell[b].0;
            let way = if col < a.ui.scroll { Hit::ScrollPrev } else { Hit::ScrollNext };
            tap_zone(&mut a, way);
            taps += 1;
            assert!(taps <= MAX_BLOCKS, "block {b} never came on screen");
        }
        tap_zone(&mut a, Hit::Block(b));
        assert_eq!(a.ui.sel, b);
        for j in 0..spec(a.ui.patch.nodes[b].kind).ins.len() {
            tap_zone(&mut a, Hit::InJack(j));
            assert_eq!(a.ui.armed, Some(j), "block {b} jack {j} arms");
            tap_zone(&mut a, Hit::Block(b));
            assert_eq!(a.ui.armed, None);
        }
    }
    // the D-pad walks every block and the canvas follows it
    for _ in 0..MAX_BLOCKS + 2 {
        a.ui.move_focus(1);
        assert!(has(&a, Hit::Block(a.ui.sel)), "the selected block {} is on screen", a.ui.sel);
    }
    // a finger dragged across the empty part of the canvas pans it
    a.ui.select(0);
    assert_eq!(a.ui.scroll, 0);
    let y = (CANVAS.y + CARD_H + ROW_GAP + 40) as f32;
    a.slint_pointer_pick(500.0, y);
    a.slint_pointer_pick(400.0, y);
    a.slint_pointer_pick(-1.0, -1.0);
    assert_eq!(a.ui.scroll, 1, "dragging left shows the next column");
    // a full patch says so instead of growing
    tap_zone(&mut a, Hit::Add);
    tap_zone(&mut a, Hit::Pick(0));
    assert_eq!(a.ui.patch.nodes.len(), MAX_BLOCKS);
    assert_eq!(a.ui.status, "PATCH IS FULL");
}

#[test]
fn the_add_sheet_offers_every_kind_and_delete_asks_before_it_removes() {
    let mut a = with_patch(collections::build(0));
    let n0 = a.ui.patch.nodes.len();
    for (at, kind) in KINDS.iter().enumerate() {
        tap_zone(&mut a, Hit::Add);
        assert!(a.ui.adding);
        let mut taps = 0;
        while a.ui.pick_page != at / PICKS {
            tap_zone(&mut a, Hit::PickNext);
            taps += 1;
            assert!(taps <= Ui::pick_pages(), "page {} of the sheet is unreachable", at / PICKS);
        }
        tap_zone(&mut a, Hit::Pick(at % PICKS));
        assert!(!a.ui.adding, "picking closes the sheet");
        assert_eq!((a.ui.patch.nodes.len(), a.ui.sel), (n0 + 1, n0));
        assert_eq!(a.ui.patch.nodes[n0].kind, *kind);
        assert!(a.ui.zones().iter().any(|(h, _)| *h == Hit::Block(n0)), "the new block is on screen");
        a.tick(&Input::default());
        assert!(a.ui.status.is_empty(), "{}: {}", spec(*kind).name, a.ui.status);
        // DELETE: one tap asks, anything else takes the question back, the second tap removes
        tap_zone(&mut a, Hit::Del);
        assert!(a.ui.confirm_del && a.ui.patch.nodes.len() == n0 + 1, "the first tap only asks");
        assert_eq!(a.ui.hint_line(), HINT_DELETE);
        tap_zone(&mut a, Hit::Block(n0));
        assert!(!a.ui.confirm_del);
        tap_zone(&mut a, Hit::Del);
        tap_zone(&mut a, Hit::Del);
        assert_eq!(a.ui.patch.nodes.len(), n0, "the second tap removes the block");
    }
    // the sheet can be left without adding, and its tiles are painted
    tap_zone(&mut a, Hit::Add);
    a.paint();
    tap_zone(&mut a, Hit::PickCancel);
    assert!(!a.ui.adding && a.ui.patch.nodes.len() == n0);
    // the collection arrows
    tap_zone(&mut a, Hit::CollNext);
    assert_eq!(a.sh.pick(P_COLL), 1);
    tap_zone(&mut a, Hit::CollPrev);
    assert_eq!(a.sh.pick(P_COLL), 0);
}

#[test]
fn the_add_sheet_zones_are_finger_sized_apart_and_on_screen() {
    let z = build_sheet();
    assert!(z.iter().filter(|(h, _)| matches!(h, Hit::Pick(_))).count() == PICKS);
    for (h, r) in &z {
        assert!(r.w >= MIN_ZONE && r.h >= MIN_ZONE, "{h:?} is {}x{}", r.w, r.h);
        assert!(r.x >= 0 && r.y >= 0 && r.x + r.w <= W && r.y + r.h <= H, "{h:?} is off screen");
    }
    for i in 0..z.len() {
        for j in i + 1..z.len() {
            assert!(z[i].1.gap(&z[j].1) >= MIN_GAP, "{:?} and {:?}", z[i].0, z[j].0);
        }
    }
}

#[test]
fn every_word_on_the_patch_page_fits_where_it_is_drawn_and_is_at_least_14_px() {
    let f = Size::Label.font();
    assert!(Size::Label.px() >= 14, "the smallest text is {} px", Size::Label.px());
    let mut names = std::collections::BTreeSet::new();
    for k in KINDS {
        let s = spec(k);
        assert!(names.insert(s.name), "{} is used twice", s.name);
        assert!(10 + text_w(s.name, f, 1) <= CARD_W - 6, "{} does not fit its card", s.name);
        assert!(36 + text_w(s.name, f, 1) <= 124 - 4, "{} does not fit its tile on the ADD sheet", s.name);
        for j in s.ins {
            assert!(10 + text_w(j.name, f, 1) <= 100 - 28, "input {} of {} does not fit its button", j.name, s.name);
        }
        for j in s.outs {
            // the longest thing a jack button says is "(#24 NAME)"
            assert!(10 + text_w(&format!("(#24 {})", j.name), f, 1) <= 100 - 2, "output {} of {}", j.name, s.name);
        }
    }
    for i in 0..collections::count() {
        assert!(text_w(&Ui::collection_line(i), f, 1) <= PATCH_TEXT_W, "{}", Ui::collection_line(i));
    }
    for h in [HINT_IDLE, HINT_ARMED, HINT_DELETE, HINT_ADD, "PATCH IS FULL", "A PATCH NEEDS A BLOCK"] {
        assert!(text_w(h, f, 1) <= PATCH_TEXT_W, "{h}");
    }
    // the tabs and the app's name share the top row
    let last = tab_rect(PAGES.len() - 1);
    assert!(last.x + last.w + 8 <= W - 12 - text_w("CIRCUITS", Size::Title.font(), 1), "the tabs run into the name");
    for p in PAGES {
        assert!(text_w(p.name(), Size::Body.font(), 1) <= last.w - 8, "{} does not fit its tab", p.name());
    }
}

#[test]
fn a_card_shows_the_wear_of_its_most_worn_part() {
    let mut a = with_patch(collections::build(1));
    let mut p = a.audio_processor().unwrap();
    a.sh.set(P_AGE, 0.0);
    let _ = blocks(p.as_mut(), 2);
    let new = a.ui.health(&a.sh);
    assert_eq!(new.len(), a.ui.patch.nodes.len());
    assert_eq!(new[0].parts, 0, "KEYS is an ideal block");
    assert!(new.iter().all(|h| h.wear == 0.0), "a new unit has no wear");
    // one part worn by hand shows on its block only
    a.sh.set_part_wear(2, 1, Some(0.9));
    let one = a.ui.health(&a.sh);
    assert!((one[2].wear - 0.9).abs() < 1e-6);
    assert!(one.iter().enumerate().all(|(b, h)| b == 2 || h.wear == 0.0));
    // AGE wears every block that has parts, the envelope's electrolytic the most
    a.sh.set(P_AGE, 1.0);
    let _ = blocks(p.as_mut(), 2);
    let old = a.ui.health(&a.sh);
    let adsr = a.ui.patch.nodes.iter().position(|n| n.kind == Kind::Adsr).unwrap();
    assert!((old[adsr].wear - 1.0).abs() < 1e-6, "an electrolytic at AGE 1 is worn out");
    assert!(old.iter().all(|h| h.parts == 0 || h.wear > 0.1));
    assert!(old.iter().all(|h| h.err.is_finite()));
    a.paint();
    let _ = (tap, zone);
}

// ---- ENV: the wear map and the drift scope ----

#[test]
fn the_env_page_has_a_wear_map_and_a_drift_scope_that_fit_and_tell_the_truth() {
    use super::engine::Shared;
    let zones = build(Page::Env);
    for r in [ENV_MAP, ENV_SCOPE] {
        assert!(r.x >= 0 && r.x + r.w <= W && r.y + r.h <= H - 34, "{r:?} is off screen or on the readout line");
        for (h, z) in &zones {
            assert!(r.gap(z) >= MIN_GAP, "{r:?} is {} px from {h:?}", r.gap(z));
        }
    }
    assert!(ENV_MAP.gap(&ENV_SCOPE) >= MIN_GAP);
    let f = Size::Label.font();
    for b in 0..MAX_BLOCKS {
        let c = Ui::map_cell(b);
        assert!(c.x >= ENV_MAP.x + 4 && c.x + c.w <= ENV_MAP.x + ENV_MAP.w - 4 && c.y >= ENV_MAP.y + 24 && c.y + c.h <= ENV_MAP.y + ENV_MAP.h - 4, "cell {b} leaves the map");
        assert!(text_w("24", f, 1) <= c.w && Size::Label.px() <= c.h, "a block number fits its cell");
        for o in 0..b {
            assert!(c.gap(&Ui::map_cell(o)) >= 2, "cells {o} and {b} touch");
        }
    }
    for k in KINDS {
        let worst = Health { parts: 1, wear: 1.0, err: -1234.5 };
        assert!(text_w(&Ui::map_line(23, spec(k), &worst), f, 1) <= ENV_MAP.w - 20, "{}", Ui::map_line(23, spec(k), &worst));
    }
    // the map: every block's most worn part and its error in its own unit, as the model has them
    let mut a = with_patch(collections::build(1));
    let mut p = a.audio_processor().unwrap();
    a.sh.set(P_AGE, 0.6);
    let _ = blocks(p.as_mut(), 2);
    a.sh.set_part_wear(2, 0, Some(0.95));
    let h = a.ui.health(&a.sh);
    assert_eq!(Ui::worst_block(&h), Some(2), "the block with the part worn by hand is the worst: {h:?}");
    let (env, th) = (a.sh.env_now(), a.sh.rises());
    for b in 0..h.len() {
        let u = a.ui.unit_of(&a.sh, b);
        let knob: [f32; super::blocks::MAXK] = std::array::from_fn(|k| a.sh.knob_n(b, k));
        let want = u.metric(&super::blocks::Upd { env: &env, th: &th, rail: super::blocks::Rail::NOMINAL, sr: 48_000.0 }, &knob);
        assert_eq!(h[b].err.to_bits(), want.to_bits(), "block {b}");
    }
    assert_eq!(Ui::worst_block(&a.ui.health(&Shared::new())[..1]), None, "KEYS alone has nothing to wear");
    // the scope: after a cold start the pitch error walks, a point every half second of audio
    a.sh.set(P_AGE, 0.0);
    a.sh.set(P_WARM, 1.0);
    let _ = blocks(p.as_mut(), 2);
    Ui::cold_start(&a.sh);
    let _ = blocks(p.as_mut(), 2);
    a.ui.drift.clear();
    for _ in 0..120 {
        let _ = blocks(p.as_mut(), 47);
        a.ui.sample_drift(&a.sh);
        a.ui.sample_drift(&a.sh);
    }
    let d = a.ui.drift.clone();
    assert!(d.len() >= 100 && d.len() <= 121, "one point per half second of audio, not per call: {}", d.len());
    let (lo, hi) = d.iter().fold((f32::MAX, f32::MIN), |(x, y), v| (x.min(*v), y.max(*v)));
    assert!(d.iter().all(|v| v.is_finite()) && hi - lo > 0.01 && hi - lo < 25.0, "a minute of warm-up moved the pitch from {lo} to {hi} cents");
    assert!((d[d.len() - 1] - a.ui.osc_error(&a.sh).unwrap()).abs() < 0.05, "the last point is the error now");
    for _ in 0..180 {
        let _ = blocks(p.as_mut(), 47);
        a.ui.sample_drift(&a.sh);
    }
    assert_eq!(a.ui.drift.len(), DRIFT_POINTS, "the scope keeps two minutes");
    // on the screen: a green trace inside the scope, cells inside the map
    a.ui.goto(Page::Env);
    a.paint();
    let green = (ENV_SCOPE.y..ENV_SCOPE.y + ENV_SCOPE.h).flat_map(|y| (ENV_SCOPE.x..ENV_SCOPE.x + ENV_SCOPE.w).map(move |x| (x, y))).filter(|(x, y)| a.canvas.get(*x, *y) & 0xFF_FFFF == GREEN).count();
    assert!(green > 100, "the trace is drawn: {green} px");
    // with WARM-UP off the unit is at steady state: a flat line
    a.sh.set(P_WARM, 0.0);
    let _ = blocks(p.as_mut(), 2);
    a.ui.drift.clear();
    for _ in 0..20 {
        let _ = blocks(p.as_mut(), 47);
        a.ui.sample_drift(&a.sh);
    }
    let (lo, hi) = a.ui.drift.iter().fold((f32::MAX, f32::MIN), |(x, y), v| (x.min(*v), y.max(*v)));
    assert!(hi - lo < 1e-3, "steady state: {lo} to {hi}");
}
