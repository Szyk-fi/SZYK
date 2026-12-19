//! A voice-patch cartridge installs, launches in the host and plays, and
//! names its macros itself.
use rove_runtime::{
    app_host::Host, builtins, cartridge_store::Store, patch_app, registry::Registry,
};
use rove_sdk::midi::NoteEvent;

const CARTRIDGE: &str = include_str!("../../../cartridges/rove_analog_blocks-1.roveapp");

fn setup(name: &str) -> (Registry, Store) {
    let registry = builtins::registry().expect("registry");
    let dir = std::env::temp_dir().join(format!("rove-patch-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let store = Store::open(&dir).expect("store");
    let package = rove_runtime::cartridge::Cartridge::decode(&registry, CARTRIDGE).expect("decode");
    store.install(&registry, &package).expect("install");
    (registry, store)
}

const ALL: [&str; 3] = [
    CARTRIDGE,
    include_str!("../../../cartridges/classic_sub-1.roveapp"),
    include_str!("../../../cartridges/feedback_va-1.roveapp"),
];

#[test]
fn patch_cartridges_decode_reencode_and_show_only_the_macros_they_wire() {
    let registry = builtins::registry().expect("registry");
    for text in ALL {
        let package = rove_runtime::cartridge::Cartridge::decode(&registry, text).expect("decode");
        assert_eq!(package.encode(), text);
        assert_eq!(package.engine(), patch_app::ID);
        let mut shown: Vec<String> = package
            .ui()
            .expect("ui")
            .pages()
            .iter()
            .flat_map(|p| p.controls.clone())
            .collect();
        let mut used: Vec<String> = patch_app::macro_labels(&package.launch())
            .into_iter()
            .map(|(k, _)| k.to_owned())
            .collect();
        shown.sort();
        used.sort();
        assert_eq!(shown, used, "{}", package.id());
    }
    // A page listing a slot the patch does not wire is refused.
    let extra = CARTRIDGE.replace("control m0\nend", "control m0\ncontrol m5\nend");
    assert!(rove_runtime::cartridge::Cartridge::decode(&registry, &extra).is_err());
}

#[test]
fn the_blocks_cartridge_plays_in_the_host() {
    let (registry, store) = setup("play");
    let mut host = Host::new().expect("host");
    let id = host
        .launch(&registry, &store, "rove_analog_blocks", 1)
        .expect("launch");
    assert!(host
        .note(
            id,
            NoteEvent::On {
                channel: 0,
                key: 60,
                velocity: 110
            }
        )
        .is_ok());
    let (mut l, mut r) = ([0.0f32; 128], [0.0f32; 128]);
    let mut peak = 0.0f32;
    for _ in 0..40 {
        l.fill(0.0);
        r.fill(0.0);
        host.render(&mut l, &mut r).expect("render");
        peak = l.iter().chain(&r).fold(peak, |p, s| p.max(s.abs()));
    }
    assert!(peak > 0.01, "peak {peak}");
    let labels = patch_app::macro_labels(host.state(id).expect("state"));
    assert_eq!(
        labels,
        vec![
            ("m0", "Gain".to_string()),
            ("m1", "Harmonics".to_string()),
            ("m2", "Timbre".to_string()),
            ("m3", "Morph".to_string()),
        ]
    );
}
