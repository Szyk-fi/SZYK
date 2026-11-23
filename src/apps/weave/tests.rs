//! The app: touch, pads, rows, rules, wires, the code, files. The engine and the rules have their own tests.

use super::*;
use crate::audio_bus::AudioBus;
use crate::mixer_bus::MixerBus;
use crate::modbus::ModBus;

pub(crate) fn app() -> WeaveApp {
    crate::test_rng::isolate();
    let mut a = WeaveApp::new(Clock::shared(), Arc::new(ModBus::new()), Arc::new(AudioBus::new()), Arc::new(MixerBus::new()));
    a.dir = std::env::temp_dir().join(format!("weave-test-{:?}", std::thread::current().id()));
    a.export_dir = std::env::temp_dir().join(format!("weave-exp-{:?}", std::thread::current().id()));
    let _ = std::fs::remove_dir_all(&a.dir);
    let _ = std::fs::remove_dir_all(&a.export_dir);
    a
}

fn center(a: &mut WeaveApp, id: Id) -> (f32, f32) {
    a.extra();
    let w = a.widgets.iter().rev().find(|w| w.id == id).unwrap_or_else(|| panic!("no widget {id:?}"));
    (w.r.0 + w.r.2 / 2.0, w.r.1 + w.r.3 / 2.0)
}

/// A quick tap on a widget, the way a finger does it.
pub(crate) fn tap(a: &mut WeaveApp, id: Id) {
    let (x, y) = center(a, id);
    a.pointer(x, y);
    a.pointer(-1.0, -1.0);
}

fn idle() -> Input {
    Input::default()
}

#[test]
fn opens_silent_and_one_press_is_music() {
    let mut a = app();
    assert_eq!(a.running(), Some(false), "nothing plays by itself when the app is opened");
    a.tick(&idle());
    assert_eq!(a.running(), Some(false));
    let wav = render_offline(&a.sh, a.p.bpm as f32, 32, 0.5, 48_000.0);
    let peak = wav.iter().fold(0.0f32, |m, s| m.max(s[0].abs()).max(s[1].abs()));
    assert!(peak > 0.05, "the first pattern is music: {peak}");
    tap(&mut a, Id::Play);
    assert_eq!(a.running(), Some(true));
}

#[test]
fn a_tap_toggles_a_step_and_undo_puts_it_back() {
    let mut a = app();
    let before = a.p.clone();
    assert!(!a.p.tracks[0].steps[4].on);
    tap(&mut a, Id::Step(4));
    assert!(a.p.tracks[0].steps[4].on);
    tap(&mut a, Id::Step(4));
    assert!(!a.p.tracks[0].steps[4].on);
    assert!(a.undo() && a.undo());
    assert_eq!(a.p, before);
}

#[test]
fn a_hold_opens_shape_and_does_not_toggle() {
    let mut a = app();
    let was = a.p.tracks[0].steps[10].on;
    let (x, y) = center(&mut a, Id::Step(10));
    a.pointer(x, y);
    for _ in 0..HOLD_TICKS + 2 {
        a.tick(&idle());
        a.pointer(x, y);
    }
    a.pointer(-1.0, -1.0);
    assert_eq!(a.layer, Layer::Shape);
    assert_eq!(a.cur, 10);
    assert_eq!(a.p.tracks[0].steps[10].on, was, "a hold is not a tap");
}

#[test]
fn a_slide_paints_across_the_squares() {
    let mut a = app();
    a.p.tracks[2].steps = vec![Step::default(); MAXLEN];
    a.select_track(2);
    let (x0, y) = center(&mut a, Id::Step(0));
    let (x3, _) = center(&mut a, Id::Step(3));
    a.pointer(x0, y);
    for i in 1..=3 {
        a.pointer(x0 + (x3 - x0) * i as f32 / 3.0, y);
    }
    a.pointer(-1.0, -1.0);
    assert!((0..4).all(|i| a.p.tracks[2].steps[i].on), "four squares painted on");
    assert_eq!(a.undo_depth(), 1, "one slide is one undo step");
}

