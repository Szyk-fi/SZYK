use rove_transport::{
    external_clock::Message,
    sequencer::{ClockEvent, Edge, Events, ExternalSequencer, Pattern, Step},
};

fn event(offset: u32, message: Message) -> ClockEvent {
    ClockEvent { offset, message }
}

fn pattern() -> Pattern {
    let mut pattern = Pattern {
        length: 2,
        ..Default::default()
    };
    pattern.lanes[0].gate_ticks = 80;
    pattern.lanes[0].steps[0] = Step {
        velocity: 100,
        probability: 100,
    };
    pattern.lanes[0].steps[1] = Step {
        velocity: 80,
        probability: 100,
    };
    pattern.lanes[1].key = 67;
    pattern.lanes[1].gate_ticks = 40;
    pattern.lanes[1].steps[0] = Step {
        velocity: 90,
        probability: 100,
    };
    pattern
}

#[test]
fn pulse_clock_drives_steps_and_releases_at_the_correct_offsets() {
    let mut seq = ExternalSequencer::new(8_000, pattern()).expect("sequencer");
    let mut out = Events::default();
    seq.advance(
        100,
        &[event(0, Message::Start), event(7, Message::Clock)],
        &mut out,
    )
    .expect("first pulse");
    assert_eq!(out.as_slice().len(), 2);
    assert_eq!(out.as_slice()[0].offset, 7);
    assert_eq!(out.as_slice()[0].edge, Edge::On(100));
    assert_eq!(out.as_slice()[1].edge, Edge::On(90));
    seq.advance(100, &[event(7, Message::Clock)], &mut out)
        .expect("second");
    assert_eq!(out.as_slice().len(), 1);
    assert_eq!(out.as_slice()[0].lane, 1);
    assert_eq!(out.as_slice()[0].edge, Edge::Off);
    seq.advance(100, &[event(7, Message::Clock)], &mut out)
        .expect("third");
    assert_eq!(out.as_slice()[0].lane, 0);
    assert_eq!(out.as_slice()[0].edge, Edge::Off);
    for _ in 0..3 {
        seq.advance(100, &[event(7, Message::Clock)], &mut out)
            .expect("pulse");
        assert!(out.as_slice().is_empty());
    }
    seq.advance(100, &[event(7, Message::Clock)], &mut out)
        .expect("step 2");
    assert_eq!(out.as_slice()[0].edge, Edge::On(80));
    seq.advance(100, &[event(2, Message::Stop)], &mut out)
        .expect("stop");
    assert_eq!(out.as_slice()[0].offset, 2);
    assert_eq!(out.as_slice()[0].edge, Edge::Off);
    assert!(!seq.status().expect("status").running);
}

#[test]
fn clock_loss_releases_and_requires_explicit_restart() {
    let mut seq = ExternalSequencer::new(8_000, pattern()).expect("sequencer");
    let mut out = Events::default();
    seq.advance(
        100,
        &[event(0, Message::Start), event(0, Message::Clock)],
        &mut out,
    )
    .expect("start");
    let before = seq.status();
    assert!(seq
        .advance(
            100,
            &[event(2, Message::Clock), event(2, Message::Clock)],
            &mut out
        )
        .is_err());
    assert_eq!(seq.status(), before);
    assert!(out.as_slice().is_empty());
    seq.advance(4_000, &[], &mut out).expect("wait");
    assert!(out.as_slice().is_empty());
    seq.advance(4_000, &[], &mut out).expect("watchdog");
    assert_eq!(out.as_slice().len(), 2);
    assert!(out
        .as_slice()
        .iter()
        .all(|e| e.offset == 3_900 && e.edge == Edge::Off));
    assert!(seq.clock_lost());
    seq.advance(100, &[event(0, Message::Clock)], &mut out)
        .expect("late clock");
    assert!(out.as_slice().is_empty());
    seq.advance(
        100,
        &[event(0, Message::Start), event(1, Message::Clock)],
        &mut out,
    )
    .expect("restart");
    assert_eq!(out.as_slice().len(), 2);
    assert!(!seq.clock_lost());
}
