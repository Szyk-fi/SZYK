use rove_audio::stereo_delay::{StereoDelay, FEEDBACK, MIX, TIME_MS};
use rove_sdk::{AudioConfig, Processor};

fn render(rate: u32, block: usize) -> (Vec<f32>, Vec<f32>) {
    let mut delay = StereoDelay::new(1.0, 0.5, 1.0).expect("delay");
    delay
        .prepare(AudioConfig {
            sample_rate: rate,
            max_frames: 512,
        })
        .expect("prepare");
    let mut left = vec![0.0; 512];
    let mut right = left.clone();
    left[0] = 1.0;
    right[1] = -0.5;
    for (l, r) in left.chunks_mut(block).zip(right.chunks_mut(block)) {
        delay.process(l, r);
    }
    (left, right)
}

#[test]
fn stereo_echoes_are_independent_and_block_invariant() {
    for rate in [48000, 96000] {
        let reference = render(rate, 1);
        let frames = rate as usize / 1000;
        assert!((reference.0[frames] - 1.0).abs() < 1e-7);
        assert!((reference.0[frames * 2] - 0.5).abs() < 1e-7);
        assert!((reference.1[frames + 1] + 0.5).abs() < 1e-7);
        assert_eq!(reference.1[frames], 0.0);
        for block in [16, 64, 128, 512] {
            assert_eq!(render(rate, block), reference);
        }
    }
}

#[test]
fn delay_parameter_changes_and_processing_do_not_allocate() {
    let mut delay = StereoDelay::new(10.0, 0.5, 0.5).expect("delay");
    delay.prepare(rove_sdk::TARGET).expect("prepare");
    let (mut l, mut r) = ([0.25; 128], [-0.25; 128]);
    let measured = allocation_counter::measure(|| {
        assert!(delay.set_parameter(TIME_MS, 2000.0));
        assert!(delay.set_parameter(FEEDBACK, -0.5));
        assert!(delay.set_parameter(MIX, 1.0));
        assert!(!delay.set_parameter(TIME_MS, f32::NAN));
        assert!(!delay.set_parameter(FEEDBACK, 1.0));
        for _ in 0..64 {
            delay.process(&mut l, &mut r);
            assert!(l.iter().chain(&r).all(|v| v.is_finite()));
        }
    });
    assert_eq!(measured.count_total, 0);
    assert_eq!(measured.count_current, 0);
}
