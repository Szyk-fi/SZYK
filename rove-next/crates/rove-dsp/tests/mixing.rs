use rove_dsp::{
    meter::Meter,
    mixer::{Mixer, StripSettings},
};

#[test]
fn stereo_sum_balance_and_solo_are_independent() {
    let mut mixer = Mixer::<2>::new(0);
    let inputs = [[0.5, 0.25], [0.25, 0.5]];
    assert_eq!(mixer.tick(&inputs), [0.75, 0.75]);
    assert!(mixer.configure(
        0,
        StripSettings {
            balance: -1.0,
            solo: true,
            ..StripSettings::default()
        }
    ));
    assert_eq!(mixer.tick(&inputs), [0.5, 0.0]);
    assert!(mixer.configure(
        0,
        StripSettings {
            solo: true,
            mute: true,
            ..StripSettings::default()
        }
    ));
    assert_eq!(mixer.tick(&inputs), [0.0, 0.0]);
    assert!(mixer.configure(0, StripSettings::default()));
    assert_eq!(mixer.tick(&inputs), [0.75, 0.75]);
}

#[test]
fn mixer_smooths_mutes_and_rejects_invalid_settings() {
    let mut mixer = Mixer::<1>::new(4);
    assert!(!mixer.configure(1, StripSettings::default()));
    assert!(!mixer.configure(
        0,
        StripSettings {
            gain: f32::NAN,
            ..StripSettings::default()
        }
    ));
    assert_eq!(mixer.settings(0), Some(StripSettings::default()));
    assert!(mixer.configure(
        0,
        StripSettings {
            mute: true,
            ..StripSettings::default()
        }
    ));
    for expected in [0.75, 0.5, 0.25, 0.0] {
        assert_eq!(mixer.tick(&[[1.0, -1.0]]), [expected, -expected]);
    }
    assert_eq!(Mixer::<0>::new(4).tick(&[]), [0.0, 0.0]);
}

#[test]
fn meter_measures_peak_power_correlation_and_faults() {
    let mut meter = Meter::default();
    meter.tick(1.0, -1.0);
    meter.tick(0.5, -0.5);
    meter.tick(f32::NAN, f32::INFINITY);
    meter.tick(0.0, 0.0);
    let reading = meter.take();
    assert_eq!(reading.frames, 4);
    assert_eq!(reading.peak, [1.0, 1.0]);
    assert_eq!(reading.mean_square, [0.3125, 0.3125]);
    assert_eq!(reading.cross_power, -0.3125);
    assert_eq!(reading.clipped_frames, 1);
    assert_eq!(reading.invalid_frames, 1);
    assert_eq!(meter.take(), Default::default());
}
