use rove_dsp::peaks::{increment, Lfo, Shape};

#[test]
fn increments_retain_source_limits_and_interpolation() {
    assert_eq!(increment(0), Some(2796));
    assert_eq!(increment(256), Some(2891));
    assert_eq!(increment(128), Some(2843));
    assert!(increment(u16::MAX).expect("max") > 14_000_000);
}

#[test]
fn fixed_point_waveforms_and_noise_are_deterministic() {
    for shape in [
        Shape::Sine,
        Shape::Triangle,
        Shape::Square,
        Shape::Steps,
        Shape::Noise,
    ] {
        let mut a = Lfo::new(42);
        let mut b = Lfo::new(42);
        for parameter in [i16::MIN, 0, i16::MAX] {
            for i in 0..1024 {
                let reset = (i == 0).then_some(0);
                assert_eq!(
                    a.tick(0x0400_0000, shape, parameter, reset),
                    b.tick(0x0400_0000, shape, parameter, reset)
                );
            }
        }
    }
}

#[test]
fn square_and_sine_reference_phases() {
    let mut lfo = Lfo::new(1);
    assert_eq!(lfo.tick(0, Shape::Sine, 0, Some(0)), 0);
    assert_eq!(lfo.tick(0, Shape::Sine, 0, Some(0x4000_0000)), 32767);
    assert_eq!(lfo.tick(0, Shape::Square, 0, Some(0)), 32767);
    assert_eq!(lfo.tick(0, Shape::Square, 0, Some(0x8000_0000)), -32767);
}
