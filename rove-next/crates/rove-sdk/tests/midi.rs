use rove_sdk::midi::NoteEvent;

#[test]
fn midi_notes_and_zero_velocity_are_normalized() {
    assert_eq!(
        NoteEvent::from_midi([0x92, 60, 127]),
        Some(NoteEvent::On {
            channel: 2,
            key: 60,
            velocity: 127,
        })
    );
    for status in [0x82, 0x92] {
        assert_eq!(
            NoteEvent::from_midi([status, 60, 0]),
            Some(NoteEvent::Off {
                channel: 2,
                key: 60,
            })
        );
    }
    assert_eq!(
        NoteEvent::from_midi([0xb2, 123, 0]),
        Some(NoteEvent::AllNotesOff { channel: 2 })
    );
    assert_eq!(NoteEvent::from_midi([0x90, 128, 1]), None);
    assert_eq!(NoteEvent::from_midi([0xe0, 0, 0]), None);
}
