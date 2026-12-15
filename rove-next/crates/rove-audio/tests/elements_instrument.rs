use rove_audio::elements_instrument::{Instrument, BLOW, BOW, STRIKE};
use rove_sdk::{midi::NoteEvent, Processor, TARGET};

fn synth(source: Option<u32>) -> Instrument {
    let mut engine = Instrument::new().expect("instrument");
    for id in [BOW, BLOW, STRIKE] {
        assert!(engine.set_parameter(id, if source == Some(id) { 1.0 } else { 0.0 }));
    }
    engine.prepare(TARGET).expect("prepare");
    assert!(engine.note(NoteEvent::On {
        channel: 0,
        key: 60,
        velocity: 127,
    }));
    engine
}

#[test]
fn each_exciter_can_sound_independently_and_all_zero_is_silent() {
    for source in [None, Some(BOW), Some(BLOW), Some(STRIKE)] {
        let mut engine = synth(source);
        let (mut l, mut r) = ([0.0; 128], [0.0; 128]);
        let mut peak = 0.0f32;
        for _ in 0..16 {
            l.fill(0.0);
            r.fill(0.0);
            engine.process(&mut l, &mut r);
            for s in l.iter().chain(&r) {
                assert!(s.is_finite());
                peak = peak.max(s.abs());
            }
        }
        if source.is_some() {
            assert!(peak > 0.000001);
        } else {
            assert_eq!(peak, 0.0);
        }
    }
}

#[test]
fn continuous_excitation_is_partition_invariant_and_releases() {
    let mut a = synth(Some(BLOW));
    let mut b = synth(Some(BLOW));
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
    assert!(a.note(NoteEvent::AllNotesOff { channel: 0 }));
    for _ in 0..(TARGET.sample_rate as usize * 2 / l.len() + 1) {
        l.fill(0.0);
        r.fill(0.0);
        a.process(&mut l, &mut r);
    }
    assert_eq!(l, [0.0; 128]);
    assert_eq!(r, [0.0; 128]);
}
