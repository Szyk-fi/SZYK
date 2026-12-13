use rove_audio::reference_render::render_reference;

#[test]
fn reference_score_matches_across_host_block_sizes() {
    for rate in [44100, 48000, 96000] {
        let reference = render_reference(rate, 128).expect("reference");
        let (l, r) = reference.channels();
        assert_eq!(l, r);
        assert!(l.iter().all(|v| v.is_finite() && v.abs() <= 0.95));
        assert!(reference.metrics().peak > 0.02);
        assert!(reference.metrics().rms > 0.001);
        assert!(l[l.len() - 128..].iter().all(|v| *v == 0.0));
        for block in [16, 32, 64, 512] {
            let alternative = render_reference(rate, block).expect("render");
            assert_eq!(alternative.channels(), (l, r));
        }
    }
}

#[test]
fn wav_header_and_samples_match_render_contract() {
    let render = render_reference(48000, 128).expect("render");
    let mut bytes = Vec::new();
    render.write_wav(&mut bytes).expect("WAV");
    let (left, _) = render.channels();
    assert_eq!(bytes.len(), 44 + 4 * left.len());
    assert_eq!(&bytes[..4], b"RIFF");
    assert_eq!(&bytes[8..16], b"WAVEfmt ");
    assert_eq!(&bytes[24..28], &48000_u32.to_le_bytes());
    assert_eq!(&bytes[40..44], &(4 * left.len() as u32).to_le_bytes());
    assert!(bytes[44..].iter().any(|&v| v != 0));
    assert!(render_reference(0, 128).is_err());
    assert!(render_reference(48000, 0).is_err());
}
