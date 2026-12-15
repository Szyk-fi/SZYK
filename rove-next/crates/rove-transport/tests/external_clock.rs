use rove_transport::external_clock::{Clock, Message};

#[test]
fn realtime_messages_track_tempo_position_and_loss() {
    assert_eq!(Message::from_midi(0xf8), Some(Message::Clock));
    assert_eq!(Message::from_midi(0xfa), Some(Message::Start));
    assert_eq!(Message::from_midi(0xfb), Some(Message::Continue));
    assert_eq!(Message::from_midi(0xfc), Some(Message::Stop));
    assert_eq!(Message::from_midi(0x90), None);
    let mut clock = Clock::new(48_000).expect("clock");
    assert!(clock.receive(0, Message::Start));
    for n in 0..24 {
        assert!(clock.receive(n * 1000, Message::Clock));
    }
    let status = clock.status(23_000).expect("status");
    assert_eq!(status.ticks, 24);
    assert_eq!(status.beat, 1.0);
    assert_eq!(status.bpm, Some(120.0));
    assert!(status.locked);
    assert!(!clock.receive(23_000, Message::Clock));
    assert!(!clock.receive(22_999, Message::Stop));
    assert_eq!(clock.status(23_000), Some(status));
    assert!(clock.receive(24_000, Message::Stop));
    assert!(clock.receive(24_000, Message::Clock));
    assert_eq!(clock.status(24_000).expect("stopped").ticks, 24);
    assert!(clock.receive(25_000, Message::Continue));
    assert!(clock.receive(25_000, Message::Clock));
    assert_eq!(clock.status(25_000).expect("continued").ticks, 25);
    let stale = clock.status(50_000).expect("loss");
    assert!(!stale.locked);
    assert_eq!(stale.bpm, None);
    assert_eq!(stale.ticks, 25);
    assert!(clock.receive(50_000, Message::Clock));
    assert!(!clock.status(50_000).expect("relock").locked);
    for n in 1..=3 {
        assert!(clock.receive(50_000 + n * 1000, Message::Clock));
    }
    assert!(clock.status(53_000).expect("relocked").locked);
    assert!(clock.receive(54_000, Message::Start));
    assert_eq!(clock.status(54_000).expect("restart").ticks, 0);
}
