use rove_dsp::plaits::{
    virtual_analog::Parameters,
    virtual_analog_vcf::VirtualAnalogVcf,
    wave_terrain::{terrain, WaveTerrain, FACTORY_TERRAINS, USER_TERRAIN_SIZE},
};

#[test]
fn factory_terrain_corners_and_user_surface() {
    let map = [64_i8; USER_TERRAIN_SIZE];
    for x in [-1.0, -0.5, 0.0, 0.5, 1.0] {
        for y in [-1.0, -0.5, 0.0, 0.5, 1.0] {
            for i in 0..FACTORY_TERRAINS {
                assert!(terrain(x, y, i, None).expect("terrain").is_finite());
            }
            assert_eq!(terrain(x, y, 8, Some(&map)), Some(0.5));
        }
    }
    assert!(terrain(0.0, 0.0, 8, None).is_none());
    assert!(terrain(f32::NAN, 0.0, 0, None).is_none());
}

#[test]
fn two_engine_families_render_deterministically_at_control_extremes() {
    let mut vcf = VirtualAnalogVcf::new(48_000).expect("vcf");
    let mut wave = WaveTerrain::new(48_000).expect("terrain");
    let mut vcf_copy = vcf;
    let mut wave_copy = wave;
    let (mut l, mut r) = ([0.0; 12], [0.0; 12]);
    let (mut x, mut y) = (l, r);
    let mut energy = [0.0_f32; 4];
    for i in 0..512 {
        let value = (i % 101) as f32 / 100.0;
        let p = Parameters {
            note: 60.0,
            harmonics: value,
            timbre: 1.0 - value,
            morph: value,
        };
        vcf.render(p, &mut l, &mut r).expect("vcf");
        vcf_copy.render(p, &mut x, &mut y).expect("copy");
        assert_eq!((l, r), (x, y));
        for (e, plane) in energy.iter_mut().take(2).zip([l, r]) {
            *e += plane.iter().map(|s| s * s).sum::<f32>();
        }
        wave.render(p, &mut l, &mut r).expect("terrain");
        wave_copy.render(p, &mut x, &mut y).expect("copy");
        assert_eq!((l, r), (x, y));
        for (e, plane) in energy.iter_mut().skip(2).zip([l, r]) {
            *e += plane.iter().map(|s| s * s).sum::<f32>();
        }
    }
    assert!(energy.iter().all(|v| v.is_finite() && *v > 0.000001));
}
