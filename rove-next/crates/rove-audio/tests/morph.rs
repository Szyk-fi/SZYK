use rove_audio::{
    morph::{Control, Morph},
    morph_effect::{MorphEffect, DEPTH, FREQUENCY, GAIN, MIX, MODE},
};
use rove_sdk::{Processor, TARGET};

fn control(mode: f32, depth: f32, mix: f32) -> Control {
    Control::new(mode, depth, mix, 1.0, 1.0 / 240.0, 1.0 / 3840.0).expect("control")
}

#[test]
fn separate_inputs_and_continuous_algorithm_morph() {
    let mut engine = Morph::new(48000).expect("morph");
    let a = [0.5, -0.5];
    let b = [-0.5, 0.25];
    assert_eq!(engine.tick(a, b, control(0.0, 1.0, 1.0)), b);
    assert_eq!(engine.tick(a, b, control(1.0, 1.0, 1.0)), [-0.25, -0.125]);
    assert_eq!(engine.tick(a, b, control(2.0, 1.0, 1.0)), [0.125, -0.3125]);
    assert_eq!(engine.tick(a, b, control(0.5, 1.0, 1.0)), [-0.375, 0.0625]);
    assert_eq!(engine.tick(a, b, control(1.0, 0.0, 1.0)), a);
    assert_eq!(engine.tick(a, b, control(4.0, 1.0, 0.0)), a);
    assert!(Control::new(f32::NAN, 1.0, 1.0, 1.0, 0.1, 0.1).is_none());
    assert!(Control::new(1.0, 1.0, 1.0, 1.0, 0.0, 0.1).is_none());
    assert!(Morph::new(8000).is_none());
}

#[test]
fn vocoder_transfers_band_energy_and_isolates_channels() {
    let mut matching = Morph::new(48000).expect("morph");
    let mut distant = Morph::new(48000).expect("morph");
    let ctl = control(4.0, 1.0, 1.0);
    let mut energy = [0.0_f64; 2];
    for i in 0..24000 {
        let phase = core::f64::consts::TAU * f64::from(i) / 48000.0;
        let a = (0.8 * (440.0 * phase).sin()) as f32;
        let b = (0.8 * (8000.0 * phase).sin()) as f32;
        let [x, r] = matching.tick([a, 0.0], [a, b], ctl);
        let [y, s] = distant.tick([a, 0.0], [b, a], ctl);
        assert_eq!(r, 0.0);
        assert_eq!(s, 0.0);
        assert!(x.is_finite() && y.is_finite());
        if i >= 12000 {
            energy[0] += f64::from(x).powi(2);
            energy[1] += f64::from(y).powi(2);
        }
    }
    assert!(energy[0] > 1000.0);
    assert!(energy[1] < energy[0] * 0.05);
}

#[test]
fn internal_carrier_partition_and_allocation_regression() {
    let mut a = MorphEffect::default();
    let mut b = MorphEffect::default();
    for effect in [&mut a, &mut b] {
        assert!(effect.set_parameter(GAIN, 1.0));
        assert!(effect.set_parameter(MIX, 0.0));
        effect.prepare(TARGET).expect("prepare");
        let (mut l, mut r) = ([0.25; 128], [-0.5; 128]);
        effect.process(&mut l, &mut r);
        assert_eq!(l, [0.25; 128]);
        assert_eq!(r, [-0.5; 128]);
    }
    let measured = allocation_counter::measure(|| {
        for effect in [&mut a, &mut b] {
            assert!(effect.set_parameter(MIX, 1.0));
            assert!(effect.set_parameter(MODE, 3.5));
            assert!(effect.set_parameter(FREQUENCY, 220.0));
            assert!(effect.set_modulation(DEPTH, -0.2));
            assert!(!effect.set_parameter(MODE, 5.0));
            assert!(!effect.set_parameter(FREQUENCY, f32::NAN));
        }
        let mut changed = false;
        for _ in 0..64 {
            let (mut l, mut r) = ([0.2; 128], [-0.3; 128]);
            let (mut x, mut y) = (l, r);
            a.process(&mut l, &mut r);
            b.process(&mut x[..31], &mut y[..31]);
            b.process(&mut x[31..], &mut y[31..]);
            assert_eq!(l, x);
            assert_eq!(r, y);
            assert!(l.iter().chain(&r).all(|v| v.is_finite() && v.abs() <= 1.0));
            changed |= l != [0.2; 128];
        }
        assert!(changed);
    });
    assert_eq!(measured.count_total, 0);
    assert_eq!(measured.count_current, 0);
}
