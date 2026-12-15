use rove_dsp::pitch::{exp2, semitones_to_ratio};

#[test]
fn exact_octaves_and_range() {
    for octave in -80..=80 {
        assert_eq!(
            semitones_to_ratio(octave as f32 * 12.0),
            Some(2.0_f32.powi(octave))
        );
    }
    assert_eq!(exp2(1.0), Some(2.0));
    assert_eq!(exp2(-1.0), Some(0.5));
    assert_eq!(semitones_to_ratio(f32::NAN), None);
    assert_eq!(semitones_to_ratio(f32::INFINITY), None);
    assert_eq!(semitones_to_ratio(-961.0), None);
    assert_eq!(semitones_to_ratio(961.0), None);
}

#[test]
fn fractional_pitch_is_monotone_and_within_one_table_step() {
    let mut previous = 0.0;
    for step in -61_440..=61_440 {
        let semitones = step as f32 / 512.0;
        let actual = semitones_to_ratio(semitones).expect("valid pitch");
        let exact = 2.0_f64.powf(f64::from(semitones) / 12.0);
        let cents = 1200.0 * (f64::from(actual) / exact).log2();
        assert!(actual >= previous);
        assert!(cents.abs() <= 0.392);
        previous = actual;
    }
}

#[test]
fn preserves_upstream_fractional_quantization() {
    assert_eq!(semitones_to_ratio(0.001), Some(1.0));
    assert_eq!(
        semitones_to_ratio(1.0 / 256.0),
        Some(f32::from_bits(0x3f80_0765))
    );
    assert_eq!(
        semitones_to_ratio(0.5),
        Some(f32::from_bits(0x3f83_c02d))
    );
}
