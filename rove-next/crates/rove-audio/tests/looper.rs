use rove_audio::looper::*;
use rove_sdk::{AudioConfig, Processor};

const RATE: u32 = 8000;
const CONFIG: AudioConfig = AudioConfig {
    sample_rate: RATE,
    max_frames: 128,
};

fn looper() -> Looper {
    let mut l = Looper::new([1.0; TRACKS], 0.0).expect("looper");
    l.prepare(CONFIG).expect("prepare");
    l
}

fn mode(l: &mut Looper, track: u32, m: u8) {
    assert!(l.set_parameter(track * 4 + MODE, f32::from(m)));
}

/// A signal that never repeats inside a test, so playback is checkable.
fn signal(n: u64) -> f32 {
    ((n % 9973) as f32 / 9973.0) - 0.5
}

/// Run `frames` frames through in `block`-sized pieces, feeding `input`,
/// returning the left output.
fn run(l: &mut Looper, frames: usize, block: usize, clock: &mut u64, feed: bool) -> Vec<f32> {
    let mut out = Vec::with_capacity(frames);
    let mut left = vec![0.0; block];
    let mut right = vec![0.0; block];
    let mut done = 0;
    while done < frames {
        let n = block.min(frames - done);
        for i in 0..n {
            let s = if feed { signal(*clock + i as u64) } else { 0.0 };
            left[i] = s;
            right[i] = -s;
        }
        l.process(&mut left[..n], &mut right[..n]);
        for i in 0..n {
            assert_eq!(right[i], -left[i], "channels stay separate");
        }
        out.extend_from_slice(&left[..n]);
        *clock += n as u64;
        done += n;
    }
    out
}

#[test]
fn a_recorded_loop_plays_back_sample_exact_in_any_block_size() {
    for block in [1, 37, 128] {
        let mut l = looper();
        let mut clock = 0;
        mode(&mut l, 0, RECORD);
        let start = clock;
        run(&mut l, 1000, block, &mut clock, true);
        mode(&mut l, 0, PLAY);
        assert_eq!(l.report(STATUS), Some(PLAYING));
        assert_eq!(l.report(SECONDS), Some(1000.0 / RATE as f32));
        let played = run(&mut l, 2500, block, &mut clock, false);
        for (i, s) in played.iter().enumerate() {
            assert_eq!(
                *s,
                signal(start + (i % 1000) as u64),
                "block {block} frame {i}"
            );
        }
    }
}

#[test]
fn overdub_stacks_and_undo_takes_it_back_whole_or_in_part() {
    for take in [1500usize, 400] {
        let mut l = looper();
        let mut clock = 0;
        mode(&mut l, 0, RECORD);
        run(&mut l, 1000, 64, &mut clock, true);
        mode(&mut l, 0, PLAY);
        let first = run(&mut l, 1000, 64, &mut clock, false);
        mode(&mut l, 0, OVERDUB);
        run(&mut l, take, 64, &mut clock, true);
        mode(&mut l, 0, PLAY);
        // Line the loop up at its start again before comparing.
        let skip = (1000 - (take % 1000)) % 1000;
        run(&mut l, skip, 64, &mut clock, false);
        let stacked = run(&mut l, 1000, 64, &mut clock, false);
        assert_ne!(stacked, first, "the overdub is heard");
        assert_eq!(l.report(CAN_UNDO), Some(1.0));
        mode(&mut l, 0, UNDO);
        assert_eq!(l.report(CAN_UNDO), Some(0.0));
        let undone = run(&mut l, 1000, 64, &mut clock, false);
        assert_eq!(undone, first, "undo after a {take}-frame take");
    }
}

#[test]
fn undo_while_overdubbing_drops_the_take_in_progress() {
    let mut l = looper();
    let mut clock = 0;
    mode(&mut l, 0, RECORD);
    run(&mut l, 1000, 64, &mut clock, true);
    mode(&mut l, 0, PLAY);
    let first = run(&mut l, 1000, 64, &mut clock, false);
    mode(&mut l, 0, OVERDUB);
    run(&mut l, 1000, 64, &mut clock, true);
    mode(&mut l, 0, UNDO);
    assert_eq!(l.report(STATUS), Some(PLAYING));
    assert_eq!(run(&mut l, 1000, 64, &mut clock, false), first);
}

