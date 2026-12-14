use rove_audio::fm_instrument::{factory, sysex};
use rove_runtime::fm_store::{Error, Store};
use std::fs;

#[test]
fn immutable_library_search_and_identity() {
    let dir = std::env::temp_dir().join(format!("rove-fm-store-{}", std::process::id()));
    fs::create_dir(&dir).expect("directory");
    let store = Store::open(&dir).expect("store");
    let patch = factory::patch(0).expect("patch");
    let bytes = sysex::encode_single(&patch, 0).expect("encode");
    let entry = store.install("glass", &bytes).expect("install");
    assert_eq!(entry.voices, 1);
    assert_eq!(store.list().expect("list"), vec![entry.clone()]);
    assert_eq!(store.search("GLASS").expect("search").len(), 1);
    assert!(store.search("other").expect("search").is_empty());
    assert_eq!(
        store.resolve("glass", entry.checksum, 0).expect("resolve"),
        patch
    );
    assert!(matches!(
        store.resolve("glass", entry.checksum ^ 1, 0),
        Err(Error::Identity)
    ));
    assert!(matches!(
        store.resolve("glass", entry.checksum, 1),
        Err(Error::Index)
    ));
    assert!(matches!(store.install("glass", &bytes), Err(Error::Exists)));
    assert!(matches!(
        store.install("../escape", &bytes),
        Err(Error::InvalidPath)
    ));
    assert!(matches!(
        store.install("broken", &[0; 163]),
        Err(Error::InvalidPatch)
    ));
    let bank = sysex::encode_bank(&[patch; 32], 0).expect("bank");
    let bank = store.install("bank", &bank).expect("install bank");
    assert_eq!(bank.voices, 32);
    assert_eq!(store.search("glass").expect("search").len(), 33);
    assert_eq!(
        store.resolve("bank", bank.checksum, 31).expect("resolve"),
        patch
    );
    fs::remove_dir_all(dir).expect("cleanup");
}
