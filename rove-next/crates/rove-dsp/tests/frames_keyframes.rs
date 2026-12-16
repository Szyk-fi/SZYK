use rove_dsp::frames::{ease, Curve, Frame, Keyframes, CAPACITY};

#[test]
fn easing_preserves_endpoints_and_step_midpoint() {
    for curve in [
        Curve::Step,
        Curve::Linear,
        Curve::QuarticIn,
        Curve::QuarticOut,
        Curve::Sine,
        Curve::Bounce,
    ] {
        assert_eq!(ease(1000, 65000, 0, curve), 1000);
        assert_eq!(ease(1000, 65000, u16::MAX, curve), 65000);
    }
    assert_eq!(ease(0, 65535, 32767, Curve::Step), 0);
    assert!(ease(0, 65535, 32768, Curve::Step) > 65530);
    assert!(ease(0, 65535, 32768, Curve::QuarticIn) < 32768);
    assert!(ease(0, 65535, 32768, Curve::QuarticOut) > 32768);
}

#[test]
fn sorted_frames_replace_remove_and_preserve_capacity() {
    let mut bank = Keyframes::default();
    assert_eq!(bank.evaluate(10, [Curve::Linear; 4], [42; 4]), [42; 4]);
    for i in (0..CAPACITY).rev() {
        assert!(bank.insert(Frame {
            timestamp: i as u16 * 100,
            levels: [i as u16 * 100; 4]
        }));
    }
    assert_eq!(bank.len(), CAPACITY);
    assert!(!bank.insert(Frame {
        timestamp: 65535,
        levels: [0; 4]
    }));
    assert!(bank.insert(Frame {
        timestamp: 100,
        levels: [120; 4]
    }));
    assert_eq!(bank.evaluate(100, [Curve::Linear; 4], [0; 4]), [120; 4]);
    assert!(bank.remove(100));
    assert!(!bank.remove(100));
    assert_eq!(bank.evaluate(100, [Curve::Linear; 4], [0; 4]), [100; 4]);
    assert_eq!(bank.evaluate(65535, [Curve::Linear; 4], [0; 4]), [6300; 4]);
}
