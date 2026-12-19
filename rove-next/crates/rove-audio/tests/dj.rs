//! The two-deck DJ player: real playback speed, cue, seek, loops, the
//! mixer's EQ, filter and crossfader.
use rove_audio::dj::{self, Dj};
use rove_sdk::{
    media::{to_i16, Track},
    Processor, TARGET,
};
use std::sync::Arc;

const RATE: u32 = 48_000;
const N: usize = 128;

/// A stereo sine track of `seconds` at `hz`, -6 dB.
fn sine(hz: f32, seconds: f32) -> Arc<Track> {
    let frames = (seconds * RATE as f32) as usize;
    let data: Box<[[i16; 2]]> = (0..frames)
        .map(|i| {
            let s = to_i16(0.5 * (std::f32::consts::TAU * hz * i as f32 / RATE as f32).sin());
            [s, s]
        })
        .collect();
    Arc::new(Track::new(RATE, data).expect("track"))
}

fn dj() -> Dj {
    let mut dj = Dj::default();
    dj.prepare(TARGET).expect("prepare");
    dj
}

fn set(dj: &mut Dj, deck: u32, control: u32, value: f32) {
    assert!(
        dj.set_parameter(deck * dj::STRIDE + control, value),
        "{control} = {value}"
    );
}

/// Render blocks; return the output's peak.
fn run(dj: &mut Dj, blocks: usize) -> f32 {
    let (mut l, mut r) = ([0.0f32; N], [0.0f32; N]);
    let mut peak = 0.0f32;
    for _ in 0..blocks {
        dj.process(&mut l, &mut r);
        for s in l.iter().chain(&r) {
            assert!(s.is_finite());
            peak = peak.max(s.abs());
        }
    }
    peak
}

fn position(dj: &Dj, deck: u32) -> f32 {
    dj.report(deck * dj::STRIDE + dj::POSITION)
        .expect("position")
}

#[test]
fn a_loaded_track_plays_at_its_own_speed_and_tempo_speeds_it_up() {
    let mut dj = dj();
    assert!(dj.load(0, sine(440.0, 10.0)).expect("slot").is_none());
    assert_eq!(dj.report(dj::DURATION), Some(10.0));
    assert_eq!(run(&mut dj, 10), 0.0, "stopped until play");
    set(&mut dj, 0, dj::PLAY, 1.0);
    let peak = run(&mut dj, 375);
    // -6 dB tone, crossfader centred: constant power gives each side -3 dB.
    assert!(
        (peak - 0.5 * std::f32::consts::FRAC_1_SQRT_2).abs() < 0.01,
        "{peak}"
    );
    assert!(
        (position(&dj, 0) - 1.0).abs() < 0.002,
        "one second: {}",
        position(&dj, 0)
    );
    set(&mut dj, 0, dj::TEMPO, 8.0);
    run(&mut dj, 375);
    assert!(
        (position(&dj, 0) - 2.08).abs() < 0.003,
        "+8 %: {}",
        position(&dj, 0)
    );
}

#[test]
fn the_cue_previews_while_held_and_returns_and_stops_while_playing() {
    let mut dj = dj();
    dj.load(0, sine(440.0, 10.0)).expect("slot");
    set(&mut dj, 0, dj::SEEK, 0.2);
    assert!((position(&dj, 0) - 2.0).abs() < 1e-3);
    set(&mut dj, 0, dj::CUE, 1.0);
    assert!(run(&mut dj, 100) > 0.3, "previews from the cue");
    set(&mut dj, 0, dj::CUE, 0.0);
    run(&mut dj, 4);
    assert!((position(&dj, 0) - 2.0).abs() < 1e-3, "back to the cue");
    assert_eq!(dj.report(dj::PLAYING), Some(0.0));
    set(&mut dj, 0, dj::PLAY, 1.0);
    run(&mut dj, 375);
    set(&mut dj, 0, dj::CUE, 1.0);
    run(&mut dj, 4);
    assert_eq!(dj.report(dj::PLAYING), Some(0.0), "cue while playing stops");
    assert!((position(&dj, 0) - 2.0).abs() < 1e-3, "at the cue");
}

#[test]
fn a_loop_holds_the_play_head_between_its_ends() {
    let mut dj = dj();
    dj.load(0, sine(440.0, 10.0)).expect("slot");
    set(&mut dj, 0, dj::PLAY, 1.0);
    run(&mut dj, 375);
    set(&mut dj, 0, dj::LOOP, 1.0);
    run(&mut dj, 188);
    set(&mut dj, 0, dj::LOOP, 2.0);
    for _ in 0..40 {
        run(&mut dj, 50);
        let p = position(&dj, 0);
        assert!((0.99..=1.51).contains(&p), "inside the loop: {p}");
    }
    assert_eq!(dj.report(dj::LOOPING), Some(1.0));
    set(&mut dj, 0, dj::LOOP, 3.0);
    run(&mut dj, 375);
    assert!(position(&dj, 0) > 1.6, "carries on after exit");
}

#[test]
fn the_crossfader_eq_and_filter_shape_what_is_heard() {
    let mut dj = dj();
    dj.load(0, sine(80.0, 10.0)).expect("slot");
    dj.load(1, sine(6000.0, 10.0)).expect("slot");
    set(&mut dj, 0, dj::PLAY, 1.0);
    set(&mut dj, 1, dj::PLAY, 1.0);
    assert!(dj.set_parameter(dj::CROSSFADER, -1.0));
    run(&mut dj, 40);
    let a_only = run(&mut dj, 40);
    // Mute A's bass with the low kill: what is left of A is far quieter.
    set(&mut dj, 0, dj::LOW, dj::EQ_MIN_DB);
    run(&mut dj, 40);
    let killed = run(&mut dj, 40);
    assert!(
        killed < a_only * 0.1,
        "the low kill takes 80 Hz down >20 dB: {a_only} -> {killed}"
    );
    // B through its filter: closing the low-pass removes the 6 kHz tone.
    assert!(dj.set_parameter(dj::CROSSFADER, 1.0));
    run(&mut dj, 40);
    let b_open = run(&mut dj, 40);
    set(&mut dj, 1, dj::FILTER, -1.0);
    run(&mut dj, 40);
    let b_closed = run(&mut dj, 40);
    assert!(
        b_open > 0.3 && b_closed < b_open * 0.01,
        "{b_open} -> {b_closed}"
    );
}

#[test]
fn bad_values_and_unknown_slots_are_refused() {
    let mut dj = dj();
    assert!(!dj.set_parameter(dj::TEMPO, 80.0));
    assert!(!dj.set_parameter(dj::PLAY, 0.5));
    assert!(!dj.set_parameter(dj::LOOP, 9.0));
    assert!(!dj.set_parameter(dj::CROSSFADER, f32::NAN));
    assert!(!dj.set_parameter(3 * dj::STRIDE, 1.0));
    assert!(dj.load(2, sine(1.0, 1.0)).is_err());
}

#[test]
fn playing_two_decks_does_not_allocate() {
    let mut dj = dj();
    dj.load(0, sine(440.0, 5.0)).expect("slot");
    dj.load(1, sine(220.0, 5.0)).expect("slot");
    set(&mut dj, 0, dj::PLAY, 1.0);
    set(&mut dj, 1, dj::PLAY, 1.0);
    let (mut l, mut r) = ([0.0f32; N], [0.0f32; N]);
    let measured = allocation_counter::measure(|| {
        for _ in 0..50 {
            dj.process(&mut l, &mut r);
        }
    });
    assert_eq!(measured.count_total, 0);
}
