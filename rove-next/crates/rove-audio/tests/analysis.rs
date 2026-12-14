use rove_audio::{analysis::analyze, sample::Sample};

#[test]
fn antiphase_tone_preserves_pitch_and_spectral_energy() {
    let rate = 48000;
    let frames = (0..12000)
        .map(|i| {
            let value = (core::f64::consts::TAU * 440.0 * f64::from(i) / f64::from(rate)).sin()
                as f32
                * 0.5;
            [value, -value]
        })
        .collect();
    let sample = Sample::new(rate, frames).expect("sample");
    let report = analyze(&sample).expect("analysis");
    assert!((report.features.peak - 0.5).abs() < 0.001);
    assert!((report.features.rms - 0.5 / 2.0_f64.sqrt()).abs() < 0.001);
    assert_eq!(report.features.stereo_correlation, Some(-1.0));
    let pitch = report.pitch.expect("pitch");
    assert!((pitch.hz - 440.0).abs() < 2.0);
    assert!((pitch.midi - 69.0).abs() < 0.1);
    assert!(pitch.periodicity > 0.95);
    assert!(report.chroma[9] > 0.8);
    assert!((report.features.centroid_hz.expect("centroid") - 440.0).abs() < 30.0);
    assert!(report.tempo.is_none());
}

#[test]
fn regular_clicks_have_approximate_tempo() {
    let rate = 48000;
    let mut frames = vec![[0.0; 2]; 240000];
    for start in (12000..230000).step_by(24000) {
        for (i, frame) in frames[start..start + 64].iter_mut().enumerate() {
            let value = if i % 2 == 0 { 0.75 } else { -0.75 };
            *frame = [value; 2];
        }
    }
    let report = analyze(&Sample::new(rate, frames).expect("sample")).expect("analysis");
    assert!(report.onsets.len() >= 9);
    let tempo = report.tempo.expect("regular tempo");
    assert!((tempo.bpm - 120.0).abs() < 3.0);
    assert!(tempo.regularity >= 0.75);
}

#[test]
fn silence_and_short_files_do_not_invent_pitch_or_tempo() {
    for rate in [8000, 48000, 192000] {
        let sample = Sample::new(rate, vec![[0.0; 2]; 8192]).expect("sample");
        let report = analyze(&sample).expect("analysis");
        assert_eq!(report.features.peak, 0.0);
        assert_eq!(report.features.rms, 0.0);
        assert!(report.features.centroid_hz.is_none());
        assert!(report.features.stereo_correlation.is_none());
        assert_eq!(report.chroma, [0.0; 12]);
        assert!(report.onsets.is_empty());
        assert!(report.pitch.is_none());
        assert!(report.tempo.is_none());
    }
    let sample = Sample::new(48000, vec![[0.2; 2]]).expect("sample");
    let report = analyze(&sample).expect("analysis");
    assert!(report.pitch.is_none() && report.tempo.is_none());
}
