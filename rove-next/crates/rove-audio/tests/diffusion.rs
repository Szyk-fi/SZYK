use rove_audio::{capture::Capture, diffusion::Diffuser};

#[test]
fn cubic_respects_history_and_linear_ramp() {
    let mut capture = Capture::new(8).expect("capture");
    for i in 0..10 {
        capture.record([i as f32 / 16.0; 2]);
    }
    assert_eq!(capture.interpolate_cubic(1, 0.5), None);
    assert_eq!(capture.interpolate_cubic(2, 0.5), Some([0.15625; 2]));
    assert_eq!(capture.interpolate_cubic(4, 0.5), Some([0.28125; 2]));
    assert_eq!(capture.interpolate_cubic(8, 0.5), Some([0.53125; 2]));
    assert_eq!(capture.interpolate_cubic(9, 0.5), None);
}

#[test]
fn allpass_cascade_preserves_impulse_energy() {
    let mut effect = Diffuser::new(48000).expect("diffusion");
    assert!(effect.set(0.5, 1.0, 0));
    let mut energy = [0.0_f64; 2];
    let mut different = false;
    for i in 0..48000 {
        let input = if i == 0 { [1.0; 2] } else { [0.0; 2] };
        let [l, r] = effect.tick(input);
        energy[0] += f64::from(l).powi(2);
        energy[1] += f64::from(r).powi(2);
        different |= l != r;
    }
    assert!(different);
    assert!(energy.iter().all(|e| (e - 1.0).abs() < 0.0001));
    effect.reset();
    assert_eq!(effect.tick([0.0; 2]), [0.0; 2]);
}
