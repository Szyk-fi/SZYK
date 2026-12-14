use rove_transport::{
    rhythm::{Gen, Rhythm, M_CHANCE, M_TEXTURE},
    rhythm_clock::{Pattern, RhythmClock, Strikes},
    rhythm_scene::{Error, Scene, SCENE_BYTES},
};

fn scene() -> Scene {
    let mut pattern = Pattern {
        swing: 73,
        ..Pattern::default()
    };
    pattern.context.seed = 987654;
    pattern.context.morph = 0.6;
    pattern.context.conductor.density = 0.72;
    pattern.lanes[0] = Rhythm {
        a: Gen::new(7, 3, 1),
        b: Gen::new(11, 5, 2),
        mode: M_CHANCE,
        recorded: 0x8000_0004,
        recorded_accents: 4,
    };
    pattern.lanes[1].mode = M_TEXTURE;
    Scene {
        bpm: 137.25,
        pattern,
    }
}

#[test]
fn scene_roundtrip_preserves_every_rhythm_and_restarts_stopped() {
    let original = scene();
    let bytes = original.encode().expect("encode");
    assert_eq!(bytes.len(), SCENE_BYTES);
    let restored = Scene::decode(&bytes).expect("decode");
    assert_eq!(restored.bpm, original.bpm);
    assert_eq!(restored.pattern.context, original.pattern.context);
    assert_eq!(restored.pattern.lanes, original.pattern.lanes);
    assert_eq!(restored.pattern.swing, original.pattern.swing);
    assert_eq!(restored.encode().expect("encode again"), bytes);
    let mut a = RhythmClock::new(48000, original.bpm, original.pattern).expect("clock");
    let mut b = RhythmClock::new(48000, restored.bpm, restored.pattern).expect("clock");
    let mut x = Strikes::default();
    let mut y = Strikes::default();
    assert!(!b.running());
    b.advance(128, &mut y).expect("stopped");
    assert!(y.as_slice().is_empty());
    a.start();
    b.start();
    for _ in 0..1024 {
        a.advance(128, &mut x).expect("advance");
        b.advance(128, &mut y).expect("advance");
        assert_eq!(x.as_slice(), y.as_slice());
        assert_eq!(a.lane_phase(0), b.lane_phase(0));
    }
}

#[test]
fn rejects_truncated_unknown_and_invalid_fields() {
    let bytes = scene().encode().expect("encode");
    for length in 0..SCENE_BYTES {
        assert!(matches!(
            Scene::decode(&bytes[..length]),
            Err(Error::Format)
        ));
    }
    let mut extended = bytes.to_vec();
    extended.push(0);
    assert!(matches!(Scene::decode(&extended), Err(Error::Format)));
    let mut invalid = bytes;
    invalid[7] = b'2';
    assert!(matches!(Scene::decode(&invalid), Err(Error::Format)));
    invalid = bytes;
    invalid[8..16].copy_from_slice(&f64::NAN.to_le_bytes());
    assert!(matches!(Scene::decode(&invalid), Err(Error::InvalidScene)));
    invalid = bytes;
    invalid[38] = 0;
    assert!(matches!(Scene::decode(&invalid), Err(Error::InvalidScene)));
    let mut bad = scene();
    bad.pattern.lanes[0].recorded_accents = 1;
    assert_eq!(bad.encode(), Err(Error::InvalidScene));
}

#[test]
fn lane_phase_uses_shared_time_and_dominant_length() {
    let mut p = scene().pattern;
    p.context.morph = 0.0;
    let mut clock = RhythmClock::new(48000, 120.0, p).expect("clock");
    let mut out = Strikes::default();
    clock.start();
    for _ in 0..6 {
        clock.advance(1000, &mut out).expect("advance");
    }
    assert_eq!(clock.lane_phase(0), Some(1.0 / 7.0));
    assert_eq!(clock.lane_phase(1), Some(1.0 / 16.0));
    assert_eq!(clock.lane_phase(8), None);
    let mut ctx = p.context;
    ctx.morph = 1.0;
    clock.set_context(ctx).expect("context");
    assert_eq!(clock.lane_phase(0), Some(1.0 / 11.0));
    clock.stop();
    clock.advance(1000, &mut out).expect("stopped");
    assert_eq!(clock.lane_phase(0), Some(1.0 / 11.0));
    clock.start();
    assert_eq!(clock.lane_phase(0), Some(0.0));
}
