use rove_audio::compressor::{Settings, StereoCompressor};
use rove_sdk::{AudioConfig, Processor};

const SETTINGS: Settings = Settings {
    threshold_db: -12.0,
    ratio: 4.0,
    attack_ms: 1.0,
    release_ms: 10.0,
};

fn render(rate: u32, block: usize) -> (Vec<f32>, Vec<f32>) {
    let mut compressor = StereoCompressor::new(SETTINGS);
    compressor
        .prepare(AudioConfig {
            sample_rate: rate,
            max_frames: 512,
        })
        .expect("prepare");
    let mut left = vec![1.0; 8192];
    let mut right = vec![-0.5; 8192];
    for (l, r) in left.chunks_mut(block).zip(right.chunks_mut(block)) {
        compressor.process(l, r);
    }
    (left, right)
}

#[test]
fn compressor_matches_steady_state_db_ratio_and_preserves_stereo() {
    // At 0 dBFS input, threshold -12 dB and ratio 4:1 produce -9 dBFS.
    let expected = 10.0_f32.powf(-9.0 / 20.0);
    for rate in [44100, 48000, 96000] {
        let reference = render(rate, 1);
        assert!((reference.0[8191] - expected).abs() < 1e-5);
        assert!(reference.0[0] > reference.0[8191]);
        assert!(reference
            .0
            .iter()
            .zip(&reference.1)
            .all(|(l, r)| (*r + *l * 0.5).abs() < 1e-7));
        for block in [64, 128, 512] {
            assert_eq!(render(rate, block), reference);
        }
    }
}

#[test]
fn compressor_recovers_and_callback_does_not_allocate() {
    let mut compressor = StereoCompressor::new(SETTINGS);
    compressor.prepare(rove_sdk::TARGET).expect("prepare");
    let (mut l, mut r) = ([1.0; 128], [-0.5; 128]);
    let measured = allocation_counter::measure(|| {
        for _ in 0..16 {
            l.fill(1.0);
            r.fill(-0.5);
            compressor.process(&mut l, &mut r);
        }
        assert!(compressor.gain().expect("gain") < 0.4);
        for _ in 0..64 {
            l.fill(0.1);
            r.fill(0.1);
            compressor.process(&mut l, &mut r);
        }
        assert!(compressor.gain().expect("gain") > 0.999);
    });
    assert_eq!(measured.count_total, 0);
    assert_eq!(measured.count_current, 0);
    let mut invalid = StereoCompressor::new(Settings {
        ratio: f32::NAN,
        ..SETTINGS
    });
    assert!(invalid.prepare(rove_sdk::TARGET).is_err());
}
