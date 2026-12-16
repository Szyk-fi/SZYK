use rove_runtime::{builtins, cartridge::Cartridge, resources};
use rove_sdk::TARGET;

#[test]
fn chord_motion_clock_gate_duration_and_reset() {
    let registry = builtins::registry().expect("registry");
    let package = Cartridge::decode(
        &registry,
        include_str!("../../../cartridges/rove_chord_motion-1.roveapp"),
    )
    .expect("package");
    let caps = resources::capabilities(&package).expect("caps");
    assert_eq!(caps.signal_inputs, 2);
    assert_eq!(caps.signal_outputs, 4);
    let mut state = package.launch();
    state.set("external", 1.0).expect("external");
    state.set("gate_ms", 1.0).expect("duration");
    let mut engine = registry.instantiate_signal(&state).expect("engine");
    engine.prepare(TARGET).expect("prepare");
    let mut out = [0.0; 4];
    engine.tick(&[1.0, 0.0], &mut out);
    assert_eq!(out, [60.0 / 127.0, 100.0 / 127.0, 1.0, 1.0]);
    for _ in 0..48 {
        engine.tick(&[0.0; 2], &mut out);
    }
    assert_eq!(out[2], 0.0);
    engine.tick(&[1.0, 0.0], &mut out);
    assert_eq!(out[3], 0.0);
    engine.tick(&[0.0; 2], &mut out);
    engine.tick(&[1.0, 0.0], &mut out);
    assert_eq!(out[0], 64.0 / 127.0);
    assert_eq!(out[3], 1.0);
    engine.tick(&[0.0, 1.0], &mut out);
    assert_eq!(out, [0.0; 4]);
}
