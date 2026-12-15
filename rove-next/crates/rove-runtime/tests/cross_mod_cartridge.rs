use rove_runtime::{author, builtins, cartridge::Cartridge, resources};
use rove_sdk::TARGET;

#[test]
fn cross_mod_roundtrip_and_audition() {
    let registry = builtins::registry().expect("registry");
    let package = Cartridge::decode(
        &registry,
        include_str!("../../../cartridges/rove_cross_mod-1.roveapp"),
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
    assert!(caps.audio_input && caps.audio_output);
    assert_eq!(caps.controls, 8);
    let state = package.launch();
    assert!(resources::native_buffer_bytes(&state) > 0);
    let mut engine = registry.instantiate(&state).expect("engine");
    engine.prepare(TARGET).expect("prepare");
    let (mut l, mut r) = ([0.2; 128], [-0.3; 128]);
    engine.process(&mut l, &mut r);
    assert!(l.iter().chain(&r).all(|s| s.is_finite()));
    assert_ne!(l, [0.2; 128]);
    assert_eq!(
        author::test(&registry, &package).expect("audition").frames,
        96_000
    );
}
