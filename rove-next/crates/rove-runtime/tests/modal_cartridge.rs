use rove_runtime::{builtins, cartridge::Cartridge, preset, resources};
use rove_sdk::{midi::NoteEvent, TARGET};

const PACKAGE: &str = include_str!("../../../cartridges/rove_modal-1.roveapp");

#[test]
fn cartridge_schema_roundtrip_and_independent_state() {
    let registry = builtins::registry().expect("registry");
    let package = Cartridge::decode(&registry, PACKAGE).expect("package");
    assert_eq!(package.id(), "rove_modal");
    assert_eq!(package.release(), 1);
    let restored = Cartridge::decode(&registry, &package.encode()).expect("roundtrip");
    assert_eq!(restored.engine(), "modal_instrument");
    let capabilities = resources::capabilities(&restored).expect("capabilities");
    assert!(capabilities.note_input && capabilities.audio_output);
    assert!(!capabilities.audio_input && !capabilities.interpreted);
    assert_eq!(capabilities.controls, 4);
    let mut state = restored.launch();
    state.set("model", 2.0).expect("model");
    state.set("brightness", 0.25).expect("brightness");
    let recovered = preset::decode(&registry, &preset::encode(&state)).expect("preset");
    assert_eq!(recovered.get("model"), Some(2.0));
    assert_eq!(recovered.get("brightness"), Some(0.25));
    assert_eq!(restored.launch().get("model"), Some(0.0));
    assert!(state.set("model", 3.0).is_err());
    assert!(state.set("brightness", f32::NAN).is_err());
}

#[test]
fn registered_factory_renders_midi_and_live_model_changes() {
    let registry = builtins::registry().expect("registry");
    let package = Cartridge::decode(&registry, PACKAGE).expect("package");
    let mut a = registry.instantiate(&package.launch()).expect("engine");
    let mut b = registry.instantiate(&package.launch()).expect("engine");
    a.prepare(TARGET).expect("prepare");
    b.prepare(TARGET).expect("prepare");
    let note = NoteEvent::On {
        channel: 0,
        key: 69,
        velocity: 127,
    };
    assert!(a.note(note));
    assert!(b.note(note));
    assert!(a.set_parameter(3, 2.0));
    assert!(!a.set_parameter(3, 3.0));
    assert!(!a.supports_modulation(3));
    assert!(a.supports_modulation(1));
    let (mut l, mut r, mut x, mut y) = ([0.0; 128], [0.0; 128], [0.0; 128], [0.0; 128]);
    a.process(&mut l, &mut r);
    b.process(&mut x, &mut y);
    assert_eq!(l, x);
    assert_eq!(r, y);
    assert!(l.iter().any(|v| v.abs() > 0.0001));
    let next = NoteEvent::On {
        channel: 0,
        key: 72,
        velocity: 100,
    };
    assert!(a.note(next));
    assert!(b.note(next));
    l.fill(0.0);
    r.fill(0.0);
    x.fill(0.0);
    y.fill(0.0);
    a.process(&mut l, &mut r);
    b.process(&mut x, &mut y);
    assert_ne!(l, x);
}
