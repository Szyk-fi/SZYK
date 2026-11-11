//! M6 acceptance: the BENCH page. Layout, reachability by touch and by the hardware keys, random edits that never
//! break the board, the complexity limit, and a board wrapped as a block that plays in the patch.
use super::bench::*;
use super::blocks::{spec, Kind};
use super::discrete::{self as d, starters, Comp, El, Fault, ELS};
use super::engine::Shared;
use super::graph::{compile, VOICE_BUDGET};
use super::model::rng::{hash, unit01};
use super::params::*;
use super::tests::{blocks, fresh, pads, rms, tap_zone};
use super::ui::*;
use super::CircuitsApp;
use crate::app::{App, Input};
use crate::apps::pedalboard::canvas::{text_w, Canvas};

fn on_bench() -> CircuitsApp {
    let mut a = fresh();
    a.ui.goto(Page::Bench);
    a
}
/// The same parts on the same nodes, with the same values to a hundredth of a percent (a value stepped up and down
/// again is not the same to the bit).
fn same(a: &[Comp], b: &[Comp]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.el == y.el && x.n == y.n && (x.value - y.value).abs() <= 1e-4 * y.value.abs() && (x.pos - y.pos).abs() < 1e-4)
}
fn taps(a: &mut CircuitsApp, h: Hit, n: usize) {
    for _ in 0..n {
        tap_zone(a, h);
    }
}

#[test]
fn the_bench_zones_are_finger_sized_apart_on_screen_and_clear_of_the_instrument_panel() {
    let schem_zones = { let mut z = super::ui::build(Page::Patch).into_iter().filter(|(h, _)| matches!(h, Hit::Tab(_))).collect::<Vec<_>>(); z.extend(build_schem()); z };
    for (name, z) in [("bench", super::ui::build(Page::Bench)), ("bench", schem_zones), ("tray", { let mut z = super::ui::build(Page::Patch).into_iter().filter(|(h, _)| matches!(h, Hit::Tab(_))).collect::<Vec<_>>(); z.extend(build_tray()); z })] {
        for (h, r) in &z {
            assert!(r.w >= MIN_ZONE && r.h >= MIN_ZONE, "{name} {h:?} is {}x{}", r.w, r.h);
            assert!(r.x >= 0 && r.y >= 0 && r.x + r.w <= W && r.y + r.h <= H - 34, "{name} {h:?} is off screen or on the readout line");
            if name == "bench" {
                assert!(r.gap(&BENCH_SIDE) >= MIN_GAP, "{h:?} is {} px from the instrument panel", r.gap(&BENCH_SIDE));
            }
        }
        for i in 0..z.len() {
            for j in i + 1..z.len() {
                assert!(z[i].1.gap(&z[j].1) >= MIN_GAP, "{name}: {:?} and {:?} are {} px apart", z[i].0, z[j].0, z[i].1.gap(&z[j].1));
            }
        }
    }
    assert_eq!(build_tray().iter().filter(|(h, _)| matches!(h, Hit::BPick(_))).count(), ELS.len(), "every kind of part has a tile");
    let s = BENCH_SCOPE;
    assert!(s.x >= BENCH_SIDE.x + 8 && s.x + s.w <= BENCH_SIDE.x + BENCH_SIDE.w - 8 && s.y >= BENCH_SIDE.y + 64 && s.y + s.h <= BENCH_SIDE.y + BENCH_SIDE.h - 28, "the scope is inside the panel, under its three lines and over its foot");
    assert!(BENCH_SIDE.y + BENCH_SIDE.h <= H - 34 && BENCH_STATUS_Y + Size::Label.px() <= H - 34 && BENCH_STATUS_Y >= 356 + 56 + 8);
}

#[test]
fn every_word_on_the_bench_fits_where_it_is_drawn() {
    let f = Size::Label.font();
    let row = super::ui::build(Page::Bench).into_iter().find(|(h, _)| *h == Hit::BPart(0)).unwrap().1;
    let field = super::ui::build(Page::Bench).into_iter().find(|(h, _)| *h == Hit::BField).unwrap().1;
    for el in ELS {
        // the worst a part can say: the highest node on every pin, the longest value, a wear of its own
        let (_, lo, hi, _) = el.value();
        for v in [lo, hi, el.value().0, 4.7e3, 22e-9] {
            let mut c = Comp::new(el, &[31, 31, 31, 31]);
            c.value = v;
            c.pos = 1.0;
            let name = format!("U48 {}", el.name());
            assert!(44 + text_w(&name, f, 1) + 8 + text_w(&value_text(&c), f, 1) + 12 <= row.w, "{name} {}", value_text(&c));
            assert!(44 + text_w(&pins_text(&c), f, 1) + 8 + text_w("W 100%", f, 1) + 12 <= row.w, "{}", pins_text(&c));
            assert!(36 + text_w(el.name(), f, 1) <= 124 - 4, "{} fits its tile in the tray", el.name());
            let mut b = Bench::new();
            b.net.comps = vec![c];
            b.wear = vec![None];
            for k in 0..b.fields() {
                b.field = k;
                assert!(10 + text_w(&b.field_text(), f, 1) <= field.w - 8 && 10 + text_w(&b.field_text(), f, 1) <= BENCH_SIDE.w - 8, "{}", b.field_text());
            }
            assert!(b.fields() >= el.pins().len());
        }
    }
    assert_eq!(value_text(&Comp::new(El::R, &[1, 2]).val(4700.0)), "4.7K");
    assert_eq!(value_text(&Comp::new(El::CFilm, &[1, 2]).val(10e-9)), "10N");
    assert_eq!(value_text(&Comp::new(El::Ota, &[1, 2, 3]).val(0.5e-3)), "500UA");
    assert_eq!(value_text(&Comp::new(El::Pot, &[1, 2, 3]).val(1e6).at(0.25)), "1MEG @25%");
    assert_eq!(value_text(&Comp::new(El::Npn, &[1, 2, 3])), "");
    // the one status line: every starter's lesson, every fault, the wrap messages
    let mut lines: Vec<String> = (0..starters::NAMES.len()).map(|i| format!("{}: {}", starters::NAMES[i], starters::LESSONS[i]).to_uppercase()).collect();
    let net = starters::build(0);
    for fl in [Fault::Empty, Fault::TooManyParts(48), Fault::TooManyNonlinear(13), Fault::TooManyNodes, Fault::NoGround, Fault::Shorted(0), Fault::SupplyShorted, Fault::Floating(31), Fault::NoProbe, Fault::Singular] {
        lines.push(format!("NOT WRAPPED: {}", fl.words(&net)));
    }
    lines.push("WRAPPED AS BLOCK #24: WIRE IT ON THE PATCH PAGE".into());
    lines.push("RUNS: 48 PARTS, 12 OF 12 THAT BEND".into());
    lines.push("PICK THE PART TO ADD. IT ARRIVES ON A NEW NODE".into());
    for l in lines {
        assert!(text_w(&l, f, 1) <= BENCH_STATUS_W, "{l}");
    }
    for (i, s) in SIGNALS.iter().enumerate() {
        assert!(10 + text_w(s, f, 1) <= 136 - 8, "signal {i}");
    }
}

