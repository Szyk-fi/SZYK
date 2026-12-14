use rove_runtime::{
    builtins,
    cartridge::{Cartridge, Error as PackageError, Icon},
    cartridge_store::{read_package, Error, Store},
    registry::Registry,
};
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

const EXAMPLES: [&str; 4] = [
    include_str!("../../../cartridges/reference_poly.roveapp"),
    include_str!("../../../cartridges/adsr.roveapp"),
    include_str!("../../../cartridges/stereo_delay.roveapp"),
    include_str!("../../../cartridges/stereo_reverb.roveapp"),
];

static TEMP: AtomicU64 = AtomicU64::new(0);
struct TestDir(PathBuf);

impl TestDir {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "rove-cartridge-test-{}-{}",
            std::process::id(),
            TEMP.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).expect("directory");
        Self(path)
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn example(registry: &Registry) -> Cartridge {
    Cartridge::decode(registry, EXAMPLES[0]).expect("cartridge")
}

#[test]
fn all_four_packages_launch_independently_prepared_processors() {
    let registry = builtins::registry().expect("registry");
    for text in EXAMPLES {
        let package = Cartridge::decode(&registry, text).expect("package");
        assert_eq!(
            Cartridge::decode(&registry, &package.encode())
                .expect("round trip")
                .id(),
            package.id()
        );
        let a = package.launch();
        let mut b = package.launch();
        let p = a.descriptor().controls[0].parameter;
        b.set(p.id, p.min).expect("control");
        assert_eq!(a.get(p.id), Some(p.default));
        assert_eq!(package.launch().get(p.id), Some(p.default));
        if a.signal_ports().is_some() {
            registry
                .instantiate_signal(&a)
                .expect("signal")
                .prepare(rove_sdk::TARGET)
                .expect("prepare");
        } else {
            registry
                .instantiate(&a)
                .expect("audio")
                .prepare(rove_sdk::TARGET)
                .expect("prepare");
        }
    }
}

#[test]
fn invalid_packages_cannot_declare_paths_code_or_unknown_engines() {
    let registry = builtins::registry().expect("registry");
    let text = EXAMPLES[0];
    for invalid in [
        text.replace("id reference_poly", "id ../system"),
        text.replace("host 1", "host 2"),
        text.replace("release 1", "release 0"),
        text.replace("mode builtin", "mode native"),
        text.replace("icon synth", "icon ../icon.svg"),
        text.replace("reference_poly 1", "unknown 1"),
        text.replace("gain=0.5", "gain=NaN"),
        text.replace("gain=0.5", "gain=3"),
        format!("{text}exec=payload\n"),
    ] {
        assert!(Cartridge::decode(&registry, &invalid).is_err());
    }
    assert!(matches!(
        Cartridge::decode(&registry, &"x".repeat(65537)),
        Err(PackageError::TooLarge)
    ));
}

#[test]
fn install_versions_remove_and_reopen_without_changing_engine_registry() {
    let registry = builtins::registry().expect("registry");
    let engines = registry.descriptors().map(|d| d.id).collect::<Vec<_>>();
    let dir = TestDir::new();
    let store = Store::open(&dir.0).expect("store");
    let first = example(&registry);
    store.install(&registry, &first).expect("install");
    assert!(matches!(
        store.install(&registry, &first),
        Err(Error::AlreadyInstalled)
    ));
    let second = Cartridge::new(
        first.id(),
        2,
        "Reference Poly II",
        Icon::Synth,
        first.launch(),
    )
    .expect("update");
    store.install(&registry, &second).expect("second release");
    let store = Store::open(&dir.0).expect("reopen");
    let releases = store.list(&registry).expect("list");
    assert_eq!(
        releases.iter().map(Cartridge::release).collect::<Vec<_>>(),
        [1, 2]
    );
    assert_eq!(
        store.get(&registry, first.id(), 1).expect("old").title(),
        first.title()
    );
    store.remove(&registry, first.id(), 2).expect("remove");
    assert_eq!(store.list(&registry).expect("list").len(), 1);
    assert_eq!(
        registry.descriptors().map(|d| d.id).collect::<Vec<_>>(),
        engines
    );
    assert!(store.get(&registry, "../outside", 1).is_err());
    assert_eq!(fs::read_dir(&dir.0).expect("files").count(), 1);
}

#[test]
fn mismatched_filename_and_oversized_import_are_rejected() {
    let registry = builtins::registry().expect("registry");
    let dir = TestDir::new();
    let store = Store::open(&dir.0).expect("store");
    let wrong = dir.0.join("wrong-1.roveapp");
    fs::write(&wrong, EXAMPLES[0]).expect("write");
    assert!(matches!(
        store.list(&registry),
        Err(Error::IdentityMismatch)
    ));
    assert!(matches!(
        store.get(&registry, "wrong", 1),
        Err(Error::IdentityMismatch)
    ));
    fs::remove_file(wrong).expect("remove");
    let large = dir.0.join("large.rov");
    fs::File::create(&large)
        .expect("file")
        .set_len(65537)
        .expect("size");
    assert!(matches!(
        read_package(&registry, &large),
        Err(Error::Package(PackageError::TooLarge))
    ));
}

#[cfg(unix)]
#[test]
fn symlink_import_and_install_destination_are_not_followed() {
    use std::os::unix::fs::symlink;
    let registry = builtins::registry().expect("registry");
    let dir = TestDir::new();
    let store = Store::open(&dir.0).expect("store");
    let target = dir.0.join("unrelated");
    fs::write(&target, "untouched").expect("write");
    let link = dir.0.join("reference_poly-1.roveapp");
    symlink(&target, &link).expect("link");
    assert!(matches!(
        read_package(&registry, &link),
        Err(Error::InvalidPath)
    ));
    assert!(matches!(
        store.install(&registry, &example(&registry)),
        Err(Error::AlreadyInstalled)
    ));
    assert!(store.remove(&registry, "reference_poly", 1).is_err());
    assert_eq!(fs::read_to_string(target).expect("read"), "untouched");
}
