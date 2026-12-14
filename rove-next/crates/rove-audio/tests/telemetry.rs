use rove_audio::{
    spectrum::{Spectrum, Window},
    telemetry::{channel, WINDOW},
};
use rove_sdk::Processor;

#[test]
fn telemetry_is_transparent_and_partition_independent() {
    for block in [1, 16, 64, 128] {
        let (mut tap, mut receiver) = channel(4).expect("channel");
        tap.prepare(rove_sdk::TARGET).expect("prepare");
        let mut l = [0.25; WINDOW * 2];
        let mut r = [-0.5; WINDOW * 2];
        for (a, b) in l.chunks_mut(block).zip(r.chunks_mut(block)) {
            tap.process(a, b);
        }
        assert_eq!(l, [0.25; WINDOW * 2]);
        assert_eq!(r, [-0.5; WINDOW * 2]);
        for sequence in 0..2 {
            let frame = receiver.pop().expect("frame");
            assert_eq!(frame.sequence, sequence);
            assert_eq!(frame.dropped, 0);
            assert_eq!(frame.sample_rate, 48000);
            assert_eq!(frame.left, [0.25; WINDOW]);
            assert_eq!(frame.right, [-0.5; WINDOW]);
            assert_eq!(frame.reading.frames, WINDOW as u64);
            assert_eq!(frame.reading.peak, [0.25, 0.5]);
            assert_eq!(frame.reading.mean_square, [0.0625, 0.25]);
        }
        assert!(receiver.pop().is_none());
    }
}

#[test]
fn overflow_drops_windows_and_reports_gaps_without_allocating() {
    let (mut tap, mut receiver) = channel(1).expect("channel");
    tap.prepare(rove_sdk::TARGET).expect("prepare");
    let (mut l, mut r) = ([1.0; 128], [-0.5; 128]);
    let measured = allocation_counter::measure(|| {
        for _ in 0..8 {
            tap.process(&mut l, &mut r);
        }
    });
    assert_eq!(measured.count_total, 0);
    assert_eq!(measured.count_current, 0);
    assert_eq!(receiver.pop().expect("first").sequence, 0);
    for _ in 0..2 {
        tap.process(&mut l, &mut r);
    }
    let frame = receiver.pop().expect("next");
    assert_eq!(frame.sequence, 4);
    assert_eq!(frame.dropped, 3);
    assert_eq!(frame.reading.clipped_frames, WINDOW as u64);
}

#[test]
fn telemetry_feeds_fft_and_handles_invalid_samples() {
    let (mut tap, mut receiver) = channel(4).expect("channel");
    tap.prepare(rove_sdk::TARGET).expect("prepare");
    let mut l: [f32; WINDOW] = core::array::from_fn(|i| {
        let phase = core::f64::consts::TAU * 8.0 * i as f64 / WINDOW as f64;
        (phase.sin() * 0.5) as f32
    });
    let mut r = l;
    r[0] = f32::NAN;
    for (a, b) in l.chunks_mut(128).zip(r.chunks_mut(128)) {
        tap.process(a, b);
    }
    assert!(r[0].is_nan());
    let frame = receiver.latest(4).expect("frame");
    assert_eq!(frame.right[0], 0.0);
    assert_eq!(frame.reading.invalid_frames, 1);
    let mut fft = Spectrum::new(WINDOW, Window::Hann).expect("FFT");
    let amplitudes = fft.analyze(&frame.left).expect("spectrum");
    assert!((amplitudes[8] - 0.5).abs() < 1e-7);
}