#[test]
fn a_board_is_built_by_touch_from_a_bare_board_runs_on_the_bench_and_plays_as_a_block() {
    let mut a = on_bench();
    let mut p = a.audio_processor().unwrap();
    taps(&mut a, Hit::BStarterNext, 5);
    assert_eq!(a.ui.bench.net.name, "BARE BOARD");
    assert!(a.ui.bench.net.comps.is_empty());
    a.paint();
    assert_eq!(a.ui.bench.fault().unwrap(), "THE BOARD IS EMPTY: ADD A PART");
    let pick = |el: El| Hit::BPick(ELS.iter().position(|e| *e == el).unwrap());
    // a resistor from IN A to a new node
    tap_zone(&mut a, Hit::BAdd);
    assert!(a.ui.bench.adding);
    a.paint();
    tap_zone(&mut a, pick(El::R));
    assert_eq!(a.ui.bench.net.comps[0].n[..2], [d::FIRST_FREE, d::GND], "a new part arrives on a new node");
    assert_eq!(a.ui.bench.field_text(), "PIN A ON N1");
    taps(&mut a, Hit::BMinus, 3);
    assert_eq!(a.ui.bench.field_text(), "PIN A ON IN A");
    tap_zone(&mut a, Hit::BField);
    taps(&mut a, Hit::BPlus, 6);
    assert_eq!(a.ui.bench.field_text(), "PIN B ON N1");
    tap_zone(&mut a, Hit::BField);
    assert_eq!(a.ui.bench.field_text(), "VALUE 10K");
    taps(&mut a, Hit::BPlus, 6);
    assert!((a.ui.bench.net.comps[0].value / 100e3 - 1.0).abs() < 1e-3, "six steps are a decade: {}", a.ui.bench.net.comps[0].value);
    taps(&mut a, Hit::BMinus, 6);
    tap_zone(&mut a, Hit::BField);
    assert_eq!(a.ui.bench.field_text(), "WEAR AGE", "a part's own wear is its last field");
    tap_zone(&mut a, Hit::BField);
    assert_eq!(a.ui.bench.field_text(), "PIN A ON IN A", "the fields go round");
    // a capacitor from that node to ground, and a probe on it
    tap_zone(&mut a, Hit::BAdd);
    tap_zone(&mut a, pick(El::CFilm));
    assert_eq!(a.ui.bench.field_text(), "PIN A ON N2");
    tap_zone(&mut a, Hit::BMinus);
    assert!(a.ui.bench.fault().unwrap().starts_with("NO OUTPUT"), "{:?}", a.ui.bench.fault());
    tap_zone(&mut a, Hit::BAdd);
    tap_zone(&mut a, pick(El::Probe));
    assert_eq!(a.ui.bench.net.comps[2].n[0], d::FIRST_FREE, "the probe arrives on the last node");
    assert_eq!(a.ui.bench.fault(), None);
    let want = starters::rc(10e3, 10e-9, false);
    assert!(same(&a.ui.bench.net.comps, &want.comps), "the board built by touch is the RC starter: {:?}", a.ui.bench.net.comps);
    // the bench runs it: the scope has a trace, the selected part has a voltage across it
    a.paint();
    assert_eq!(a.ui.bench.trace.len(), BENCH_SHOW);
    assert!(a.ui.bench.peak > 3.0 && a.ui.bench.peak < 5.1, "220 Hz goes through a 1.6 kHz low-pass: {} V", a.ui.bench.peak);
    assert!(a.ui.bench.across().is_some());
    let green = (BENCH_SCOPE.y..BENCH_SCOPE.y + BENCH_SCOPE.h).flat_map(|y| (BENCH_SCOPE.x..BENCH_SCOPE.x + BENCH_SCOPE.w).map(move |x| (x, y))).filter(|(x, y)| a.canvas.get(*x, *y) & 0xFF_FFFF == GREEN).count();
    assert!(green > 200, "the trace is drawn: {green} px");
    // a brighter test signal comes through lower
    let low = a.ui.bench.peak;
    tap_zone(&mut a, Hit::BSignal);
    a.paint();
    assert!(a.ui.bench.peak < 0.75 * low, "2 kHz is past the corner: {} V", a.ui.bench.peak);
    // wear of its own for one part, shown on its row
    a.ui.bench.select(1);
    a.ui.bench.field = 0;
    taps(&mut a, Hit::BField, 3);
    taps(&mut a, Hit::BPlus, 3);
    assert_eq!(a.ui.bench.field_text(), "WEAR 30%");
    assert!((a.ui.bench.wear[1].unwrap() - 0.3).abs() < 1e-5);
    taps(&mut a, Hit::BMinus, 4);
    assert_eq!(a.ui.bench.wear[1], None, "under zero it follows AGE again");
    assert_eq!(a.ui.bench.field_text(), "WEAR AGE");
    // WRAP: the board becomes a block of the patch
    let n0 = a.ui.patch.nodes.len();
    tap_zone(&mut a, Hit::BWrap);
    assert_eq!(a.ui.patch.nodes.len(), n0 + 1);
    assert_eq!(a.ui.patch.nodes[n0].kind, Kind::Board);
    assert_eq!(a.ui.bench.msg, format!("WRAPPED AS BLOCK #{}: WIRE IT ON THE PATCH PAGE", n0 + 1));
    a.tick(&Input::default());
    assert!(a.ui.status.is_empty(), "{}", a.ui.status);
    // wired between the sine and the VCA of the reference voice by touch, it is in the sound
    tap_zone(&mut a, Hit::Tab(Page::Patch));
    tap_zone(&mut a, Hit::Block(n0));
    tap_zone(&mut a, Hit::InJack(0));
    tap_zone(&mut a, Hit::Block(1));
    tap_zone(&mut a, Hit::Block(3));
    tap_zone(&mut a, Hit::InJack(0));
    tap_zone(&mut a, Hit::Block(n0));
    assert!(a.ui.patch.cables.iter().any(|c| (c.from, c.to, c.inp) == (1, n0, 0)) && a.ui.patch.cables.iter().any(|c| (c.from, c.to, c.inp) == (n0, 3, 0)));
    a.tick(&pads(&[3]));
    let x = blocks(p.as_mut(), 60);
    let through = rms(&x[x.len() / 2..]);
    assert!(x.iter().all(|v| v.is_finite()) && through > 0.01, "the note goes through the board: {through}");
    // the same board with a capacitor a hundred times larger is a much lower low-pass: the note nearly disappears
    a.ui.goto(Page::Bench);
    a.ui.bench.select(1);
    a.ui.bench.field = 0;
    taps(&mut a, Hit::BField, 2);
    assert!(a.ui.bench.field_text().starts_with("VALUE"));
    taps(&mut a, Hit::BPlus, 12);
    tap_zone(&mut a, Hit::BWrap);
    assert_eq!(a.ui.patch.nodes.len(), n0 + 1, "wrapping again replaces the patch's board block");
    a.tick(&pads(&[3]));
    let _ = blocks(p.as_mut(), 30);
    let x = blocks(p.as_mut(), 60);
    assert!(rms(&x[x.len() / 2..]) < 0.25 * through, "a corner at 16 Hz: {} against {through}", rms(&x[x.len() / 2..]));
    // the WEAR page knows the board's parts by their labels, and the PATCH card shows its wear
    assert_eq!(a.ui.part_names(n0), vec!["R1".to_string(), "C1".to_string()]);
    a.sh.set_part_wear(n0, 1, Some(0.8));
    assert!((a.ui.health(&a.sh)[n0].wear - 0.8).abs() < 1e-6);
    for page in [Page::Wear, Page::Block, Page::Patch] {
        a.ui.goto(page);
        a.ui.select(n0);
        a.paint();
    }
    assert_eq!(spec(Kind::Board).name, "BOARD");
}

