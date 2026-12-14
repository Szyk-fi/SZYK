use rove_audio::eq::{Band, StereoEq};
use rove_dsp::biquad::{Biquad, Coefficients};
use rove_sdk::{AudioConfig, Processor};

#[test]
fn biquad_rejects_unstable_poles_and_matches_impulse() {
    assert!(Coefficients::new([1.0, 0.0, 0.0], [-2.0, 1.0]).is_none());
    assert!(Coefficients::new([f64::NAN, 0.0, 0.0], [0.0, 0.0]).is_none());
    let c = Coefficients::new([1.0, 0.0, 0.0], [-0.5, 0.0]).expect("stable");
    let mut filter = Biquad::new(c);
    assert_eq!(filter.tick(1.0), 1.0);
    assert_eq!(filter.tick(0.0), 0.5);
    assert_eq!(filter.tick(f32::NAN), 0.25);
    filter.reset();
    assert_eq!(filter.tick(0.0), 0.0);
}

fn measure(rate: u32, db: f64, block: usize) -> (Vec<f32>, f64) {
    let band = Band {
        hz: 1000.0,
        q: 1.0,
        db,
    };
    let flat = Band { db: 0.0, ..band };
    let mut eq = StereoEq::new([band, flat, flat]);
    eq.prepare(AudioConfig {
        sample_rate: rate,
        max_frames: 512,
    })
    .expect("prepare");
    let mut l: Vec<f32> = (0..8192)
        .map(|i| {
            (core::f64::consts::TAU * 1000.0 * f64::from(i) / f64::from(rate)).sin() as f32 * 0.1
        })
        .collect();
    let input_power: f64 = l[4096..].iter().map(|&v| f64::from(v).powi(2)).sum();
    let mut r = vec![0.0; l.len()];
    for (a, b) in l.chunks_mut(block).zip(r.chunks_mut(block)) {
        eq.process(a, b);
    }
    assert!(r.iter().all(|&v| v == 0.0));
    let power: f64 = l[4096..].iter().map(|&v| f64::from(v).powi(2)).sum();
    (l, 10.0 * (power / input_power).log10())
}

#[test]
fn parametric_eq_matches_center_gain_and_block_partition() {
    for rate in [44100, 48000, 96000] {
        for db in [-12.0, 0.0, 12.0] {
            let (reference, gain) = measure(rate, db, 1);
            assert!((gain - db).abs() < 0.01);
            for block in [64, 128, 512] {
                assert_eq!(measure(rate, db, block).0, reference);
            }
        }
    }
}
