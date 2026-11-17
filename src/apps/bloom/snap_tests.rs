//! Anemone on the SNAP, every key: pads, soft keys, `-` `+`, PLAY, REC, HOME and the chords with SHIFT.

use super::face::*;
use super::face_tests::new_app;
use super::*;
use crate::snap_input::{Key, Keys, Script, SnapApp};

fn snap_app() -> BloomApp {
    let mut a = new_app();
    a.layout = snap::SNAP;
    a
}

fn run(a: &BloomApp, s: usize) -> bool {
    a.params.shapes[s].running.load(Ordering::Relaxed)
}

#[test]
fn the_snap_is_a_320_by_240_picture_with_the_four_soft_keys_named() {
    let mut a = snap_app();
    let crate::app::SlintExtra::Screen(s) = a.slint_extra() else { panic!("a screen") };
    assert_eq!((s.width, s.height), (320, 240));
    assert_eq!(s.frame_rgba.len(), 320 * 240 * 4);
    for names in snap::KEYS {
        for n in names {
            assert!(n.chars().count() <= crate::snap_input::FKEY_CHARS, "{n} fits its key");
        }
    }
    // the strip along the bottom is lit; SHIFT shows the second names (a different picture)
    let plain = s.frame_rgba.clone();
    a.snap_tick(&Keys::default().with(Key::Shift));
    let crate::app::SlintExtra::Screen(t) = a.slint_extra() else { panic!() };
    assert_ne!(plain, t.frame_rgba, "SHIFT shows the second names");
    // the menu does not take the SNAP's screen
    a.kit.menu = true;
    assert!(matches!(a.slint_extra(), crate::app::SlintExtra::Screen(_)));
}

#[test]
fn the_first_key_greets_once_and_an_idle_tick_does_not() {
    let mut a = snap_app();
    a.snap_tick(&Keys::default());
    assert_eq!(a.params.bell_ring.load(Ordering::Relaxed), 0);
    a.snap_tick(&Keys::default().with(Key::F(0)));
    a.snap_tick(&Keys::default());
    a.snap_tick(&Keys::default().with(Key::Plus));
    assert_eq!(a.params.bell_ring.load(Ordering::Relaxed), 1);
}

#[test]
fn the_top_two_rows_of_pads_pick_the_shapes_and_the_picked_one_starts_and_stops() {
    let mut a = snap_app();
    for s in 0..NUM_SHAPES {
        let mut sc = Script::new(&mut a);
        sc.tap(Key::Pad(s as u8));
        let _ = sc;
        if s == 0 {
            // pad 1 is the shape already picked: it starts
            assert!(run(&a, 0));
        } else {
            assert_eq!(a.focus_shape(), s, "pad {} picks shape {}", s + 1, s + 1);
            assert!(!run(&a, s), "picking does not start it");
        }
    }
    let mut sc = Script::new(&mut a);
    sc.tap(Key::Pad(7));
    assert!(run(&a, 7), "the picked shape's pad again starts it");
    let mut sc = Script::new(&mut a);
    sc.tap(Key::Pad(7));
    assert!(!run(&a, 7), "and again stops it");
}

#[test]
fn the_bottom_two_rows_of_pads_switch_the_trigger_dots() {
    let mut a = snap_app();
    let sp = |a: &BloomApp| (a.params.shapes[0].outer.load(Ordering::Relaxed), (0..8).map(|o| a.params.shapes[0].outer_active[o].load(Ordering::Relaxed)).collect::<Vec<_>>());
    let (n0, act0) = sp(&a);
    assert_eq!(n0, DEFAULT_OUTER);
    // pad 9 is dot 1 (on by default): off, then on
    Script::new(&mut a).tap(Key::Pad(8));
    assert!(!sp(&a).1[0]);
    Script::new(&mut a).tap(Key::Pad(8));
    assert_eq!(sp(&a).1, act0);
    // pad 16 is dot 8, past the count of 5: the ring grows to it and it is on
    Script::new(&mut a).tap(Key::Pad(15));
    let (n1, act1) = sp(&a);
    assert_eq!(n1, 8);
    assert!(act1[7]);
    // SHIFT + pad steps that dot's octave, round the range
    let oct = |a: &BloomApp| a.params.shapes[0].outer_octave[2].load(Ordering::Relaxed);
    assert_eq!(oct(&a), 0);
    let mut seen = vec![];
    for _ in 0..5 {
        Script::new(&mut a).chord(Key::Pad(10));
        seen.push(oct(&a));
    }
    assert_eq!(seen, vec![1, 2, -2, -1, 0], "up to +2, then round to -2");
}

