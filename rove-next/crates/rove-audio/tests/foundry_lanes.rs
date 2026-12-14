use rove_audio::foundry::{
    kit::{Kit, DEFAULT_SOURCES},
    lanes::{self, Lane},
};
use rove_sdk::{midi::NoteEvent, Processor, TARGET};

fn strike(key: u8) -> NoteEvent {
    NoteEvent::On {
        channel: 0,
        key,
        velocity: 127,
    }
}

#[test]
fn independent_lane_pan_mute_solo_and_live_source_changes() {
    let mut lanes = DEFAULT_SOURCES.map(Lane::new);
    lanes[0].pan = 0.0;
    lanes[1].pan = 1.0;
    let mut kit = Kit::with_lanes(1.0, lanes).expect("kit");
    kit.prepare(TARGET).expect("prepare");
    assert!(kit.note(strike(36)));
    let (mut l, mut r) = ([0.0; 128], [0.0; 128]);
    kit.process(&mut l, &mut r);
    assert!(l.iter().any(|v| v.abs() > 0.001));
    assert_eq!(r, [0.0; 128]);
    assert!(kit.note(strike(37)));
    l.fill(0.0);
    r.fill(0.0);
    kit.process(&mut l, &mut r);
    assert!(r.iter().any(|v| v.abs() > 0.001));
    assert!(kit.set_parameter(lanes::FIRST + lanes::SOLO, 1.0));
    for _ in 0..3 {
        l.fill(0.0);
        r.fill(0.0);
        kit.process(&mut l, &mut r);
    }
    assert_eq!(r, [0.0; 128]);
    assert!(kit.set_parameter(lanes::FIRST + lanes::MUTE, 1.0));
    for _ in 0..3 {
        l.fill(0.0);
        r.fill(0.0);
        kit.process(&mut l, &mut r);
    }
    assert_eq!(l, [0.0; 128]);
    assert_eq!(r, [0.0; 128]);
    assert!(!kit.set_parameter(lanes::FIRST + lanes::SOURCE, 11.0));
    assert!(!kit.set_parameter(lanes::FIRST + lanes::PAN, f32::NAN));
    assert!(!kit.set_parameter(lanes::FIRST + lanes::WIDTH * 8, 0.5));
    let measured = allocation_counter::measure(|| {
        assert!(kit.set_parameter(lanes::FIRST + lanes::SOURCE, 10.0));
        assert!(kit.set_parameter(lanes::FIRST + lanes::MUTE, 0.0));
        assert!(kit.set_parameter(lanes::FIRST + lanes::SOLO, 0.0));
        assert!(kit.note(strike(36)));
        kit.process(&mut l, &mut r);
    });
    assert_eq!(measured.count_total, 0);
    assert_eq!(measured.count_current, 0);
}
