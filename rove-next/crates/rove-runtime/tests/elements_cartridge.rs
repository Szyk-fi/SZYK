use rove_runtime::{author, builtins, cartridge::Cartridge, resources};
use rove_sdk::{midi::NoteEvent, TARGET};

#[test]
fn physical_body_roundtrip_admission_and_playback() {
    let registry = builtins::registry().expect("registry");
    let package = Cartridge::decode(
        &registry,
        include_str!("../../../cartridges/rove_physical_body-1.roveapp"),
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
    assert_eq!(caps.controls, 9);
    let state = package.launch();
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
    engine.process(&mut l, &mut r);
    assert!(l.iter().chain(&r).all(|s| s.is_finite()));
    assert!(l.iter().any(|s| s.abs() > 0.000001));
    assert_eq!(
        author::test(&registry, &package).expect("audition").frames,
        96_000
    );
}
