use rove_dsp::{
    daisy::{wavefold, Decimator, Overdrive, SampleHold},
    soundpipe::{Port, TrackHold},
};

#[test]
fn decimator_holds_and_quantizes_with_source_threshold() {
    let mut decimator = Decimator::default();
    assert!(decimator.configure(0.125, 0.0, false));
    assert_eq!(decimator.tick(0.5), 0.0);
    assert_eq!(decimator.tick(0.25), 0.25);
    assert_eq!(decimator.tick(-0.5), 0.25);
    assert_eq!(decimator.tick(-0.75), -0.75);
    assert!(decimator.configure(0.0, 0.5, false));
    assert_eq!(decimator.tick(0.12345), 31.0 / 256.0);
    assert!(!decimator.configure(f32::NAN, 0.5, false));
    for crush in [0.0, 0.5, 1.0] {
        assert!(decimator.configure(0.0, crush, true));
        assert!(decimator.tick(-1.0).is_finite());
    }
}

#[test]
fn folder_and_overdrive_transfer_vectors() {
    for (input, gain, expected) in [
        (0.5, 1.0, 0.5),
        (0.5, 3.0, 0.5),
        (-0.5, 3.0, -0.5),
        (0.5, -3.0, -0.5),
        (0.5, 5.0, -0.5),
    ] {
        assert_eq!(wavefold(input, gain, 0.0), Some(expected));
    }
    assert_eq!(wavefold(f32::NAN, 1.0, 0.0), None);
    assert_eq!(Overdrive::new(0.0).expect("drive").tick(1.0), 0.0);
    for drive in [0.1, 0.5, 1.0] {
        let effect = Overdrive::new(drive).expect("drive");
        assert_eq!(effect.tick(0.0), 0.0);
        assert!(effect.tick(0.5).is_finite());
        assert_eq!(effect.tick(-0.5), -effect.tick(0.5));
    }
}

#[test]
fn hold_edges_and_glide_half_time() {
    let mut hold = SampleHold::default();
    let mut track = TrackHold::default();
    assert_eq!(hold.tick(false, 0.2), [0.0, 0.0]);
    assert_eq!(hold.tick(true, 0.25), [0.25, 0.25]);
    assert_eq!(hold.tick(true, 0.75), [0.25, 0.75]);
    assert_eq!(hold.tick(false, 0.0), [0.25, 0.75]);
    assert_eq!(hold.tick(true, -0.5), [-0.5, -0.5]);
    assert_eq!(track.tick(-1.0, 0.5), 0.5);
    assert_eq!(track.tick(0.0, 0.8), 0.5);
    let mut glide = Port::new(0.5).expect("pole");
    assert_eq!(glide.tick(1.0), 0.5);
    assert_eq!(glide.tick(1.0), 0.75);
    assert!(!glide.set_pole(1.0));
    glide.reset(0.0);
    assert_eq!(glide.tick(1.0), 0.5);
}
