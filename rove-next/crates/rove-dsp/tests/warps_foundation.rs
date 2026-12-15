use rove_dsp::warps::{algorithm, morph};

#[test]
fn digital_ring_and_xor_match_source_equations() {
    let a = 0.25f32;
    let b = -0.5f32;
    let p = 0.75f32;
    let ring = 4.0 * a * b * (1.0 + p * 8.0);
    assert_eq!(algorithm(3, a, b, p), Some(ring / (1.0 + ring.abs())));
    let xor = f32::from(8192i16 ^ -16384i16) / 32768.0;
    assert_eq!(algorithm(4, a, b, 1.0), Some(xor));
    assert_eq!(algorithm(6, a, b, p), Some(a));
}

#[test]
fn all_modes_are_finite_at_signed_boundaries() {
    for mode in 0..=6 {
        for a in [-1.0, -0.5, 0.0, 0.5, 1.0] {
            for b in [-1.0, -0.5, 0.0, 0.5, 1.0] {
                for p in [0.0, 0.5, 1.0] {
                    let actual = algorithm(mode, a, b, p).expect("algorithm");
                    assert!(actual.is_finite());
                    let blended = morph(mode as f32, a, b, p).expect("morph");
                    assert!((actual - blended).abs() < 0.00001);
                }
            }
        }
    }
    assert_eq!(algorithm(7, 0.0, 0.0, 0.0), None);
    assert_eq!(morph(f32::NAN, 0.0, 0.0, 0.0), None);
}
