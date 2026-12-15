use rove_audio::spectral_effect::{
    SpectralEffect, BLUR, COMB, CUTOFF, FEEDBACK, FREEZE, MIX, SIZE, SPACING, TILT,
};
use rove_sdk::{Processor, TARGET};

fn effect() -> SpectralEffect {
    let mut effect = SpectralEffect::default();
    effect.prepare(TARGET).expect("prepare");
    effect
}

fn tone(i: usize, hz: f64) -> f32 {
    (0.2 * (core::f64::consts::TAU * hz * i as f64 / 48000.0).sin()) as f32
}

#[test]
fn neutral_reconstruction_and_latency_matched_dry() {
    for mix in [0.0, 0.5, 1.0] {
        let mut engine = SpectralEffect::default();
        assert!(engine.set_parameter(MIX, mix));
        engine.prepare(TARGET).expect("prepare");
        assert_eq!(engine.latency_frames(), SIZE);
        for start in (0..8192).step_by(128) {
            let mut l = core::array::from_fn::<_, 128, _>(|i| tone(start + i, 750.0));
            let mut r = [0.0; 128];
            engine.process(&mut l, &mut r);
            for (i, &v) in l.iter().enumerate() {
                let t = start + i;
                let expected = if t < SIZE { 0.0 } else { tone(t - SIZE, 750.0) };
                assert!((v - expected).abs() < 0.000002);
            }
            assert_eq!(r, [0.0; 128]);
        }
    }
}

#[test]
fn freeze_continues_tone_then_releases() {
    let mut engine = effect();
    for start in (0..8192).step_by(128) {
        if start == 6144 {
            assert!(engine.set_parameter(FREEZE, 1.0));
        }
        let mut l = core::array::from_fn::<_, 128, _>(|i| tone(start + i, 750.0));
        engine.process(&mut l, &mut [0.0; 128]);
    }
    let mut energy = 0.0_f64;
    for block in 0..64 {
        let (mut l, mut r) = ([0.0; 128], [0.0; 128]);
        engine.process(&mut l, &mut r);
        assert_eq!(r, [0.0; 128]);
        if block >= 32 {
            energy += l.iter().map(|&v| f64::from(v).powi(2)).sum::<f64>();
        }
    }
    let rms = (energy / 4096.0).sqrt();
    assert!((rms - 0.2 / 2.0_f64.sqrt()).abs() < 0.001);
    assert!(engine.set_parameter(FREEZE, 0.0));
    for _ in 0..32 {
        engine.process(&mut [0.0; 128], &mut [0.0; 128]);
    }
    let (mut l, mut r) = ([0.0; 128], [0.0; 128]);
    engine.process(&mut l, &mut r);
    assert!(l.iter().chain(&r).all(|x| x.abs() < 0.000001));
}

#[test]
fn cutoff_attenuates_high_bin_and_preserves_low_bin() {
    let mut engine = effect();
    assert!(engine.set_parameter(CUTOFF, 0.1));
    let mut energy = [0.0_f64; 2];
    for start in (0..8192).step_by(128) {
        let mut l = core::array::from_fn::<_, 128, _>(|i| tone(start + i, 750.0));
        let mut r = core::array::from_fn::<_, 128, _>(|i| tone(start + i, 12000.0));
        engine.process(&mut l, &mut r);
        if start >= 4096 {
            for (&a, &b) in l.iter().zip(&r) {
                energy[0] += f64::from(a).powi(2);
                energy[1] += f64::from(b).powi(2);
            }
        }
    }
    assert!(energy[0] > 70.0);
    assert!(energy[1] < energy[0] * 0.000001);
}

#[test]
fn partition_invariance_and_allocator_instrumentation() {
    let mut a = effect();
    let mut b = effect();
    let measured = allocation_counter::measure(|| {
        for engine in [&mut a, &mut b] {
            assert!(engine.set_parameter(BLUR, 0.8));
            assert!(engine.set_parameter(COMB, 0.7));
            assert!(engine.set_parameter(SPACING, 6.0));
            assert!(engine.set_parameter(TILT, -0.5));
            assert!(engine.set_parameter(FEEDBACK, 0.95));
            assert!(!engine.set_parameter(FEEDBACK, 1.0));
            assert!(!engine.set_parameter(CUTOFF, f32::NAN));
        }
        for start in (0..8192).step_by(128) {
            let mut l = core::array::from_fn::<_, 128, _>(|i| tone(start + i, 750.0));
            let mut r = core::array::from_fn::<_, 128, _>(|i| tone(start + i, 1500.0));
            let (mut x, mut y) = (l, r);
            a.process(&mut l, &mut r);
            b.process(&mut x[..31], &mut y[..31]);
            b.process(&mut x[31..], &mut y[31..]);
            assert_eq!(l, x);
            assert_eq!(r, y);
            assert!(l.iter().chain(&r).all(|v| v.is_finite() && v.abs() < 4.0));
        }
    });
    assert_eq!(measured.count_total, 0);
    assert_eq!(measured.count_current, 0);
}
