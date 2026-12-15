use rove_dsp::plaits::six_op::{
    core::{routing, Core},
    envelope::Envelope,
    units,
};

#[test]
fn all_32_algorithms_render_and_feedback_is_active() {
    for algorithm in 0..32 {
        let row = routing(algorithm).expect("routing");
        assert_eq!(row.len(), 6);
        let mut a = Core::default();
        let mut b = a;
        let mut dry = a;
        let mut x = [0.0; 12];
        let mut y = x;
        let mut z = x;
        let mut different = false;
        for _ in 0..64 {
            let f = [0.003, 0.005, 0.007, 0.011, 0.013, 0.017];
            a.render(algorithm, 7, f, [0.6; 6], &mut x).expect("render");
            b.render(algorithm, 7, f, [0.6; 6], &mut y).expect("copy");
            dry.render(algorithm, 0, f, [0.6; 6], &mut z).expect("dry");
            assert_eq!(x, y);
            assert!(x.iter().all(|v| v.is_finite()));
            different |= x != z;
        }
        assert!(different, "feedback algorithm {algorithm}");
    }
    assert!(routing(32).is_none());
}

#[test]
fn pitch_and_envelope_units() {
    assert_eq!(units::operator_level(99), 127);
    assert_eq!(units::operator_level(0), 0);
    assert_eq!(units::pitch_level(50), 0.0);
    assert_eq!(units::frequency_ratio(0, 1, 0, 7), Some(1.0));
    assert_eq!(units::frequency_ratio(0, 0, 0, 7), Some(0.5));
    let mut env =
        Envelope::operator([99, 60, 50, 70], [99, 85, 65, 0], 99, 48_000).expect("envelope");
    for _ in 0..100 {
        assert!(env.render(true, 12.0, 1.0, 1.0).expect("gate").is_finite());
    }
    let held = env.scrub(72_000.0, 72_000.0).expect("held");
    let end = env.scrub(48_000_000.0, 72_000.0).expect("released");
    assert!(held > end);
}
