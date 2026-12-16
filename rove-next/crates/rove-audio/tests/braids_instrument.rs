use rove_audio::braids_instrument::{Instrument, BALANCE, TIMBRE};
use rove_sdk::{midi::NoteEvent, Processor, TARGET};

fn engine() -> Instrument {
    let mut engine = Instrument::default();
    engine.prepare(TARGET).expect("prepare");
    for (channel, key) in [(0, 60), (1, 67)] {
        assert!(engine.note(NoteEvent::On {
            channel,
            key,
            velocity: 110,
        }));
    }
    engine
}

#[test]
fn fold_is_partition_invariant_and_controls_are_bounded() {
    let mut a = engine();
    let mut b = engine();
    for engine in [&mut a, &mut b] {
        assert!(engine.set_parameter(TIMBRE, 0.8));
        assert!(engine.set_parameter(BALANCE, 0.2));
        assert!(!engine.set_parameter(TIMBRE, f32::NAN));
        assert!(!engine.set_parameter(100, 0.5));
    }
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
fn fold_releases_channels_independently() {
    let mut engine = engine();
    let (mut l, mut r) = ([0.0; 128], [0.0; 128]);
    for channel in [0, 1] {
        assert!(engine.note(NoteEvent::AllNotesOff { channel }));
        for _ in 0..24 {
            l.fill(0.0);
            r.fill(0.0);
            engine.process(&mut l, &mut r);
        }
        if channel == 0 {
            assert!(l.iter().any(|s| s.abs() > 0.0001));
        } else {
            assert_eq!(l, [0.0; 128]);
            assert_eq!(r, [0.0; 128]);
        }
    }
}
