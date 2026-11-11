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
    for (name, z) in [("bench", super::ui::build(Page::Bench)), ("tray", { let mut z = super::ui::build(Page::Patch).into_iter().filter(|(h, _)| matches!(h, Hit::Tab(_))).collect::<Vec<_>>(); z.extend(build_tray()); z })] {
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
        assert!(10 + text_w(s, f, 1) <= 152 - 8, "signal {i}");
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
    taps(&mut a, Hit::BWearUp, 3);
    assert!((a.ui.bench.wear[1].unwrap() - 0.3).abs() < 1e-5);
    taps(&mut a, Hit::BWearDown, 4);
    assert_eq!(a.ui.bench.wear[1], None, "under zero it follows AGE again");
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
fn the_hardware_keys_reach_every_part_probe_and_field() {
    let mut a = fresh();
    let k = |f: &dyn Fn(&mut Input)| {
        let mut i = Input::default();
        f(&mut i);
        i
    };
    while a.ui.page != Page::Bench {
        a.tick(&k(&|i| i.knob1 = 1));
    }
    a.ui.bench.load_starter(2);
    let n = a.ui.bench.net.comps.len();
    assert!(n > BENCH_ROWS, "this starter needs the list to scroll");
    let mut seen = std::collections::BTreeSet::new();
    for _ in 0..n {
        seen.insert(a.ui.bench.sel);
        // the part in focus is always on screen
        assert!(a.ui.zones().iter().any(|(h, _)| *h == Hit::BPart(a.ui.bench.sel - a.ui.bench.scroll)), "part {} is not shown", a.ui.bench.sel);
        // K2 click walks every field of it, K2 changes the one in focus
        let fields = a.ui.bench.fields();
        let mut texts = std::collections::BTreeSet::new();
        for _ in 0..fields {
            texts.insert(a.ui.bench.field_text());
            let before = a.ui.bench.net.comps[a.ui.bench.sel];
            a.tick(&k(&|i| i.knob2 = 1));
            assert_ne!(a.ui.bench.net.comps[a.ui.bench.sel], before, "K2 changes {}", a.ui.bench.field_text());
            a.tick(&k(&|i| i.knob2 = -1));
            assert!(same(&[a.ui.bench.net.comps[a.ui.bench.sel]], &[before]), "and back");
            a.tick(&k(&|i| i.knob2_press = true));
        }
        assert_eq!(texts.len(), fields, "every field of part {} can be brought into focus", a.ui.bench.sel);
        a.tick(&k(&|i| i.navigation_steps = 1));
    }
    assert_eq!(seen.len(), n, "the D-pad reaches every part and both probes");
    assert!(same(&a.ui.bench.net.comps, &starters::pair().comps), "walking changed nothing");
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