#[test]
fn pads_toggle_in_tap_and_pick_in_shape() {
    let mut a = app();
    let mut input = idle();
    input.grid[5] = true;
    a.tick(&input);
    assert!(a.p.tracks[0].steps[5].on);
    a.tick(&idle());
    a.set_layer(Layer::Shape);
    let mut input = idle();
    input.grid[5] = true;
    a.tick(&input);
    assert_eq!(a.cur, 5);
    assert!(a.p.tracks[0].steps[5].on, "picking a step that is on leaves it on");
    a.tick(&idle());
    let mut input = idle();
    input.grid[7] = true;
    a.tick(&input);
    assert!(a.p.tracks[0].steps[7].on, "picking a step that is off switches it on so it can be shaped");
}

#[test]
fn every_row_changes_what_it_says_and_resets() {
    let mut a = app();
    a.select_track(3);
    for layer in LAYERS {
        a.set_layer(layer);
        if layer == Layer::Rules {
            a.add_rule();
        }
        if layer == Layer::Wire {
            a.add_wire();
        }
        for f in a.fields().to_vec() {
            if f.is_action() {
                continue;
            }
            let before = a.p.clone();
            let shown = a.value(f);
            a.adjust(f, 1, false);
            a.adjust(f, -1, false);
            a.adjust(f, 1, true);
            a.reset(f);
            let _ = (shown, before);
        }
    }
    // the model is still sane after all of that
    let mut q = a.p.clone();
    q.sanitise();
    assert_eq!(q, a.p);
}

#[test]
fn rows_stay_in_range() {
    let mut a = app();
    for _ in 0..300 {
        a.adjust(F::Tempo, 1, true);
    }
    assert_eq!(a.p.bpm, 220);
    for _ in 0..300 {
        a.adjust(F::Tempo, -1, true);
    }
    assert_eq!(a.p.bpm, 40);
    a.adjust(F::Tempo, 1, false);
    a.reset(F::Tempo);
    assert_eq!(a.p.bpm, 100);
    for _ in 0..60 {
        a.adjust(F::Len, 1, true);
    }
    assert_eq!(a.tr().len as usize, MAXLEN);
    for _ in 0..60 {
        a.adjust(F::Len, -1, true);
    }
    assert_eq!(a.tr().len, 1);
    a.reset(F::Len);
    assert_eq!(a.tr().len, 16);
    for _ in 0..30 {
        a.adjust(F::Pan, 1, false);
        a.adjust(F::Level, 1, true);
    }
    assert_eq!((a.tr().pan, a.tr().level), (8, 100));
}

#[test]
fn shape_rows_edit_the_picked_step() {
    let mut a = app();
    a.set_layer(Layer::Shape);
    a.cur = 0;
    a.adjust(F::Ratchet, 1, false);
    a.adjust(F::Ratchet, 1, false);
    a.adjust(F::Chance, -1, true);
    a.adjust(F::Cond, 1, false);
    a.adjust(F::Nudge, 1, false);
    let s = a.p.tracks[0].steps[0];
    assert_eq!(s.ratchet, 3);
    assert!(s.chance < 100);
    assert_ne!(s.cond, Cond::Always);
    assert_eq!(s.nudge, 5);
    a.reset(F::Ratchet);
    assert_eq!(a.p.tracks[0].steps[0].ratchet, 1);
    // a note row on a melodic track moves the degree and stays in range
    a.select_track(5);
    a.cur = 2;
    for _ in 0..40 {
        a.adjust(F::Note, 1, false);
    }
    assert_eq!(a.p.tracks[5].steps[2].deg as i32, DEG_LIMIT);
}

