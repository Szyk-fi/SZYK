use rove_audio::texture_effect::{
    TextureEffect, DENSITY, DIFFUSION, FEEDBACK, FREEZE, MIX, POSITION, SIZE,
};
use rove_sdk::{Processor, TARGET};

#[test]
fn captured_audio_survives_freeze_without_callback_allocations() {
    let mut effect = TextureEffect::new(42);
    assert!(effect.set_parameter(MIX, 0.0));
    assert!(effect.set_parameter(SIZE, 20.0));
    assert!(effect.set_parameter(DENSITY, 40.0));
    assert!(effect.set_parameter(POSITION, 0.5));
    assert!(effect.set_parameter(FEEDBACK, 0.0));
    assert!(effect.set_parameter(DIFFUSION, 0.0));
    effect.prepare(TARGET).expect("prepare");
    let (mut l, mut r) = ([0.25; 128], [-0.25; 128]);
    let measured = allocation_counter::measure(|| {
        for _ in 0..250 {
            l.fill(0.25);
            r.fill(-0.25);
            effect.process(&mut l, &mut r);
            assert_eq!(l, [0.25; 128]);
            assert_eq!(r, [-0.25; 128]);
        }
        assert!(effect.counts().spawned > 0);
        assert!(effect.set_parameter(FREEZE, 1.0));
        assert!(effect.frozen());
        assert!(effect.set_parameter(MIX, 1.0));
        assert!(!effect.set_parameter(FEEDBACK, 1.0));
        let mut peak = 0.0_f32;
        for _ in 0..100 {
            l.fill(0.0);
            r.fill(0.0);
            effect.process(&mut l, &mut r);
            for (&a, &b) in l.iter().zip(&r) {
                assert!(a.is_finite() && b.is_finite());
                peak = peak.max(a.abs()).max(b.abs());
            }
        }
        assert!(peak > 0.01);
        assert!(effect.set_parameter(FREEZE, 0.0));
        for _ in 0..100 {
            l.fill(0.0);
            r.fill(0.0);
            effect.process(&mut l, &mut r);
        }
        assert!(!effect.frozen());
        assert!(!effect.resume_pending());
    });
    assert_eq!(measured.count_total, 0);
    assert_eq!(measured.count_current, 0);
}

#[test]
fn render_partition_and_control_validation() {
    let mut a = TextureEffect::new(7);
    let mut b = TextureEffect::new(7);
    a.prepare(TARGET).expect("prepare");
    b.prepare(TARGET).expect("prepare");
    assert!(!a.set_parameter(POSITION, f32::NAN));
    assert!(!a.set_parameter(8, 0.5));
    for _ in 0..350 {
        let (mut l, mut r) = ([0.2; 128], [-0.3; 128]);
        let (mut x, mut y) = (l, r);
        a.process(&mut l, &mut r);
        b.process(&mut x[..31], &mut y[..31]);
        b.process(&mut x[31..], &mut y[31..]);
        assert_eq!(l, x);
        assert_eq!(r, y);
    }
    assert_eq!(a.counts(), b.counts());
    assert!(a.counts().spawned > 0);
}
