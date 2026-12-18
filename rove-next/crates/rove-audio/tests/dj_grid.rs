//! Beat-grid features of the DJ decks: beat loops, beat jumps, and sync
//! holding one deck on the other's tempo and beat.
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

fn dj() -> Dj {
    let mut dj = Dj::default();
    dj.prepare(TARGET).expect("prepare");
    dj
}

fn set(dj: &mut Dj, deck: u32, control: u32, value: f32) -> bool {
    dj.set_parameter(deck * dj::STRIDE + control, value)
}

fn report(dj: &Dj, deck: u32, what: u32) -> Option<f32> {
    dj.report(deck * dj::STRIDE + what)
}

fn seconds(dj: &mut Dj, s: f32) {
    let (mut l, mut r) = ([0.0f32; N], [0.0f32; N]);
    for _ in 0..(s * TARGET.sample_rate as f32 / N as f32) as usize {
        dj.process(&mut l, &mut r);
    }
}

fn loaded(bpm: f32, anchor: f32) -> Dj {
    let mut dj = dj();
    dj.load(0, tone(60.0)).expect("slot");
    assert!(set(&mut dj, 0, dj::ANCHOR, anchor));
    assert!(set(&mut dj, 0, dj::BPM, bpm));
    dj
}

#[test]
fn the_grid_reports_beats_and_needs_a_track() {
    let mut dj = dj();
    assert!(report(&dj, 0, dj::BEAT).is_none());
    let mut dj2 = loaded(120.0, 0.25);
    assert_eq!(report(&dj2, 0, dj::BPM_NOW), Some(120.0));
    assert!((report(&dj2, 0, dj::BEAT).expect("beat") + 0.5).abs() < 1e-4);
    set(&mut dj2, 0, dj::PLAY, 1.0);
    seconds(&mut dj2, 1.0);
    let beat = report(&dj2, 0, dj::BEAT).expect("beat");
    assert!((beat - 1.5).abs() < 0.01, "{beat}");
    // Without a grid there is no beat to loop or jump by.
    dj.load(0, tone(5.0)).expect("slot");
    assert!(!set(&mut dj, 0, dj::BEAT_LOOP, 4.0));
    assert!(!set(&mut dj, 0, dj::BEAT_JUMP, 4.0));
    assert!(!set(&mut dj2, 0, dj::BPM, 300.0));
}

#[test]
fn a_beat_loop_starts_on_the_beat_and_repeats_exactly() {
    let mut dj = loaded(120.0, 0.0);
    set(&mut dj, 0, dj::PLAY, 1.0);
    seconds(&mut dj, 2.3);
    // 2.3 s is beat 4.6; a 2-beat loop runs from beat 4 (2 s) to 6 (3 s).
    assert!(set(&mut dj, 0, dj::BEAT_LOOP, 2.0));
    assert_eq!(report(&dj, 0, dj::LOOP_BEATS), Some(2.0));
    for _ in 0..10 {
        seconds(&mut dj, 0.37);
        let at = report(&dj, 0, dj::POSITION).expect("position");
        assert!((2.0..3.0).contains(&at), "{at}");
    }
    // Halving while inside the loop keeps its start.
    assert!(set(&mut dj, 0, dj::BEAT_LOOP, 1.0));
    seconds(&mut dj, 0.7);
    let at = report(&dj, 0, dj::POSITION).expect("position");
    assert!((2.0..2.5).contains(&at), "{at}");
    set(&mut dj, 0, dj::LOOP, 3.0);
    assert_eq!(report(&dj, 0, dj::LOOP_BEATS), Some(0.0));
}

#[test]
fn a_beat_jump_moves_by_whole_beats() {
    let mut dj = loaded(128.0, 0.0);
    set(&mut dj, 0, dj::SEEK, 0.25);
    let before = report(&dj, 0, dj::BEAT).expect("beat");
    assert!(set(&mut dj, 0, dj::BEAT_JUMP, 16.0));
    assert!((report(&dj, 0, dj::BEAT).expect("beat") - before - 16.0).abs() < 1e-3);
    assert!(set(&mut dj, 0, dj::BEAT_JUMP, -4.0));
    assert!((report(&dj, 0, dj::BEAT).expect("beat") - before - 12.0).abs() < 1e-3);
}

#[test]
fn sync_matches_tempo_and_holds_the_beat() {
    let mut dj = loaded(124.0, 0.1);
    dj.load(1, tone(60.0)).expect("slot");
    set(&mut dj, 1, dj::ANCHOR, 0.37);
    set(&mut dj, 1, dj::BPM, 128.0);
    set(&mut dj, 0, dj::TEMPO, 2.0);
    set(&mut dj, 0, dj::PLAY, 1.0);
    seconds(&mut dj, 1.3);
    set(&mut dj, 1, dj::SYNC, 1.0);
    set(&mut dj, 1, dj::PLAY, 1.0);
    seconds(&mut dj, 0.1);
    // 124 * 1.02 = 126.48 BPM: B slows by 1.19 %.
    let tempo = report(&dj, 1, dj::TEMPO_NOW).expect("tempo");
    assert!((tempo + 1.1875).abs() < 0.01, "{tempo}");
    for _ in 0..8 {
        seconds(&mut dj, 1.0);
        let a = report(&dj, 0, dj::BEAT).expect("a").rem_euclid(1.0);
        let b = report(&dj, 1, dj::BEAT).expect("b").rem_euclid(1.0);
        let error = (a - b + 0.5).rem_euclid(1.0) - 0.5;
        assert!(error.abs() < 0.01, "phase error {error}");
    }
    // The leader's tempo change carries over.
    set(&mut dj, 0, dj::TEMPO, 0.0);
    seconds(&mut dj, 0.1);
    let bpm = report(&dj, 1, dj::BPM_NOW).expect("bpm");
    assert!((bpm - 124.0).abs() < 0.05, "{bpm}");
    assert_eq!(report(&dj, 1, dj::SYNCED), Some(1.0));
    set(&mut dj, 1, dj::SYNC, 0.0);
    assert_eq!(report(&dj, 1, dj::SYNCED), Some(0.0));
}

#[test]
fn sync_meets_half_time_at_the_same_beat() {
    let mut dj = loaded(140.0, 0.0);
    dj.load(1, tone(60.0)).expect("slot");
    set(&mut dj, 1, dj::ANCHOR, 0.0);
    set(&mut dj, 1, dj::BPM, 71.0);
    set(&mut dj, 1, dj::SYNC, 1.0);
    // 71 to 70 (half of 140), not 71 to 140.
    let tempo = report(&dj, 1, dj::TEMPO_NOW).expect("tempo");
    assert!((tempo + 1.408).abs() < 0.01, "{tempo}");
}
