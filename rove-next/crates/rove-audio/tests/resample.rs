use rove_audio::{resample::ResamplePlan, sample::MAX_SAMPLE_FRAMES};

fn tone(hz: f64, rate: u32, count: usize) -> Vec<[f32; 2]> {
    (0..count)
        .map(|i| {
            let phase = core::f64::consts::TAU * hz * i as f64 / f64::from(rate);
            let x = phase.sin() as f32;
            [x, -x]
        })
        .collect()
}

fn rms(frames: &[[f32; 2]]) -> f64 {
    (frames.iter().map(|x| f64::from(x[0]).powi(2)).sum::<f64>() / frames.len() as f64)
        .sqrt()
}

#[test]
fn duration_rounding_and_exact_identity() {
    let identity = ResamplePlan::new(48000, 48000).expect("plan");
    let input = tone(1000.0, 48000, 257);
    let mut output = vec![[0.0; 2]; 257];
    assert!(identity.convert(&input, &mut output));
    assert_eq!(input, output);
    let plan = ResamplePlan::new(44100, 48000).expect("plan");
    assert_eq!(plan.output_len(44100), Some(48000));
    assert_eq!(plan.output_len(1), Some(2));
    assert_eq!(plan.output_len(MAX_SAMPLE_FRAMES), None);
}

#[test]
fn dc_and_stereo_separation_are_preserved() {
    let plan = ResamplePlan::new(44100, 48000).expect("plan");
    let input = vec![[0.25, -0.75]; 257];
    let mut output = vec![[0.0; 2]; plan.output_len(input.len()).expect("length")];
    assert!(plan.convert(&input, &mut output));
    for [l, r] in output {
        assert!((l - 0.25).abs() < 1e-6);
        assert!((r + 0.75).abs() < 1e-6);
    }
}

#[test]
fn passband_and_downsampling_alias_rejection() {
    let plan = ResamplePlan::new(48000, 24000).expect("plan");
    let mut output = vec![[0.0; 2]; 2048];
    assert!(plan.convert(&tone(3000.0, 48000, 4096), &mut output));
    let passband = rms(&output[128..1920]);
    assert!((passband - 2.0_f64.sqrt().recip()).abs() < 0.002);
    assert!(plan.convert(&tone(18000.0, 48000, 4096), &mut output));
    let stopband = rms(&output[128..1920]);
    assert!(stopband < 0.0001);
}

#[test]
fn invalid_requests_leave_output_untouched() {
    assert!(ResamplePlan::new(0, 48000).is_none());
    assert!(ResamplePlan::new(8000, 192000).is_none());
    let plan = ResamplePlan::new(48000, 24000).expect("plan");
    assert_eq!(plan.output_len(0), None);
    let mut output = [[0.5; 2]; 2];
    assert!(!plan.convert(&[[0.0; 2]; 2], &mut output));
    assert!(!plan.convert(&[[f32::NAN; 2]; 4], &mut output));
    assert_eq!(output, [[0.5; 2]; 2]);
}
