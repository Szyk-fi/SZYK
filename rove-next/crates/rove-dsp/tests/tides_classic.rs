use rove_dsp::tides_classic::{breakpoint, waveform};

#[test]
fn slope_and_wave_endpoints() {
    assert_eq!(breakpoint(0.0), Some(0.0));
    assert_eq!(breakpoint(1.0), Some(1.0));
    assert_eq!(breakpoint(f32::NAN), None);
    for shape in [0.0, 0.16666667, 0.33333334, 0.5, 0.6666667, 0.8333333, 1.0] {
        assert_eq!(waveform(0.0, shape), Some([0.0, 0.0]));
        assert_eq!(waveform(1.0, shape), Some([0.0, 0.0]));
        let [u, b] = waveform(0.25, shape).expect("waveform");
        assert!((0.0..=1.0).contains(&u));
        assert!((0.0..=1.0).contains(&b));
        assert_eq!(waveform(0.75, shape).expect("waveform")[1], -b);
    }
    assert_eq!(waveform(0.5, 0.5), Some([1.0, 0.0]));
}
