use rove_dsp::{
    beads::{density, Density, PulseTrain},
    clouds,
};

#[test]
fn cloud_size_table_endpoints_and_overlap() {
    assert_eq!(clouds::grain_size(0.0, 32_000), Some(1024));
    assert_eq!(clouds::grain_size(1.0, 32_000), Some(16_384));
    assert_eq!(clouds::grain_size(0.0, 48_000), Some(1536));
    assert_eq!(clouds::overlap(0.5, 64), Some(8.0));
    assert_eq!(clouds::overlap(f32::NAN, 64), None);
}

#[test]
fn bead_density_modes_and_seed_train() {
    assert_eq!(density(0.5), Some(Density::Manual));
    assert!(matches!(density(0.0), Some(Density::Regular(hz)) if hz > 130.0));
    assert!(matches!(density(1.0), Some(Density::Random(hz)) if hz > 65.0));
    let mut pulses = PulseTrain::new(1);
    assert!(!pulses.tick(Density::Manual, 48_000, false));
    assert!(pulses.tick(Density::Manual, 48_000, true));
    let mut a = PulseTrain::new(42);
    let mut b = PulseTrain::new(42);
    for i in 0..48_000 {
        assert_eq!(
            a.tick(Density::Random(20.0), 48_000, i == 0),
            b.tick(Density::Random(20.0), 48_000, i == 0)
        );
    }
}

#[test]
fn bead_density_accepts_complete_normalized_control_domain() {
    for step in 0..=1000 {
        let mode = density(step as f32 / 1000.0).expect("density");
        match mode {
            Density::Manual => {}
            Density::Regular(hz) | Density::Random(hz) => {
                assert!(hz.is_finite() && hz > 0.0);
            }
        }
    }
}
