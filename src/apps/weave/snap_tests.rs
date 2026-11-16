//! Weave on the SNAP: keys-only walks, the number of presses each job takes, and the fit of the 320 x 240 screen.
//! Nothing here ran on the SNAP itself; the simulator feeds the same `Keys` a driver would.

use super::rules::{effective, EMPTY};
use super::tests::app;
use super::*;
use crate::snap_input::{Key, Script, CHAR_W};

fn snap_app() -> WeaveApp {
    let mut a = app();
    a.layout = SNAP;
    a
}

fn on_steps(a: &WeaveApp, t: usize) -> Vec<usize> {
    (0..a.p.tracks[t].len as usize).filter(|i| a.p.tracks[t].steps[*i].on).collect()
}

/// Types a code the way a thumb does: a pad for 0 to F, SHIFT and a pad for G to Z.
fn type_code(s: &mut Script<WeaveApp>, code: &str) {
    for c in code.chars() {
        let v = seed::symbol_value(c).expect("a symbol");
        if v < 16 {
            s.tap(Key::Pad(v));
        } else {
            s.chord(Key::Pad(v - 16));
        }
    }
}

#[test]
fn hear_the_loop_in_one_press() {
    let mut a = snap_app();
    assert_eq!(a.running(), Some(false));
    let mut s = Script::new(&mut a);
    s.tap(Key::Play);
    assert_eq!(s.presses, 1);
    assert_eq!(a.running(), Some(true));
}

#[test]
fn four_on_the_floor_is_four_presses() {
    let mut a = snap_app();
    let mut s = Script::new(&mut a);
    // the kick is selected, with steps 1 and 11 on: switch 11 off, 5, 9 and 13 on
    for pad in [10, 4, 8, 12] {
        s.tap(Key::Pad(pad));
    }
    let n = s.presses;
    assert!(n <= 6, "four on the floor took {n} presses");
    assert_eq!(on_steps(&a, 0), vec![0, 4, 8, 12]);
}

#[test]
fn a_ratchet_is_four_presses() {
    let mut a = snap_app();
    let mut s = Script::new(&mut a);
    s.tap(Key::F(0)); // SHAPE
    s.tap(Key::Pad(0)); // the first kick
    s.tap(Key::F(2)); // the row after NOTE: RATCHET
    s.tap(Key::Plus);
    let n = s.presses;
    assert!(n <= 5, "a ratchet took {n} presses");
    assert_eq!(a.layer, Layer::Shape);
    assert_eq!(a.p.tracks[0].steps[0].ratchet, 2);
}

#[test]
fn a_euclidean_rule_is_three_presses_and_four_hits_six_more() {
    let mut a = snap_app();
    let mut s = Script::new(&mut a);
    s.times(Key::F(0), 2); // RULES
    s.tap(Key::Rec); // add one: Euclid
    assert_eq!(s.presses, 3);
    assert_eq!(s.app.tr().rules.len(), 1);
    assert_eq!(s.app.rule().unwrap().kind, RuleKind::Euclid);
    s.times(Key::F(2), 2); // AMOUNT
    s.tap(Key::Minus); // 5 hits becomes 4
    let n = s.presses;
    assert!(n <= 7, "four Euclidean hits took {n} presses");
    let t = a.tr();
    let mut eff = EMPTY;
    effective(&t.steps, t.len as usize, &t.rules, 0, &mut eff);
    assert_eq!(eff.iter().take(16).filter(|x| x.on).count(), 4);
    assert!(eff[0].on && eff[4].on && eff[8].on && eff[12].on, "four in sixteen is four on the floor");
    // the stored steps are untouched
    assert_eq!(on_steps(&a, 0), vec![0, 10]);
}

