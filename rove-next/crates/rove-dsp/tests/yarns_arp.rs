use rove_dsp::yarns::{Arpeggiator, Direction, Note, PATTERNS};

fn chord() -> Arpeggiator {
    let mut arp = Arpeggiator::new(42);
    for key in [67, 60, 64] {
        assert!(arp.note_on(Note { key, velocity: 100 }));
    }
    arp
}

#[test]
fn rhythm_masks_preserve_rest_and_direction() {
    assert_eq!(PATTERNS[0], 0x5555);
    for (direction, expected) in [
        (Direction::Up, [60, 64, 67, 72, 76, 79]),
        (Direction::Down, [79, 76, 72, 67, 64, 60]),
        (Direction::UpDown, [60, 64, 67, 72, 76, 79]),
        (Direction::AsPlayed, [67, 60, 64, 79, 72, 76]),
    ] {
        let mut arp = chord();
        for key in expected {
            assert_eq!(arp.clock(direction, 2, 0).expect("note").key, key);
            assert_eq!(arp.clock(direction, 2, 0), None);
        }
    }
}

#[test]
fn note_removal_and_single_note_pingpong() {
    let mut arp = chord();
    assert!(arp.note_off(64));
    assert!(arp.note_off(67));
    assert!(!arp.note_off(67));
    for _ in 0..8 {
        assert_eq!(arp.clock(Direction::UpDown, 1, 0).expect("note").key, 60);
        assert_eq!(arp.clock(Direction::UpDown, 1, 0), None);
    }
    arp.clear();
    assert_eq!(arp.clock(Direction::Up, 1, 0), None);
}
