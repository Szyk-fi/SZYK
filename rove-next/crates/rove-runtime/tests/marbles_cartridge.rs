use rove_runtime::{author, builtins, cartridge::Cartridge, resources};
use rove_sdk::TARGET;

#[test]
fn random_motion_outputs_clocked_gates_and_held_cv() {
    let registry = builtins::registry().expect("registry");
    let package = Cartridge::decode(
        &registry,
        include_str!("../../../cartridges/rove_random_motion-1.roveapp"),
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
    assert_eq!(caps.signal_inputs, 2);
    assert_eq!(caps.signal_outputs, 6);
    let mut state = package.launch();
    state.set("external", 1.0).expect("external");
    state.set("deja", 0.5).expect("loop");
    state.set("length", 4.0).expect("length");
    let mut engine = registry.instantiate_signal(&state).expect("engine");
    engine.prepare(TARGET).expect("prepare");
    let mut out = [0.0; 6];
    let mut sequence = [[0.0; 6]; 4];
    for frame in &mut sequence {
        engine.tick(&[1.0, 0.0], &mut out);
        assert_eq!(out[1], 1.0);
        assert_eq!(out[0] + out[2], 1.0);
        *frame = out;
        engine.tick(&[0.0, 0.0], &mut out);
        assert_eq!(&out[..3], &[0.0; 3]);
        assert_eq!(&out[3..], &frame[3..]);
    }
    for frame in sequence {
        engine.tick(&[1.0, 0.0], &mut out);
        assert_eq!(out, frame);
        engine.tick(&[0.0, 0.0], &mut out);
    }
    assert!(
        author::test(&registry, &package)
            .expect("audition")
            .signal_only
    );
}
