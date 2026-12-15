use rove_runtime::clock_route::{Event, Route, CHANNEL};
use rove_sdk::midi::NoteEvent;
use rove_transport::external_clock::Message;

fn event(offset: usize, message: Message) -> Event {
    Event { offset, message }
}

#[test]
fn divided_gates_cross_blocks_and_end_without_more_clock_messages() {
    let mut route = Route::new(9, 60, 100, 2, 20).expect("route");
    let notes = route
        .schedule(16, &[event(0, Message::Start), event(10, Message::Clock)])
        .expect("first");
    assert_eq!(notes.as_slice().len(), 1);
    assert_eq!(notes.as_slice()[0].offset, 10);
    assert_eq!(notes.as_slice()[0].target, 9);
    assert_eq!(
        notes.as_slice()[0].note,
        NoteEvent::On {
            channel: CHANNEL,
            key: 60,
            velocity: 100
        }
    );
    let notes = route
        .schedule(32, &[event(2, Message::Clock), event(20, Message::Clock)])
        .expect("second");
    assert_eq!(notes.as_slice().len(), 2);
    assert_eq!(notes.as_slice()[0].offset, 14);
    assert_eq!(
        notes.as_slice()[0].note,
        NoteEvent::Off {
            channel: CHANNEL,
            key: 60
        }
    );
    assert_eq!(notes.as_slice()[1].offset, 20);
    assert!(matches!(notes.as_slice()[1].note, NoteEvent::On { .. }));
    let notes = route.schedule(32, &[]).expect("no clock");
    assert_eq!(notes.as_slice().len(), 1);
    assert_eq!(notes.as_slice()[0].offset, 8);
    assert!(matches!(notes.as_slice()[0].note, NoteEvent::Off { .. }));
    assert!(route
        .schedule(32, &[])
        .expect("silent")
        .as_slice()
        .is_empty());
}

#[test]
fn invalid_batches_preserve_state_and_stop_releases_immediately() {
    let mut route = Route::new(0, 36, 127, 6, 100).expect("route");
    route
        .schedule(16, &[event(0, Message::Start), event(2, Message::Clock)])
        .expect("start");
    let before = route.status();
    assert!(route
        .schedule(16, &[event(3, Message::Clock), event(3, Message::Clock)])
        .is_err());
    assert!(route.schedule(16, &[event(16, Message::Stop)]).is_err());
    assert_eq!(route.status(), before);
    let notes = route
        .schedule(16, &[event(4, Message::Stop)])
        .expect("stop");
    assert_eq!(notes.as_slice().len(), 1);
    assert_eq!(notes.as_slice()[0].offset, 4);
    assert!(matches!(notes.as_slice()[0].note, NoteEvent::Off { .. }));
    assert!(!route.status().expect("status").running);
    assert!(route
        .schedule(16, &[event(0, Message::Clock)])
        .expect("stopped")
        .as_slice()
        .is_empty());
}

#[test]
fn arbitrary_block_boundaries_preserve_gate_offsets() {
    let mut whole = Route::new(1, 42, 80, 1, 9).expect("route");
    let mut split = whole;
    let a = whole
        .schedule(
            32,
            &[
                event(0, Message::Start),
                event(5, Message::Clock),
                event(23, Message::Clock),
            ],
        )
        .expect("whole");
    let b = split
        .schedule(13, &[event(0, Message::Start), event(5, Message::Clock)])
        .expect("first");
    let c = split
        .schedule(19, &[event(10, Message::Clock)])
        .expect("second");
    let mut joined = b.as_slice().to_vec();
    joined.extend(c.as_slice().iter().map(|note| {
        let mut note = *note;
        note.offset += 13;
        note
    }));
    assert_eq!(a.as_slice(), joined);
    assert_eq!(whole.status(), split.status());
}
