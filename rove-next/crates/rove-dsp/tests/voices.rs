use rove_dsp::voice::VoiceBank;

#[test]
fn stealing_prefers_release_then_oldest_held() {
    let mut bank = VoiceBank::<2>::new(0, 4);
    assert!(bank.note_on(0, 60, 127, 0.01));
    assert!(bank.note_on(0, 64, 127, 0.02));
    assert!(bank.note_off(0, 64));
    assert!(bank.note_on(0, 67, 127, 0.03));
    assert!(bank.is_held(0, 60));
    assert!(bank.is_held(0, 67));
    assert!(bank.note_on(0, 69, 127, 0.04));
    assert!(!bank.is_held(0, 60));
    assert!(bank.is_held(0, 67));
    assert!(bank.is_held(0, 69));
    assert_eq!(bank.active_count(), 2);
}

#[test]
fn channels_retrigger_and_release_are_independent() {
    let mut bank = VoiceBank::<4>::new(2, 4);
    assert!(bank.note_on(0, 60, 127, 0.01));
    assert!(bank.note_on(1, 60, 127, 0.01));
    assert!(bank.note_on(1, 60, 100, 0.01));
    assert_eq!(bank.active_count(), 2);
    for _ in 0..2 {
        assert!(bank.tick().abs() <= 1.0);
    }
    assert!(bank.all_notes_off(0));
    for _ in 0..4 {
        bank.tick();
    }
    assert_eq!(bank.active_count(), 1);
    assert!(bank.is_held(1, 60));
    assert!(bank.note_off(1, 60));
    for _ in 0..4 {
        bank.tick();
    }
    assert_eq!(bank.active_count(), 0);
    assert!(bank.tick().abs() < 1e-7);
}

#[test]
fn invalid_notes_and_zero_capacity_are_safe() {
    let mut bank = VoiceBank::<1>::new(0, 0);
    assert!(!bank.note_on(16, 60, 100, 0.01));
    assert!(!bank.note_on(0, 128, 100, 0.01));
    assert!(!bank.note_on(0, 60, 0, 0.01));
    assert!(!bank.note_on(0, 60, 100, f64::NAN));
    assert!(!bank.note_on(0, 60, 100, 0.5));
    assert_eq!(bank.active_count(), 0);
    assert!(!VoiceBank::<0>::new(0, 0).note_on(0, 60, 127, 0.01));
}