#[test]
fn a_tracks_length_is_two_presses() {
    let mut a = snap_app();
    let mut s = Script::new(&mut a);
    s.chord(Key::Pad(11));
    assert_eq!(s.presses, 2);
    assert_eq!(s.app.tr().len, 12);
    s.tap(Key::F(1)); // the snare
    s.chord(Key::Pad(4));
    assert_eq!(a.p.tracks[1].len, 5);
    assert_eq!(a.p.tracks[0].len, 12, "each track has its own length");
}

#[test]
fn shift_play_mutes_and_the_tempo_is_shift_plus_minus() {
    let mut a = snap_app();
    let mut s = Script::new(&mut a);
    s.chord(Key::Play);
    assert!(a.p.tracks[0].mute);
    let mut s = Script::new(&mut a);
    s.chord(Key::Plus);
    assert_eq!(a.p.bpm, 101);
}

#[test]
fn layers_and_rows_walk_with_f_keys() {
    let mut a = snap_app();
    let mut s = Script::new(&mut a);
    for want in [Layer::Shape, Layer::Rules, Layer::Wire, Layer::Tap] {
        s.tap(Key::F(0));
        assert_eq!(s.app.layer, want);
    }
    s.tap(Key::F(2));
    assert_eq!(s.app.focus, 1);
    s.chord(Key::F(2));
    assert_eq!(s.app.focus, 0);
    s.tap(Key::Home);
    assert_eq!(s.app.layer, Layer::Shape);
    s.chord(Key::Home);
    assert_eq!(s.app.layer, Layer::Tap);
}

#[test]
fn a_wire_is_added_with_rec_and_moves_with_the_hand() {
    let mut a = snap_app();
    let mut s = Script::new(&mut a);
    s.times(Key::F(0), 3); // WIRE
    s.tap(Key::Rec);
    assert_eq!(s.presses, 4);
    assert_eq!(a.p.wires.len(), 1);
    assert_eq!(a.sh.read_back().wires.len(), 1);
}

