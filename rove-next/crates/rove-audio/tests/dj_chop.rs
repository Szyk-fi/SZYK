//! Beat chop: four bars cut on the grid into 16 slices the pads play, in
//! trigger, roll and slip modes.
use rove_audio::dj::{self, Dj};
use rove_sdk::{
    media::{to_i16, Track},
    Processor, TARGET,
};
use std::sync::Arc;

const RATE: u32 = 48_000;
const N: usize = 128;

fn tone(seconds: f32) -> Arc<Track> {
    let frames = (seconds * RATE as f32) as usize;
    let data: Box<[[i16; 2]]> = (0..frames)
        .map(|i| {
            let s = to_i16(0.3 * (std::f32::consts::TAU * 220.0 * i as f32 / RATE as f32).sin());
            [s, s]
        })
        .collect();
    Arc::new(Track::new(RATE, data).expect("track"))
}

fn set(dj: &mut Dj, control: u32, value: f32) -> bool {
    dj.set_parameter(control, value)
}

fn report(dj: &Dj, what: u32) -> Option<f32> {
    dj.report(what)
}

fn position(dj: &Dj) -> f32 {
    report(dj, dj::POSITION).expect("position")
}

fn seconds(dj: &mut Dj, s: f32) {
    let (mut l, mut r) = ([0.0f32; N], [0.0f32; N]);
    for _ in 0..(s * TARGET.sample_rate as f32 / N as f32).round() as usize {
        dj.process(&mut l, &mut r);
    }
}

/// Deck A at 120 BPM (a beat is 0.5 s, a bar 2 s), anchor 0, playing
/// from 2.3 s: the chop region is 2..10 s and slice n starts at 1.5 + n/2.
fn playing(mode: f32) -> Dj {
    let mut dj = Dj::default();
    dj.prepare(TARGET).expect("prepare");
    dj.load(0, tone(60.0)).expect("slot");
    assert!(set(&mut dj, dj::ANCHOR, 0.0));
    assert!(set(&mut dj, dj::BPM, 120.0));
    assert!(set(&mut dj, dj::CHOP_MODE, mode));
    assert!(set(&mut dj, dj::SEEK, 2.3 / 60.0));
    assert!(set(&mut dj, dj::PLAY, 1.0));
    dj
}

#[test]
fn chopping_needs_a_grid_and_takes_only_whole_slices() {
    let mut dj = Dj::default();
    dj.prepare(TARGET).expect("prepare");
    dj.load(0, tone(10.0)).expect("slot");
    assert!(!set(&mut dj, dj::CHOP, 1.0));
    assert!(!set(&mut dj, dj::SLICE, 1.0));
    assert!(report(&dj, dj::CHOP_START).is_none());
    let mut dj = playing(0.0);
    assert!(!set(&mut dj, dj::SLICE, 17.0));
    assert!(!set(&mut dj, dj::SLICE, 1.5));
    assert!(!set(&mut dj, dj::CHOP_MODE, 3.0));
    assert!(set(&mut dj, dj::CHOP, 1.0));
    assert_eq!(report(&dj, dj::CHOP_START), Some(2.0));
    assert_eq!(report(&dj, dj::SLICE_NOW), Some(1.0));
    assert!(set(&mut dj, dj::CHOP, 0.0));
    assert!(report(&dj, dj::CHOP_START).is_none());
    assert_eq!(report(&dj, dj::SLICE_NOW), Some(0.0));
}

#[test]
fn a_trigger_pad_jumps_to_its_slice_and_plays_on() {
    let mut dj = playing(0.0);
    assert!(set(&mut dj, dj::SLICE, 5.0));
    assert_eq!(report(&dj, dj::CHOP_START), Some(2.0));
    assert_eq!(report(&dj, dj::SLICE_HELD), Some(5.0));
    seconds(&mut dj, 0.1);
    assert!((position(&dj) - 4.1).abs() < 0.01, "{}", position(&dj));
    assert_eq!(report(&dj, dj::SLICE_NOW), Some(5.0));
    assert!(set(&mut dj, dj::SLICE, 0.0));
    seconds(&mut dj, 0.6);
    assert!(
        (position(&dj) - 4.7).abs() < 0.01,
        "trigger does not slip back"
    );
    assert_eq!(report(&dj, dj::SLICE_NOW), Some(6.0));
}

