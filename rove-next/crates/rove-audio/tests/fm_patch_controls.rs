use rove_audio::fm_instrument::{
    patch_controls::{Instrument, Settings, FACTORY_ID, FIELDS, FIRST_FIELD},
    GAIN_ID,
};
use rove_sdk::{midi::NoteEvent, Processor, TARGET};

fn instrument() -> Instrument {
    let mut instrument = Instrument::new(
        Settings::from_values(0.0, [-1.0; FIELDS]).expect("settings"),
        0.8,
    )
    .expect("instrument");
    instrument.prepare(TARGET).expect("prepare");
    instrument
}

fn on(key: u8) -> NoteEvent {
    NoteEvent::On {
        channel: 0,
        key,
        velocity: 127,
    }
}

#[test]
fn edits_are_allocation_free_and_preserve_held_voices() {
    let mut a = instrument();
    let mut b = instrument();
    assert!(a.note(on(69)));
    assert!(b.note(on(69)));
    let (mut l, mut r, mut x, mut y) = ([0.0; 128], [0.0; 128], [0.0; 128], [0.0; 128]);
    let measured = allocation_counter::measure(|| {
        for i in 0..20 {
            l.fill(0.0);
            r.fill(0.0);
            x.fill(0.0);
            y.fill(0.0);
            if i == 2 {
                assert!(a.set_parameter(FACTORY_ID, 4.0));
                assert!(a.set_parameter(FIRST_FIELD, 88.0));
                assert!(!a.set_parameter(FIRST_FIELD, f32::NAN));
                assert!(!a.set_parameter(999, 0.0));
            }
            a.process(&mut l, &mut r);
            b.process(&mut x, &mut y);
            assert_eq!(l, x);
            assert_eq!(r, y);
        }
        assert!(a.note(on(72)));
        assert!(b.note(on(72)));
        assert!(a.supports_modulation(GAIN_ID));
        assert!(!a.supports_modulation(FACTORY_ID));
        l.fill(0.0);
        r.fill(0.0);
        x.fill(0.0);
        y.fill(0.0);
        a.process(&mut l, &mut r);
        b.process(&mut x, &mut y);
        assert_ne!(l, x);
    });
    assert_eq!(measured.count_total, 0);
    assert_eq!(measured.count_current, 0);
}
