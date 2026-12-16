use rove_dsp::marbles::{cv, gates, GateModel, Sequence};

#[test]
fn middle_deja_vu_repeats_the_entire_loop() {
    let mut seq = Sequence::new(42);
    let first: [f32; 8] = core::array::from_fn(|_| seq.next_value(8, 0.5).expect("sample"));
    let next: [f32; 8] = core::array::from_fn(|_| seq.next_value(8, 0.5).expect("sample"));
    assert_eq!(first, next);
    assert_eq!(seq.next_value(0, 0.5), None);
    assert_eq!(seq.next_value(8, f32::NAN), None);
}

#[test]
fn source_gate_masks_and_quantized_cv() {
    for value in [0.0, 0.25, 0.5, 0.75, 1.0] {
        let [a, b] = gates(GateModel::Complementary, [value, 0.0], 0.5).expect("gates");
        assert_ne!(a, b);
    }
    assert_eq!(
        gates(GateModel::Independent, [0.75, 0.25], 0.5),
        Some([true, true])
    );
    assert_eq!(
        gates(GateModel::ThreeStates, [0.0, 0.0], 0.5),
        Some([false, false])
    );
    assert_eq!(cv(0.9, 0.5, 0.0, 0), Some(0.5));
    assert_eq!(cv(0.3, 0.5, 0.5, 4), Some(0.25));
}