#[test]
fn shift_and_a_shape_pad_randomizes_that_shape_only() {
    let mut a = snap_app();
    let before1 = (a.params.shapes[1].dots.load(Ordering::Relaxed), a.params.shapes[1].scale.load(Ordering::Relaxed));
    let before0 = (a.params.shapes[0].dots.load(Ordering::Relaxed), a.params.shapes[0].scale.load(Ordering::Relaxed), a.params.shapes[0].speed_hz.get());
    Script::new(&mut a).chord(Key::Pad(0));
    let after0 = (a.params.shapes[0].dots.load(Ordering::Relaxed), a.params.shapes[0].scale.load(Ordering::Relaxed), a.params.shapes[0].speed_hz.get());
    assert_ne!(before0, after0, "shape 1 is randomized");
    assert_eq!(before1, (a.params.shapes[1].dots.load(Ordering::Relaxed), a.params.shapes[1].scale.load(Ordering::Relaxed)), "shape 2 is not");
    assert_eq!(a.focus_shape(), 0, "and it does not pick");
}

#[test]
fn the_soft_keys_walk_rows_and_pages_start_the_shape_and_ring_the_bell() {
    let mut a = snap_app();
    assert_eq!((a.face.page, a.face.row), (0, 0));
    Script::new(&mut a).tap(Key::F(0));
    assert_eq!(a.face.row, 1, "F1 is the next row");
    let n = a.face_rows().len();
    for _ in 0..n {
        Script::new(&mut a).tap(Key::F(0));
    }
    assert_eq!(a.face.row, 1, "and it wraps");
    Script::new(&mut a).tap(Key::F(1));
    assert_eq!((a.face.page, a.face.row), (1, 0), "F2 is the next page, at its first row");
    Script::new(&mut a).tap(Key::F(2));
    assert!(run(&a, 0), "F3 starts the picked shape");
    Script::new(&mut a).tap(Key::F(2));
    assert!(!run(&a, 0), "and stops it");
    let rings = a.params.bell_ring.load(Ordering::Relaxed);
    Script::new(&mut a).tap(Key::F(3));
    assert_eq!(a.params.bell_ring.load(Ordering::Relaxed), rings + 1, "F4 rings the bell (the first key rang the greeting)");
}

#[test]
fn the_shifted_soft_keys_pick_the_next_shape_and_pattern_stop_all_and_restart() {
    let mut a = snap_app();
    Script::new(&mut a).chord(Key::F(0));
    assert_eq!(a.focus_shape(), 1, "SHIFT + F1 is the next shape");
    for _ in 0..7 {
        Script::new(&mut a).chord(Key::F(0));
    }
    assert_eq!(a.focus_shape(), 0, "eight steps round the eight shapes come back to the first");
    Script::new(&mut a).chord(Key::F(0));
    let p = a.params.shapes[1].pattern.load(Ordering::Relaxed);
    Script::new(&mut a).chord(Key::F(1));
    assert_eq!(a.params.shapes[1].pattern.load(Ordering::Relaxed), p + 1, "SHIFT + F2 is the next pattern");
    assert_eq!(a.params.shapes[1].dots.load(Ordering::Relaxed), PATTERN_PRESETS[p + 1].dots, "and it applies");
    for s in 0..NUM_SHAPES {
        a.params.shapes[s].running.store(true, Ordering::Relaxed);
    }
    let kills = a.params.bell_kill.load(Ordering::Relaxed);
    Script::new(&mut a).chord(Key::F(2));
    assert!((0..NUM_SHAPES).all(|s| !run(&a, s)), "SHIFT + F3 stops all");
    assert_eq!(a.params.bell_kill.load(Ordering::Relaxed), kills + 1, "and ends the bell");
    a.params.shapes[1].random_start.store(false, Ordering::Relaxed);
    a.params.shapes[1].dot_phases[0].set(0.3);
    Script::new(&mut a).chord(Key::F(3));
    assert_eq!(a.params.shapes[1].dot_phases[0].get(), 0.0, "SHIFT + F4 restarts the orbit");
}

