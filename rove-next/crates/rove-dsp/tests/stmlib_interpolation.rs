//! Regression contracts for the shared cubic interpolation and allpass.
use rove_dsp::{
    delay::DelayCursor,
    stmlib::{hermite, hermite_lut},
};

#[test]
fn cubic_reference_and_guard_samples() {
    // Hand-evaluated scalar polynomial with nonzero curvature.
    let samples = [0.0, 1.0, 3.0, 2.0];
    assert_eq!(hermite(samples, 0.0), Some(1.0));
    assert_eq!(hermite(samples, 0.25), Some(1.5));
    assert_eq!(hermite(samples, 0.5), Some(2.125));
    assert_eq!(hermite(samples, 0.75), Some(2.6875));
    assert_eq!(hermite(samples, 1.0), Some(3.0));
    assert_eq!(hermite_lut(&samples, 1.5), Some(2.125));
    assert_eq!(hermite_lut(&samples, 0.5), None);
    assert_eq!(hermite_lut(&samples, 2.0), None);
    assert_eq!(hermite_lut(&samples, f32::NAN), None);
    assert_eq!(hermite([0.0, f32::INFINITY, 0.0, 0.0], 0.5), None);
}

#[test]
fn causal_cubic_impulse_and_wrap() {
    let mut storage = [0.0; 8];
    let mut cursor = DelayCursor::default();
    let expected = [0.0, -0.0625, 0.5625, 0.5625, -0.0625, 0.0];
    for (frame, value) in expected.into_iter().enumerate() {
        let input = if frame == 0 { 1.0 } else { 0.0 };
        assert_eq!(
            cursor.tick_hermite(&mut storage, input, 2.5, 0.0),
            Some(value)
        );
    }
    for _ in 0..24 {
        assert_eq!(cursor.tick_hermite(&mut storage, 0.0, 2.5, 0.0), Some(0.0));
    }
}

#[test]
fn allpass_impulse_energy_and_sign() {
    let mut storage = [0.0; 8];
    let mut cursor = DelayCursor::default();
    let mut energy = 0.0;
    for frame in 0..128 {
        let input = if frame == 0 { 1.0 } else { 0.0 };
        let output = cursor
            .tick_allpass(&mut storage, input, 2, 0.5)
            .expect("valid allpass");
        match frame {
            0 => assert_eq!(output, -0.5),
            2 => assert_eq!(output, 0.75),
            4 => assert_eq!(output, 0.375),
            _ if frame % 2 == 1 => assert_eq!(output, 0.0),
            _ => {}
        }
        energy += output * output;
    }
    assert!((energy - 1.0).abs() < 0.000001);
}

#[test]
fn invalid_controls_do_not_advance_the_cursor() {
    let mut storage = [0.0; 8];
    let mut cursor = DelayCursor::default();
    assert_eq!(cursor.tick_allpass(&mut storage, 1.0, 2, 0.0), Some(0.0));
    let before = storage;
    assert_eq!(cursor.tick_allpass(&mut storage, 9.0, 0, 0.5), None);
    assert_eq!(cursor.tick_allpass(&mut storage, 9.0, 2, 1.0), None);
    assert_eq!(cursor.tick_hermite(&mut storage, 9.0, 1.5, 0.0), None);
    assert_eq!(cursor.tick_hermite(&mut storage, 9.0, 7.0, 0.0), None);
    assert_eq!(cursor.tick_hermite(&mut storage, 9.0, 2.5, f32::NAN), None);
    assert_eq!(storage, before);
    assert_eq!(cursor.tick_allpass(&mut storage, 0.0, 2, 0.0), Some(0.0));
    assert_eq!(cursor.tick_allpass(&mut storage, 0.0, 2, 0.0), Some(1.0));
}