#[test]
fn the_hardware_keys_reach_every_part_probe_and_field_and_add_delete_name_and_wrap() {
    let mut a = fresh();
    let k = |f: &dyn Fn(&mut Input)| {
        let mut i = Input::default();
        f(&mut i);
        i
    };
    while a.ui.page != Page::Bench {
        a.tick(&k(&|i| i.knob1 = 1));
    }
    for drawn in [true, false] {
        a.ui.bench.load_starter(2);
        a.ui.bench.schematic = drawn;
        a.ui.bench.zoom = Some(1.0);
        let n = a.ui.bench.net.comps.len();
        assert!(n > BENCH_ROWS, "this starter needs the list to scroll");
        let mut seen = std::collections::BTreeSet::new();
        for _ in 0..n {
            let sel = a.ui.bench.sel;
            seen.insert(sel);
            // the part in focus is always on screen: its row in the list, its symbol in the schematic's window
            if drawn {
                assert!(whole_in_window(a.ui.bench.sym_screen(sel).expect("every part has a symbol")), "part {sel} is not in the window");
            } else {
                assert!(a.ui.zones().iter().any(|(h, _)| *h == Hit::BPart(sel - a.ui.bench.scroll)), "part {sel} is not shown");
            }
            // K2 click walks every field of it, K2 changes the one in focus
            let fields = a.ui.bench.fields();
            let mut texts = std::collections::BTreeSet::new();
            for _ in 0..fields {
                texts.insert(a.ui.bench.field_text());
                let before = (a.ui.bench.net.comps[sel], a.ui.bench.wear[sel]);
                a.tick(&k(&|i| i.knob2 = 1));
                assert_ne!((a.ui.bench.net.comps[sel], a.ui.bench.wear[sel]), before, "K2 changes {}", a.ui.bench.field_text());
                a.tick(&k(&|i| i.knob2 = -1));
                assert!(same(&[a.ui.bench.net.comps[sel]], &[before.0]) && a.ui.bench.wear[sel].unwrap_or(0.0).abs() < 1e-6, "and back");
                a.tick(&k(&|i| i.knob2_press = true));
            }
            assert_eq!(texts.len(), fields, "every field of part {sel} can be brought into focus");
            a.tick(&k(&|i| i.navigation_steps = 1));
        }
        assert_eq!(seen.len(), n, "the D-pad reaches every part and both probes");
        assert!(same(&a.ui.bench.net.comps, &starters::pair().comps), "walking changed nothing");
    }
    // R1 opens the tray, the D-pad points at a part, R1 adds it
    let n = a.ui.bench.net.comps.len();
    a.tick(&k(&|i| i.shoulder_press[1] = true));
    assert!(a.ui.bench.adding);
    let want = ELS.iter().position(|e| *e == El::CFilm).unwrap();
    while a.ui.bench.tray_sel != want {
        a.tick(&k(&|i| i.navigation_steps = 1));
    }
    a.tick(&k(&|i| i.shoulder_press[1] = true));
    assert!(!a.ui.bench.adding && a.ui.bench.net.comps.len() == n + 1 && a.ui.bench.net.comps[n].el == El::CFilm && a.ui.bench.sel == n);
    // a K1 click asks, a second one deletes
    a.tick(&k(&|i| i.knob1_press = true));
    assert!(a.ui.bench.confirm_del && a.ui.bench.net.comps.len() == n + 1);
    a.tick(&k(&|i| i.knob1_press = true));
    assert_eq!(a.ui.bench.net.comps.len(), n);
    // L1 with a K2 click is NAME: K2 changes the letter, a click steps to the next one
    a.ui.bench.net.name.clear();
    a.tick(&k(&|i| {
        i.knob2_press = true;
        i.shoulders[0] = true;
    }));
    assert!(a.ui.bench.naming);
    for letter in ['F', 'U', 'Z', 'Z'] {
        let steps = NAME_CHARS.chars().position(|c| c == letter).unwrap() as i32;
        a.tick(&k(&|i| i.knob2 = steps));
        a.tick(&k(&|i| i.knob2_press = true));
    }
    assert_eq!(a.ui.bench.name(), "FUZZ");
    assert_eq!(a.ui.bench.field_text(), "NAME FUZZ______ (5)");
    a.tick(&k(&|i| {
        i.knob2_press = true;
        i.shoulders[0] = true;
    }));
    assert!(!a.ui.bench.naming);
    // L1+R1 wraps, and the block's card carries the name
    let n0 = a.ui.patch.nodes.len();
    a.tick(&k(&|i| {
        i.shoulder_press[1] = true;
        i.shoulders[0] = true;
    }));
    assert_eq!(a.ui.patch.nodes.len(), n0 + 1, "{}", a.ui.bench.msg);
    assert_eq!(a.ui.block_name(n0), "FUZZ");
    assert_eq!(a.ui.block_name(0), "KEYS");
    assert_eq!(a.sh.trim.load(std::sync::atomic::Ordering::Relaxed), 0, "on BENCH, L1+R1 is not SERVICE");
    a.ui.goto(Page::Patch);
    a.paint();
    assert!(a.hint().chars().count() <= crate::contract::HINT_MAX);
}

