use rove_audio::spectrum::{Spectrum, Window};

#[test]
fn coherent_tone_has_correct_bin_and_amplitude() {
    for size in [256, 1024, 4096] {
        let bin = 17;
        let signal: Vec<_> = (0..size)
            .map(|i| {
                let phase = core::f64::consts::TAU * (bin * i) as f64 / size as f64;
                (0.25 * phase.sin()) as f32
            })
            .collect();
        for window in [Window::Rectangular, Window::Hann] {
            let mut fft = Spectrum::new(size, window).expect("FFT");
            assert_eq!(
                fft.bin_hz(bin, 48000),
                Some(bin as f64 * 48000.0 / size as f64)
            );
            let amplitudes = fft.analyze(&signal).expect("spectrum");
            let (peak, amplitude) = amplitudes
                .iter()
                .enumerate()
                .max_by(|a, b| a.1.total_cmp(b.1))
                .expect("peak");
            assert_eq!(peak, bin);
            assert!((*amplitude - 0.25).abs() < 1e-7);
        }
    }
}

#[test]
fn fft_matches_direct_dft_for_small_arbitrary_signal() {
    let signal: [f32; 64] = core::array::from_fn(|i| ((i * 13 % 19) as f32 - 9.0) / 9.0);
    let mut fft = Spectrum::new(64, Window::Rectangular).expect("FFT");
    let result = fft.analyze(&signal).expect("spectrum");
    for (bin, &amplitude) in result.iter().enumerate() {
        let (mut re, mut im) = (0.0, 0.0);
        for (i, &sample) in signal.iter().enumerate() {
            let angle = -core::f64::consts::TAU * (bin * i) as f64 / 64.0;
            re += f64::from(sample) * angle.cos();
            im += f64::from(sample) * angle.sin();
        }
        let factor = if bin == 0 || bin == 32 { 1.0 } else { 2.0 };
        assert!((amplitude - re.hypot(im) * factor / 64.0).abs() < 1e-12);
    }
}

#[test]
fn fft_dc_nyquist_silence_and_invalid_input() {
    assert!(Spectrum::new(1000, Window::Hann).is_none());
    let mut fft = Spectrum::new(256, Window::Rectangular).expect("FFT");
    assert!(fft.analyze(&[0.0; 128]).is_none());
    let dc = fft.analyze(&[0.5; 256]).expect("spectrum");
    assert!((dc[0] - 0.5).abs() < 1e-12);
    assert!(dc[1..].iter().all(|v| v.abs() < 1e-12));
    let alternating: [f32; 256] = core::array::from_fn(|i| if i % 2 == 0 { 0.5 } else { -0.5 });
    let nyquist = fft.analyze(&alternating).expect("spectrum");
    assert!((nyquist[128] - 0.5).abs() < 1e-12);
    assert!(nyquist[..128].iter().all(|v| v.abs() < 1e-12));
    let silence = fft.analyze(&[f32::NAN; 256]).expect("spectrum");
    assert!(silence.iter().all(|v| v.abs() < 1e-12));
}

#[test]
fn prepared_fft_reuses_all_buffers() {
    let mut fft = Spectrum::new(1024, Window::Hann).expect("FFT");
    let input = [0.25; 1024];
    let measured = allocation_counter::measure(|| {
        for _ in 0..8 {
            let result = fft.analyze(&input).expect("spectrum");
            assert!((result[0] - 0.25).abs() < 1e-12);
        }
    });
    assert_eq!(measured.count_total, 0);
    assert_eq!(measured.count_current, 0);
}
