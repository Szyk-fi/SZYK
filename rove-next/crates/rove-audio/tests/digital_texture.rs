use rove_audio::digital_texture::DigitalTexture;
use rove_sdk::{Processor, TARGET};

#[test]
fn stereo_texture_is_partition_invariant_and_has_dry_bypass() {
    let mut a = DigitalTexture::default();
    let mut b = DigitalTexture::default();
    for effect in [&mut a, &mut b] {
        effect.prepare(TARGET).expect("prepare");
        assert!(effect.set_parameter(3, -3.0));
        assert!(!effect.set_parameter(3, f32::NAN));
    }
    let (mut l, mut r) = ([0.25; 128], [-0.3; 128]);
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
    assert_ne!(l, [0.25; 128]);
    assert!(l.iter().chain(&r).all(|s| s.is_finite()));
    assert!(a.set_parameter(6, 0.0));
    a.prepare(TARGET).expect("prepare");
    let (mut l, mut r) = ([0.25; 128], [-0.3; 128]);
    a.process(&mut l, &mut r);
    assert_eq!(l, [0.25; 128]);
    assert_eq!(r, [-0.3; 128]);
}
