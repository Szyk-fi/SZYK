use rove_runtime::{author, builtins, cartridge::Cartridge, resources};
use rove_sdk::{midi::NoteEvent, TARGET};

#[test]
fn analog_cartridge_roundtrip_admission_and_playback() {
    let registry = builtins::registry().expect("registry");
    let package = Cartridge::decode(
        &registry,
        include_str!("../../../cartridges/rove_analog-1.roveapp"),
    )
    .expect("package");
    let restored = Cartridge::decode(&registry, &package.encode()).expect("roundtrip");
    assert_eq!(restored.encode(), package.encode());
    let caps = resources::capabilities(&restored).expect("caps");
    assert!(caps.note_input && caps.audio_output);
    assert!(!caps.audio_input && !caps.interpreted);
    assert_eq!(caps.controls, 4);
    let mut state = restored.launch();
    state.set("harmonics", 0.7).expect("harmonics");
    assert_eq!(restored.launch().get("harmonics"), Some(0.5));
    let bytes = resources::native_buffer_bytes(&state);
    assert!(bytes > 0);
    assert_eq!(
        resources::account([&state]).expect("budget").ram_bytes,
        bytes + resources::state_payload_bytes(&state)
    );
    let mut engine = registry.instantiate(&state).expect("engine");
    engine.prepare(TARGET).expect("prepare");
    assert!(engine.note(NoteEvent::On {
        channel: 0,
        key: 60,
        velocity: 127,
    }));
    let (mut l, mut r) = ([0.0; 128], [0.0; 128]);
    for _ in 0..8 {
        l.fill(0.0);
        r.fill(0.0);
        engine.process(&mut l, &mut r);
        assert!(l.iter().chain(&r).all(|s| s.is_finite()));
    }
    assert!(l.iter().any(|s| s.abs() > 0.0001));
    assert!(r.iter().any(|s| s.abs() > 0.0001));
    assert_eq!(
        author::test(&registry, &restored).expect("audition").frames,
        96000
    );
}
