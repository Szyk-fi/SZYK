use rove_runtime::{builtins, cartridge::Cartridge, resources};
use rove_sdk::{midi::NoteEvent, TARGET};

#[test]
fn clock_lens_roundtrip_and_external_lock() {
    let registry = builtins::registry().expect("registry");
    let package = Cartridge::decode(
        &registry,
        include_str!("../../../cartridges/rove_clock_lens-1.roveapp"),
    )
    .expect("package");
    let encoded = package.encode();
    assert_eq!(
        Cartridge::decode(&registry, &encoded)
            .expect("roundtrip")
            .encode(),
        encoded
    );
    let caps = resources::capabilities(&package).expect("caps");
    assert_eq!(caps.signal_inputs, 2);
    assert_eq!(caps.signal_outputs, 4);
    let state = package.launch();
    let mut engine = registry.instantiate_signal(&state).expect("engine");
    engine.prepare(TARGET).expect("prepare");
    let mut out = [0.0; 4];
    engine.tick(&[1.0, 0.0], &mut out);
    assert_eq!(out, [0.0; 4]);
    for _ in 0..479 {
        engine.tick(&[0.0; 2], &mut out);
    }
    engine.tick(&[1.0, 0.0], &mut out);
    assert_eq!(out, [0.0, 1.0, 1.0, 1.0]);
    engine.tick(&[0.0, 0.0], &mut out);
    assert!(out[0] > 0.0 && out[0] < 0.01);
    engine.tick(&[0.0, 1.0], &mut out);
    assert_eq!(out, [0.0; 4]);
}

#[test]
fn noise_percussion_all_sources_and_bounded_tail() {
    let registry = builtins::registry().expect("registry");
    let package = Cartridge::decode(
        &registry,
        include_str!("../../../cartridges/rove_noise_percussion-1.roveapp"),
    )
    .expect("package");
    let encoded = package.encode();
    assert_eq!(
        Cartridge::decode(&registry, &encoded)
            .expect("roundtrip")
            .encode(),
        encoded
    );
    let caps = resources::capabilities(&package).expect("caps");
    assert!(caps.note_input && caps.audio_output);
    let mut state = package.launch();
    assert!(resources::native_buffer_bytes(&state) > 0);
    state.set("decay", 20.0).expect("duration");
    for color in [0.0, 1.0, 2.0] {
        state.set("color", color).expect("color");
        let mut engine = registry.instantiate(&state).expect("engine");
        engine.prepare(TARGET).expect("prepare");
        assert!(engine.note(NoteEvent::On {
            channel: 0,
            key: 60,
            velocity: 127
        }));
        let (mut l, mut r) = ([0.0; 128], [0.0; 128]);
        engine.process(&mut l, &mut r);
        assert!(l.iter().chain(&r).all(|s| s.is_finite()));
        assert!(l.iter().chain(&r).any(|s| s.abs() > 0.000001));
        for _ in 0..8 {
            l.fill(0.0);
            r.fill(0.0);
            engine.process(&mut l, &mut r);
        }
        assert_eq!(l, [0.0; 128]);
        assert_eq!(r, [0.0; 128]);
    }
}