#[test]
fn delete_asks_first_and_a_board_over_the_limit_is_refused_and_never_runs() {
    let mut a = on_bench();
    a.ui.bench.load_starter(1);
    let n = a.ui.bench.net.comps.len();
    tap_zone(&mut a, Hit::BDel);
    assert!(a.ui.bench.confirm_del && a.ui.bench.net.comps.len() == n, "the first tap only asks");
    tap_zone(&mut a, Hit::BDown);
    assert!(!a.ui.bench.confirm_del);
    taps(&mut a, Hit::BDel, 2);
    assert_eq!(a.ui.bench.net.comps.len(), n - 1);
    assert_eq!(a.ui.bench.wear.len(), n - 1);
    // thirteen diodes: one too many
    a.ui.bench.load_starter(1);
    while a.ui.bench.net.nonlinear() <= d::MAX_NL {
        a.ui.bench.add(El::DSi);
        a.ui.bench.net.comps.last_mut().unwrap().n = [d::FIRST_FREE, d::GND, 0, 0];
    }
    a.paint();
    let f = a.ui.bench.fault().unwrap();
    assert!(f.contains("RUNS 12"), "{f}");
    assert!(a.ui.bench.net.complexity() > 1.0);
    assert!(a.ui.bench.trace.is_empty() && a.ui.bench.across().is_none(), "the board over the limit does not run on the bench");
    let n0 = a.ui.patch.nodes.len();
    tap_zone(&mut a, Hit::BWrap);
    assert_eq!(a.ui.patch.nodes.len(), n0, "and it is not wrapped");
    assert!(a.ui.bench.msg.starts_with("NOT WRAPPED"), "{}", a.ui.bench.msg);
    // a patch that somehow carries such a board is refused by the compiler, in the same words
    let mut p = a.ui.patch.clone();
    let b = p.add(Kind::Board);
    p.nodes[b].board = Some(std::sync::Arc::new(a.ui.bench.net.clone()));
    let e = compile(&p, 1, VOICE_BUDGET).err().expect("refused");
    assert!(e.contains("RUNS 12"), "{e}");
    // a full board says so
    a.ui.bench.load_starter(5);
    for _ in 0..d::MAX_PARTS + 3 {
        a.ui.bench.add(El::R);
    }
    assert_eq!(a.ui.bench.net.comps.len(), d::MAX_PARTS);
    assert!(a.ui.bench.msg.starts_with("THE BOARD IS FULL"));
}

