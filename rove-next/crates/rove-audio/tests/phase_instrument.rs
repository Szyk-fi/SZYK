use rove_audio::{
    oversample::SynthDecimator,
    phase_instrument::{PhaseInstrument, ATTACK, FOLD, GAIN, PM, RELEASE},
};
use rove_sdk::{midi::NoteEvent, Processor, TARGET};

#[test]
fn direct_decimation_has_32_frame_group_delay() {
    let mut decimator = SynthDecimator::new();
    let mut max = 0.0_f32;
    let mut peak_at = 0;
    for i in 0..65 {
        let mut frames = [[0.0; 2]; 4];
        if i == 0 {
            frames[0][0] = 1.0;
        }
        let [l, r] = decimator.tick(frames);
        assert_eq!(r, 0.0);
        if l.abs() > max {
            max = l.abs();
            peak_at = i;
        }
    }
    assert_eq!(peak_at, 32);
    assert!((max - 0.2125).abs() < 0.001);
    for _ in 0..128 {
        decimator.tick([[0.5, -0.5]; 4]);
    }
    let [l, r] = decimator.tick([[0.5, -0.5]; 4]);
    assert!((l - 0.5).abs() < 0.00001);
    assert!((r + 0.5).abs() < 0.00001);
}

#[test]
fn phase_partition_voice_saturation_and_release() {
    let mut a = PhaseInstrument::default();
    let mut b = PhaseInstrument::default();
    for synth in [&mut a, &mut b] {
        assert!(!synth.note(NoteEvent::On {
            channel: 0,
            key: 69,
            velocity: 127,
        }));
        assert!(synth.set_parameter(ATTACK, 2.0));
        assert!(synth.set_parameter(RELEASE, 10.0));
        synth.prepare(TARGET).expect("prepare");
    }
    let measured = allocation_counter::measure(|| {
        for synth in [&mut a, &mut b] {
            for key in 60..72 {
                assert!(synth.note(NoteEvent::On {
                    channel: 0,
                    key,
                    velocity: 100,
                }));
            }
            assert_eq!(synth.active_voices(), 8);
            assert!(synth.set_parameter(FOLD, 0.7));
            assert!(synth.set_modulation(PM, 0.2));
            assert!(!synth.set_parameter(GAIN, f32::NAN));
        }
        let mut peak = 0.0_f32;
        for _ in 0..16 {
            let (mut l, mut r) = ([0.0; 128], [0.0; 128]);
            let (mut x, mut y) = (l, r);
            a.process(&mut l, &mut r);
            b.process(&mut x[..31], &mut y[..31]);
            b.process(&mut x[31..], &mut y[31..]);
            assert_eq!(l, x);
            assert_eq!(r, y);
            for &sample in l.iter().chain(&r) {
                assert!(sample.is_finite());
                peak = peak.max(sample.abs());
            }
        }
        assert!(peak > 0.01);
        assert!(a.note(NoteEvent::AllNotesOff { channel: 0 }));
        for _ in 0..8 {
            a.process(&mut [0.0; 128], &mut [0.0; 128]);
        }
        assert_eq!(a.active_voices(), 0);
        let (mut l, mut r) = ([0.0; 128], [0.0; 128]);
        a.process(&mut l, &mut r);
        assert_eq!(l, [0.0; 128]);
        assert_eq!(r, [0.0; 128]);
    });
    assert_eq!(measured.count_total, 0);
    assert_eq!(measured.count_current, 0);
}
