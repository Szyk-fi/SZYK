use rove_runtime::{
    builtins,
    cartridge_store::{read_package, Store},
    super_synth::plaits::{build, SLOTS},
};
use std::{
    collections::BTreeSet,
    fs,
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
};

static NEXT: AtomicU64 = AtomicU64::new(0);

#[test]
fn every_plaits_slot_maps_to_a_shipped_note_instrument() {
    let registry = builtins::registry().expect("registry");
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../cartridges");
    let mut ids = BTreeSet::new();
    for slot in SLOTS {
        assert!(ids.insert(slot.engine));
        let path = root.join(format!("{}-1.roveapp", slot.package));
        let package = read_package(&registry, &path).expect("package");
        assert_eq!(package.engine(), slot.engine);
        assert!(package.launch().descriptor().note_input);
    }
    assert_eq!(ids.len(), 24);
}

#[test]
fn selected_layers_use_existing_fx_and_independent_performance_routes() {
    let registry = builtins::registry().expect("registry");
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../cartridges");
    let path = std::env::temp_dir().join(format!(
        "rove-plaits-workspace-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir(&path).expect("directory");
    let store = Store::open(&path).expect("store");
    for id in [
        "rove_analog",
        "rove_texture",
        "rove_morph",
        "rove_spectral",
    ] {
        let package = read_package(&registry, &root.join(format!("{id}-1.roveapp")))
            .expect("package");
        store.install(&registry, &package).expect("install");
    }
    assert!(build(&registry, &store, &[]).is_err());
    assert!(build(&registry, &store, &[24]).is_err());
    assert!(build(&registry, &store, &[15]).is_err());
    let mut host = build(&registry, &store, &[8, 8]).expect("workspace");
    assert_eq!(host.instances().count(), 5);
    assert_eq!(host.audio_patches().count(), 4);
    assert_eq!(
        host.performance_routes().filter(|(_, enabled)| *enabled).count(),
        1
    );
    host.set(&registry, 0, "harmonics", 0.1).expect("control");
    assert_ne!(
        host.state(0).expect("first").get("harmonics"),
        host.state(1).expect("second").get("harmonics")
    );
    host.performance_target(1, true).expect("enable");
    let mut notes = [0; 128];
    notes[60] = 100;
    host.performance_notes(notes).expect("notes");
    let mut peak = 0.0_f32;
    for _ in 0..128 {
        let (mut l, mut r) = ([0.0; 128], [0.0; 128]);
        host.render(&mut l, &mut r).expect("render");
        assert!(l.iter().chain(&r).all(|s| s.is_finite()));
        peak = l.iter().chain(&r).fold(peak, |p, s| p.max(s.abs()));
    }
    assert!(peak > 0.0);
    host.performance_clear().expect("clear");
    drop(host);
    fs::remove_dir_all(path).expect("cleanup");
}
