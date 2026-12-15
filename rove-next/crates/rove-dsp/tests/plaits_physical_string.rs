use rove_dsp::{
    plaits::{string_engine::StringEngine, virtual_analog::Parameters},
    stmlib::delay_line::DelayLine,
};

#[test]
fn circular_delay_linear_cubic_and_allpass() {
    let mut line = DelayLine::<8>::default();
    for x in 1..=8 {
        line.write(x as f32).expect("write");
    }
    assert_eq!(line.read(1), Some(8.0));
    assert_eq!(line.linear(1.5), Some(7.5));
    assert_eq!(line.cubic(2.5), Some(6.5));
    assert_eq!(line.read(8), None);
    line.reset();
    assert_eq!(line.allpass(1.0, 4, 0.5), Some(-0.5));
    assert_eq!(line.read(1), Some(1.0));
    assert_eq!(line.write(f32::NAN), None);
}

#[test]
fn struck_strings_and_both_nonlinearities_are_deterministic() {
    let mut a = StringEngine::new(48_000).expect("engine");
    let mut b = a.clone();
    let mut p = Parameters {
        note: 60.0,
        harmonics: 0.0,
        timbre: 0.8,
        morph: 0.7,
    };
    let (mut l, mut r) = ([0.0; 12], [0.0; 12]);
    let (mut x, mut y) = (l, r);
    let mut energy = 0.0;
    for i in 0..1024 {
        p.harmonics = if i < 512 { 0.0 } else { 1.0 };
        let trigger = i % 256 == 0;
        a.render_triggered(p, false, trigger, 0.8, &mut l, &mut r)
            .expect("string");
        b.render_triggered(p, false, trigger, 0.8, &mut x, &mut y)
            .expect("copy");
        assert_eq!((l, r), (x, y));
        assert!(l.iter().chain(&r).all(|s| s.is_finite()));
        energy += l.iter().map(|s| s * s).sum::<f32>();
    }
    assert!(energy.is_finite() && energy > 0.001);
    p.note = f32::NAN;
    assert_eq!(a.render(p, &mut l, &mut r), None);
}
