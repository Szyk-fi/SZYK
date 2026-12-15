use rove_runtime::{author, builtins, cartridge::Cartridge, resources};
use rove_sdk::{midi::NoteEvent, TARGET};

#[test]
fn body_roundtrip_and_independent_playback() {
    let registry = builtins::registry().expect("registry");
    let package = Cartridge::decode(
        &registry,
        include_str!("../../../cartridges/rove_resonant_body-1.roveapp"),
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
    assert!(!caps.audio_input && !caps.interpreted);
    assert_eq!(caps.controls, 6);
    let state = package.launch();
    assert!(resources::native_buffer_bytes(&state) > 0);
    let mut a = registry.instantiate(&state).expect("engine");
    let mut b = registry.instantiate(&state).expect("engine");
    for engine in [&mut a, &mut b] {
        engine.prepare(TARGET).expect("prepare");
    }
    assert!(a.note(NoteEvent::On {
        channel: 0,
        key: 60,
        velocity: 127,
    }));
    let (mut l, mut r) = ([0.0; 128], [0.0; 128]);
    b.process(&mut l, &mut r);
    assert_eq!(l, [0.0; 128]);
    a.process(&mut l, &mut r);
    assert!(l.iter().chain(&r).all(|s| s.is_finite()));
    assert!(l.iter().any(|s| s.abs() > 0.0001));
    assert_ne!(l, r);
    assert_eq!(
        author::test(&registry, &package).expect("audition").frames,
        96_000
    );
}
