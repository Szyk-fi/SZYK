use rove_audio::foundry::{
    kit::{Kit, DEFAULT_SOURCES},
    lanes::Lane,
    texture,
};
use rove_sdk::{percussion::Strike, Processor, TARGET};

#[test]
fn texture_strikes_use_preallocated_voices_and_independent_pan() {
    let mut kit = Kit::with_lanes(1.0, DEFAULT_SOURCES.map(Lane::new)).expect("kit");
    kit.prepare(TARGET).expect("prepare");
    assert!(kit.supports_percussion());
    let mut cloud = texture::Cloud::new(
        texture::Settings {
            rate: 1.0,
            scatter: 1.0,
            swell: 0.0,
        },
        48000,
        42,
    )
    .expect("cloud");
    let mut samples = 0;
    let measured = allocation_counter::measure(|| {
        for _ in 0..48000 {
            if let Some(s) = cloud.tick(0.5, true, true) {
                assert!(kit.percussion(Strike {
                    channel: 2,
                    lane: 0,
                    velocity: s.velocity,
                    semitones: s.semitones,
                    pan: s.pan,
                }));
                samples += 1;
            }
        }
        let (mut l, mut r) = ([0.0; 128], [0.0; 128]);
        kit.process(&mut l, &mut r);
        assert!(l.iter().any(|v| v.abs() > 0.001));
        assert_ne!(l, r);
    });
    assert!(samples > 30);
    assert_eq!(measured.count_total, 0);
    assert_eq!(measured.count_current, 0);
}
