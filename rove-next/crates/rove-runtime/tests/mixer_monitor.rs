use rove_runtime::{
    app_host::{snapshot, Hear, Host},
    builtins,
    cartridge::Cartridge,
    cartridge_store::Store,
};
use rove_sdk::{midi::NoteEvent, TARGET};
use std::fs;

#[test]
fn monitor_modes_change_master_only_and_persist_without_losing_faders() {
    let path = std::env::temp_dir().join(format!("rove-monitor-{}", std::process::id()));
    fs::create_dir(&path).expect("directory");
    let registry = builtins::registry().expect("registry");
    let store = Store::open(&path).expect("store");
    for text in [
        include_str!("../../../cartridges/reference_poly.roveapp"),
        include_str!("../../../cartridges/stereo_memory.roveapp"),
    ] {
        let package = Cartridge::decode(&registry, text).expect("package");
        store.install(&registry, &package).expect("install");
    }
    let mut host = Host::new().expect("host");
    let synth = host
        .launch(&registry, &store, "reference_poly", 1)
        .expect("synth");
    let effect = host
        .launch(&registry, &store, "stereo_memory", 1)
        .expect("effect");
    host.set(&registry, effect, "p0", 0.0).expect("no feedback");
    host.strip(synth, 0.7, false, false).expect("fader");
    host.monitor(synth, false, Hear::Processed)
        .expect("fx only");
    host.connect_audio(synth, effect).expect("connect");
    assert!(host.monitor(synth, true, Hear::Dry).is_err());
    let saved = snapshot::encode(&host).expect("snapshot");
    assert!(saved.starts_with("ROVE-HOST 4\n"));
    let render = |hear| {
        let mut h = snapshot::decode(&registry, &store, &saved).expect("restore");
        h.monitor(effect, true, hear).expect("hear");
        h.note(
            synth,
            NoteEvent::On {
                channel: 0,
                key: 69,
                velocity: 127,
            },
        )
        .expect("note");
        let (mut l, mut r) = ([0.0; TARGET.max_frames], [0.0; TARGET.max_frames]);
        h.render(&mut l, &mut r).expect("render");
        l
    };
    let wet = render(Hear::Processed);
    let dry = render(Hear::Dry);
    let both = render(Hear::Both);
    assert!(dry.iter().any(|v| v.abs() > 0.001));
    for ((wet, dry), both) in wet.into_iter().zip(dry).zip(both) {
        assert!((wet * 2.0 - dry).abs() < 0.00001);
        assert!((wet + dry - both).abs() < 0.00001);
    }
    host.monitor(effect, true, Hear::Both).expect("both");
    let saved = snapshot::encode(&host).expect("snapshot");
    let restored = snapshot::decode(&registry, &store, &saved).expect("restore");
    assert_eq!(
        restored.monitors().collect::<Vec<_>>(),
        vec![(synth, false, Hear::Processed), (effect, true, Hear::Both)]
    );
    assert_eq!(
        restored
            .instances()
            .find(|r| r.0 == synth)
            .expect("synth")
            .3,
        0.7
    );
    let bad = saved.replace("monitor 0 0 processed\n", "monitor 0 0 dry\n");
    assert!(snapshot::decode(&registry, &store, &bad).is_err());
    let duplicate = format!(
        "{}monitor 0 0 processed\nend\n",
        saved.strip_suffix("end\n").expect("end")
    );
    assert!(snapshot::decode(&registry, &store, &duplicate).is_err());
    fs::remove_dir_all(path).expect("cleanup");
}
