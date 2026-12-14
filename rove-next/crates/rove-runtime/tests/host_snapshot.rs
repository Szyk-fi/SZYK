use rove_runtime::{
    app_host::{snapshot, Host},
    builtins,
    cartridge::Cartridge,
    cartridge_store::Store,
};
use std::fs;

#[test]
fn full_host_recovery_preserves_ids_settings_focus_mixer_and_suspension() {
    let dir = std::env::temp_dir().join(format!("rove-host-snapshot-{}", std::process::id()));
    fs::create_dir(&dir).expect("directory");
    let registry = builtins::registry().expect("registry");
    let store = Store::open(&dir).expect("store");
    for text in [
        include_str!("../../../cartridges/reference_poly.roveapp"),
        include_str!("../../../cartridges/stereo_memory.roveapp"),
    ] {
        store
            .install(
                &registry,
                &Cartridge::decode(&registry, text).expect("package"),
            )
            .expect("install");
    }
    let mut host = Host::new().expect("host");
    let a = host
        .launch(&registry, &store, "reference_poly", 1)
        .expect("a");
    let removed = host
        .launch(&registry, &store, "reference_poly", 1)
        .expect("removed");
    let b = host
        .launch(&registry, &store, "stereo_memory", 1)
        .expect("b");
    host.close(removed).expect("close");
    host.set(&registry, a, "gain", 0.25).expect("set");
    host.strip(a, 0.6, false, true).expect("strip");
    host.suspend(b).expect("suspend");
    host.show(a).expect("focus");
    host.master(0.7).expect("master");
    let text = snapshot::encode(&host).expect("encode");
    let path = dir.join("session.rovehost");
    snapshot::save_new(&host, &path).expect("save");
    assert!(snapshot::save_new(&host, &path).is_err());
    let mut restored = snapshot::load(&registry, &store, &path).expect("restore");
    assert_eq!(snapshot::encode(&restored).expect("encode"), text);
    assert_eq!(restored.focus(), Some(a));
    assert_eq!(restored.state(a).expect("a").get("gain"), Some(0.25));
    assert!(!restored.instances().find(|row| row.0 == b).expect("b").2);
    assert_eq!(
        restored
            .launch(&registry, &store, "reference_poly", 1)
            .expect("next"),
        b + 1
    );
    for invalid in [
        text.replace("master 0.7", "master NaN"),
        text.replace("focus 0", "focus 99"),
        format!("{text}extra"),
    ] {
        assert!(snapshot::decode(&registry, &store, &invalid).is_err());
    }
    store.remove(&registry, "stereo_memory", 1).expect("remove");
    assert!(snapshot::decode(&registry, &store, &text).is_err());
    fs::remove_dir_all(dir).expect("cleanup");
}