#[test]
fn a_later_loop_records_on_to_a_whole_number_of_base_loops() {
    let mut l = looper();
    let mut clock = 0;
    mode(&mut l, 0, RECORD);
    run(&mut l, 1000, 64, &mut clock, true);
    mode(&mut l, 0, PLAY);
    assert_eq!(l.report(BASE_SECONDS), Some(1000.0 / RATE as f32));
    run(&mut l, 250, 64, &mut clock, false);
    mode(&mut l, 1, RECORD);
    run(&mut l, 1300, 64, &mut clock, true);
    mode(&mut l, 1, PLAY);
    assert_eq!(l.report(4 + STATUS), Some(RECORDING), "runs on to 2000");
    run(&mut l, 699, 1, &mut clock, true);
    assert_eq!(l.report(4 + STATUS), Some(RECORDING));
    run(&mut l, 1, 1, &mut clock, true);
    assert_eq!(l.report(4 + STATUS), Some(PLAYING));
    assert_eq!(l.report(4 + SECONDS), Some(2000.0 / RATE as f32));
    // Both loops cross their starts on base-loop boundaries: track 1 began
    // a quarter loop late, so it is a quarter loop ahead of track 2's zero.
    let a = l.report(POSITION).expect("pos");
    let b = l.report(4 + POSITION).expect("pos");
    assert_eq!(a, 0.25);
    assert_eq!(b, 0.0);
}

#[test]
fn stop_keeps_time_and_clearing_everything_resets_the_base() {
    let mut l = looper();
    let mut clock = 0;
    mode(&mut l, 0, RECORD);
    run(&mut l, 1000, 64, &mut clock, true);
    mode(&mut l, 0, STOP);
    assert_eq!(l.report(STATUS), Some(STOPPED));
    assert!(run(&mut l, 300, 64, &mut clock, false)
        .iter()
        .all(|s| *s == 0.0));
    assert_eq!(l.report(POSITION), Some(0.3));
    mode(&mut l, 0, PLAY);
    assert_eq!(run(&mut l, 1, 1, &mut clock, false)[0], signal(300));
    mode(&mut l, 0, CLEAR);
    assert_eq!(l.report(STATUS), Some(EMPTY));
    assert_eq!(l.report(BASE_SECONDS), Some(0.0));
    // A fresh first loop sets a new base of its own length.
    mode(&mut l, 1, RECORD);
    run(&mut l, 333, 64, &mut clock, true);
    mode(&mut l, 1, PLAY);
    assert_eq!(l.report(4 + STATUS), Some(PLAYING));
    assert_eq!(l.report(BASE_SECONDS), Some(333.0 / RATE as f32));
}

#[test]
fn the_input_passes_through_at_the_dry_level_and_buttons_never_fail() {
    let mut l = Looper::new([0.8; TRACKS], 1.0).expect("looper");
    l.prepare(CONFIG).expect("prepare");
    let mut clock = 0;
    let out = run(&mut l, 64, 64, &mut clock, true);
    assert_eq!(out[10], signal(10));
    // Commands that make no sense for an empty track are taken and ignored.
    for m in [STOP, PLAY, OVERDUB, UNDO, CLEAR] {
        mode(&mut l, 2, m);
        assert_eq!(l.report(8 + STATUS), Some(EMPTY));
    }
    assert!(!l.set_parameter(MODE, 6.0));
    assert!(!l.set_parameter(MODE, f32::NAN));
    assert!(!l.set_parameter(LEVEL, 1.5));
    assert!(!l.set_parameter(DRY, -0.1));
    assert!(!l.set_parameter(99, 0.0));
    assert_eq!(l.report(99), None);
    assert!(Looper::new([0.5, 0.5, 2.0, 0.5], 1.0).is_none());
}

#[test]
fn a_loop_fills_its_track_and_then_plays() {
    let mut l = looper();
    let mut clock = 0;
    mode(&mut l, 0, RECORD);
    run(
        &mut l,
        RATE as usize * MAX_SECONDS + 10,
        128,
        &mut clock,
        true,
    );
    assert_eq!(l.report(STATUS), Some(PLAYING));
    assert_eq!(l.report(SECONDS), Some(MAX_SECONDS as f32));
}

#[test]
fn looper_callback_is_allocation_free() {
    let mut l = looper();
    let (mut a, mut b) = ([0.0f32; 128], [0.0f32; 128]);
    let measured = allocation_counter::measure(|| {
        mode(&mut l, 0, RECORD);
        for _ in 0..10 {
            a.fill(0.2);
            b.fill(-0.2);
            l.process(&mut a, &mut b);
        }
        mode(&mut l, 0, OVERDUB);
        for _ in 0..5 {
            a.fill(f32::NAN);
            l.process(&mut a, &mut b);
        }
        mode(&mut l, 0, UNDO);
        for _ in 0..20 {
            l.process(&mut a, &mut b);
        }
        let _ = l.report(STATUS);
    });
    assert_eq!(measured.count_total, 0);
    assert!(a.iter().chain(&b).all(|v| v.is_finite()));
}

