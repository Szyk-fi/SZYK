use rove_dsp::biquad::Biquad;
use rove_dsp::sndkit::phase_tools::{
    bezier, biramp, bit_oscillator, LatchedBiramp, PhaseFlipper, Phasor,
};
use rove_dsp::sndkit::sample_trigger::TriggerSample;
use rove_dsp::sndkit::sparse_noise::SparseNoise;
use rove_dsp::sndkit::tone_filters::{high_shelf, low_shelf, OnePole};

#[test]
fn signed_phasor_crosses_wrap_and_preserves_state() -> Result<(), &'static str> {
    let mut phase = Phasor::new(0.75, 0.25).ok_or("phase")?;
    assert_eq!(
        core::array::from_fn::<_, 5, _>(|_| phase.tick()),
        [0.75, 0.0, 0.25, 0.5, 0.75]
    );
    assert!(phase.set_increment(-0.25));
    assert!(!phase.set_increment(f64::NAN));
    assert_eq!(
        core::array::from_fn::<_, 5, _>(|_| phase.tick()),
        [0.0, 0.75, 0.5, 0.25, 0.0]
    );
    assert!(!phase.reset(1.0));
    assert_eq!(phase.tick(), 0.75);
    assert!(phase.reset(0.5));
    assert!(phase.set_increment(0.0));
    assert_eq!(phase.tick(), 0.5);
    assert_eq!(phase.tick(), 0.5);
    Ok(())
}

#[test]
fn ramp_modes_capture_only_at_wrap() {
    assert_eq!(biramp(0.125, 0.25), Some(0.5));
    assert_eq!(biramp(0.25, 0.25), Some(1.0));
    assert_eq!(biramp(0.625, 0.25), Some(0.5));
    assert_eq!(biramp(0.5, 0.0), Some(0.0));
    assert_eq!(biramp(0.5, 1.0), Some(1.0));
    assert!(biramp(-0.1, 0.5).is_none());
    let mut latched = LatchedBiramp::default();
    assert_eq!(latched.tick(0.0, 0.25), Some(0.0));
    assert_eq!(latched.tick(0.25, 0.75), Some(1.0));
    assert!(latched.tick(0.0, f64::NAN).is_none());
    assert_eq!(latched.tick(0.625, 0.75), Some(0.5));
    assert_eq!(latched.tick(0.0, 0.75), Some(0.0));
    assert_eq!(latched.tick(0.75, 0.25), Some(1.0));
    let mut flip = PhaseFlipper::default();
    for (phase, expected) in [(0.0, 0.0), (0.5, 0.5), (1.0, 1.0), (0.0, 1.0)] {
        assert_eq!(flip.tick(phase), Some(expected));
    }
    assert!(flip.tick(f64::NAN).is_none());
    assert_eq!(flip.tick(0.75), Some(0.25));
    assert_eq!(flip.tick(0.0), Some(0.0));
}

#[test]
fn bit_table_endpoints_and_maximum_width() {
    assert_eq!(bit_oscillator(0.0, 0b0101, 4), Some(1.0));
    assert_eq!(bit_oscillator(0.25, 0b0101, 4), Some(-1.0));
    assert_eq!(bit_oscillator(0.5, 0b0101, 4), Some(1.0));
    assert_eq!(bit_oscillator(1.0, 0b0101, 4), Some(-1.0));
    assert_eq!(bit_oscillator(1.0, 1 << 31, 32), Some(1.0));
    assert!(bit_oscillator(0.0, 1, 0).is_none());
    assert!(bit_oscillator(0.0, 1, 33).is_none());
    assert!(bit_oscillator(f64::NAN, 1, 1).is_none());
}

#[test]
fn bezier_handles_degenerate_control_points() -> Result<(), &'static str> {
    assert_eq!(bezier(0.0, 0.0, 1.0), Some(0.0));
    assert_eq!(bezier(1.0, 1.0, 0.0), Some(1.0));
    assert_eq!(bezier(0.375, 0.5, 0.5), Some(0.375));
    assert!((bezier(0.25, 0.0, 1.0).ok_or("curve")? - 0.75).abs() < 1e-6);
    assert!((bezier(0.75, 1.0, 0.0).ok_or("curve")? - 0.25).abs() < 1e-6);
    let mut previous = 0.0;
    for n in 0..=1024 {
        let value = bezier(f64::from(n) / 1024.0, 0.99, 0.01).ok_or("curve")?;
        assert!((0.0..=1.0).contains(&value));
        assert!(value >= previous);
        previous = value;
    }
    assert!(bezier(0.5, f64::NAN, 0.5).is_none());
    Ok(())
}

