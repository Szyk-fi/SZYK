use rove_audio::grain_effect::{
    delay_for, Family, GrainEffect, DENSITY, DIFFUSION, FEEDBACK, FREEZE, MIX, SEED, SIZE,
};
use rove_sdk::{Processor, TARGET};

#[test]
fn safe_history_bounds_cover_both_directions() {
    assert_eq!(delay_for(1000, 100, 2.0, true, 0.0), Some(198));
    assert_eq!(delay_for(1000, 100, -2.0, true, 1.0), Some(801));
    assert_eq!(delay_for(1000, 100, -2.0, false, 1.0), Some(701));
    assert_eq!(delay_for(100, 100, 4.0, false, 0.0), None);
    assert_eq!(delay_for(1000, 100, f64::NAN, false, 0.0), None);
}

fn prepared(family: Family) -> GrainEffect {
    let mut effect = GrainEffect::new(family, 42);
    for (id, value) in [
        (MIX, 1.0),
        (SIZE, 0.0),
        (DENSITY, if family == Family::Cloud { 0.0 } else { 0.5 }),
        (FEEDBACK, 0.0),
        (DIFFUSION, 0.0),
    ] {
        assert!(effect.set_parameter(id, value));
    }
    effect.prepare(TARGET).expect("prepare");
    for _ in 0..128 {
        let (mut l, mut r) = ([0.5; 128], [-0.5; 128]);
        effect.process(&mut l, &mut r);
    }
    assert!(effect.set_parameter(FREEZE, 1.0));
    assert!(effect.frozen());
    effect
}

#[test]
fn frozen_grains_seed_once_per_edge_and_play_back_captured_audio() {
    for family in [Family::Cloud, Family::Bead] {
        let mut a = prepared(family);
        let mut b = prepared(family);
        for effect in [&mut a, &mut b] {
            assert!(effect.set_parameter(SEED, 1.0));
            assert!(!effect.set_parameter(SIZE, f32::NAN));
        }
        let (mut l, mut r) = ([0.0; 128], [0.0; 128]);
        let (mut x, mut y) = (l, r);
        a.process(&mut l, &mut r);
        for (left, right) in x
            .as_chunks_mut::<32>()
            .0
            .iter_mut()
            .zip(y.as_chunks_mut::<32>().0)
        {
            b.process(left, right);
        }
        assert_eq!(l, x);
        assert_eq!(r, y);
        assert!(l.iter().any(|s| s.abs() > 0.0001));
        assert_eq!(a.counts().spawned, 1);
        assert!(a.set_parameter(SEED, 1.0));
        a.process(&mut l, &mut r);
        assert_eq!(a.counts().spawned, 1);
        assert!(a.set_parameter(SEED, 0.0));
        assert!(a.set_parameter(SEED, 1.0));
        a.process(&mut l, &mut r);
        assert_eq!(a.counts().spawned, 2);
    }
}
