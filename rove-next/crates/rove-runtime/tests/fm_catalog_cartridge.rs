use rove_audio::fm_instrument::{factory, sysex};
use rove_runtime::{builtins, cartridge::Cartridge, fm_app, fm_store::Store};
use std::{fs, path::PathBuf, process::Command};

struct Fixture(PathBuf);

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn catalog_and_factory_publish_exact_independent_cartridges() {
    let dir = Fixture(std::env::temp_dir().join(format!(
        "rove-fm-catalog-cartridge-{}",
        std::process::id()
    )));
    fs::create_dir(&dir.0).expect("directory");
    let root = dir.0.join("library");
    let store = Store::open(&root).expect("store");
    let patch = factory::patch(4).expect("patch");
    let bytes = sysex::encode_bank(&[patch; 32], 0).expect("bank");
    let entry = store.install("bank", &bytes).expect("install");
    let hash = format!("{:016x}", entry.checksum);
    let wrong = format!("{:016x}", entry.checksum ^ 1);
    let output = dir.0.join("catalog.roveapp");
    let factory_output = dir.0.join("factory.roveapp");
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_rove-runtime"))
            .arg("fm")
            .args(args)
            .output()
            .expect("cli")
    };
    let root = root.to_str().expect("path");
    let path = output.to_str().expect("path");
    let library = |hash: &str, index: &str, id: &str| {
        run(&["library", "cartridge", root, "bank", hash, index, id, path])
    };

    assert!(!library(&wrong, "31", "catalog_fm").status.success());
    assert!(!library(&hash, "32", "catalog_fm").status.success());
    assert!(!library(&hash, "31", "../bad").status.success());
    assert!(!output.exists());
    let result = library(&hash, "31", "catalog_fm");
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let original = fs::read_to_string(&output).expect("file");
    assert!(!library(&hash, "31", "catalog_fm").status.success());
    assert_eq!(fs::read_to_string(&output).expect("file"), original);

    let result = run(&[
        "factory",
        "cartridge",
        "4",
        "factory_fm",
        factory_output.to_str().expect("path"),
    ]);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let registry = builtins::registry().expect("registry");
    for (id, path) in [("catalog_fm", output), ("factory_fm", factory_output)] {
        let package = Cartridge::decode(&registry, &fs::read_to_string(path).expect("file"))
            .expect("package");
        assert_eq!(package.id(), id);
        let resolved = fm_app::resolved_patch(&package.launch()).expect("resolve");
        assert_eq!(&resolved.bytes()[..145], &patch.bytes()[..145]);
    }
    assert_eq!(
        store.resolve("bank", entry.checksum, 31).expect("voice"),
        patch
    );
}