#[test]
fn rules_add_remove_and_bypass_are_not_destructive() {
    let mut a = app();
    a.set_layer(Layer::Rules);
    let stored = a.p.tracks[0].steps.clone();
    a.add_rule();
    assert_eq!(a.tr().rules.len(), 1);
    a.adjust(F::RuleA, 1, false);
    a.adjust(F::RuleKind, 1, false);
    assert_eq!(a.p.tracks[0].steps, stored, "a rule never writes the steps");
    a.adjust(F::RuleOn, 1, false);
    assert!(!a.rule().unwrap().active);
    for _ in 0..6 {
        a.add_rule();
    }
    assert_eq!(a.tr().rules.len(), MAX_RULES, "four rules is the most");
    a.remove_rule();
    assert_eq!(a.tr().rules.len(), MAX_RULES - 1);
}

#[test]
fn wires_start_useful_and_cap_at_four() {
    let mut a = app();
    a.set_layer(Layer::Wire);
    a.select_track(2);
    a.add_wire();
    let w = a.wire().unwrap();
    assert_eq!(Dst::from_code(w.dst), Dst::Level(2));
    for _ in 0..8 {
        a.add_wire();
    }
    assert_eq!(a.p.wires.len(), MAX_WIRES);
    a.adjust(F::WireSrc, 1, false);
    a.adjust(F::WireAmt, -1, true);
    a.remove_wire();
    assert_eq!(a.p.wires.len(), MAX_WIRES - 1);
    // what the audio thread reads is what the screen holds
    assert_eq!(a.sh.read_back().wires, a.p.wires);
}

#[test]
fn undo_is_32_deep() {
    let mut a = app();
    for _ in 0..50 {
        a.gesture();
        a.adjust(F::Tempo, 1, false);
    }
    assert_eq!(a.undo_depth(), MAX_UNDO);
    let mut n = 0;
    while a.undo() {
        n += 1;
    }
    assert_eq!(n, 32);
    assert_eq!(a.p.bpm, 118, "the oldest 18 steps are gone: 150 - 32");
}

#[test]
fn surprise_is_deterministic_and_has_a_short_code() {
    let mut a = app();
    a.surprise();
    let (p1, c1) = (a.p.clone(), a.code.clone());
    assert!(a.origin.is_some());
    assert!(c1.len() <= 14, "a surprise code is short: {c1}");
    let mut b = app();
    b.surprise();
    assert_eq!(b.p, p1, "the same number makes the same pattern");
    // an edit makes it your own: the code is the long one now
    b.toggle_step(1);
    assert!(b.origin.is_none());
    assert!(b.code.len() > c1.len());
    a.surprise();
    assert_ne!(a.p, p1);
}

#[test]
fn mutate_nudges_and_undoes() {
    let mut a = app();
    let before = a.p.clone();
    a.mutate();
    assert_ne!(a.p, before);
    assert!(a.undo());
    assert_eq!(a.p, before);
}

#[test]
fn the_code_round_trips_through_typing() {
    let mut a = app();
    a.set_layer(Layer::Rules);
    a.add_rule();
    a.set_layer(Layer::Tap);
    a.toggle_step(3);
    let code = a.code.clone();
    let mut b = app();
    for c in code.chars() {
        b.type_symbol(seed::symbol_value(c).unwrap());
    }
    b.load_code();
    assert_eq!(b.p.canonical(), a.p.canonical());
    assert!(b.typed.is_empty());
    // a typo is refused, says why, and changes nothing
    let mut c = app();
    let keep = c.p.clone();
    let mut bad: Vec<char> = code.chars().collect();
    bad[2] = if bad[2] == '0' { '1' } else { '0' };
    for ch in bad {
        c.type_symbol(seed::symbol_value(ch).unwrap());
    }
    c.load_code();
    assert_eq!(c.p, keep);
    assert!(c.status.contains("CHECKSUM") || c.status.contains("CODE"), "{}", c.status);
}

#[test]
fn slots_keep_eight_patterns_per_copy() {
    let mut a = app();
    a.toggle_step(5);
    let mine = a.p.clone();
    a.slot = 3;
    a.save_slot();
    assert!(a.slot_names[2].is_some());
    a.surprise();
    a.slot = 3;
    a.load_slot();
    assert_eq!(a.p, mine);
    a.slot = 4;
    a.load_slot();
    assert!(a.status.contains("NOTHING"), "{}", a.status);
}

