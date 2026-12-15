use rove_dsp::plaits::{speech::Speech, virtual_analog::Parameters};

#[test]
fn three_phoneme_models_render_deterministically() {
    for rate in [8_000, 48_000, 192_000] {
        for harmonics in [0.0, 0.25, 0.5, 0.75, 1.0] {
            let mut a = Speech::new(rate).expect("speech");
            let mut b = a;
            let p = Parameters {
                note: 60.0,
                harmonics,
                timbre: 0.4,
                morph: 0.7,
            };
            let (mut l, mut r) = ([0.0; 12], [0.0; 12]);
            let (mut x, mut y) = (l, r);
            let mut energy = 0.0;
            for i in 0..256 {
                a.render_triggered(p, i == 0, &mut l, &mut r)
                    .expect("render");
                b.render_triggered(p, i == 0, &mut x, &mut y).expect("copy");
                assert_eq!((l, r), (x, y));
                assert!(l.iter().chain(&r).all(|s| s.is_finite()));
                energy += l.iter().map(|s| s * s).sum::<f32>();
            }
            assert!(energy.is_finite() && energy > 0.000001);
        }
    }
}
