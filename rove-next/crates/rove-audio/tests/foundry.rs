use rove_audio::foundry::{
    kit::{Kit, Settings},
    mode_ratios, Hit, Source, Voice, MAX_SECONDS,
};
use rove_sdk::{midi::NoteEvent, Processor, TARGET};

fn hit(source: Source) -> Hit {
    Hit {
        source,
        frequency: source.base_hz(),
        velocity: 0.8,
        material: 0.5,
        size: 0.5,
        damp: 0.3,
        grit: 0.2,
        seed: 7,
    }
}

#[test]
fn legacy_modal_ratios() {
    let bar = mode_ratios(Source::Bar).expect("bar");
    assert!((bar[1] - 2.7565).abs() < 0.001);
    assert!((bar[2] - 5.4039).abs() < 0.002);
    let plate = mode_ratios(Source::Plate).expect("plate");
    assert!((plate[1] - 2.0).abs() < 0.0001);
    assert!((plate[2] - 3.0).abs() < 0.0001);
    let bowl = mode_ratios(Source::Bowl).expect("bowl");
    assert!((bowl[1] - 2.828).abs() < 0.01);
    assert!(mode_ratios(Source::Thump).is_none());
}

#[test]
fn real_sources_are_seeded_finite_audible_and_terminate() {
    for index in 0..11 {
        let source = Source::from_index(index).expect("source");
        for rate in [44100, 48000, 96000] {
            let mut voice = Voice::default();
            let mut second = Voice::default();
            let h = hit(source);
            assert!(voice.trigger(h, rate));
            assert!(second.trigger(h, rate));
            let mut energy = 0.0;
            for _ in 0..rate / 10 {
                let value = voice.tick();
                assert!(value.is_finite());
                assert_eq!(value, second.tick());
                energy += value * value;
            }
            assert!(energy > 0.001, "{source:?} at {rate}");
            assert!(!voice.trigger(
                Hit {
                    grit: f32::NAN,
                    ..h
                },
                rate
            ));
            for _ in 0..((MAX_SECONDS + 0.1) * rate as f32) as u32 {
                if !voice.active() {
                    break;
                }
                assert!(voice.tick().is_finite());
            }
            assert!(!voice.active(), "{source:?} at {rate}");
            assert_eq!(voice.tick(), 0.0);
        }
    }
}

fn note(channel: u8, key: u8) -> NoteEvent {
    NoteEvent::On {
        channel,
        key,
        velocity: 127,
    }
}

#[test]
fn dense_lane_hits_allocate_nothing_and_channel_release_is_scoped() {
    let mut a = Kit::new(Settings::default()).expect("kit");
    let mut b = Kit::new(Settings::default()).expect("kit");
    a.prepare(TARGET).expect("prepare");
    b.prepare(TARGET).expect("prepare");
    let (mut l, mut r) = ([0.0; 128], [0.0; 128]);
    let measured = allocation_counter::measure(|| {
        for key in 36..44 {
            for _ in 0..8 {
                assert!(a.note(note(0, key)));
                assert!(b.note(note(0, key)));
            }
        }
        a.process(&mut l, &mut r);
    });
    assert_eq!(measured.count_total, 0);
    assert_eq!(measured.count_current, 0);
    let (mut x, mut y) = ([0.0; 128], [0.0; 128]);
    b.process(&mut x[..31], &mut y[..31]);
    b.process(&mut x[31..], &mut y[31..]);
    assert_eq!(l, x);
    assert_eq!(r, y);
    assert!(l.iter().any(|v| v.abs() > 0.001));
    assert!(a.note(note(1, 36)));
    assert!(a.note(NoteEvent::AllNotesOff { channel: 0 }));
    l.fill(0.0);
    r.fill(0.0);
    a.process(&mut l, &mut r);
    assert!(l.iter().any(|v| v.abs() > 0.001));
    assert!(a.note(NoteEvent::AllNotesOff { channel: 1 }));
    l.fill(0.0);
    r.fill(0.0);
    a.process(&mut l, &mut r);
    assert_eq!(l, [0.0; 128]);
}

#[test]
fn delay_sources_retrigger_without_allocations_or_stale_history() {
    for index in 5..11 {
        let source = Source::from_index(index).expect("source");
        for material in [0.1, 0.5, 0.9] {
            let h = Hit {
                material,
                ..hit(source)
            };
            let mut used = Voice::default();
            let mut clean = Voice::default();
            assert!(used.trigger(Hit { seed: 1, ..h }, 48000));
            for _ in 0..4096 {
                used.tick();
            }
            let measured = allocation_counter::measure(|| {
                assert!(used.trigger(h, 48000));
                assert!(clean.trigger(h, 48000));
                for _ in 0..8192 {
                    assert_eq!(used.tick(), clean.tick());
                }
            });
            assert_eq!(measured.count_total, 0);
            assert_eq!(measured.count_current, 0);
        }
    }
}
