use rove_dsp::plaits::{
    particle::Particles, particle_diffuser::ParticleDiffuser, virtual_analog::Parameters,
};

#[test]
fn diffuser_bypass_and_finite_tail() {
    let mut diffuser = ParticleDiffuser::new(48_000).expect("diffuser");
    assert_eq!(diffuser.tick(0.5, 0.0, 0.75), Some(0.5));
    assert_eq!(diffuser.tick(f32::NAN, 1.0, 0.75), None);
    let mut energy = 0.0;
    for _ in 0..24_000 {
        let sample = diffuser.tick(0.0, 1.0, 0.75).expect("tail");
        assert!(sample.is_finite());
        energy += sample * sample;
    }
    assert!(energy > 0.0 && energy.is_finite());
}

#[test]
fn particles_seeded_sync_and_resonance() {
    let mut a = Particles::new(48_000).expect("engine");
    let mut b = a.clone();
    let mut p = Parameters {
        note: 60.0,
        harmonics: 0.8,
        timbre: 0.9,
        morph: 0.2,
    };
    let (mut l, mut r) = ([0.0; 12], [0.0; 12]);
    let (mut x, mut y) = (l, r);
    let mut energy = 0.0;
    for i in 0..1024 {
        p.morph = (i % 101) as f32 / 100.0;
        let sync = i % 64 == 0;
        a.render_triggered(p, sync, &mut l, &mut r)
            .expect("render");
        b.render_triggered(p, sync, &mut x, &mut y)
            .expect("copy");
        assert_eq!((l, r), (x, y));
        assert!(l.iter().chain(&r).all(|s| s.is_finite()));
        if sync {
            assert!((r[0] - 6.0).abs() < 0.00001);
        }
        energy += l.iter().map(|s| s * s).sum::<f32>();
    }
    assert!(energy > 0.0 && energy.is_finite());
}
