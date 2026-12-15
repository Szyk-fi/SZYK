use rove_audio::cross_mod::{CrossMod, ALGORITHM, CARRIER, MIX};
use rove_sdk::{Processor, TARGET};

fn effect() -> CrossMod {
    let mut effect = CrossMod::default();
    effect.prepare(TARGET).expect("prepare");
    effect
}

#[test]
fn modulation_is_partition_invariant_and_carrier_is_independent() {
    let mut a = effect();
    let mut b = effect();
    for effect in [&mut a, &mut b] {
        assert!(effect.set_parameter(ALGORITHM, 4.5));
        assert!(effect.set_parameter(CARRIER, 1.0));
        assert!(!effect.set_parameter(CARRIER, f32::NAN));
    }
    let (mut l, mut r) = ([0.2; 128], [-0.3; 128]);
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
    assert!(l.iter().chain(&r).all(|s| s.is_finite()));
    assert_ne!(l, [0.2; 128]);
}

#[test]
fn zero_mix_preserves_input() {
    let mut effect = CrossMod::default();
    assert!(effect.set_parameter(MIX, 0.0));
    effect.prepare(TARGET).expect("prepare");
    let (mut l, mut r) = ([0.2; 128], [-0.3; 128]);
    effect.process(&mut l, &mut r);
    assert_eq!(l, [0.2; 128]);
    assert_eq!(r, [-0.3; 128]);
}
