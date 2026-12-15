use rove_runtime::{builtins, cartridge::Cartridge, resources};
use rove_sdk::{midi::NoteEvent, TARGET};

#[test]
fn string_cartridge_roundtrip_and_factory() {
    let registry = builtins::registry().expect("registry");
    let package = Cartridge::decode(
        &registry,
        include_str!("../../../cartridges/rove_string-1.roveapp"),
    )
    .expect("package");
    let restored = Cartridge::decode(&registry, &package.encode()).expect("roundtrip");
    let caps = resources::capabilities(&restored).expect("capabilities");
    assert!(caps.note_input && caps.audio_output);
    assert!(!caps.audio_input && !caps.interpreted);
    assert_eq!(caps.controls, 8);
    let mut state = restored.launch();
    state.set("decay", 4.0).expect("decay");
    let mut engine = registry.instantiate(&state).expect("engine");
    engine.prepare(TARGET).expect("prepare");
    assert!(engine.note(NoteEvent::On {
        channel: 0,
        key: 69,
        velocity: 127,
    }));
    let mut peak = 0.0_f32;
    for _ in 0..8 {
        let (mut l, mut r) = ([0.0; 128], [0.0; 128]);
        engine.process(&mut l, &mut r);
        peak = l.iter().chain(&r).fold(peak, |p, v| p.max(v.abs()));
    }
    assert!(peak > 0.001);
    assert_eq!(restored.launch().get("decay"), Some(2.0));
}