#[test]
fn minus_and_plus_change_the_picked_row_and_shift_changes_the_tempo_and_home_the_volume() {
    let mut a = snap_app();
    // row 0 of RHYTHM is RUN: + starts, - stops
    Script::new(&mut a).tap(Key::Plus);
    assert!(run(&a, 0));
    Script::new(&mut a).tap(Key::Minus);
    assert!(!run(&a, 0));
    // the pattern row
    Script::new(&mut a).tap(Key::F(0));
    Script::new(&mut a).tap(Key::Plus);
    assert_eq!(a.params.shapes[0].pattern.load(Ordering::Relaxed), 1);
    Script::new(&mut a).tap(Key::Minus);
    assert_eq!(a.params.shapes[0].pattern.load(Ordering::Relaxed), 0);
    // tempo with SHIFT, 5 a press
    let bpm = a.params.master_bpm.get();
    Script::new(&mut a).chord(Key::Plus);
    assert_eq!(a.params.master_bpm.get(), bpm + 5.0);
    Script::new(&mut a).chord(Key::Minus);
    Script::new(&mut a).chord(Key::Minus);
    assert_eq!(a.params.master_bpm.get(), bpm - 5.0);
    // volume with HOME
    let v = a.params.mix_level.get();
    Script::new(&mut a).home_and(Key::Plus);
    assert!((a.params.mix_level.get() - (v + 0.05)).abs() < 1e-5);
    Script::new(&mut a).home_and(Key::Minus);
    Script::new(&mut a).home_and(Key::Minus);
    assert!((a.params.mix_level.get() - (v - 0.05)).abs() < 1e-5);
}

#[test]
fn play_rec_and_home_do_what_the_table_says() {
    let mut a = snap_app();
    Script::new(&mut a).tap(Key::Play);
    assert!(run(&a, 0), "PLAY starts the picked shape");
    Script::new(&mut a).tap(Key::Play);
    assert!(!run(&a, 0));
    let before = (a.params.shapes[0].dots.load(Ordering::Relaxed), a.params.shapes[0].scale.load(Ordering::Relaxed), a.params.shapes[0].speed_hz.get());
    Script::new(&mut a).tap(Key::Rec);
    assert_ne!(before, (a.params.shapes[0].dots.load(Ordering::Relaxed), a.params.shapes[0].scale.load(Ordering::Relaxed), a.params.shapes[0].speed_hz.get()), "REC randomizes it");
    for s in 0..NUM_SHAPES {
        a.params.shapes[s].running.store(true, Ordering::Relaxed);
    }
    Script::new(&mut a).chord(Key::Play);
    assert!((0..NUM_SHAPES).all(|s| !run(&a, s)), "SHIFT + PLAY stops all");
    a.params.shapes[0].random_start.store(false, Ordering::Relaxed);
    a.params.shapes[0].dot_phases[0].set(0.3);
    Script::new(&mut a).chord(Key::Rec);
    assert_eq!(a.params.shapes[0].dot_phases[0].get(), 0.0, "SHIFT + REC restarts the orbit");
    // HOME taps turn the page, SHIFT + HOME turns back
    Script::new(&mut a).tap(Key::Home);
    assert_eq!(a.face.page, 1);
    Script::new(&mut a).tap(Key::Home);
    assert_eq!(a.face.page, 2);
    Script::new(&mut a).chord(Key::Home);
    assert_eq!(a.face.page, 1);
}

#[test]
fn the_simulator_stand_ins_reach_the_same_keys_through_tick() {
    // the shell has no SNAP keys: F1 to F4 are the top buttons, SHIFT is L1, `-` `+` the first dial
    let mut a = snap_app();
    a.tick(&Input { top: [false, false, true, false], ..Default::default() });
    assert!(run(&a, 0), "the third top button is F3: RUN");
    a.tick(&Input::default());
    a.tick(&Input { knob1: -1, ..Default::default() });
    a.tick(&Input::default());
    assert!(!run(&a, 0), "so is `-` on the first row (RUN off)");
    a.tick(&Input { shoulders: [true, false], top: [true, false, false, false], ..Default::default() });
    assert_eq!(a.focus_shape(), 1, "SHIFT + F1 is the next shape");
    a.on_exit();
}

#[test]
fn every_row_of_every_page_is_reachable_and_changeable_with_the_snap_keys() {
    let mut a = snap_app();
    for page in 0..PAGES {
        a.face.page = page;
        a.face.row = 0;
        let rows = a.face_rows();
        for i in 0..rows.len() {
            assert_eq!(a.face.row, i, "F1 walks to row {i}");
            let r = a.face_row();
            assert_eq!(r, rows[i]);
            if !matches!(r, FaceRow::Page | FaceRow::Bell | FaceRow::Sel(Selection::Randomize(_) | Selection::Retrigger(_) | Selection::ShapePlays(_) | Selection::GateSource(_))) {
                let v0 = a.face_value(r);
                Script::new(&mut a).tap(Key::Plus);
                let up = a.face_value(r);
                Script::new(&mut a).tap(Key::Minus);
                Script::new(&mut a).tap(Key::Minus);
                let down = a.face_value(r);
                assert!(up != v0 || down != v0, "{r:?}: `-` `+` change it ({v0} / {up} / {down})");
            }
            Script::new(&mut a).tap(Key::F(0));
        }
    }
}
