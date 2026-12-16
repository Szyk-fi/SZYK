use rove_runtime::{builtins, cartridge::Cartridge, resources};
use rove_sdk::TARGET;

#[test]
fn new_open_dsp_cartridges_roundtrip_and_expose_real_ports() {
    let registry = builtins::registry().expect("registry");
    for source in [
        include_str!("../../../cartridges/rove_digital_texture-1.roveapp"),
        include_str!("../../../cartridges/rove_hold_lab-1.roveapp"),
    ] {
        let package = Cartridge::decode(&registry, source).expect("package");
        let text = package.encode();
        assert_eq!(
            Cartridge::decode(&registry, &text)
                .expect("roundtrip")
                .encode(),
            text
        );
        let state = package.launch();
        assert!(resources::native_buffer_bytes(&state) > 0);
        let caps = resources::capabilities(&package).expect("caps");
        if caps.audio_input {
            let mut effect = registry.instantiate(&state).expect("effect");
            effect.prepare(TARGET).expect("prepare");
            let (mut l, mut r) = ([0.5; 128], [-0.5; 128]);
            effect.process(&mut l, &mut r);
            assert!(l.iter().chain(&r).all(|s| s.is_finite()));
            assert_ne!(l, [0.5; 128]);
        } else {
            assert_eq!(caps.signal_inputs, 3);
            assert_eq!(caps.signal_outputs, 4);
            let mut engine = registry.instantiate_signal(&state).expect("engine");
            engine.prepare(TARGET).expect("prepare");
            let mut out = [0.0; 4];
            engine.tick(&[0.25, 1.0, 0.0], &mut out);
            assert_eq!(out[0], 0.25);
            assert!(out[2] > 0.0 && out[2] < 0.25);
            engine.tick(&[0.75, 1.0, 0.0], &mut out);
            assert_eq!(out[0], 0.25);
            assert_eq!(out[1], 0.75);
            assert_eq!(out[3], 0.75);
            engine.tick(&[0.0, 0.0, 1.0], &mut out);
            assert_eq!(out, [0.0; 4]);
        }
    }
}
