use rove_runtime::{builtins, cartridge::Cartridge, resources};
use rove_sdk::TARGET;

#[test]
fn spectral_cartridge_roundtrip_and_factory_latency() {
    let registry = builtins::registry().expect("registry");
    let package = Cartridge::decode(
        &registry,
        include_str!("../../../cartridges/rove_spectral-1.roveapp"),
    )
    .expect("package");
    let restored = Cartridge::decode(&registry, &package.encode()).expect("roundtrip");
    let caps = resources::capabilities(&restored).expect("caps");
    assert!(caps.audio_input && caps.audio_output);
    assert!(!caps.note_input && !caps.interpreted);
    assert_eq!(caps.controls, 8);
    let mut state = restored.launch();
    state.set("mix", 0.0).expect("mix");
    let mut engine = registry.instantiate(&state).expect("engine");
    engine.prepare(TARGET).expect("prepare");
    for i in 0..9 {
        let (mut l, mut r) = ([0.25; 128], [-0.25; 128]);
        engine.process(&mut l, &mut r);
        assert_eq!(l, [if i < 8 { 0.0 } else { 0.25 }; 128]);
        assert_eq!(r, [if i < 8 { 0.0 } else { -0.25 }; 128]);
    }
    assert_eq!(restored.launch().get("mix"), Some(1.0));
}
