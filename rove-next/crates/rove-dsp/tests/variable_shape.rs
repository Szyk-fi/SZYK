use rove_dsp::variable_shape::{ShapeControl, VariableShape};

#[test]
fn saw_reference_at_binary_fraction_frequency() {
    let mut oscillator = VariableShape::default();
    let control = ShapeControl::new(0.0, 0.125, 0.5, 0.5).expect("saw");
    let expected = [-1.0, -0.75, -0.5, -0.25, 0.0, 0.25, 0.5, 0.75, 0.0];
    for sample in expected {
        assert_eq!(oscillator.tick(control), sample);
    }
}

#[test]
fn master_sync_resets_slave_phase() {
    let mut oscillator = VariableShape::default();
    let control = ShapeControl::new(0.125, 0.1875, 0.5, 0.5).expect("sync");
    for _ in 0..7 {
        assert!(oscillator.tick(control).is_finite());
    }
    assert_eq!(oscillator.phases(), (0.875, 0.3125));
    assert!(oscillator.tick(control).is_finite());
    assert_eq!(oscillator.phases(), (0.0, 0.0));
}

#[test]
fn controls_reject_invalid_values_and_bound_width() {
    assert!(ShapeControl::new(f32::NAN, 0.1, 0.5, 0.5).is_none());
    assert!(ShapeControl::new(0.0, 0.26, 0.5, 0.5).is_none());
    assert!(ShapeControl::new(0.0, 0.1, -0.1, 0.5).is_none());
    assert!(ShapeControl::new(0.0, 0.1, 0.5, 1.1).is_none());
    let mut a = VariableShape::default();
    let mut b = VariableShape::default();
    let low = ShapeControl::new(0.0, 0.25, 0.0, 0.0).expect("width");
    let high = ShapeControl::new(0.0, 0.25, 1.0, 0.0).expect("width");
    for _ in 0..1024 {
        assert_eq!(a.tick(low), b.tick(high));
    }
}

#[test]
fn morph_and_sync_are_finite_and_partition_invariant() {
    let mut a = VariableShape::default();
    let mut b = VariableShape::default();
    let controls: Vec<_> = (0..4096)
        .map(|i| {
            let shape = (i % 257) as f32 / 256.0;
            let width = (i % 129) as f32 / 128.0;
            ShapeControl::new(0.03125, 0.078125, width, shape).expect("morph")
        })
        .collect();
    let expected: Vec<_> = controls.iter().map(|&c| a.tick(c)).collect();
    let mut actual = Vec::new();
    for block in controls.chunks(37) {
        actual.extend(block.iter().map(|&c| b.tick(c)));
    }
    assert!(actual.iter().all(|v| v.is_finite() && v.abs() < 4.0));
    assert_eq!(actual, expected);
    b.reset();
    let mut fresh = VariableShape::default();
    for control in controls {
        assert_eq!(b.tick(control), fresh.tick(control));
    }
}
