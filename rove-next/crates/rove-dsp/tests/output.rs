use rove_dsp::output::{OutputGuard, ProtectionStats};

#[test]
fn stereo_protection_preserves_balance_and_counts_faults() {
    let mut guard = OutputGuard::new(0.9).expect("ceiling");
    assert_eq!(guard.tick(0.25, -0.5), (0.25, -0.5));
    let (l, r) = guard.tick(4.0, -2.0);
    assert!((l - 0.9).abs() < 1e-6);
    assert!((r + 0.45).abs() < 1e-6);
    assert_eq!(guard.tick(f32::NAN, 1.0), (0.0, 0.0));
    assert_eq!(guard.tick(f32::INFINITY, 0.0), (0.0, 0.0));
    let (l, r) = guard.tick(f32::MAX, -f32::MAX);
    assert!(l.is_finite() && r.is_finite());
    assert!(l.abs() <= 0.9 && r.abs() <= 0.9);
    assert_eq!(
        guard.stats(),
        ProtectionStats {
            invalid_frames: 2,
            limited_frames: 2,
        }
    );
    guard.reset_stats();
    assert_eq!(guard.stats(), ProtectionStats::default());
}

#[test]
fn invalid_ceiling_is_rejected() {
    for value in [0.0, -1.0, 1.1, f32::NAN, f32::INFINITY, f32::from_bits(1)] {
        assert!(OutputGuard::new(value).is_none());
    }
}
