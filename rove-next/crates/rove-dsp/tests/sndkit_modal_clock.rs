use rove_dsp::{
    daisy::{tremolo_gain, Dust},
    sndkit_clock::ClockPhase,
    sndkit_modal::{Coefficients, Resonator},
};

#[test]
fn modal_resonator_matches_c_reference() {
    // Standalone transcription of pinned sndkit modalres.org, gcc -O0
    // -ffp-contract=off, at 48 kHz and an impulse of 0.5.
    let vectors: [(f32, f32, [f64; 8]); 3] = [
        (
            110.0,
            5.0,
            [
                0.0,
                0.0035945659,
                0.00717805047,
                0.0107497443,
                0.0143089406,
                0.0178549383,
                0.0213870425,
                0.0249045622,
            ],
        ),
        (
            440.0,
            45.0,
            [
                0.0,
                0.014389758,
                0.0287134089,
                0.0429235511,
                0.0569732264,
                0.0708160624,
                0.084406428,
                0.0976995975,
            ],
        ),
        (
            1760.0,
            200.0,
            [
                0.0,
                0.0575627126,
                0.112005688,
                0.160444528,
                0.200316653,
                0.229516879,
                0.246508539,
                0.250404358,
            ],
        ),
    ];
    for (frequency, q, expected) in vectors {
        let c = Coefficients::new(frequency, 48000, q).expect("coefficients");
        let mut resonator = Resonator::default();
        for (i, expected) in expected.into_iter().enumerate() {
            let actual = resonator.tick(if i == 0 { 0.5 } else { 0.0 }, c);
            assert!((f64::from(actual) - expected).abs() < 0.000002);
        }
        resonator.reset();
        assert_eq!(resonator.tick(0.0, c), 0.0);
    }
    assert!(Coefficients::new(20000.0, 48000, 50.0).is_none());
    assert!(Coefficients::new(440.0, 48000, f32::NAN).is_none());
}

#[test]
fn clock_locks_after_two_edges_waits_and_times_out() {
    let mut clock = ClockPhase::default();
    assert!(!clock.tick(true, 32).locked);
    for _ in 0..7 {
        assert!(!clock.tick(false, 32).locked);
    }
    let start = clock.tick(true, 32);
    assert!(start.locked && start.wrap);
    assert_eq!(start.phase, 0.0);
    assert_eq!(clock.period(), Some(8));
    for n in 1..8 {
        assert_eq!(clock.tick(false, 32).phase, n as f32 / 8.0);
    }
    assert_eq!(clock.tick(true, 32).phase, 0.0);
    for _ in 0..12 {
        clock.tick(false, 32);
    }
    assert_eq!(clock.tick(false, 32).phase, 1.0);
    for _ in 0..20 {
        clock.tick(false, 32);
    }
    assert!(!clock.tick(false, 32).locked);
    assert_eq!(clock.period(), None);
}

#[test]
fn dust_is_repeatable_and_tremolo_preserves_endpoints() {
    let mut a = Dust::new(42);
    let mut b = Dust::new(42);
    let mut count = 0;
    for _ in 0..10000 {
        let x = a.tick(1.0).expect("dust");
        assert_eq!(Some(x), b.tick(1.0));
        assert!((0.0..=1.0).contains(&x));
        count += usize::from(u8::from(x > 0.0));
    }
    assert!((2500..3500).contains(&count));
    assert_eq!(a.tick(0.0), Some(0.0));
    assert_eq!(a.tick(f32::NAN), None);
    assert_eq!(tremolo_gain(-1.0, 1.0), Some(0.0));
    assert_eq!(tremolo_gain(1.0, 1.0), Some(1.0));
    assert_eq!(tremolo_gain(-1.0, 0.0), Some(1.0));
}

#[test]
fn faster_external_clock_spillover_reports_wrap_with_new_phase() {
    let mut clock = ClockPhase::default();
    clock.tick(true, 64);
    for _ in 0..7 {
        clock.tick(false, 64);
    }
    clock.tick(true, 64);
    for _ in 0..3 {
        clock.tick(false, 64);
    }
    let faster = clock.tick(true, 64);
    assert_eq!(clock.period(), Some(4));
    assert_eq!(faster.phase, 0.5);
    assert!(!faster.wrap);
    let wrapped = clock.tick(false, 64);
    assert!(wrapped.wrap);
    assert_eq!(wrapped.phase, 0.0);
    assert!(!clock.tick(false, 64).wrap);
}
