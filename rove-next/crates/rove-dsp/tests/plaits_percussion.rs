use rove_dsp::plaits::{hi_hat::HiHat, snare_drum::SnareDrum, virtual_analog::Parameters};

#[test]
fn percussion_outputs_are_deterministic_at_supported_rates() {
    for rate in [8_000, 48_000, 192_000] {
        let mut snare = SnareDrum::new(rate).expect("snare");
        let mut hat = HiHat::new(rate).expect("hat");
        let mut snare_copy = snare;
        let mut hat_copy = hat;
        let mut p = Parameters {
            note: 60.0,
            harmonics: 0.6,
            timbre: 0.7,
            morph: 0.5,
        };
        let (mut l, mut r) = ([0.0; 12], [0.0; 12]);
        let (mut x, mut y) = (l, r);
        let mut energy = [0.0_f32; 4];
        for i in 0..256 {
            let trigger = i % 64 == 0;
            snare
                .render_triggered(p, false, trigger, 0.8, &mut l, &mut r)
                .expect("snare render");
            snare_copy
                .render_triggered(p, false, trigger, 0.8, &mut x, &mut y)
                .expect("snare copy");
            assert_eq!((l, r), (x, y));
            for (acc, samples) in energy.iter_mut().take(2).zip([l, r]) {
                *acc += samples.iter().map(|s| s * s).sum::<f32>();
            }
            hat.render_triggered(p, false, trigger, 0.8, &mut l, &mut r)
                .expect("hat render");
            hat_copy
                .render_triggered(p, false, trigger, 0.8, &mut x, &mut y)
                .expect("hat copy");
            assert_eq!((l, r), (x, y));
            for (acc, samples) in energy.iter_mut().skip(2).zip([l, r]) {
                *acc += samples.iter().map(|s| s * s).sum::<f32>();
            }
        }
        assert!(energy.iter().all(|v| v.is_finite() && *v > 0.000001));
        p.note = f32::NAN;
        assert!(snare
            .render_triggered(p, false, true, 1.0, &mut l, &mut r)
            .is_none());
        assert!(hat
            .render_triggered(p, false, true, 1.0, &mut l, &mut r)
            .is_none());
        assert_eq!((l, r), (x, y));
    }
}
