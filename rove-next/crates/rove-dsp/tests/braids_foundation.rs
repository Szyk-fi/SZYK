use rove_dsp::braids::{phase_increment, sine, triangle, FoldOscillator};

#[test]
fn pinned_fixed_point_pitch_vectors() {
    for (pitch, expected) in [
        (0, 365779),
        (1536, 731558),
        (7680, 11704929),
        (8832, 19685266),
        (8896, 20262089),
        (10240, 37160835),
        (11776, 74321670),
        (16256, 561202525),
        (16383, 594306019),
    ] {
        assert_eq!(phase_increment(pitch), Some(expected));
    }
    assert!(phase_increment(-1).is_none());
    assert!(phase_increment(16384).is_none());
}

#[test]
fn wave_tables_and_triangle_preserve_cardinal_points() {
    assert_eq!(sine(0), -32512);
    assert_eq!(sine(u32::MAX), -32512);
    assert_eq!(triangle(0), -32768);
    assert_eq!(triangle(0x40000000), 0);
    assert_eq!(triangle(0x80000000), 32767);
    assert_eq!(triangle(0xc0000000), -1);
}

#[test]
fn folded_oscillators_are_independent_and_invalid_controls_are_transactional() {
    let mut a = FoldOscillator::default();
    let mut b = a;
    for i in 0..1024 {
        let t = (i * 31 % 32768) as u16;
        assert_eq!(
            a.tick(69 * 128, t, 16384, i == 0),
            b.tick(69 * 128, t, 16384, i == 0)
        );
    }
    assert!(a.tick(-1, 0, 0, true).is_none());
    assert!(a.tick(69 * 128, 32768, 0, true).is_none());
    assert_eq!(a.tick(69 * 128, 0, 0, false), b.tick(69 * 128, 0, 0, false));
    a.reset();
    b.reset();
    assert_eq!(
        a.tick(60 * 128, 24000, 32767, false),
        b.tick(60 * 128, 24000, 32767, false)
    );
}
