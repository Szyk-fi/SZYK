use rove_dsp::plaits::{noise::Noise, swarm::Swarm, virtual_analog::Parameters};

#[test]
fn swarm_and_noise_deterministic_outputs() {
    let mut swarm = Swarm::new(48_000).expect("swarm");
    let mut noise = Noise::new(48_000).expect("noise");
    let mut s2 = swarm;
    let mut n2 = noise;
    let mut p = Parameters {
        note: 60.0,
        harmonics: 0.7,
        timbre: 0.8,
        morph: 0.9,
    };
    let (mut l, mut r) = ([0.0; 12], [0.0; 12]);
    let (mut x, mut y) = (l, r);
    let mut energy = [0.0; 4];
    for i in 0..512 {
        let trigger = i % 64 == 0;
        p.morph = (i % 101) as f32 / 100.0;
        swarm
            .render_triggered(p, true, trigger, &mut l, &mut r)
            .expect("swarm");
        s2.render_triggered(p, true, trigger, &mut x, &mut y)
            .expect("swarm copy");
        assert_eq!((l, r), (x, y));
        assert!(l.iter().chain(&r).all(|s| s.is_finite()));
        energy[0] += l.iter().map(|s| s * s).sum::<f32>();
        energy[1] += r.iter().map(|s| s * s).sum::<f32>();
        noise
            .render_triggered(p, true, trigger, &mut l, &mut r)
            .expect("noise");
        n2.render_triggered(p, true, trigger, &mut x, &mut y)
            .expect("noise copy");
        assert_eq!((l, r), (x, y));
        assert!(l.iter().chain(&r).all(|s| s.is_finite()));
        energy[2] += l.iter().map(|s| s * s).sum::<f32>();
        energy[3] += r.iter().map(|s| s * s).sum::<f32>();
    }
    assert!(energy.iter().all(|v| v.is_finite() && *v > 0.01));
    p.note = f32::NAN;
    assert_eq!(swarm.render(p, &mut l, &mut r), None);
    assert_eq!(noise.render(p, &mut l, &mut r), None);
    assert_eq!((l, r), (x, y));
}
