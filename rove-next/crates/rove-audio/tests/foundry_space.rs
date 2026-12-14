use rove_audio::foundry::{
    space::{Settings, Space},
    texture,
};

#[test]
fn room_and_resonator_produce_independent_bounded_stereo_tails() {
    for rate in [8000, 48000, 192000] {
        let mut room = Space::new(Settings::default(), rate).expect("room");
        let mut res = Space::new(Settings::default(), rate).expect("resonator");
        let mut quiet = Space::new(Settings::default(), rate).expect("quiet");
        let mut a = 0.0;
        let mut b = 0.0;
        let mut stereo = false;
        let measured = allocation_counter::measure(|| {
            for i in 0..rate {
                let impulse = if i == 0 { 1.0 } else { 0.0 };
                let (l, r) = room.tick(impulse, 0.0);
                let (x, y) = res.tick(0.0, impulse);
                assert!(l.is_finite() && r.is_finite() && x.is_finite() && y.is_finite());
                assert_eq!(quiet.tick(0.0, 0.0), (0.0, 0.0));
                a += l.abs() + r.abs();
                b += x.abs() + y.abs();
                stereo |= (x - y).abs() > 0.0001;
            }
        });
        assert_eq!(measured.count_total, 0);
        assert!(a > 0.01 && b > 0.01 && stereo);
    }
    assert!(Space::new(Settings::default(), 0).is_none());
}
#[test]
fn texture_is_seeded_bounded_and_stops_with_transport() {
    let settings = texture::Settings {
        rate: 1.0,
        scatter: 1.0,
        swell: 1.0,
    };
    let mut a = texture::Cloud::new(settings, 48000, 42).expect("a");
    let mut b = texture::Cloud::new(settings, 48000, 42).expect("b");
    let mut hits = 0;
    let measured = allocation_counter::measure(|| {
        for _ in 0..48000 {
            assert!(a.tick(0.0, true, true).is_none());
            assert!(a.tick(0.5, true, false).is_none());
            assert!(b.tick(0.0, true, true).is_none());
            assert!(b.tick(0.5, false, true).is_none());
            let strike = a.tick(0.5, true, true);
            assert_eq!(strike, b.tick(0.5, true, true));
            if let Some(s) = strike {
                assert!((0.3..=0.75).contains(&s.velocity));
                assert!((-12.0..=12.0).contains(&s.semitones));
                assert!((-1.0..=1.0).contains(&s.pan));
                hits += 1;
            }
        }
    });
    assert_eq!(measured.count_total, 0);
    assert!(hits > 30 && hits < 200);
}

#[test]
fn live_room_parameters_preserve_tails_and_reject_invalid_updates() {
    use rove_audio::foundry::space::{DECAY, FEEDBACK, RETURN, ROOM, TONE};

    let mut room = Space::new(Settings::default(), 48000).expect("space");
    let mut control = Space::new(Settings::default(), 48000).expect("control");
    for i in 0..4096 {
        let impulse = if i == 0 { 1.0 } else { 0.0 };
        assert_eq!(room.tick(impulse, impulse), control.tick(impulse, impulse));
    }
    assert!(!room.set_live(ROOM, 0.7));
    assert!(!room.set_live(DECAY, f32::NAN));
    assert!(!room.set_live(RETURN, 1.1));
    for _ in 0..256 {
        assert_eq!(room.tick(0.0, 0.0), control.tick(0.0, 0.0));
    }
    let mut energy = 0.0;
    let mut changed = false;
    let measured = allocation_counter::measure(|| {
        for (id, value) in [(DECAY, 0.9), (TONE, 0.1), (RETURN, 0.8), (FEEDBACK, 0.8)] {
            assert!(room.set_live(id, value));
        }
        for _ in 0..8192 {
            let (l, r) = room.tick(0.0, 0.0);
            let old = control.tick(0.0, 0.0);
            assert!(l.is_finite() && r.is_finite());
            energy += l.abs() + r.abs();
            changed |= (l, r) != old;
        }
    });
    assert!(energy > 0.0001 && changed);
    assert_eq!(measured.count_total, 0);
    assert_eq!(measured.count_current, 0);
}
