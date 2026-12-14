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
        0xbd73c7cc, 0x1ac951dd, 0x1592183c, 0xc2312967, 0x487128f2, 0x6a5670ba,
        0xa2475cc3, 0x9849a46e, 0x95be1f30, 0x1dc79a8b, 0xb40e5c49, 0x3eae95c7,
        0x4593c115, 0x1f705e2a, 0xc7444011, 0xa16608a6, 0xba257a53, 0xb315d126,
        0xd0991424, 0xe3878c18, 0xb587bb57, 0xff6b1877, 0x36012837, 0x8b68d6ad,
        0xf9e472ef, 0x396da466, 0xdeb7bc8b, 0xa10d0baa, 0xebb9bea8, 0x385047ec,
        0xbb3699e0, 0x335020af,
    ];
    let counts = [
        2, 2, 2, 2, 3, 3, 2, 2, 2, 2, 2, 2, 2, 2, 2, 1,
        1, 1, 3, 3, 4, 4, 4, 5, 5, 3, 3, 3, 4, 4, 5, 6,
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
    assert_eq!(
        a.render(&sine, 0, 7, &mut x),
        b.render(&sine, 0, 7, &mut y)
    );
    let mut silent = [Operator {
        increment: 100,
        ..Operator::default()
    }; 6];
    assert_eq!(a.render(&sine, 31, 0, &mut silent), Ok([0; BLOCK]));
    assert!(silent.iter().all(|op| op.phase == 6400));
}
