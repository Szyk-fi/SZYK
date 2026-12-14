use rove_audio::reverb::{Settings, StereoReverb, MIX};
use rove_dsp::reverb::Fdn;
use rove_sdk::{AudioConfig, Processor};

const SETTINGS: Settings = Settings {
    decay_seconds: 0.5,
    damping: 0.2,
    mix: 1.0,
};

fn render(rate: u32, block: usize) -> (Vec<f32>, Vec<f32>) {
    let mut reverb = StereoReverb::new(SETTINGS);
    reverb
        .prepare(AudioConfig {
            sample_rate: rate,
            max_frames: 512,
        })
        .expect("prepare");
    let mut left = vec![0.0; rate as usize];
    let mut right = left.clone();
    left[0] = 1.0;
    for (l, r) in left.chunks_mut(block).zip(right.chunks_mut(block)) {
        reverb.process(l, r);
    }
    (left, right)
}

#[test]
fn reverb_impulse_is_causal_stereo_decaying_and_partition_invariant() {
    for rate in [44100, 48000, 96000] {
        let reference = render(rate, 128);
        let (l, r) = &reference;
        let first = (0.0297 * f64::from(rate)).round() as usize;
        assert!(l[..first].iter().chain(&r[..first]).all(|v| *v == 0.0));
        assert!((l[first] - 0.25).abs() < 1e-7);
        assert!(r.iter().any(|v| v.abs() > 0.01));
        assert_ne!(l, r);
        assert!(l.iter().chain(r).all(|v| v.is_finite()));
        let early: f64 = l[..rate as usize / 4]
            .iter()
            .map(|&v| f64::from(v).powi(2))
            .sum();
        let late: f64 = l[rate as usize * 3 / 4..]
            .iter()
            .map(|&v| f64::from(v).powi(2))
            .sum();
        assert!(early > 0.01 && late < early * 0.001);
        assert_eq!(render(rate, 1), reference);
        assert_eq!(render(rate, 512), reference);
    }
}

#[test]
fn reverb_callback_is_allocation_free_and_rejects_bad_mix() {
    let mut reverb = StereoReverb::new(SETTINGS);
    reverb.prepare(rove_sdk::TARGET).expect("prepare");
    let (mut l, mut r) = ([0.0; 128], [0.0; 128]);
    let measured = allocation_counter::measure(|| {
        assert!(reverb.set_parameter(MIX, 0.5));
        assert!(!reverb.set_parameter(MIX, f32::NAN));
        for _ in 0..64 {
            l.fill(0.1);
            r.fill(-0.1);
            reverb.process(&mut l, &mut r);
        }
    });
    assert_eq!(measured.count_total, 0);
    assert_eq!(measured.count_current, 0);
    assert!(l.iter().chain(&r).all(|v| v.is_finite()));
}

#[test]
fn invalid_network_coefficients_and_empty_storage_are_rejected() {
    assert!(Fdn::new([1.0; 4], 0.0).is_none());
    assert!(Fdn::new([0.5; 4], f32::NAN).is_none());
    let mut network = Fdn::new([0.5; 4], 0.0).expect("network");
    let (mut a, mut b, mut c, mut d) = ([0.0; 1], [0.0; 2], [0.0; 3], [0.0; 4]);
    assert_eq!(
        network.tick(&mut [&mut a, &mut b, &mut c, &mut []], [1.0, 0.0]),
        None
    );
    assert_eq!(a, [0.0; 1]);
    assert_eq!(
        network.tick(&mut [&mut a, &mut b, &mut c, &mut d], [1.0, 0.0]),
        Some([0.0, 0.0])
    );
}
