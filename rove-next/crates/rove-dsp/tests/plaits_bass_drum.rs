use rove_dsp::plaits::{bass_drum::BassDrum, virtual_analog::Parameters};

#[test]
fn analog_and_synthetic_kick_are_seeded_and_distinct() {
    let mut a = BassDrum::new(48_000).expect("engine");
    let mut b = a;
    let p = Parameters {
        note: 33.0,
        harmonics: 0.7,
        timbre: 0.5,
        morph: 0.6,
    };
    let (mut l, mut r) = ([0.0; 12], [0.0; 12]);
    let (mut x, mut y) = (l, r);
    let mut energy = [0.0; 2];
    let mut difference = 0.0;
    for block in 0..1024 {
        let trigger = block % 512 == 0;
        a.render_triggered(p, false, trigger, 0.8, &mut l, &mut r)
            .expect("kick");
        b.render_triggered(p, false, trigger, 0.8, &mut x, &mut y)
            .expect("copy");
        assert_eq!((l, r), (x, y));
        assert!(l.iter().chain(&r).all(|s| s.is_finite()));
        energy[0] += l.iter().map(|s| s * s).sum::<f32>();
        energy[1] += r.iter().map(|s| s * s).sum::<f32>();
        difference += l.iter().zip(r).map(|(a, b)| (a - b).abs()).sum::<f32>();
    }
    assert!(energy.iter().all(|e| e.is_finite() && *e > 0.001));
    assert!(difference > 0.01);
    assert!(a
        .render_triggered(p, false, true, f32::NAN, &mut l, &mut r)
        .is_none());
}