#[test]
fn sparse_noise_matches_integer_reference_and_expected_density() -> Result<(), &'static str> {
    let mut noise = SparseNoise::new(1);
    // Reference from the source recurrence: two LCG advances at probability 1.
    let mut state = 1_u64;
    for _ in 0..64 {
        state = (state * 1_103_515_245 + 12_345) % 2_147_483_648;
        state = (state * 1_103_515_245 + 12_345) % 2_147_483_648;
        let reference = (2.0 * state as f64 / 2_147_483_648.0 - 1.0) as f32;
        assert_eq!(noise.tick(1.0), Some(reference));
    }
    let mut other = SparseNoise::new(17);
    noise.reset(17);
    assert!(noise.tick(f64::NAN).is_none());
    let mut count = 0;
    let mut sum = 0.0;
    for _ in 0..100_000 {
        let value = noise.tick(0.02).ok_or("noise")?;
        assert_eq!(other.tick(0.02), Some(value));
        assert!((-1.0..=1.0).contains(&value));
        count += i32::from(value != 0.0);
        sum += f64::from(value);
    }
    assert!((1700..=2300).contains(&count));
    assert!(sum.abs() < 150.0);
    assert_eq!(noise.tick(0.0), Some(0.0));
    Ok(())
}

#[test]
fn sample_player_interpolates_retriggers_and_stops() -> Result<(), &'static str> {
    let table = [0.0, 1.0, 0.0, -1.0, 0.0];
    let mut sample = TriggerSample::new(&table).ok_or("table")?;
    assert_eq!(sample.tick(false, 1.0), Some(0.0));
    assert!(!sample.active());
    assert_eq!(sample.tick(true, 0.5), Some(0.0));
    assert_eq!(sample.tick(false, 0.5), Some(0.5));
    assert!(sample.tick(true, f64::NAN).is_none());
    assert_eq!(sample.tick(false, 0.5), Some(1.0));
    assert_eq!(sample.tick(false, 0.0), Some(0.5));
    assert_eq!(sample.tick(false, 0.0), Some(0.5));
    assert_eq!(sample.tick(true, 2.0), Some(0.0));
    assert_eq!(sample.tick(false, 2.0), Some(0.0));
    assert!(!sample.active());
    assert_eq!(sample.tick(false, 2.0), Some(0.0));
    let mut bad = TriggerSample::new(&[f32::NAN, 1.0]).ok_or("guard")?;
    assert_eq!(bad.tick(true, 1.0), Some(0.0));
    assert!(TriggerSample::new(&[1.0]).is_none());
    Ok(())
}

#[test]
fn tpt_one_pole_recurrence_and_multi_rate_response() -> Result<(), &'static str> {
    let mut filter = OnePole::new(1.0).ok_or("filter")?;
    assert_eq!(filter.tick(1.0), 0.5);
    assert_eq!(filter.tick(0.0), 0.5);
    assert_eq!(filter.tick(0.0), 0.0);
    assert!(!filter.set_prewarp(f64::INFINITY));
    for rate in [8000, 44100, 48000, 96000, 192000] {
        let mut filter = OnePole::prepare(rate, 1000.0).ok_or("filter")?;
        for _ in 0..rate / 10 {
            assert!(filter.tick(1.0).is_finite());
        }
        assert!((filter.tick(1.0) - 1.0).abs() < 1e-5);
        filter.reset();
        assert_eq!(filter.tick(f32::NAN), 0.0);
    }
    assert!(OnePole::prepare(48000, 24000.0).is_none());
    Ok(())
}

#[test]
fn shelf_unity_and_dc_nyquist_gain() -> Result<(), &'static str> {
    for rate in [8000, 44100, 48000, 96000, 192000] {
        for a in [0.5_f64, 1.0, 2.0] {
            for slope in [0.2, 1.0] {
                let mut low = Biquad::new(low_shelf(rate, 1000.0, a, slope).ok_or("low")?);
                let mut high = Biquad::new(high_shelf(rate, 1000.0, a, slope).ok_or("high")?);
                for _ in 0..rate / 10 {
                    assert!(low.tick(0.125).is_finite());
                    assert!(high.tick(0.125).is_finite());
                }
                let gain = (a * a) as f32;
                assert!((low.tick(0.125) - 0.125 * gain).abs() < 0.0001);
                assert!((high.tick(0.125) - 0.125).abs() < 0.0001);
                low.reset();
                high.reset();
                for n in 0..rate / 10 {
                    let input = if n % 2 == 0 { 0.125 } else { -0.125 };
                    assert!(low.tick(input).is_finite());
                    assert!(high.tick(input).is_finite());
                }
                assert!((low.tick(0.125) - 0.125).abs() < 0.0001);
                assert!((high.tick(0.125) - 0.125 * gain).abs() < 0.0001);
            }
        }
    }
    assert!(low_shelf(48000, 1000.0, 1.0, 0.0).is_none());
    assert!(high_shelf(48000, f32::NAN, 1.0, 1.0).is_none());
    Ok(())
}
