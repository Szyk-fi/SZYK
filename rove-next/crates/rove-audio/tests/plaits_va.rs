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

#[test]
fn fm_import_and_native_release_survive_outer_adsr_deadline() {
    use rove_audio::plaits_va::{Model, MORPH};
    use rove_dsp::msfa::{editor, factory, sysex};

    let mut patch = factory::patch(4).expect("patch");
    for i in 0..6 {
        let field = |name| editor::Address::operator(i, name).expect("field");
        patch = editor::edit(
            &patch,
            &[
                (field("rate1"), 99),
                (field("rate2"), 99),
                (field("rate3"), 99),
                (field("rate4"), 30),
                (field("level1"), 99),
                (field("level2"), 99),
                (field("level3"), 99),
                (field("level4"), 0),
                (field("rate_scaling"), 0),
            ],
        )
        .expect("edit");
    }
    let packet = sysex::encode_bank(&[patch; 32], 0).expect("encode");
    assert!(!Instrument::default().set_fm_bank(&packet));
    let mut a = Instrument::with_model(Model::SixOpBass);
    let mut b = Instrument::with_model(Model::SixOpBass);
    for synth in [&mut a, &mut b] {
        assert!(synth.set_fm_bank(&packet));
        assert!(!synth.set_fm_bank(&packet[..packet.len() - 1]));
        assert!(synth.set_parameter(MORPH, 0.3));
        synth.prepare(TARGET).expect("prepare");
        assert!(!synth.set_fm_bank(&packet));
        assert!(synth.note(NoteEvent::On {
            channel: 0,
            key: 60,
            velocity: 127,
        }));
    }
    let (mut l, mut r) = ([0.0; 128], [0.0; 128]);
    let (mut x, mut y) = (l, r);
    for _ in 0..80 {
        a.process(&mut l, &mut r);
        b.process(&mut x, &mut y);
        l.fill(0.0);
        r.fill(0.0);
        x.fill(0.0);
        y.fill(0.0);
    }
    for synth in [&mut a, &mut b] {
        assert!(synth.note(NoteEvent::Off {
            channel: 0,
            key: 60,
        }));
    }
    for _ in 0..100 {
        l.fill(0.0);
        r.fill(0.0);
        x.fill(0.0);
        y.fill(0.0);
        a.process(&mut l, &mut r);
        for (x, y) in x.chunks_mut(17).zip(y.chunks_mut(17)) {
            b.process(x, y);
        }
        assert_eq!((l, r), (x, y));
    }
    assert_eq!(a.active_voices(), 1);
    assert_eq!(b.active_voices(), 1);
    assert!(l.iter().any(|s| s.abs() > 0.0001));
    for _ in 0..((TARGET.sample_rate * 31).div_ceil(128)) {
        l.fill(0.0);
        r.fill(0.0);
        a.process(&mut l, &mut r);
        if a.active_voices() == 0 {
            break;
        }
    }
    assert_eq!(a.active_voices(), 0);
    assert!(a.note(NoteEvent::On {
        channel: 0,
        key: 62,
        velocity: 127,
    }));
    assert_eq!(a.active_voices(), 1);
}
