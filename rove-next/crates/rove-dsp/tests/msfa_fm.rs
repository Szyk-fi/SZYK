use rove_dsp::msfa::{
    fm::{carrier_count, routing, Core, Error, Operator, ALGORITHMS, BLOCK, MAX_GAIN},
    sine::Sine,
};

#[test]
fn sine_recurrence_matches_upstream_fixed_point_values() {
    let sine = Sine::new();
    for (phase, expected) in [
        (0, 0),
        (1, 6),
        (1 << 22, 1 << 24),
        (1 << 23, 0),
        (3 << 22, -(1 << 24)),
        (0xffffff, -7),
    ] {
        assert_eq!(sine.lookup(phase), expected);
        assert_eq!(sine.lookup(phase + (1 << 24)), expected);
    }
}

fn operators() -> [Operator; 6] {
    std::array::from_fn(|i| Operator {
        phase: 0,
        increment: 100_003 + i as u32 * 15_701,
        gain_start: 1 << 22,
        gain_end: (1 << 22) + (i as i32 + 1) * 1000,
    })
}

#[test]
fn all_32_algorithms_match_scalar_reference_hashes() {
    // Word-wise FNV-1a over 3 x 64 samples, independent integer reference.
    let hashes: [u32; ALGORITHMS] = [
        0xbd73_c7cc,
        0x1ac9_51dd,
        0x1592_183c,
        0xc231_2967,
        0x4871_28f2,
        0x6a56_70ba,
        0xa247_5cc3,
        0x9849_a46e,
        0x95be_1f30,
        0x1dc7_9a8b,
        0xb40e_5c49,
        0x3eae_95c7,
        0x4593_c115,
        0x1f70_5e2a,
        0xc744_4011,
        0xa166_08a6,
        0xba25_7a53,
        0xb315_d126,
        0xd099_1424,
        0xe387_8c18,
        0xb587_bb57,
        0xff6b_1877,
        0x3601_2837,
        0x8b68_d6ad,
        0xf9e4_72ef,
        0x396d_a466,
        0xdeb7_bc8b,
        0xa10d_0baa,
        0xebb9_bea8,
        0x3850_47ec,
        0xbb36_99e0,
        0x3350_20af,
    ];
    let counts = [
        2, 2, 2, 2, 3, 3, 2, 2, 2, 2, 2, 2, 2, 2, 2, 1, 1, 1, 3, 3, 4, 4, 4, 5, 5, 3, 3, 3, 4, 4,
        5, 6,
    ];
    let sine = Sine::new();
    for (index, (expected, count)) in hashes.into_iter().zip(counts).enumerate() {
        let algorithm = index as u8;
        assert_eq!(carrier_count(algorithm), Some(count));
        let mut core = Core::default();
        let mut ops = operators();
        let mut hash = 2_166_136_261_u32;
        for _ in 0..3 {
            let block = core.render(&sine, algorithm, 6, &mut ops).expect("render");
            for sample in block {
                hash = (hash ^ sample as u32).wrapping_mul(16_777_619);
            }
        }
        assert_eq!(hash, expected, "algorithm {}", index + 1);
    }
    assert!(routing(32).is_none());
}

#[test]
fn independent_state_invalid_input_and_silent_operators() {
    let sine = Sine::new();
    let mut a = Core::default();
    let mut b = Core::default();
    let mut x = operators();
    let mut y = x;
    let first = a.render(&sine, 0, 7, &mut x).expect("block");
    assert_eq!(first, b.render(&sine, 0, 7, &mut y).expect("block"));
    assert!(first.iter().any(|&sample| sample != 0));
    let before = x;
    assert_eq!(a.render(&sine, 32, 7, &mut x), Err(Error::Algorithm));
    assert_eq!(a.render(&sine, 0, 8, &mut x), Err(Error::Feedback));
    assert_eq!(x, before);
    let mut invalid = x;
    invalid[3].gain_end = MAX_GAIN + 1;
    let invalid_before = invalid;
    assert_eq!(a.render(&sine, 0, 7, &mut invalid), Err(Error::Operator));
    assert_eq!(invalid, invalid_before);
    assert_eq!(a.render(&sine, 0, 7, &mut x), b.render(&sine, 0, 7, &mut y));
    let mut silent = [Operator {
        increment: 100,
        ..Operator::default()
    }; 6];
    assert_eq!(a.render(&sine, 31, 0, &mut silent), Ok([0; BLOCK]));
    assert!(silent.iter().all(|op| op.phase == 6400));
}
