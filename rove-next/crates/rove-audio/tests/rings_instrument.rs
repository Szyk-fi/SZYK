use rove_audio::rings_instrument::{Instrument, STRUCTURE};
use rove_sdk::{midi::NoteEvent, Processor, TARGET};

fn instrument() -> Instrument {
    let mut synth = Instrument::new().expect("instrument");
    synth.prepare(TARGET).expect("prepare");
    for (channel, key) in [(0, 60), (1, 67)] {
        assert!(synth.note(NoteEvent::On {
            channel,
            key,
            velocity: 127,
        }));
    }
    synth
}

#[test]
fn existing_strikes_keep_their_plan_and_render_independently_of_partition() {
    let mut a = instrument();
    let mut b = instrument();
    assert!(a.set_parameter(STRUCTURE, 1.0));
    assert!(!a.set_parameter(STRUCTURE, f32::NAN));
    let (mut l, mut r) = ([0.0; 128], [0.0; 128]);
    let (mut x, mut y) = (l, r);
    a.process(&mut l, &mut r);
    for (left, right) in x
        .as_chunks_mut::<32>()
        .0
        .iter_mut()
        .zip(y.as_chunks_mut::<32>().0)
    {
        b.process(left, right);
    }
    assert_eq!(l, x);
    assert_eq!(r, y);
    assert!(l.iter().any(|s| s.abs() > 0.0001));
}

#[test]
fn channel_release_does_not_change_other_channel_note_ownership() {
    let mut a = instrument();
    let mut b = instrument();
    assert!(a.note(NoteEvent::AllNotesOff { channel: 0 }));
    let (mut l, mut r) = ([0.0; 128], [0.0; 128]);
    let (mut x, mut y) = (l, r);
    a.process(&mut l, &mut r);
    b.process(&mut x, &mut y);
    // A release keeps the natural tail until the final fade window.
    assert_eq!(l, x);
    assert_eq!(r, y);
    assert!(a.note(NoteEvent::Off {
        channel: 1,
        key: 67,
    }));
}
