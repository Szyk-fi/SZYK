use rove_dsp::delay::DelayCursor;

#[test]
fn integer_and_fractional_impulses_are_causal() {
    let mut cursor = DelayCursor::default();
    let mut memory = [0.0; 8];
    let mut samples = [0.0; 10];
    for (i, sample) in samples.iter_mut().enumerate() {
        let input = if i == 0 { 1.0 } else { 0.0 };
        *sample = cursor.tick(&mut memory, input, 2.5, 0.0).expect("delay");
    }
    assert_eq!(samples, [0.0, 0.0, 0.5, 0.5, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
    cursor.reset(&mut memory);
    for i in 0..24 {
        let input = if i == 0 { 1.0 } else { 0.0 };
        let sample = cursor.tick(&mut memory, input, 8.0, 0.5).expect("delay");
        let expected = match i {
            8 => 1.0,
            16 => 0.5,
            _ => 0.0,
        };
        assert!((sample - expected).abs() < 1e-7);
    }
}

#[test]
fn rejected_delay_arguments_do_not_modify_the_memory() {
    let mut cursor = DelayCursor::default();
    let mut memory = [0.0; 4];
    assert_eq!(cursor.tick(&mut memory, 1.0, 0.0, 0.0), None);
    assert_eq!(cursor.tick(&mut memory, 1.0, 5.0, 0.0), None);
    assert_eq!(cursor.tick(&mut memory, 1.0, f64::NAN, 0.0), None);
    assert_eq!(cursor.tick(&mut memory, 1.0, 1.0, 1.0), None);
    assert_eq!(cursor.tick(&mut memory, 1.0, 1.0, -1.0), None);
    assert_eq!(cursor.tick(&mut [], 1.0, 1.0, 0.0), None);
    assert_eq!(memory, [0.0; 4]);
    assert_eq!(cursor.tick(&mut memory, f32::NAN, 1.0, 0.5), Some(0.0));
    assert_eq!(memory, [0.0; 4]);
}
