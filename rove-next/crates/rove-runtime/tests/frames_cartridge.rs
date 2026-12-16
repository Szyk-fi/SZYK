use rove_runtime::{author, builtins, cartridge::Cartridge, resources};
use rove_sdk::TARGET;

#[test]
fn frame_morph_roundtrip_and_cv_interpolation() {
    let registry = builtins::registry().expect("registry");
    let package = Cartridge::decode(
        &registry,
        include_str!("../../../cartridges/rove_frame_morph-1.roveapp"),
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
    assert_eq!(caps.signal_inputs, 1);
    assert_eq!(caps.signal_outputs, 4);
    assert_eq!(caps.controls, 46);
    let state = package.launch();
    let mut engine = registry.instantiate_signal(&state).expect("engine");
    engine.prepare(TARGET).expect("prepare");
    let mut out = [0.0; 4];
    engine.tick(&[0.0], &mut out);
    assert_eq!(out, [1.0, 0.0, 0.0, 0.0]);
    engine.tick(&[1.0], &mut out);
    assert_eq!(out, [0.0, 0.0, 0.0, 1.0]);
    assert!(engine.set_control(0, 0.16666667));
    engine.tick(&[0.0], &mut out);
    assert!((out[0] - 0.5).abs() < 0.001);
    assert!((out[1] - 0.5).abs() < 0.001);
    assert!(
        author::test(&registry, &package)
            .expect("audition")
            .signal_only
    );
}
