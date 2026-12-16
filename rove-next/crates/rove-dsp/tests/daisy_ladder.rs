use rove_dsp::daisy_ladder::{Ladder, Mode, Settings};

const MODES: [Mode; 6] = [
    Mode::Low24,
    Mode::Low12,
    Mode::Band24,
    Mode::Band12,
    Mode::High24,
    Mode::High12,
];

// Eight impulse samples per mode from a standalone C++ transcription of
// the pinned DaisySP scalar recurrence, g++ -O0 -ffp-contract=off.
const EXPECTED: [[f64; 8]; 6] = [
    [
        8.35732935e-05,
        0.000992400339,
        0.00384609587,
        0.00920174457,
        0.0165791791,
        0.024935605,
        0.0331436619,
        0.0402216986,
    ],
    [
        0.0108154844,
        0.039176181,
        0.070839785,
        0.0886757672,
        0.093313247,
        0.088800773,
        0.0778710619,
        0.0624965504,
    ],
    [
        0.0355323739,
        0.104950272,
        0.14921321,
        0.125058472,
        0.065193966,
        -0.000834822655,
        -0.0590002388,
        -0.103598624,
    ],
    [
        0.171715483,
        0.234215721,
        0.208243161,
        0.0853574798,
        0.000950351357,
        -0.058009699,
        -0.099366948,
        -0.127489924,
    ],
    [
        0.294015557,
        -0.0154531747,
        -0.353924364,
        -0.13897042,
        -0.0271078795,
        0.0262772143,
        0.048244752,
        0.0542718172,
    ],
    [
        0.437232941,
        0.128103644,
        -0.287281483,
        -0.195616186,
        -0.135488555,
        -0.0951802582,
        -0.0663494766,
        -0.0436936542,
    ],
];

#[test]
fn impulse_matches_cpp_reference_for_all_six_modes() {
    for (mode, expected) in MODES.into_iter().zip(EXPECTED) {
        let settings = Settings::new(48000, 2000.0, 0.7, 0.3, 1.5, mode).expect("settings");
        let mut filter = Ladder::default();
        for (i, sample) in expected.into_iter().enumerate() {
            let actual = filter.tick(if i == 0 { 0.5 } else { 0.0 }, settings);
            assert!((f64::from(actual) - sample).abs() < 0.00001);
        }
    }
}

#[test]
fn maximum_resonance_remains_finite_and_reset_is_exact() {
    for mode in MODES {
        let settings = Settings::new(48000, 20000.0, 1.8, 0.5, 4.0, mode).expect("settings");
        let mut filter = Ladder::default();
        for i in 0..48000 {
            let actual = filter.tick(if i == 0 { 1.0 } else { 0.0 }, settings);
            assert!(actual.is_finite() && actual.abs() < 32.0);
        }
        filter.reset();
        assert_eq!(filter.tick(0.0, settings), 0.0);
    }
    assert!(Settings::new(48000, f32::NAN, 1.0, 0.0, 1.0, Mode::Low24).is_none());
}
