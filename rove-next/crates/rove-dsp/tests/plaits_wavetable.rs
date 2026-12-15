use rove_dsp::plaits::{
    virtual_analog::Parameters,
    wave_data::{wave, FACTORY_WAVES, WAVE_SIZE},
    wavetable::Wavetable,
};

#[test]
fn original_wave_dimensions_and_guard_data() {
    assert_eq!(FACTORY_WAVES, 192);
    for i in 0..FACTORY_WAVES {
        assert_eq!(wave(i).expect("factory wave").len(), WAVE_SIZE);
    }
    assert!(wave(FACTORY_WAVES).is_none());
    assert_ne!(wave(0), wave(191));
}

#[test]
fn terrain_outputs_and_quantized_aux() {
    let mut a = Wavetable::new(48_000).expect("engine");
    let mut b = a;
    let (mut l, mut r) = ([0.0; 12], [0.0; 12]);
    let (mut x, mut y) = (l, r);
    let mut p = Parameters {
        note: 60.0,
        harmonics: 1.0,
        timbre: 0.9,
        morph: 1.0,
    };
    for _ in 0..256 {
        a.render(p, &mut l, &mut r).expect("render");
        b.render(p, &mut x, &mut y).expect("render");
        assert_eq!((l, r), (x, y));
        for (&main, &aux) in l.iter().zip(&r) {
            assert!(main.is_finite());
            assert_eq!(aux, (main * 32.0) as i32 as f32 / 32.0);
        }
    }
    assert!(l.iter().any(|s| s.abs() > 0.001));
    p.morph = f32::NAN;
    assert_eq!(a.render(p, &mut l, &mut r), None);
    assert_eq!((l, r), (x, y));
}
