use rove_dsp::plaits::sine::{sine, sine_no_wrap, sine_pm, sine_raw, SineOscillator};

#[test]
fn table_quadrature_and_wrapping() {
    assert_eq!(sine(0.25), Some(1.0));
    assert_eq!(sine(0.75), Some(-1.0));
    assert_eq!(sine(2.25), Some(1.0));
    assert_eq!(sine_no_wrap(1.25), None);
    assert_eq!(sine_raw(0x4000_0000), 1.0);
    assert_eq!(sine_pm(0, 0.25), Some(1.0));
    assert_eq!(sine_pm(0, -0.25), Some(-1.0));
    assert_eq!(sine_pm(0, 32.0), Some(0.0));
    assert_eq!(sine_pm(0, f32::NAN), None);
}

#[test]
fn oscillator_instances_and_invalid_input() {
    let mut a = SineOscillator::default();
    let mut b = SineOscillator::default();
    assert_eq!(a.tick(0.25), Some(1.0));
    assert_eq!(a.tick(-0.1), None);
    assert_eq!(a.phase(), 0.25);
    assert_eq!(b.phase(), 0.0);
    assert_eq!(b.tick(0.25), Some(1.0));
    assert_eq!(a.tick(0.5), Some(-1.0));
    assert_eq!(b.tick(0.5), Some(-1.0));
    let (sin, cos) = a.quadrature(0.25, 0.5).expect("quadrature");
    assert_eq!(sin, 0.0);
    assert_eq!(cos, 0.5);
}

#[test]
fn magic_circle_block_and_attenuation() {
    use rove_dsp::plaits::sine::FastSine;
    let mut oscillator = FastSine::default();
    assert!(oscillator.begin_block(0.01, 1.0, 0).is_none());
    {
        let mut block = oscillator.begin_block(0.0, 1.0, 2).expect("block");
        assert_eq!(block.tick(), Some((1.0, (0.5, 0.0))));
        assert_eq!(block.tick(), Some((1.0, (1.0, 0.0))));
        assert_eq!(block.tick(), None);
    }
    {
        let mut block = oscillator.begin_block(0.25, 1.0, 1).expect("block");
        let (raw, (x, y)) = block.tick().expect("sample");
        assert!(raw.is_finite());
        assert_eq!((x, y), (0.0, 0.0));
    }
}
