use rove_dsp::sndkit::{increment, BitNoise, ChaosNoise};

#[test]
fn bitnoise_retains_initial_bit_order_and_short_mode() {
    let step = increment(48000.0, 48000).expect("step");
    let mut noise = BitNoise::default();
    assert_eq!(noise.tick(0, false), Some(0.0));
    assert_eq!(noise.tick(step, false), Some(1.0));
    for _ in 0..14 {
        assert_eq!(noise.tick(step, false), Some(-1.0));
    }
    for _ in 0..14 {
        assert_eq!(noise.tick(step, false), Some(-1.0));
    }
    assert_eq!(noise.tick(step, false), Some(1.0));
    let mut a = BitNoise::default();
    let mut b = BitNoise::default();
    let mut differs = false;
    for _ in 0..1000 {
        differs |= a.tick(step, false) != b.tick(step, true);
    }
    assert!(differs);
    assert_eq!(noise.tick(step + 1, false), None);
}

#[test]
fn chaos_noise_is_clocked_deterministic_and_bounded() {
    let step = increment(24000.0, 48000).expect("step");
    let mut a = ChaosNoise::new(0.25).expect("state");
    let mut b = ChaosNoise::new(0.25).expect("state");
    assert_eq!(a.tick(step, 1.5), Some(0.25));
    let next = a.tick(step, 1.5).expect("sample");
    assert!((next - 0.325).abs() < 0.000001);
    b.tick(step, 1.5);
    b.tick(step, 1.5);
    for _ in 0..48000 {
        let v = a.tick(step, 1.9).expect("sample");
        assert_eq!(Some(v), b.tick(step, 1.9));
        assert!((0.0..=64.0).contains(&v));
    }
    assert_eq!(a.tick(step, f32::NAN), None);
    assert_eq!(increment(48001.0, 48000), None);
}
