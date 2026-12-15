use rove_runtime::{
    builtins,
    cartridge_store::{read_package, Store},
    stream::{Pull, PACKET_BYTES},
    super_synth::plaits_stream::{parse_slots, Session},
};
use std::{fs, path::Path};

#[test]
fn selectable_super_synth_stream_validates_controls_and_routes_independent_layers() {
    let registry = builtins::registry().expect("registry");
    let path = std::env::temp_dir().join(format!("rove-plaits-stream-{}", std::process::id()));
    fs::create_dir(&path).expect("temporary directory");
    let store = Store::open(&path).expect("store");
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../cartridges");
    for id in ["rove_analog", "rove_texture", "rove_morph", "rove_spectral"] {
        let package =
            read_package(&registry, &root.join(format!("{id}-1.roveapp"))).expect("package");
        store.install(&registry, &package).expect("install");
    }
    assert_eq!(parse_slots("8,8").expect("slots"), vec![8, 8]);
    for bad in ["", "24", "1,", "1,2,3,4", "1,-1"] {
        assert!(parse_slots(bad).is_err());
    }
    let mut session = Session::new(&registry, &store, &[8, 8]).expect("session");
    assert_eq!(
        session.host().performance_routes().collect::<Vec<_>>(),
        vec![(0, true), (1, false)]
    );
    let before = session.host().state(0).expect("layer").get("harmonics");
    for bad in [
        "block - 0.harmonics=0.1 1.enabled=0.5",
        "block - 0.harmonics=0.1 99.gain=0.5",
        "block - 0.harmonics=0.1 00.harmonics=0.2",
        "block - 0.harmonics=0.1 0.harmonics=0.2",
    ] {
        assert!(session.command(bad).is_err());
        assert_eq!(
            session.host().state(0).expect("layer").get("harmonics"),
            before
        );
    }
    session
        .command("block 60:100 0.harmonics=0.1 1.harmonics=0.9 1.enabled=1")
        .expect("play");
    assert_eq!(
        session.host().performance_routes().collect::<Vec<_>>(),
        vec![(0, true), (1, true)]
    );
    assert_ne!(
        session.host().state(0).expect("layer").get("harmonics"),
        session.host().state(1).expect("layer").get("harmonics")
    );
    let mut packet = [0; PACKET_BYTES];
    let mut peak = 0.0_f32;
    for _ in 0..16 {
        session.render(&mut packet).expect("render");
        assert_eq!(&packet[..4], b"ROV1");
        for sample in packet[4..].as_chunks::<4>().0 {
            let value = f32::from_le_bytes(*sample);
            assert!(value.is_finite());
            peak = peak.max(value.abs());
        }
    }
    assert!(peak > 0.0);
    session
        .command("block - 0.enabled=0 1.enabled=0")
        .expect("release");
    assert!(session
        .host()
        .performance_routes()
        .all(|(_, enabled)| !enabled));
    drop(session);
    fs::remove_dir_all(path).expect("cleanup");
}
