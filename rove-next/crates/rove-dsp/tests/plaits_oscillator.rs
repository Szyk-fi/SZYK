use rove_dsp::plaits::oscillator::{Oscillator, Shape};

#[test]
fn saw_initial_samples_and_reverse_phase() {
    let mut osc = Oscillator::new(Shape::Saw);
    assert_eq!(osc.tick(0.125, 0.5, None), Some(-1.0));
    assert_eq!(osc.phase(), 0.625);
    assert_eq!(osc.tick(0.125, 0.5, None), Some(0.25));
    assert_eq!(osc.tick(0.125, 0.5, Some(-2.0)), Some(0.5));
    assert_eq!(osc.phase(), 0.625);
    assert_eq!(osc.tick(0.125, 0.5, Some(-1.0)), Some(0.25));
    assert_eq!(osc.phase(), 0.625);
}

#[test]
fn eight_shapes_are_finite_and_instances_are_independent() {
    for shape in [
        Shape::ImpulseTrain,
        Shape::Saw,
        Shape::Triangle,
        Shape::Slope,
        Shape::Square,
        Shape::SquareBright,
        Shape::SquareDark,
        Shape::SquareTriangle,
    ] {
        let mut a = Oscillator::new(shape);
        let mut b = a;
        for i in 0..8192 {
            let width = (i % 101) as f32 / 100.0;
            let x = a.tick(0.013, width, None).expect("sample");
            assert!(x.is_finite() && x.abs() < 8.0);
            assert_eq!(b.tick(0.013, width, None), Some(x));
        }
        let before = a.phase();
        assert_eq!(a.tick(f32::NAN, 0.5, None), None);
        assert_eq!(a.phase(), before);
        a.reset();
        assert_eq!(a.phase(), 0.5);
    }
}

#[test]
fn filtered_reverse_is_rejected_without_state_change() {
    let mut osc = Oscillator::new(Shape::SquareDark);
    assert_eq!(osc.tick(0.1, 0.5, Some(-2.0)), None);
    assert_eq!(osc.phase(), 0.5);
}
