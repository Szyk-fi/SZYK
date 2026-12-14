use rove_dsp::msfa::{
    envelope::{Envelope, PitchEnvelope, Shape},
    sine::Sine,
    tables::{key_level, oscillator_pitch, scale_level, scale_rate, scale_velocity, Tables, OCTAVE},
    unpack,
    voice::Voice,
    PACKED_BYTES,
};

#[test]
fn frequency_and_gain_conversion_are_bounded_and_calibrated() {
    for rate in [8000, 44100, 48000, 96000, 192000] {
        let tables = Tables::new(rate).expect("tables");
        let pitch = oscillator_pitch(69, 0, 1, 0, 7).expect("A4");
        let increment = tables.increment(pitch);
        let hz = f64::from(increment) * f64::from(rate) / f64::from(OCTAVE);
        assert!((hz - 440.0).abs() < 0.1);
        assert_eq!(tables.increment(i32::MIN), 0);
        assert_eq!(tables.increment(i32::MAX), 1 << 23);
        assert_eq!(tables.gain(0), OCTAVE);
        assert_eq!(tables.gain(-OCTAVE), OCTAVE / 2);
        assert_eq!(tables.gain(i32::MIN), 0);
        assert_eq!(tables.gain(i32::MAX), 1 << 27);
    }
    assert!(Tables::new(0).is_none());
    assert_eq!(oscillator_pitch(0, 1, 0, 0, 7), Some(0));
    assert_eq!(oscillator_pitch(127, 1, 0, 0, 7), Some(0));
    assert!(oscillator_pitch(60, 2, 0, 0, 7).is_none());
    assert_eq!(scale_level(99), Some(127));
    assert_eq!(scale_velocity(127, 7), Some(224));
    assert_eq!(scale_rate(127, 7), Some(27));
    assert_eq!(key_level(65, 48, (99, 0), (99, 3)), Some(0));
}

#[test]
fn original_envelope_stages_sustain_and_release() {
    let shape = Shape {
        rates: [99; 4],
        levels: [99, 80, 60, 0],
    };
    let mut env = Envelope::new(shape, 4064, 0).expect("EG");
    let mut pitch = PitchEnvelope::new(
        Shape {
            rates: [99; 4],
            levels: [60, 55, 50, 50],
        },
        48000,
    )
    .expect("pitch EG");
    for _ in 0..10000 {
        env.tick();
        pitch.tick();
    }
    assert_eq!(env.stage(), 3);
    assert_eq!(pitch.stage(), 3);
    let sustain = env.tick();
    assert_eq!(env.tick(), sustain);
    assert_eq!(pitch.tick(), 0);
    env.gate(false);
    pitch.gate(false);
    for _ in 0..10000 {
        env.tick();
        pitch.tick();
    }
    assert_eq!(env.stage(), 4);
    assert_eq!(pitch.stage(), 4);
    assert!(env.tick() < sustain);
    env.gate(true);
    assert_eq!(env.stage(), 0);
}

fn patch() -> rove_dsp::msfa::Patch {
    let mut bytes = [0; PACKED_BYTES];
    for op in bytes[..102].chunks_exact_mut(17) {
        op.copy_from_slice(&[
            99, 99, 99, 99, 99, 90, 80, 0, 48, 0, 0, 0, 56, 0, 80, 2, 0,
        ]);
    }
    bytes[102..118].copy_from_slice(&[
        99, 99, 99, 99, 50, 50, 50, 50, 31, 0, 0, 0, 0, 0, 0, 24,
    ]);
    unpack(&bytes).expect("patch")
}

#[test]
fn patch_drives_deterministic_audio_and_release() {
    let sine = Sine::new();
    let tables = Tables::new(48000).expect("tables");
    let wrong = Tables::new(44100).expect("wrong rate");
    let p = patch();
    let mut a = Voice::new(&p, 69, 100, 48000).expect("voice");
    let mut b = Voice::new(&p, 69, 100, 48000).expect("voice");
    assert!(a.render(&sine, &wrong).is_none());
    let mut audible = false;
    for _ in 0..100 {
        let x = a.render(&sine, &tables).expect("block");
        assert_eq!(x, b.render(&sine, &tables).expect("block"));
        audible |= x.iter().any(|&v| v.abs() > 1120);
    }
    assert!(audible);
    a.release();
    assert!(a.released());
    for _ in 0..10000 {
        a.render(&sine, &tables).expect("release");
        if a.release_finished() {
            break;
        }
    }
    assert!(a.release_finished());
    assert!(Voice::new(&p, 60, 0, 48000).is_none());
}

#[test]
fn polyphony_is_bounded_and_channel_owned() {
    use rove_dsp::msfa::poly::{Pool, POLYPHONY};

    let p = patch();
    let mut pool = Pool::new(48000).expect("pool");
    assert!(pool.note_on(&p, 0, 60, 100));
    assert!(pool.note_on(&p, 1, 60, 100));
    assert!(pool.note_off(0, 60));
    assert!(!pool.owns(0, 60));
    assert!(pool.owns(1, 60));
    for note in 61..75 {
        assert!(pool.note_on(&p, 0, note, 100));
    }
    assert_eq!(pool.active(), POLYPHONY);
    assert!(!pool.note_on(&p, 16, 75, 100));
    assert!(!pool.note_on(&p, 0, 75, 0));
    assert_eq!(pool.active(), POLYPHONY);
    assert!(pool.note_on(&p, 0, 75, 100));
    assert!(pool.owns(1, 60));
    assert!(pool.note_on(&p, 0, 76, 100));
    assert!(!pool.owns(1, 60));
    assert_eq!(pool.active(), POLYPHONY);
    assert!(pool.note_on(&p, 0, 76, 100));
    assert_eq!(pool.active(), POLYPHONY);
    let mut audible = false;
    for _ in 0..100 {
        let block = pool.render().expect("render");
        audible |= block.iter().any(|&v| v != 0);
    }
    assert!(audible);
    assert!(pool.all_notes_off(0));
    for _ in 0..10000 {
        pool.render().expect("release");
        if pool.active() == 0 {
            break;
        }
    }
    assert_eq!(pool.active(), 0);
    pool.reset();
    assert_eq!(pool.render(), Some([0; 64]));
}
