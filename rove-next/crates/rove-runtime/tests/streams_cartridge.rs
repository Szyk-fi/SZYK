use rove_runtime::{builtins, cartridge::Cartridge, resources};
use rove_sdk::TARGET;

#[test]
fn control_flux_has_independent_state_and_optical_memory() {
    let registry = builtins::registry().expect("registry");
    let package = Cartridge::decode(
        &registry,
        include_str!("../../../cartridges/rove_control_flux-1.roveapp"),
    )
    .expect("package");
    let caps = resources::capabilities(&package).expect("caps");
    assert_eq!(caps.signal_inputs, 2);
    assert_eq!(caps.signal_outputs, 2);
    let mut state = package.launch();
    state.set("mode", 1.0).expect("mode");
    state.set("attack", 0.001).expect("attack");
    let mut a = registry.instantiate_signal(&state).expect("engine");
    let mut b = registry.instantiate_signal(&state).expect("engine");
    a.prepare(TARGET).expect("prepare");
    b.prepare(TARGET).expect("prepare");
    let mut out = [0.0; 2];
    for _ in 0..256 {
        a.tick(&[1.0, 0.0], &mut out);
    }
    assert!(out[0] > 0.8);
    a.tick(&[0.0, 0.0], &mut out);
    assert!(out[0] > 0.8);
    b.tick(&[0.0, 0.0], &mut out);
    assert_eq!(out, [0.0; 2]);
    a.tick(&[0.0, 1.0], &mut out);
    assert_eq!(out, [0.0; 2]);
}