#[test]
fn a_thousand_random_edit_sequences_never_panic_and_leave_a_valid_board() {
    let sh = Shared::new();
    let mut canvas = Canvas::new(W as usize, H as usize);
    let mut wrapped = 0;
    for seq in 0..1000u32 {
        let mut ui = Ui::new();
        ui.goto(Page::Bench);
        ui.bench.load_starter((seq % 6) as usize);
        for step in 0..40u32 {
            let z = ui.zones();
            let (h, r) = z[(unit01(hash(seq, 0xBE2C, step)) * z.len() as f32) as usize % z.len()];
            if matches!(h, Hit::Tab(_)) {
                continue;
            }
            ui.down(&sh, r.x as f32 + r.w as f32 / 2.0, r.y as f32 + r.h as f32 / 2.0);
            ui.up(&sh);
            if h == Hit::BWrap && ui.patch.nodes.iter().any(|n| n.kind == Kind::Board) {
                wrapped += 1;
            }
        }
        let b = &ui.bench;
        assert!(b.net.comps.len() <= d::MAX_PARTS && b.wear.len() == b.net.comps.len(), "sequence {seq}");
        assert!(b.net.comps.is_empty() || b.sel < b.net.comps.len(), "sequence {seq}: the selection points at a part");
        assert!(b.field < b.fields().max(1), "sequence {seq}: the field in focus exists");
        for c in &b.net.comps {
            assert!(c.n.iter().all(|n| (*n as usize) < d::MAX_NODES), "sequence {seq}: a pin is on a node that does not exist");
            let (_, lo, hi, _) = c.el.value();
            assert!(c.value.is_finite() && (hi == 0.0 || (c.value >= lo && c.value <= hi)) && (0.0..=1.0).contains(&c.pos), "sequence {seq}: {c:?}");
        }
        // whatever it is now, it can be looked at, and a patch with it either compiles or says why not
        let _ = b.net.faults();
        if seq % 10 == 0 {
            ui.paint(&mut canvas, &Frame { sh: &sh });
            assert!(ui.bench.trace.iter().all(|v| v.is_finite() && v.abs() <= 100.0));
        }
        match compile(&ui.patch, 1, VOICE_BUDGET) {
            Ok(mut g) => {
                let e = super::model::Env::NEW;
                let th = super::model::expconv::Rises { q1: 6.0, q2: 6.0, res: 6.0 };
                let rp = super::graph::Render { env: &e, th: &th, sr: 48_000.0, level: 1.0, voct: 0.0, rail: 1.0, ctrl_hz: 400.0, quality: 2 };
                g.note_on(60, 1.0);
                let (mut l, mut r) = ([0.0f32; 256], [0.0f32; 256]);
                g.render(&rp, &mut l, &mut r);
                assert!(l.iter().all(|v| v.is_finite()), "sequence {seq}: the patch with the wrapped board renders");
            }
            Err(e) => assert!(!e.is_empty()),
        }
    }
    assert!(wrapped > 20, "some of the random sequences wrapped a board: {wrapped}");
}

// ---- the schematic ----

use super::discrete::{Netlist, GND, IN_A, VPOS};
use super::schem::{self, Schem, BOX};

fn every_part() -> Netlist {
    let mut n = Netlist::named("ALL");
    for (i, el) in ELS.iter().enumerate() {
        let b = d::FIRST_FREE + i as u8;
        n.add(Comp::new(*el, &[b, if i % 3 == 0 { GND } else { b + 1 }, if i % 2 == 0 { VPOS } else { b + 2 }, d::GATE]));
    }
    n
}
fn chain_of_diodes() -> Netlist {
    let mut net = Netlist::named("FULL");
    let mut last = IN_A;
    for k in 0..d::MAX_NL as u8 {
        let node = d::FIRST_FREE + k;
        net.add(Comp::new(El::R, &[last, node]).val(4.7e3));
        net.add(Comp::new(El::CFilm, &[node, GND]).val(4.7e-9));
        net.add(Comp::new(if k % 2 == 0 { El::DSi } else { El::DGe }, &if k % 2 == 0 { [node, GND] } else { [GND, node] }));
        last = node;
    }
    net.add(Comp::new(El::Probe, &[last]));
    net
}
fn random_net(seed: u32) -> Netlist {
    let r = |k: u32| unit01(hash(seed, 0x5C4E, k));
    let mut net = Netlist::named("RANDOM");
    let nodes = d::FIRST_FREE + 1 + (r(1) * 10.0) as u8;
    for i in 0..2 + (r(0) * 22.0) as u32 {
        let el = ELS[(r(10 + i * 8) * ELS.len() as f32) as usize % ELS.len()];
        let pins: [u8; 4] = std::array::from_fn(|j| (r(11 + i * 8 + j as u32) * nodes as f32) as u8);
        net.add(Comp::new(el, &pins));
    }
    net
}
fn schem_boards() -> Vec<Netlist> {
    let mut v: Vec<Netlist> = (0..starters::NAMES.len()).map(starters::build).collect();
    v.push(every_part());
    v.push(chain_of_diodes());
    v.extend((0..300).map(random_net));
    v
}
/// Whether the point lies on the wire (ends included).
fn on(w: &schem::Wire, p: (i32, i32)) -> bool {
    let (x0, x1, y0, y1) = (w.a.0.min(w.b.0), w.a.0.max(w.b.0), w.a.1.min(w.b.1), w.a.1.max(w.b.1));
    p.0 >= x0 && p.0 <= x1 && p.1 >= y0 && p.1 <= y1
}
/// Whether pin `p` on signal node `node` is joined to that node's bus by wires of that node.
fn reaches_bus(s: &Schem, node: u8, p: (i32, i32)) -> bool {
    let Some(&(_, bx, top, bot)) = s.buses.iter().find(|b| b.0 == node) else { return false };
    let on_bus = |q: (i32, i32)| q.0 == bx && q.1 >= top && q.1 <= bot;
    let wires: Vec<&schem::Wire> = s.wires.iter().filter(|w| w.node == node).collect();
    let mut reached = vec![p];
    let mut used = vec![false; wires.len()];
    loop {
        if reached.iter().any(|q| on_bus(*q)) {
            return true;
        }
        let Some(i) = (0..wires.len()).find(|i| !used[*i] && reached.iter().any(|q| on(wires[*i], *q))) else { return false };
        used[i] = true;
        reached.push(wires[i].a);
        reached.push(wires[i].b);
    }
}