#[test]
fn a_long_partial_undo_is_heard_at_once_while_it_restores() {
    // 100 000 frames is more than one block restores, so the first loop
    // after undo is read partly from the saved copy.
    let mut l = looper();
    let mut clock = 0;
    mode(&mut l, 0, RECORD);
    run(&mut l, 100_000, 128, &mut clock, true);
    mode(&mut l, 0, PLAY);
    let first = run(&mut l, 100_000, 128, &mut clock, false);
    mode(&mut l, 0, OVERDUB);
    run(&mut l, 90_000, 128, &mut clock, true);
    mode(&mut l, 0, PLAY);
    // Undo with the loop at frame 70 000: past the first restored chunk.
    run(&mut l, 80_000, 128, &mut clock, false);
    mode(&mut l, 0, UNDO);
    let undone = run(&mut l, 20_000, 128, &mut clock, false);
    assert_eq!(undone, first[70_000..90_000]);
}

#[test]
fn a_queued_record_starts_on_its_frame_and_lasts_exactly_the_bar_length() {
    let mut l = Looper::with_seconds([1.0; TRACKS], 0.0, 4).expect("looper");
    l.prepare(CONFIG).expect("prepare");
    let mut clock = 0;
    // Bar grid: 1000 frames; the press comes 300 frames before the line.
    assert!(l.set_parameter(RECORD_FRAMES, 1000.0));
    assert!(l.set_parameter(QUEUE_IN, 300.0));
    mode(&mut l, 0, RECORD);
    assert_eq!(l.report(QUEUED), Some(1.0));
    run(&mut l, 300, 77, &mut clock, true);
    assert_eq!(l.report(STATUS), Some(EMPTY), "nothing before the line");
    run(&mut l, 1, 1, &mut clock, true);
    assert_eq!(l.report(STATUS), Some(RECORDING));
    assert_eq!(l.report(QUEUED), Some(0.0));
    // A play press mid-take does not cut it short: the bar length wins.
    mode(&mut l, 0, PLAY);
    run(&mut l, 999, 77, &mut clock, true);
    assert_eq!(l.report(STATUS), Some(PLAYING));
    assert_eq!(l.report(SECONDS), Some(1000.0 / RATE as f32));
    // Playback is what came in from frame 300 to 1300, on repeat.
    let out = run(&mut l, 2000, 64, &mut clock, false);
    for (i, s) in out.iter().enumerate() {
        assert_eq!(*s, signal(300 + (i as u64 % 1000)), "frame {i}");
    }
}

#[test]
fn synced_loops_of_different_lengths_all_keep_their_bars() {
    let mut l = looper();
    let mut clock = 0;
    assert!(l.set_parameter(RECORD_FRAMES, 800.0));
    mode(&mut l, 0, RECORD);
    run(&mut l, 800, 64, &mut clock, true);
    // A second loop twice as long, started on the next line, is kept even
    // though it is not a whole number of the first in free-looper terms.
    assert!(l.set_parameter(RECORD_FRAMES, 1600.0));
    mode(&mut l, 1, RECORD);
    run(&mut l, 1600, 64, &mut clock, true);
    assert_eq!(l.report(4 + STATUS), Some(PLAYING));
    assert_eq!(l.report(4 + SECONDS), Some(1600.0 / RATE as f32));
    assert_eq!(l.report(STATUS), Some(PLAYING));
}

#[test]
fn bad_queue_and_length_values_are_refused() {
    let mut l = looper();
    assert!(!l.set_parameter(QUEUE_IN, -1.0));
    assert!(!l.set_parameter(QUEUE_IN, 0.5));
    assert!(!l.set_parameter(RECORD_FRAMES, f32::NAN));
    assert!(!l.set_parameter(RECORD_FRAMES, 1.0e9));
    assert!(Looper::with_seconds([1.0; TRACKS], 0.0, 0).is_none());
    assert!(Looper::with_seconds([1.0; TRACKS], 0.0, MAX_SECONDS + 1).is_none());
}

#[test]
fn an_eight_track_looper_records_on_its_last_track_and_refuses_a_ninth() {
    let mut l = Looper::with_tracks(&[1.0; MAX_TRACKS], 0.0, 2).expect("looper");
    l.prepare(CONFIG).expect("prepare");
    let mut clock = 0;
    mode(&mut l, 7, RECORD);
    run(&mut l, 500, 64, &mut clock, true);
    mode(&mut l, 7, PLAY);
    assert_eq!(l.report(7 * 4 + STATUS), Some(PLAYING));
    assert!(
        !l.set_parameter(8 * 4 + MODE, 2.0),
        "there is no ninth track"
    );
    assert!(Looper::with_tracks(&[1.0; MAX_TRACKS + 1], 0.0, 2).is_none());
    let four = looper();
    assert_eq!(
        four.report(4 * 4 + STATUS),
        None,
        "a four-track looper has four"
    );
}
