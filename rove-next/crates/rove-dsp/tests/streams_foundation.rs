use rove_dsp::streams::{gompertz, lorenz_increment, Lorenz, PeakFollower};

#[test]
fn response_endpoints_and_peak_detector() {
    assert_eq!(gompertz(0.0), Some(0.0));
    assert_eq!(gompertz(1.0), Some(1.0));
    assert_eq!(lorenz_increment(0), Some(3));
    assert_eq!(lorenz_increment(256), Some(335_544));
    let mut follower = PeakFollower::default();
    for x in [0.0, 0.5, 1.0] {
        follower.tick(x, 1.0, 1.0).expect("sample");
    }
    assert_eq!(follower.tick(0.5, 1.0, 1.0), Some(1.0));
    assert_eq!(follower.tick(0.0, 1.0, 1.0), Some(1.0));
    // The detector recognizes the zero plateau after two prior zero samples.
    assert_eq!(follower.tick(0.0, 1.0, 1.0), Some(1.0));
    assert_eq!(follower.tick(0.0, 1.0, 1.0), Some(0.0));
}

#[test]
fn chaotic_recurrence_is_bounded_and_repeatable() {
    let mut a = Lorenz::default();
    let mut b = Lorenz::default();
    let mut changed = false;
    for _ in 0..10_000 {
        let v = a.tick(335_544).expect("sample");
        assert_eq!(Some(v), b.tick(335_544));
        assert!(v.iter().all(|x| (0.0..=1.0).contains(x)));
        changed |= v[0] > 0.1;
    }
    assert!(changed);
    assert_eq!(a.tick(335_545), None);
}