#[test]
fn the_schematic_draws_every_part_once_with_no_overlaps_and_every_pin_on_its_node() {
    for net in schem_boards() {
        let s = schem::layout(&net);
        assert_eq!(s, schem::layout(&net), "the layout is the same every time");
        assert_eq!(s.syms.len(), net.comps.len(), "{}: one symbol per part", net.name);
        for (i, a) in s.syms.iter().enumerate() {
            let r = a.rect();
            assert_eq!((a.comp, r.w, r.h), (i, BOX, BOX));
            assert!(BOX >= MIN_ZONE, "a symbol is a finger target");
            assert!(r.x >= 0 && r.y > s.rail_top && r.x + r.w <= s.w && r.y + r.h < s.rail_gnd && s.rail_gnd < s.h, "{}: part {i} at {r:?} is off the sheet or over a rail", net.name);
            for b in &s.syms[..i] {
                assert!(r.gap(&b.rect()) >= MIN_GAP, "{}: parts {} and {i} are {} px apart", net.name, b.comp, r.gap(&b.rect()));
            }
            // every pin is on its node: by wire to the node's bus, by wire to a rail, or by a rail's flag
            let c = &net.comps[i];
            for k in 0..c.el.pins().len() {
                let (node, p) = (c.n[k], a.pins[k]);
                let ok = if node >= IN_A {
                    reaches_bus(&s, node, p)
                } else {
                    s.wires.iter().any(|w| w.node == node && on(w, p) && ((w.b.1 == s.rail_top && node == VPOS) || (w.b.1 == s.rail_gnd && node == GND) || s.tags.iter().any(|t| t.node == node && t.at == w.b)))
                };
                assert!(ok, "{}: pin {} of part {i} ({:?}) does not reach {}", net.name, c.el.pins()[k], c.el, d::node_name(node));
            }
        }
        for (i, w) in s.wires.iter().enumerate() {
            assert!(w.a.0 == w.b.0 || w.a.1 == w.b.1, "{}: a wire runs at an angle", net.name);
            assert!(w.a.0.min(w.b.0) >= 0 && w.a.0.max(w.b.0) <= s.w && w.a.1.min(w.b.1) >= s.rail_top && w.a.1.max(w.b.1) <= s.rail_gnd, "{}: a wire leaves the sheet", net.name);
            // no wire lies along a wire of another node
            for v in &s.wires[..i] {
                if v.node == w.node {
                    continue;
                }
                let along = |a0: i32, a1: i32, b0: i32, b1: i32| a0.max(a1).min(b0.max(b1)) - a0.min(a1).max(b0.min(b1));
                let vertical = w.a.0 == w.b.0 && v.a.0 == v.b.0 && w.a.0 == v.a.0 && along(w.a.1, w.b.1, v.a.1, v.b.1) > 0;
                let level = w.a.1 == w.b.1 && v.a.1 == v.b.1 && w.a.1 == v.a.1 && along(w.a.0, w.b.0, v.a.0, v.b.0) > 0;
                assert!(!vertical && !level, "{}: wires of {} and {} lie on each other: {w:?} {v:?}", net.name, d::node_name(w.node), d::node_name(v.node));
            }
            // no wire runs through a symbol
            for a in &s.syms {
                let r = a.rect();
                let (x0, x1, y0, y1) = (w.a.0.min(w.b.0), w.a.0.max(w.b.0), w.a.1.min(w.b.1), w.a.1.max(w.b.1));
                assert!(x1 <= r.x + 2 || x0 >= r.x + r.w - 2 || y1 <= r.y + 2 || y0 >= r.y + r.h - 2, "{}: a wire of {} runs through part {}: {w:?}", net.name, d::node_name(w.node), a.comp);
            }
        }
        // names: at least 14 px, on the sheet, clear of every symbol
        assert!(Size::Label.px() >= 14);
        let texts = s.names.iter().map(|(k, x, y)| (net.label(*k), *x, *y)).chain(s.labels.iter().map(|(n, x, y)| (d::node_name(*n), *x, *y)));
        for (t, x, y) in texts {
            let r = Rect::new(x, y, 8 * t.len() as i32, 16);
            assert!(r.x >= 0 && r.y >= 0 && r.x + r.w <= s.w && r.y + r.h <= s.h, "{}: the name {t} is off the sheet", net.name);
            for a in &s.syms {
                assert!(r.gap(&a.rect()) >= 0, "{}: the name {t} is on part {}", net.name, a.comp);
            }
        }
    }
}

