use rove_audio::string_instrument::{tuned_delay, StringInstrument, DECAY, GAIN, RELEASE, SPREAD};
use rove_dsp::waveguide::{StringControl, WaveguideState};
use rove_sdk::{midi::NoteEvent, Processor, TARGET};

#[test]
fn detached_reset_hides_old_samples_without_clearing_storage() {
    let mut memory = [9.0; 8];
    let mut state = WaveguideState::new(8, 42).expect("state");
    let control = StringControl::new(2.0, 0.0, 0.0, None).expect("control");
    assert_eq!(state.tick(&mut memory, 1.0, control), Some((0.0, 1.0)));
    assert_eq!(state.tick(&mut memory, 0.0, control), Some((0.0, 0.0)));
    assert_eq!(state.tick(&mut memory, 0.0, control), Some((1.0, 0.0)));
    assert_eq!(memory[0], 1.0);
    state.reset();
    assert_eq!(memory[0], 1.0);
    assert_eq!(state.tick(&mut memory, 0.0, control), Some((0.0, 0.0)));
    assert_eq!(state.tick(&mut [0.0; 3], 0.0, control), None);
    assert_eq!(state.tick(&mut memory, 0.0, control), Some((0.0, 0.0)));
    assert_eq!(state.tick(&mut memory, 0.0, control), Some((0.0, 0.0)));
}

#[test]
fn compensated_delay_matches_fundamental_phase() {
    for rate in [128000, 176400, 192000, 384000, 768000] {
        for key in 0..128 {
            let hz = 440.0 * 2.0_f64.powf((f64::from(key) - 69.0) / 12.0);
            let w = core::f64::consts::TAU * hz / f64::from(rate);
            let (s, c) = w.sin_cos();
            for damping in [0.0_f32, 0.125, 0.25, 0.375, 0.5] {
                for dispersion in [
                    None,
                    Some(0.8_f32),
                    Some(0.45),
                    Some(0.1),
                    Some(-0.25),
                    Some(-0.6),
                ] {
                    let delay = tuned_delay(rate, hz, damping, dispersion).expect("delay");
                    let n = delay.floor();
                    let f = f64::from((delay - n) as f32);
                    let d = f64::from(damping);
                    let mut phase = n * w + (f * s).atan2(1.0 - f + f * c)
                        + (d * s).atan2(1.0 - d + d * c);
                    if let Some(a) = dispersion {
                        let a = f64::from(a);
                        phase += s.atan2(a + c) - (a * s).atan2(1.0 + a * c);
                    }
                    assert!((phase - core::f64::consts::TAU).abs() < 0.000001);
                }
            }
        }
    }
    assert!(tuned_delay(48000, f64::NAN, 0.0, None).is_none());
    assert!(tuned_delay(48000, f64::MIN_POSITIVE, 0.0, None).is_none());
}

#[test]
fn string_polyphony_partition_and_callback_allocations() {
    let mut a = StringInstrument::default();
    let mut b = StringInstrument::default();
    for synth in [&mut a, &mut b] {
        assert!(synth.set_parameter(RELEASE, 20.0));
        synth.prepare(TARGET).expect("prepare");
    }
    let measured = allocation_counter::measure(|| {
        for synth in [&mut a, &mut b] {
            for key in 60..72 {
                assert!(synth.note(NoteEvent::On {
                    channel: 0,
                    key,
                    velocity: 127,
                }));
            }
            assert_eq!(synth.active_voices(), 8);
            assert!(synth.set_modulation(SPREAD, 0.2));
            assert!(!synth.set_parameter(DECAY, 0.0));
            assert!(!synth.set_parameter(GAIN, f32::NAN));
        }
        let mut peak = 0.0_f32;
        for _ in 0..32 {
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
        assert!(peak > 0.001);
        assert!(a.note(NoteEvent::AllNotesOff { channel: 0 }));
        for _ in 0..10 {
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
