use rove_audio::plaits_va::{Instrument, HARMONICS, POLYPHONY};
use rove_sdk::{midi::NoteEvent, Processor, TARGET};

fn synth() -> Instrument {
    let mut synth = Instrument::default();
    synth.prepare(TARGET).expect("prepare");
    assert!(synth.set_parameter(HARMONICS, 0.7));
    assert!(synth.note(NoteEvent::On {
        channel: 0,
        key: 60,
        velocity: 100,
    }));
    synth
}

#[test]
fn partition_independent_and_two_outputs() {
    let mut a = synth();
    let mut b = synth();
    let (mut l, mut r) = ([0.0; 128], [0.0; 128]);
    let (mut x, mut y) = ([0.0; 128], [0.0; 128]);
    for _ in 0..8 {
        l.fill(0.0);
        r.fill(0.0);
        x.fill(0.0);
        y.fill(0.0);
        a.process(&mut l, &mut r);
        for (x, y) in x.chunks_mut(13).zip(y.chunks_mut(13)) {
            b.process(x, y);
        }
        assert_eq!(l, x);
        assert_eq!(r, y);
        assert!(l.iter().chain(&r).all(|s| s.is_finite()));
    }
    assert!(l.iter().any(|s| s.abs() > 0.0001));
    assert!(r.iter().any(|s| s.abs() > 0.0001));
    assert!(!a.set_parameter(HARMONICS, f32::NAN));
}

#[test]
fn bounded_voices_and_release() {
    let mut synth = synth();
    for key in 61..70 {
        assert!(synth.note(NoteEvent::On {
            channel: 0,
            key,
            velocity: 100,
        }));
    }
    assert_eq!(synth.active_voices(), POLYPHONY);
    assert!(synth.note(NoteEvent::AllNotesOff { channel: 0 }));
    let (mut l, mut r) = ([0.0; 128], [0.0; 128]);
    for _ in 0..80 {
        l.fill(0.0);
        r.fill(0.0);
        synth.process(&mut l, &mut r);
    }
    assert_eq!(synth.active_voices(), 0);
}