#[test]
fn the_signal_runs_left_to_right_on_the_schematic_with_ground_along_the_bottom() {
    let s = schem::layout(&starters::rc(10e3, 10e-9, false));
    let bus = |n: u8| s.buses.iter().find(|b| b.0 == n).unwrap().1;
    assert!(bus(IN_A) < bus(d::FIRST_FREE), "IN A is left of the node it feeds");
    // the resistor lies between the two buses, the capacitor stands between its node and the ground rail
    let (r, c, probe) = (s.sym(0).unwrap(), s.sym(1).unwrap(), s.sym(2).unwrap());
    assert!(bus(IN_A) < r.cx && r.cx < bus(d::FIRST_FREE) && matches!(r.turn, schem::Turn::Right));
    assert!(c.cx == bus(d::FIRST_FREE) && c.cy > r.cy && c.cy < s.rail_gnd && matches!(c.turn, schem::Turn::Down));
    assert!(probe.cy < r.cy, "the probe is a flag above its node");
    for b in schem_boards().iter().take(8) {
        let s = schem::layout(b);
        assert!(s.syms.iter().all(|a| a.cy + BOX / 2 < s.rail_gnd && a.cy - BOX / 2 > s.rail_top), "{}", b.name);
        // columns in the order the signal reaches them: a node is never left of every node it is fed from
        let xs: Vec<i32> = s.buses.iter().map(|b| b.1).collect();
        assert!(xs.windows(2).all(|w| w[0] < w[1]), "{}: the buses are in order", b.name);
    }
    // a diode drawn the other way round when its pins are the other way round
    let mut net = starters::clipper();
    let a = schem::layout(&net).sym(1).unwrap().turn;
    net.comps[1].n.swap(0, 1);
    assert_ne!(schem::layout(&net).sym(1).unwrap().turn, a);
}

#[test]
fn the_schematic_is_the_default_view_a_tap_selects_a_drag_pans_and_wear_tints() {
    let mut a = on_bench();
    assert!(a.ui.bench.schematic && a.ui.zones().iter().any(|(h, _)| *h == Hit::BSchem));
    a.ui.bench.net = chain_of_diodes();
    a.ui.bench.wear = vec![None; a.ui.bench.net.comps.len()];
    assert_eq!(a.ui.bench.zoom, None, "a board opens in FIT");
    a.ui.bench.zoom = Some(1.0);
    a.ui.bench.select(2);
    let s = a.ui.bench.schem();
    assert!(s.w > BENCH_VIEW.w, "this board is wider than the window: {}", s.w);
    // a tap on a symbol selects that part (the list and the panel follow, they share the selection)
    let r = a.ui.bench.sym_screen(1).unwrap();
    let at = (r.0 + r.2 / 2.0, r.1 + r.3 / 2.0);
    assert!(BENCH_VIEW.contains(at.0, at.1));
    a.slint_pointer_pick(at.0, at.1);
    a.slint_pointer_pick(-1.0, -1.0);
    assert_eq!(a.ui.bench.sel, 1);
    // a drag pans, and stops at the sheet's edge
    let pan = a.ui.bench.pan;
    a.slint_pointer_pick(400.0, 200.0);
    a.slint_pointer_pick(250.0, 200.0);
    a.slint_pointer_pick(-1.0, -1.0);
    assert_eq!(a.ui.bench.pan.0, pan.0 + 150, "dragging left shows what is right");
    for _ in 0..40 {
        a.slint_pointer_pick(400.0, 200.0);
        a.slint_pointer_pick(100.0, 200.0);
        a.slint_pointer_pick(-1.0, -1.0);
    }
    assert_eq!(a.ui.bench.pan.0, s.w - BENCH_VIEW.w);
    // selecting a part that is out of the window brings it in
    a.ui.bench.select(0);
    assert!(whole_in_window(a.ui.bench.sym_screen(0).unwrap()));
    // wear tints a symbol: a part worn out by hand is drawn in another colour than its new neighbours
    assert_ne!(wear_tint(0.0), wear_tint(1.0));
    let count = |a: &CircuitsApp, col: u32| (BENCH_VIEW.y..BENCH_VIEW.y + BENCH_VIEW.h).flat_map(|y| (BENCH_VIEW.x..BENCH_VIEW.x + BENCH_VIEW.w).map(move |x| (x, y))).filter(|(x, y)| a.canvas.get(*x, *y) & 0xFF_FFFF == col).count();
    a.paint();
    let (new, worn) = (count(&a, wear_tint(0.0)), count(&a, wear_tint(1.0)));
    a.ui.bench.wear[0] = Some(1.0);
    a.paint();
    assert!(new > 100 && count(&a, wear_tint(1.0)) > worn + 20 && count(&a, wear_tint(0.0)) < new, "{new} px new, {} px worn", count(&a, wear_tint(1.0)));
    assert!(count(&a, GREEN) > 50, "the selected part is outlined");
    // nothing of the schematic is painted outside its window
    for (x, y) in [(BENCH_VIEW.x + BENCH_VIEW.w + 2, 100), (BENCH_VIEW.x + 100, BENCH_VIEW.y + BENCH_VIEW.h + 5)] {
        let px = a.canvas.get(x, y) & 0xFF_FFFF;
        assert!(px != wear_tint(0.0) && px != DIM, "({x}, {y}) is {px:06X}");
    }
    // LIST shows the same parts as rows, DRAWN comes back
    tap_zone(&mut a, Hit::BView);
    assert!(!a.ui.bench.schematic && a.ui.zones().iter().any(|(h, _)| matches!(h, Hit::BPart(_))));
    a.paint();
    tap_zone(&mut a, Hit::BView);
    assert!(a.ui.bench.schematic);
    // NAME by touch: the letter in focus changes with - / +, FIELD steps along the name
    a.ui.bench.net.name.clear();
    tap_zone(&mut a, Hit::BName);
    taps(&mut a, Hit::BPlus, 2);
    tap_zone(&mut a, Hit::BField);
    tap_zone(&mut a, Hit::BPlus);
    assert_eq!(a.ui.bench.name(), "BA");
    tap_zone(&mut a, Hit::BName);
    assert!(!a.ui.bench.naming);
}