#[test]
fn a_roll_repeats_the_slice_and_lets_go_where_the_track_ran_on() {
    let mut dj = playing(1.0);
    set(&mut dj, dj::SLICE, 3.0);
    for _ in 0..15 {
        seconds(&mut dj, 0.08);
        let p = position(&dj);
        assert!((2.99..3.5).contains(&p), "roll left slice 3: {p}");
    }
    assert_eq!(report(&dj, dj::LOOP_BEATS), Some(1.0));
    set(&mut dj, dj::SLICE, 0.0);
    seconds(&mut dj, 0.01);
    assert!((position(&dj) - 3.51).abs() < 0.01, "{}", position(&dj));
    assert_eq!(report(&dj, dj::LOOPING), Some(0.0));
}

#[test]
fn a_roll_gives_back_the_loop_that_was_running() {
    let mut dj = playing(1.0);
    assert!(set(&mut dj, dj::BEAT_LOOP, 8.0));
    set(&mut dj, dj::SLICE, 2.0);
    seconds(&mut dj, 0.2);
    assert_eq!(report(&dj, dj::LOOP_BEATS), Some(1.0));
    set(&mut dj, dj::SLICE, 0.0);
    seconds(&mut dj, 0.01);
    assert_eq!(report(&dj, dj::LOOP_BEATS), Some(8.0));
}

#[test]
fn slip_plays_on_from_the_slice_and_returns_on_release() {
    let mut dj = playing(2.0);
    set(&mut dj, dj::SLICE, 9.0);
    seconds(&mut dj, 0.4);
    assert!((position(&dj) - 6.4).abs() < 0.01, "{}", position(&dj));
    // A second pad while held moves the play head, not the slip point.
    set(&mut dj, dj::SLICE, 1.0);
    seconds(&mut dj, 0.2);
    assert!((position(&dj) - 2.2).abs() < 0.01, "{}", position(&dj));
    set(&mut dj, dj::SLICE, 0.0);
    seconds(&mut dj, 0.1);
    assert!((position(&dj) - 3.0).abs() < 0.01, "{}", position(&dj));
}

#[test]
fn a_pad_starts_a_stopped_deck_and_making_sound() {
    let mut dj = playing(0.0);
    set(&mut dj, dj::PLAY, 0.0);
    seconds(&mut dj, 0.05);
    assert_eq!(report(&dj, dj::PLAYING), Some(0.0));
    set(&mut dj, dj::SLICE, 4.0);
    let (mut l, mut r) = ([0.0f32; N], [0.0f32; N]);
    let mut peak = 0.0f32;
    for _ in 0..40 {
        dj.process(&mut l, &mut r);
        peak = l.iter().fold(peak, |m, s| m.max(s.abs()));
    }
    assert_eq!(report(&dj, dj::PLAYING), Some(1.0));
    assert!(peak > 0.1, "{peak}");
    assert!((position(&dj) - 3.5).abs() < 0.12);
}

#[test]
fn hot_cues_store_then_jump_and_clear() {
    let mut dj = playing(0.0);
    seconds(&mut dj, 0.08);
    assert!(report(&dj, dj::HOT_CUE_AT).is_none());
    assert!(set(&mut dj, dj::HOT_CUE, 1.0));
    let stored = report(&dj, dj::HOT_CUE_AT).expect("cue 1");
    assert!((stored - 2.38).abs() < 0.01, "{stored}");
    seconds(&mut dj, 0.8);
    assert!(set(&mut dj, dj::HOT_CUE, 1.0));
    seconds(&mut dj, 0.08);
    assert!((position(&dj) - 2.46).abs() < 0.01, "{}", position(&dj));
    assert!(!set(&mut dj, dj::HOT_CUE, 9.0));
    assert!(set(&mut dj, dj::HOT_CUE, -1.0));
    assert!(report(&dj, dj::HOT_CUE_AT).is_none());
}

#[test]
fn a_roll_pad_repeats_from_the_grid_and_slips_back() {
    let mut dj = playing(0.0);
    assert!(!set(&mut dj, dj::ROLL, 8.0));
    // 2.3 s is beat 4.6; a quarter-beat roll starts on 4.5 = 2.25 s.
    assert!(set(&mut dj, dj::ROLL, 0.25));
    for _ in 0..10 {
        seconds(&mut dj, 0.08);
        let p = position(&dj);
        assert!((2.24..2.376).contains(&p), "roll left: {p}");
    }
    assert!(set(&mut dj, dj::ROLL, 0.0));
    seconds(&mut dj, 0.08);
    assert!((position(&dj) - 3.18).abs() < 0.01, "{}", position(&dj));
    assert_eq!(report(&dj, dj::LOOPING), Some(0.0));
}
