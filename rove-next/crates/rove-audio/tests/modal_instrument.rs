use rove_audio::modal_instrument::{
    ModalInstrument, Preset, BRIGHTNESS_ID, GAIN_ID, POLYPHONY, SPREAD_ID,
};
use rove_sdk::{midi::NoteEvent, AudioConfig, Processor, TARGET};

fn on(channel: u8, key: u8) -> NoteEvent {
    NoteEvent::On {
        channel,
        key,
        velocity: 100,
    }
}

fn instrument(preset: Preset) -> ModalInstrument {
    let mut synth = ModalInstrument::new(42).expect("instrument");
    synth.select_preset(preset);
    synth.prepare(TARGET).expect("prepare");
    synth
}

#[test]
fn midi_polyphony_and_channel_release() {
    let mut synth = instrument(Preset::Wood);
    for key in 60..64 {
        assert!(synth.note(on(0, key)));
        assert!(synth.note(on(1, key)));
    }
    assert_eq!(synth.active_voices(), POLYPHONY);
    assert!(synth.note(on(0, 70)));
    assert_eq!(synth.dropped_notes(), 0);
    assert_eq!(synth.stolen_notes(), 1);
    assert!(!synth.note(on(16, 60)));
    assert!(synth.note(NoteEvent::AllNotesOff { channel: 0 }));
    let mut peak = 0.0_f32;
    for _ in 0..9600 {
        let (a, b) = synth.tick_ports();
        peak = peak.max(a.abs()).max(b.abs());
    }
    assert!(peak > 0.0001);
    assert_eq!(synth.active_voices(), 4);
    assert!(synth.note(on(0, 70)));
    assert!(synth.note(NoteEvent::Off {
        channel: 0,
        key: 70,
    }));
    assert!(synth.note(NoteEvent::AllNotesOff { channel: 1 }));
    for _ in 0..9600 {
        synth.tick_ports();
    }
    assert_eq!(synth.active_voices(), 0);
    assert_eq!(synth.tick_ports(), (0.0, 0.0));
}

#[test]
fn presets_differ_and_existing_notes_keep_their_model() {
    let mut wood = instrument(Preset::Wood);
    let mut metal = instrument(Preset::Metal);
    let mut air = instrument(Preset::Air);
    let mut same = instrument(Preset::Wood);
    for synth in [&mut wood, &mut metal, &mut air, &mut same] {
        assert!(synth.note(on(0, 69)));
    }
    same.select_preset(Preset::Metal);
    let mut different_metal = false;
    let mut different_air = false;
    for _ in 0..1024 {
        let w = wood.tick_ports();
        assert_eq!(w, same.tick_ports());
        different_metal |= w != metal.tick_ports();
        different_air |= w != air.tick_ports();
    }
    assert!(different_metal && different_air);
}

#[test]
fn partition_invariance_and_callback_allocations() {
    let mut a = instrument(Preset::Air);
    let mut b = instrument(Preset::Air);
    let (mut l, mut r, mut x, mut y) = ([0.0; 128], [0.0; 128], [0.0; 128], [0.0; 128]);
    let measured = allocation_counter::measure(|| {
        for synth in [&mut a, &mut b] {
            assert!(synth.note(on(0, 69)));
            assert!(synth.note(on(1, 72)));
            assert!(synth.set_parameter(GAIN_ID, 0.8));
            assert!(synth.set_parameter(BRIGHTNESS_ID, 0.9));
            assert!(synth.set_parameter(SPREAD_ID, 0.7));
            assert!(synth.set_modulation(GAIN_ID, -0.1));
            assert!(!synth.set_parameter(4, 0.5));
            assert!(!synth.set_modulation(BRIGHTNESS_ID, f32::NAN));
        }
        let mut peak = 0.0_f32;
        for _ in 0..20 {
            l.fill(0.0);
            r.fill(0.0);
            x.fill(0.0);
            y.fill(0.0);
            a.process(&mut l, &mut r);
            b.process(&mut x[..31], &mut y[..31]);
            b.process(&mut x[31..97], &mut y[31..97]);
            b.process(&mut x[97..], &mut y[97..]);
            assert_eq!(l, x);
            assert_eq!(r, y);
            for &sample in l.iter().chain(&r) {
                assert!(sample.is_finite());
                peak = peak.max(sample.abs());
            }
        }
        assert!(peak > 0.0001);
        assert!(a.note(NoteEvent::AllNotesOff { channel: 0 }));
    });
    assert_eq!(measured.count_total, 0);
    assert_eq!(measured.count_current, 0);
}

#[test]
fn multiple_rates_and_unprepared_rejection() {
    let mut synth = ModalInstrument::new(9).expect("instrument");
    assert!(!synth.note(on(0, 69)));
    for rate in [32000, 44100, 48000, 96000, 192000] {
        synth
            .prepare(AudioConfig {
                sample_rate: rate,
                max_frames: 128,
            })
            .expect("prepare");
        assert_eq!(synth.active_voices(), 0);
        assert!(synth.note(on(0, 0)));
        assert!(synth.note(on(0, 127)));
        for _ in 0..128 {
            let (a, b) = synth.tick_ports();
            assert!(a.is_finite() && b.is_finite());
        }
    }
}

#[test]
fn released_voice_is_preferred_and_retrigger_is_bounded() {
    let mut synth = instrument(Preset::Air);
    for key in 60..68 {
        assert!(synth.note(on(0, key)));
    }
    assert!(synth.note(NoteEvent::Off {
        channel: 0,
        key: 67,
    }));
    assert!(synth.note(on(0, 80)));
    assert_eq!(synth.stolen_notes(), 1);
    assert!(synth.note(on(0, 80)));
    assert_eq!(synth.stolen_notes(), 1);
    assert_eq!(synth.active_voices(), POLYPHONY);
    assert!(synth.note(NoteEvent::Off {
        channel: 0,
        key: 60,
    }));
    for _ in 0..9600 {
        let (a, b) = synth.tick_ports();
        assert!(a.is_finite() && b.is_finite());
    }
    assert_eq!(synth.active_voices(), POLYPHONY - 1);
}