/// Whether a box on the screen (x, y, w, h) lies wholly in the schematic's window.
fn whole_in_window(r: (f32, f32, f32, f32)) -> bool {
    let v = BENCH_VIEW;
    r.0 >= v.x as f32 && r.1 >= v.y as f32 && r.0 + r.2 <= (v.x + v.w) as f32 && r.1 + r.3 <= (v.y + v.h) as f32
}

#[test]
fn a_board_opens_in_fit_with_all_of_it_in_the_window_and_zoom_steps_in_and_out() {
    let mut a = on_bench();
    let mask = MASK & 0xFF_FFFF;
    for i in 0..starters::NAMES.len() {
        a.ui.bench.zoom = Some(1.5);
        a.ui.bench.pan = (300, 300);
        a.ui.bench.load_starter(i);
        assert_eq!(a.ui.bench.zoom, None, "{}: a board opens in FIT", starters::NAMES[i]);
        let s = a.ui.bench.schem();
        let k = Bench::fit_scale(&s);
        assert!(k <= 1.0 && s.w as f32 * k <= BENCH_VIEW.w as f32 + 0.01 && s.h as f32 * k <= BENCH_VIEW.h as f32 + 0.01, "{}: the sheet is larger than the window at {k}", starters::NAMES[i]);
        a.paint();
        assert_eq!(a.ui.bench.pan, (0, 0));
        for c in 0..a.ui.bench.net.comps.len() {
            assert!(whole_in_window(a.ui.bench.sym_screen(c).unwrap()), "{}: part {c} is not wholly in the window", starters::NAMES[i]);
        }
        // nothing is cut off: no ink on the window's outermost pixels, and none of the schematic's ink outside it
        let v = BENCH_VIEW;
        let edge = (v.x..v.x + v.w).flat_map(|x| [(x, v.y), (x, v.y + v.h - 1)]).chain((v.y..v.y + v.h).flat_map(|y| [(v.x, y), (v.x + v.w - 1, y)]));
        for (x, y) in edge {
            assert_eq!(a.canvas.get(x, y) & 0xFF_FFFF, mask, "{}: something is drawn up to the window's edge at ({x}, {y})", starters::NAMES[i]);
        }
        // every part can be tapped where it is drawn
        for c in 0..a.ui.bench.net.comps.len() {
            let r = a.ui.bench.sym_screen(c).unwrap();
            a.slint_pointer_pick(r.0 + r.2 / 2.0, r.1 + r.3 / 2.0);
            a.slint_pointer_pick(-1.0, -1.0);
            assert_eq!(a.ui.bench.sel, c, "{}: a tap on part {c}", starters::NAMES[i]);
        }
    }
    // at any scale and pan, nothing of the schematic is painted outside its window
    a.ui.bench.net = chain_of_diodes();
    a.ui.bench.wear = vec![None; a.ui.bench.net.comps.len()];
    a.ui.bench.select(0);
    a.ui.bench.zoom = None;
    let ink = |a: &CircuitsApp| {
        let v = BENCH_VIEW;
        let mut n = 0;
        for y in v.y - 4..v.y + v.h + 4 {
            for x in v.x - 4..v.x + v.w + 4 {
                // (the panel's four rounded corners are not the board's colour)
                let corner = (x < v.x || x >= v.x + v.w) && (y < v.y || y >= v.y + v.h);
                if !corner && !v.contains(x as f32, y as f32) && a.canvas.get(x, y) & 0xFF_FFFF != mask {
                    n += 1;
                }
            }
        }
        n
    };
    a.paint();
    assert!(Bench::fit_scale(&a.ui.bench.schem()) < 0.75, "this board is drawn small in FIT");
    assert_eq!(ink(&a), 0);
    // ZOOM + goes up the steps and stops at the largest, ZOOM - comes back down and ends in FIT
    let mut seen = vec![];
    for _ in 0..8 {
        tap_zone(&mut a, Hit::BZoomIn);
        seen.push(a.ui.bench.zoom);
        a.ui.bench.pan = (10_000, 10_000);
        a.paint();
        assert_eq!(ink(&a), 0, "at {:?}", a.ui.bench.zoom);
        let s = a.ui.bench.schem();
        let k = a.ui.bench.scale(&s);
        assert_eq!(a.ui.bench.pan.0, (s.w as f32 * k).ceil() as i32 - BENCH_VIEW.w, "the pan stops at the sheet's edge");
    }
    assert_eq!(a.ui.bench.zoom, Some(*ZOOMS.last().unwrap()));
    assert!(seen.windows(2).all(|w| w[0] <= w[1]));
    for _ in 0..8 {
        tap_zone(&mut a, Hit::BZoomOut);
    }
    assert_eq!(a.ui.bench.zoom, None);
    tap_zone(&mut a, Hit::BZoomIn);
    assert!(a.ui.bench.zoom.is_some());
    tap_zone(&mut a, Hit::BFit);
    assert_eq!(a.ui.bench.zoom, None);
}