#[test]
fn make_share_load_and_export_with_keys_only() {
    // A makes a pattern: a few steps, a rule, a hold of character
    let mut a = snap_app();
    {
        let mut s = Script::new(&mut a);
        s.tap(Key::Pad(4));
        s.tap(Key::F(1)); // the snare
        s.tap(Key::Pad(6));
        s.times(Key::F(0), 2);
        s.tap(Key::Rec);
        s.tap(Key::F(3)); // SHARE
    }
    assert_eq!(a.view, View::Share);
    let code = a.code.clone();
    assert!(seed::decode(&code).is_ok());
    // B loads it by typing
    let mut b = snap_app();
    let presses;
    {
        let mut s = Script::new(&mut b);
        s.tap(Key::F(3));
        type_code(&mut s, &code);
        s.tap(Key::Rec);
        presses = s.presses;
    }
    assert_eq!(b.p.canonical(), a.p.canonical(), "the typed code made the same pattern");
    assert!((presses as usize) < code.len() * 2 + 3, "typing {} characters took {presses} presses", code.len());
    // B exports a WAV from the SHARE view
    b.export_dir = std::env::temp_dir().join(format!("weave-snap-exp-{:?}", std::thread::current().id()));
    let _ = std::fs::remove_dir_all(&b.export_dir);
    {
        let mut s = Script::new(&mut b);
        s.tap(Key::F(2));
        assert_eq!(s.presses, 1);
    }
    for _ in 0..4000 {
        b.tick(&Input::default());
        if !b.is_exporting() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(b.status.starts_with("EXPORTED"), "{}", b.status);
    let wavs = std::fs::read_dir(&b.export_dir).unwrap().filter_map(|e| e.ok()).filter(|e| e.path().extension().map_or(false, |x| x == "wav")).count();
    assert_eq!(wavs, 1);
}

#[test]
fn a_surprise_code_is_short_to_type() {
    let mut a = snap_app();
    let mut s = Script::new(&mut a);
    s.chord(Key::Rec); // SURPRISE
    assert_eq!(s.presses, 2);
    assert!(a.origin.is_some());
    let code = a.code.clone();
    let mut b = snap_app();
    let mut s = Script::new(&mut b);
    s.tap(Key::F(3));
    type_code(&mut s, &code);
    s.tap(Key::Rec);
    let n = s.presses;
    assert_eq!(b.p, a.p);
    assert!(n <= 40, "a surprise code took {n} presses to type and load");
}

#[test]
fn a_bad_code_changes_nothing_and_says_why() {
    let mut a = snap_app();
    let keep = a.p.clone();
    let mut s = Script::new(&mut a);
    s.tap(Key::F(3));
    s.times(Key::Pad(1), 12);
    s.tap(Key::Rec);
    assert_eq!(a.p, keep);
    assert!(!a.status.is_empty());
}

#[test]
fn saved_slots_come_back_with_three_presses() {
    let mut a = snap_app();
    a.toggle_step(7);
    let mine = a.p.clone();
    {
        let mut s = Script::new(&mut a);
        s.tap(Key::F(3));
        s.times(Key::Plus, 2); // slot 3
        s.tap(Key::F(0)); // SAVE
    }
    a.surprise();
    let mut s = Script::new(&mut a);
    s.times(Key::Plus, 0);
    s.tap(Key::F(1)); // LOAD
    assert_eq!(s.presses, 1);
    assert_eq!(a.p, mine);
}

#[test]
fn the_snap_screen_fits() {
    let mut a = snap_app();
    for view in [View::Grid, View::Share] {
        for layer in LAYERS {
            for shift in [false, true] {
                a.set_layer(layer);
                a.view = view;
                a.snap.shift = shift;
                if layer == Layer::Rules {
                    a.add_rule();
                }
                a.say("");
                a.surprise();
                let f = a.snap_frame();
                assert!(f.widgets.is_empty(), "the SNAP has no touch targets");
                for c in &f.cells {
                    assert!(c.x >= -0.01 && c.y >= -0.01 && c.x + c.w <= 320.01 && c.y + c.h <= 240.01, "{:?} is off the screen: {} {} {} {}", c.text, c.x, c.y, c.w, c.h);
                    if !c.text.is_empty() {
                        assert!(c.size >= 14.0, "text under 14: {:?}", c.text);
                        assert!(c.text.chars().count() as f32 * CHAR_W <= c.w + 0.6, "{:?} does not fit its {} px", c.text, c.w);
                    }
                }
            }
        }
    }
}

#[test]
fn the_rove_is_unchanged_by_the_snap_layout() {
    let mut a = app();
    let f = a.frame();
    assert!(f.widgets.len() > 40, "the Rove still has its touch targets");
    assert_eq!(a.layout.name, ROVE.name);
    a.extra();
    assert!(!a.widgets.is_empty());
}

fn overlap(a: &crate::app::DawCell, b: &crate::app::DawCell) -> bool {
    a.x < b.x + b.w - 0.5 && b.x < a.x + a.w - 0.5 && a.y < b.y + b.h - 0.5 && b.y < a.y + a.h - 0.5
}

#[test]
fn nothing_with_words_sits_on_something_else_with_words() {
    let mut a = snap_app();
    for rove in [false, true] {
        for view in [View::Grid, View::Share] {
            for layer in LAYERS {
                a.layout = if rove { ROVE } else { SNAP };
                a.set_layer(layer);
                a.view = view;
                a.add_rule();
                a.add_wire();
                a.say("");
                let f = if rove { a.frame() } else { a.snap_frame() };
                let words: Vec<_> = f.cells.iter().filter(|c| !c.text.is_empty()).collect();
                for i in 0..words.len() {
                    for j in i + 1..words.len() {
                        assert!(!overlap(words[i], words[j]), "{} {:?} {:?}: {:?} sits on {:?}", if rove { "ROVE" } else { "SNAP" }, view, layer, words[i].text, words[j].text);
                    }
                }
            }
        }
    }
}