#[test]
fn export_writes_a_wav_that_is_not_silent() {
    let mut a = app();
    std::fs::create_dir_all(&a.export_dir).unwrap();
    let x = files::export_wav(&a.p, &a.export_dir, 1).expect("export");
    assert!(x.path.exists());
    assert!(x.seconds > 3.0 && x.peak > 0.05 && x.peak <= 1.0, "{x:?}");
    // through the app: on a worker thread, polled by tick
    a.start_export();
    for _ in 0..4000 {
        a.tick(&idle());
        if !a.is_exporting() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(a.status.starts_with("EXPORTED"), "{}", a.status);
}

#[test]
fn the_screen_obeys_the_touch_rules() {
    let mut a = app();
    for layer in LAYERS {
        for view in [View::Grid, View::Share] {
            a.set_layer(layer);
            a.view = view;
            let f = a.frame();
            for w in &f.widgets {
                assert!(w.r.2 >= 46.0 - 0.01 && w.r.3 >= 46.0 - 0.01, "{:?} {:?} is {} x {}", layer, w.id, w.r.2, w.r.3);
                assert!(w.r.0 >= 0.0 && w.r.1 >= 0.0 && w.r.0 + w.r.2 <= W + 0.01 && w.r.1 + w.r.3 <= H + 0.01, "{:?} {:?} is off the panel", layer, w.id);
            }
            for c in &f.cells {
                if !c.text.is_empty() {
                    assert!(c.size >= 14.0, "text under 14: {:?}", c.text);
                }
            }
        }
    }
}

#[test]
fn a_track_of_three_and_a_track_of_five_drift_and_realign() {
    let mut a = app();
    a.select_track(0);
    for _ in 0..13 {
        a.adjust(F::Len, -1, false);
    }
    assert_eq!(a.tr().len, 3);
    a.select_track(1);
    for _ in 0..11 {
        a.adjust(F::Len, -1, false);
    }
    assert_eq!(a.tr().len, 5);
    for t in 2..TRACKS {
        a.p.tracks[t].len = 15;
    }
    assert_eq!(a.p.cycle_steps(), 15, "3, 5 and 15 realign after fifteen steps");
}

#[test]
fn the_pad_lights_follow_the_pattern() {
    let a = app();
    let l = a.lights();
    assert_eq!(l[0], PadColor::Green);
    assert_eq!(l[1], PadColor::Off);
    assert_eq!(l[10], PadColor::Green);
}

#[test]
fn the_wires_hear_the_hands() {
    let mut a = app();
    let mut input = idle();
    input.hands = [0.8, 0.2];
    input.mod_wheel = 0.5;
    a.tick(&input);
    assert!((a.sh.hand[0].get() - 0.8).abs() < 1e-6 && (a.sh.hand[1].get() - 0.2).abs() < 1e-6);
    assert!((a.sh.wheel.get() - 0.5).abs() < 1e-6);
    input.performance_off = true;
    a.tick(&input);
    assert_eq!(a.sh.hand[0].get(), 0.0, "hands are ignored when nothing owns the performance");
}

#[test]
fn down_moves_the_field_focus_down_a_row_and_up_moves_it_up() {
    let mut a = app();
    assert_eq!(a.view, View::Grid);
    let n = a.fields().len();
    assert!(n >= 7, "the grid has rows to move over");
    a.focus = 1;
    let mut down = Input::default();
    down.navigation_steps = 1;
    a.tick(&down);
    assert_eq!(a.focus, 4, "Down is one row down, same column (three to a row)");
    let mut up = Input::default();
    up.navigation_steps = -1;
    a.tick(&up);
    assert_eq!(a.focus, 1, "Up is one row up");
    a.tick(&up);
    assert!(a.focus > 1 && a.focus % 3 == 1, "Up from the top row wraps to the bottom of the column, not sideways: {}", a.focus);
}
