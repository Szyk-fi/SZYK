use rove_transport::Transport;

#[test]
fn transport_is_block_independent_and_tempo_continuous() {
    for rate in [44100, 48000, 96000] {
        let mut a = Transport::new(rate, 120.0).expect("valid");
        let mut b = Transport::new(rate, 120.0).expect("valid");
        a.set_running(true);
        b.set_running(true);
        a.advance(rate);
        for _ in 0..rate {
            b.advance(1);
        }
        assert_eq!(a.frame(), b.frame());
        assert!((a.beat() - b.beat()).abs() < 1e-12);
        assert!(a.set_bpm(60.0));
        assert!((a.beat() - 2.0).abs() < 1e-12);
        a.advance(rate);
        assert!((a.beat() - 3.0).abs() < 1e-12);
        a.set_running(false);
        a.advance(rate);
        assert!((a.beat() - 3.0).abs() < 1e-12);
        assert!(!a.set_bpm(f64::NAN));
    }
}
