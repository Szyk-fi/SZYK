use rove_runtime::{builtins, cartridge::Cartridge, resources};
use rove_sdk::TARGET;

#[test]
fn classic_tide_ad_freeze_and_release() {
    let registry = builtins::registry().expect("registry");
    let package = Cartridge::decode(
        &registry,
        include_str!("../../../cartridges/rove_classic_tide-1.roveapp"),
    )
    .expect("package");
    let caps = resources::capabilities(&package).expect("caps");
    assert_eq!(caps.signal_inputs, 3);
    assert_eq!(caps.signal_outputs, 4);
    let mut state = package.launch();
    state.set("rate", 100.0).expect("rate");
    state.set("mode", 0.0).expect("mode");
    let mut engine = registry.instantiate_signal(&state).expect("engine");
    engine.prepare(TARGET).expect("prepare");
    let mut out = [0.0; 4];
    engine.tick(&[1.0, 0.0, 0.0], &mut out);
    for _ in 0..100 {
        engine.tick(&[0.0; 3], &mut out);
    }
    assert!(out[0] > 0.0);
    let held = out;
    for _ in 0..50 {
        engine.tick(&[0.0, 1.0, 0.0], &mut out);
        assert_eq!(out, held);
    }
    let mut completions = 0;
    for _ in 0..600 {
        engine.tick(&[0.0; 3], &mut out);
        completions += u32::from(out[3] == 1.0);
    }
    assert_eq!(completions, 1);
    assert_eq!(out, [0.0, 0.0, 1.0, 0.0]);
}
