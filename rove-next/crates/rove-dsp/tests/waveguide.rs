use rove_dsp::waveguide::{StringControl, Waveguide};

#[test]
fn integer_loop_echo_and_decay() {
    let mut storage = [0.0; 32];
    let mut voice = Waveguide::new(&mut storage, 42).expect("voice");
    let control = StringControl::new(4.0, 0.5, 0.0, None).expect("control");
    for frame in 0..65 {
        let input = if frame == 0 { 1.0 } else { 0.0 };
        let (wet, aux) = voice.tick(input, control).expect("render");
        let expected = if frame > 0 && frame % 4 == 0 {
            0.5_f32.powi(frame / 4 - 1)
        } else {
            0.0
        };
        assert_eq!(wet, expected);
        assert_eq!(aux, input);
    }
}

#[test]
fn fractional_delay_splits_impulse() {
    let mut storage = [0.0; 16];
    let mut voice = Waveguide::new(&mut storage, 42).expect("voice");
    let control = StringControl::new(4.5, 0.0, 0.0, None).expect("control");
    for frame in 0..32 {
        let (wet, _) = voice
            .tick(if frame == 0 { 1.0 } else { 0.0 }, control)
            .expect("render");
        assert_eq!(wet, if frame == 4 || frame == 5 { 0.5 } else { 0.0 });
    }
}

#[test]
fn damping_spreads_first_round_trip() {
    let mut storage = [0.0; 16];
    let mut voice = Waveguide::new(&mut storage, 42).expect("voice");
    let control = StringControl::new(4.0, 0.5, 0.5, None).expect("control");
    for frame in 0..10 {
        let (wet, _) = voice
            .tick(if frame == 0 { 1.0 } else { 0.0 }, control)
            .expect("render");
        let expected = match frame {
            4 => 1.0,
            8 | 9 => 0.25,
            _ => 0.0,
        };
        assert_eq!(wet, expected);
    }
}

#[test]
fn dispersion_changes_loop_phase_and_stays_finite() {
    let mut storage = [0.0; 64];
    let mut voice = Waveguide::new(&mut storage, 42).expect("voice");
    let control = StringControl::new(8.0, 0.9, 0.2, Some(0.5)).expect("control");
    for frame in 0..16_384 {
        let (wet, _) = voice
            .tick(if frame == 0 { 1.0 } else { 0.0 }, control)
            .expect("render");
        assert!(wet.is_finite() && wet.abs() <= 8.0);
        if frame > 12_000 {
            assert!(wet.abs() < 0.001);
        }
    }
}

#[test]
fn pluck_is_deterministic_and_invalid_requests_are_atomic() {
    let mut a_storage = [0.0; 64];
    let mut b_storage = [0.0; 64];
    let mut a = Waveguide::new(&mut a_storage, 21).expect("voice");
    let mut b = Waveguide::new(&mut b_storage, 21).expect("voice");
    let control = StringControl::from_frequency(48_000, 1500.0, 0.9, 0.2, None)
        .expect("control");
    let too_long = StringControl::new(64.0, 0.9, 0.2, None).expect("control");
    assert!(a.pluck(32, 0.5));
    assert!(b.pluck(32, 0.5));
    assert!(!a.pluck(65, 1.0));
    assert_eq!(a.tick(0.0, too_long), None);
    assert!(StringControl::new(4.0, 1.0, 0.0, None).is_none());
    assert!(StringControl::new(4.0, 0.9, 0.0, Some(f32::NAN)).is_none());
    for frame in 0..512 {
        let output = a.tick(0.0, control).expect("render");
        assert_eq!(Some(output), b.tick(0.0, control));
        if frame >= 32 {
            assert_eq!(output.1, 0.0);
        }
    }
    a.reset();
    assert_eq!(a.tick(0.0, control), Some((0.0, 0.0)));
}
