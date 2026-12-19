//! Loops out to 16-bit tracks and back (a set saving its clips), and
//! synced clips starting from their beginning when launched.
use rove_audio::looper::*;
use rove_sdk::{media, AudioConfig, Processor};
use std::sync::Arc;

const RATE: u32 = 8000;
const CONFIG: AudioConfig = AudioConfig {
    sample_rate: RATE,
    max_frames: 128,
};

fn looper() -> Looper {
    let mut l = Looper::with_seconds([1.0; TRACKS], 0.0, 4).expect("looper");
    l.prepare(CONFIG).expect("prepare");
    l
}

fn mode(l: &mut Looper, track: u32, m: u8) {
    assert!(l.set_parameter(track * 4 + MODE, f32::from(m)));
}

fn signal(n: u64) -> f32 {
    ((n % 9973) as f32 / 9973.0) - 0.5
}

fn run(l: &mut Looper, frames: usize, clock: &mut u64, feed: bool) -> Vec<f32> {
    let mut out = Vec::with_capacity(frames);
    let (mut left, mut right) = (vec![0.0; 64], vec![0.0; 64]);
    let mut done = 0;
    while done < frames {
        let n = 64.min(frames - done);
        for i in 0..n {
            let s = if feed { signal(*clock + i as u64) } else { 0.0 };
            left[i] = s;
            right[i] = -s;
        }
        l.process(&mut left[..n], &mut right[..n]);
        out.extend_from_slice(&left[..n]);
        *clock += n as u64;
        done += n;
    }
    out
}

/// A synced take of `frames` on track 0, starting now.
fn record(l: &mut Looper, frames: usize, clock: &mut u64) {
    assert!(l.set_parameter(RECORD_FRAMES, frames as f32));
    mode(l, 0, RECORD);
    run(l, frames, clock, true);
    assert_eq!(l.report(STATUS), Some(PLAYING));
}

#[test]
fn a_saved_loop_comes_back_as_it_was_to_16_bit_precision() {
    let (mut a, mut clock) = (looper(), 0);
    assert!(a.export(0).is_none(), "nothing to save yet");
    record(&mut a, 1000, &mut clock);
    let saved = a.export(0).expect("loop");
    assert_eq!((saved.len(), saved.rate()), (1000, RATE));
    let mut b = looper();
    let back = b.load(0, Arc::new(saved));
    assert!(back.is_ok());
    assert_eq!(b.report(STATUS), Some(STOPPED));
    assert_eq!(b.report(SECONDS), Some(1000.0 / RATE as f32));
    mode(&mut b, 0, PLAY);
    let mut c = 0;
    let out = run(&mut b, 2000, &mut c, false);
    for (i, s) in out.iter().enumerate() {
        let want = signal(i as u64 % 1000);
        assert!(
            (s - want).abs() < 1.0 / 16_000.0,
            "frame {i}: {s} vs {want}"
        );
    }
}

#[test]
fn a_loop_that_does_not_fit_or_has_another_rate_is_refused() {
    let mut l = looper();
    let long = media::Track::new(RATE, vec![[0, 0]; 5 * RATE as usize].into()).expect("track");
    assert!(l.load(0, Arc::new(long)).is_err(), "longer than 4 s");
    let other = media::Track::new(48_000, vec![[0, 0]; 100].into()).expect("track");
    assert!(l.load(0, Arc::new(other)).is_err(), "another rate");
    let fine = media::Track::new(RATE, vec![[100, -100]; 100].into()).expect("track");
    assert!(
        l.load(TRACKS as u32, Arc::new(fine)).is_err(),
        "no such track"
    );
}

#[test]
fn a_synced_clip_launched_from_stop_starts_at_its_beginning() {
    let (mut l, mut clock) = (looper(), 0);
    record(&mut l, 1000, &mut clock);
    mode(&mut l, 0, STOP);
    run(&mut l, 333, &mut clock, false);
    mode(&mut l, 0, PLAY);
    let out = run(&mut l, 1000, &mut clock, false);
    for (i, s) in out.iter().enumerate() {
        assert_eq!(*s, signal(i as u64), "frame {i}");
    }
}
