use rove_dsp::nonlinear::{ring, Shape, Shaper};

#[test]
fn transfer_symmetry_and_bounds() {
    for shape in [Shape::HardClip, Shape::SoftClip, Shape::Fold] {
        let shaper = Shaper::new(shape, 8.0, 0.0, 1.0).expect("shape");
        assert_eq!(shaper.tick(0.0), 0.0);
        for i in 0..=1024 {
            let x = i as f32 / 1024.0;
            let y = shaper.tick(x);
            assert!(y.is_finite() && y.abs() <= 1.0);
            assert!((y + shaper.tick(-x)).abs() < 0.000001);
        }
    }
}

#[test]
fn fold_reference_and_mix() {
    let shaper = Shaper::new(Shape::Fold, 4.0, 0.0, 1.0).expect("fold");
    for (x, y) in [
        (0.0, 0.0),
        (0.25, 1.0),
        (0.5, 0.0),
        (0.75, -1.0),
        (1.0, 0.0),
    ] {
        assert_eq!(shaper.tick(x), y);
    }
    let dry = Shaper::new(Shape::Fold, 16.0, 1.0, 0.0).expect("dry");
    assert_eq!(dry.tick(-0.75), -0.75);
    assert_eq!(dry.tick(f32::NAN), 0.0);
    assert!(Shaper::new(Shape::Fold, 17.0, 0.0, 1.0).is_none());
    assert_eq!(ring(0.5, -0.5, 1.0), Some(-0.25));
    assert_eq!(ring(0.5, -0.5, 0.0), Some(0.5));
    assert_eq!(ring(0.5, -0.5, f32::NAN), None);
}
