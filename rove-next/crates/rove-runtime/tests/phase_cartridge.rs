use rove_runtime::{builtins, cartridge::Cartridge, resources};
use rove_sdk::{midi::NoteEvent, TARGET};

#[test]
fn phase_cartridge_roundtrip_and_factory() {
    let registry = builtins::registry().expect("registry");
    let package = Cartridge::decode(
        &registry,
        include_str!("../../../cartridges/rove_phase-1.roveapp"),
    )
    .expect("package");
    let restored = Cartridge::decode(&registry, &package.encode()).expect("roundtrip");
    let caps = resources::capabilities(&restored).expect("caps");
    assert!(caps.note_input && caps.audio_output);
    assert!(!caps.audio_input && !caps.interpreted);
    assert_eq!(caps.controls, 8);
    let mut state = restored.launch();
    state.set("pm", 0.4).expect("pm");
    let mut engine = registry.instantiate(&state).expect("engine");
    engine.prepare(TARGET).expect("prepare");
    assert!(engine.note(NoteEvent::On {
        channel: 0,
        key: 69,
        velocity: 127,
    }));
    let (mut l, mut r) = ([0.0; 128], [0.0; 128]);
    engine.process(&mut l, &mut r);
    assert!(l.iter().any(|v| v.abs() > 0.0001));
    assert_eq!(restored.launch().get("pm"), Some(0.15));
}
