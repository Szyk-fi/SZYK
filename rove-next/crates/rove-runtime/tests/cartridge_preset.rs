use rove_runtime::{
    builtins, cartridge::Cartridge, cartridge_preset as presets, cartridge_store::Store,
};
use std::{
    fs,
    path::PathBuf,
    process::Command,
    sync::atomic::{AtomicU64, Ordering},
};
static TEMP: AtomicU64 = AtomicU64::new(0);
struct Dir(PathBuf);
impl Dir {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "rove-user-preset-{}-{}",
            std::process::id(),
            TEMP.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).expect("directory");
        Self(path)
    }
}
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn scoped_preset_round_trip_does_not_change_factory_and_rejects_wrong_release() {
    let registry = builtins::registry().expect("registry");
    let package = Cartridge::decode(
        &registry,
        include_str!("../../../cartridges/stereo_delay.roveapp"),
    )
    .expect("package");
    let state =
        presets::from_controls(&package, &[("time_ms", 0.5), ("mix", 0.75)]).expect("state");
    let text = presets::encode(&package, &state).expect("encode");
    let loaded = presets::decode(&registry, &package, &text).expect("load");
    assert_eq!(
        loaded.values().collect::<Vec<_>>(),
        state.values().collect::<Vec<_>>()
    );
    assert_eq!(package.launch().get("mix"), Some(0.5));
    let other =
        Cartridge::new("other", 1, "Other", package.icon(), package.launch()).expect("package");
    let newer = Cartridge::new(package.id(), 2, "Newer", package.icon(), package.launch())
        .expect("package");
    assert!(matches!(
        presets::decode(&registry, &other, &text),
        Err(presets::Error::Incompatible)
    ));
    assert!(matches!(
        presets::decode(&registry, &newer, &text),
        Err(presets::Error::Incompatible)
    ));
    assert!(presets::decode(&registry, &package, &text.replace("mix=0.75", "mix=NaN")).is_err());
    assert!(presets::from_controls(&package, &[("mix", 0.1), ("mix", 0.2)]).is_err());
    assert!(presets::from_controls(&package, &[("nope", 0.1)]).is_err());
}

#[test]
fn preset_cli_saves_and_loads_create_only_without_touching_installed_release() {
    let dir = Dir::new();
    let registry = builtins::registry().expect("registry");
    let store = Store::open(&dir.0).expect("store");
    let package = Cartridge::decode(
        &registry,
        include_str!("../../../cartridges/reference_poly.roveapp"),
    )
    .expect("package");
    store.install(&registry, &package).expect("install");
    let root = dir.0.to_str().expect("path");
    let path = dir.0.join("quiet.rovepreset");
    let file = path.to_str().expect("path");
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_rove-runtime"))
            .args(args)
            .output()
            .expect("command")
    };
    let save = [
        "preview",
        "save-preset",
        root,
        package.id(),
        "1",
        file,
        "gain=0.25",
    ];
    assert!(run(&save).status.success());
    let saved = fs::read(&path).expect("file");
    assert!(!run(&save).status.success());
    assert_eq!(fs::read(&path).expect("file"), saved);
    let result = run(&["preview", "load-preset", root, package.id(), "1", file]);
    assert!(result.status.success());
    let rows = String::from_utf8(result.stdout).expect("UTF8");
    assert!(rows.starts_with("domain\taudio\ncontrol\tgain\t"));
    assert!(rows.contains("\t0.25\t0.25\t"));
    assert_eq!(
        store
            .get(&registry, package.id(), 1)
            .expect("original")
            .launch()
            .get("gain"),
        Some(0.5)
    );
    fs::write(&path, "broken").expect("corrupt");
    assert!(
        !run(&["preview", "load-preset", root, package.id(), "1", file])
            .status
            .success()
    );
}
