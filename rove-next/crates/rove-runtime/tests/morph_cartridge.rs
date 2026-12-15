use rove_runtime::{builtins, cartridge::Cartridge, resources};
use rove_sdk::TARGET;

#[test]
fn morph_cartridge_roundtrip_and_internal_carrier_factory() {
    let registry = builtins::registry().expect("registry");
    let package = Cartridge::decode(
        &registry,
        include_str!("../../../cartridges/rove_morph-1.roveapp"),
    )
    .expect("package");
    let restored = Cartridge::decode(&registry, &package.encode()).expect("roundtrip");
    let caps = resources::capabilities(&restored).expect("capabilities");
    assert!(caps.audio_input && caps.audio_output);
    assert!(!caps.note_input && !caps.interpreted);
    assert_eq!(caps.controls, 8);
    let mut state = restored.launch();
    state.set("mix", 0.0).expect("mix");
    state.set("gain", 1.0).expect("gain");
    let mut engine = registry.instantiate(&state).expect("engine");
    engine.prepare(TARGET).expect("prepare");
    let (mut l, mut r) = ([0.25; 128], [-0.25; 128]);
    engine.process(&mut l, &mut r);
    assert_eq!(l, [0.25; 128]);
    assert_eq!(r, [-0.25; 128]);
    assert_eq!(restored.launch().get("mix"), Some(0.5));
}
