use rove_dsp::msfa::{lfo::{self, Lfo, Settings}, sine::Sine, tables::OCTAVE};

#[test]
fn six_waveforms_are_bounded_and_seeded() {
    let sine = Sine::new();
    for wave in 0..6 {
        let settings = Settings { speed: 99, delay: 0, sync: true, wave };
        let mut a = Lfo::new(settings, 48000).expect("lfo");
        let mut b = Lfo::new(settings, 48000).expect("lfo");
        a.keydown();
        b.keydown();
        let initial = a.tick(&sine);
        assert_eq!(initial, b.tick(&sine));
        let mut changed = false;
        for _ in 0..10000 {
            let (value, delay) = a.tick(&sine);
            assert_eq!((value, delay), b.tick(&sine));
            assert!((0..=OCTAVE).contains(&value));
            assert_eq!(delay, OCTAVE);
            changed |= value != initial.0;
        }
        assert!(changed);
    }
}

#[test]
fn delay_and_pitch_controls_are_bounded() {
    let sine = Sine::new();
    let mut lfo = Lfo::new(Settings { speed: 50, delay: 99, sync: false, wave: 4 }, 48000).expect("lfo");
    lfo.keydown();
    assert_eq!(lfo.tick(&sine).1, 0);
    let mut previous = 0;
    for _ in 0..100000 {
        let delay = lfo.tick(&sine).1;
        assert!(delay >= previous);
        previous = delay;
    }
    assert_eq!(previous, OCTAVE);
    assert_eq!(lfo::pitch_modulation(99, 7, OCTAVE / 2, OCTAVE), Some(0));
    assert_eq!(lfo::pitch_modulation(99, 0, OCTAVE, OCTAVE), Some(0));
    assert_eq!(lfo::pitch_modulation(99, 7, OCTAVE, 0), Some(0));
    assert!(lfo::pitch_modulation(99, 7, OCTAVE, OCTAVE).expect("mod") > 0);
    assert_eq!(lfo::pitch_bend(8192), Some(0));
    assert_eq!(lfo::pitch_bend(0), Some(-4_194_304));
    assert!(lfo::pitch_bend(16384).is_none());
}
