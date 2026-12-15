use rove_runtime::{builtins, cartridge::Cartridge, resources};
use rove_sdk::TARGET;

#[test]
fn texture_package_and_live_factory_controls() {
    let registry = builtins::registry().expect("registry");
    let package = Cartridge::decode(
        &registry,
        include_str!("../../../cartridges/rove_texture-1.roveapp"),
    )
    .expect("package");
    let restored = Cartridge::decode(&registry, &package.encode()).expect("roundtrip");
    let caps = resources::capabilities(&restored).expect("capabilities");
    assert!(caps.audio_input && caps.audio_output);
    assert!(!caps.note_input && !caps.interpreted);
    assert_eq!(caps.controls, 8);
    let mut state = restored.launch();
    state.set("mix", 0.0).expect("mix");
    state.set("size", 20.0).expect("size");
    let mut processor = registry.instantiate(&state).expect("factory");
    processor.prepare(TARGET).expect("prepare");
    let (mut l, mut r) = ([0.2; 128], [-0.3; 128]);
    processor.process(&mut l, &mut r);
    assert_eq!(l, [0.2; 128]);
    assert_eq!(r, [-0.3; 128]);
    assert!(processor.set_parameter(0, 0.5));
    assert!(processor.set_parameter(7, 1.0));
    assert!(!processor.set_parameter(5, 1.0));
    assert_eq!(restored.launch().get("mix"), Some(0.5));
}
