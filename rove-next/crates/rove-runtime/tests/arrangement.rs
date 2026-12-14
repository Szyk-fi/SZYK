use rove_runtime::{
    arrangement::Arrangement,
    arrangement_file, builtins,
    cartridge::Cartridge,
    cartridge_store::Store,
    patch::ModPatch,
    project::Connection,
    rack::Rack,
    registry::Registry,
    stream::{Pull, PACKET_BYTES},
};
use std::{
    fs,
    path::PathBuf,
    process::Command,
    sync::atomic::{AtomicU64, Ordering},
};
static TEMP: AtomicU64 = AtomicU64::new(0);
struct Fixture {
    path: PathBuf,
    registry: Registry,
    store: Store,
}
impl Fixture {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "rove-arrangement-{}-{}",
            std::process::id(),
            TEMP.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).expect("directory");
        let registry = builtins::registry().expect("registry");
        let store = Store::open(&path).expect("store");
        for text in [
            include_str!("../../../cartridges/reference_poly.roveapp"),
            include_str!("../../../cartridges/adsr.roveapp"),
            include_str!("../../../cartridges/stereo_delay.roveapp"),
            include_str!("../../../cartridges/stereo_reverb.roveapp"),
        ] {
            store
                .install(
                    &registry,
                    &Cartridge::decode(&registry, text).expect("package"),
                )
                .expect("install");
        }
        Self {
            path,
            registry,
            store,
        }
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

#[test]
fn restored_arrangement_reproduces_audio_with_sparse_ids_and_duplicate_packages() {
    let f = Fixture::new();
    let mut a = Arrangement::default();
    let mut add = |name| a.add(&f.registry, &f.store, name, 1).expect("add");
    let discarded = add("stereo_delay");
    let synth = add("reference_poly");
    let env = add("adsr");
    let second = add("reference_poly");
    let output = add("stereo_reverb");
    a.remove(discarded).expect("remove");
    a.set_control(synth, "gain", 0.0).expect("gain");
    a.set_control(second, "gain", 0.25).expect("gain");
    a.set_control(env, "attack", 0.0).expect("attack");
    a.connect_modulation(ModPatch {
        from: env,
        output: "envelope".into(),
        to: synth,
        control: "gain".into(),
        depth: 1.0,
    })
    .expect("mod");
    for from in [synth, second] {
        a.connect_audio(Connection {
            from,
            to: output,
            delayed: false,
        })
        .expect("audio");
    }
    a.set_output(output).expect("output");
    let path = f.path.join("patch.rovearr");
    arrangement_file::save_new(&f.registry, &f.store, &a, &path).expect("save");
    assert!(arrangement_file::save_new(&f.registry, &f.store, &a, &path).is_err());
    let restored = arrangement_file::load(&f.registry, &f.store, &path).expect("load");
    assert_eq!(
        a.encode().expect("encode"),
        restored.encode().expect("encode")
    );
    let mut before = Rack::from_project(&f.registry, a.project().clone()).expect("rack");
    let mut after = Rack::from_project(&f.registry, restored.project().clone()).expect("rack");
    let mut x = [0; PACKET_BYTES];
    let mut y = [0; PACKET_BYTES];
    for cmd in ["block 69:127", "block 69:127 3.gain=0.1", "block -"] {
        before.command(cmd).expect("command");
        after.command(cmd).expect("command");
        before.render(&mut x).expect("render");
        after.render(&mut y).expect("render");
        assert_eq!(x, y);
    }
    assert!(x[4..].iter().any(|&v| v != 0));
    let text = a.encode().expect("text");
    assert!(Arrangement::decode(
        &f.registry,
        &f.store,
        &text.replace("package 1 reference_poly 1", "package 1 reference_poly 2")
    )
    .is_err());
    assert!(Arrangement::decode(
        &f.registry,
        &f.store,
        &text.replace("package 1 reference_poly 1", "package 1 adsr 1")
    )
    .is_err());
    assert!(Arrangement::decode(
        &f.registry,
        &f.store,
        &text.replace("package 1 reference_poly 1", "package 3 reference_poly 1")
    )
    .is_err());
}

#[test]
fn offline_cli_build_edit_and_failed_edit_leave_original_file_unchanged() {
    let f = Fixture::new();
    let root = f.path.to_str().expect("path");
    let first = f.path.join("first.rovearr");
    let second = f.path.join("second.rovearr");
    let missing = f.path.join("invalid.rovearr");
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_rove-runtime"))
            .args(args)
            .output()
            .expect("command")
    };
    let a = first.to_str().expect("path");
    let b = second.to_str().expect("path");
    let result = run(&[
        "arrangement",
        "build",
        root,
        a,
        "add:reference_poly:1",
        "add:stereo_delay:1",
        "audio:0:1:0",
        "out:1",
    ]);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let original = fs::read(&first).expect("first");
    assert!(run(&[
        "arrangement",
        "edit",
        root,
        a,
        b,
        "add:stereo_reverb:1",
        "audio:1:2:0",
        "out:2",
        "set:1:mix:0.25"
    ])
    .status
    .success());
    assert!(!run(&[
        "arrangement",
        "edit",
        root,
        a,
        missing.to_str().expect("path"),
        "audio:1:1:0"
    ])
    .status
    .success());
    assert!(!missing.exists());
    assert_eq!(fs::read(&first).expect("original"), original);
    let result = run(&["arrangement", "describe", root, b]);
    assert!(result.status.success());
    let text = String::from_utf8(result.stdout).expect("text");
    assert!(text.contains("module\t2\tstereo_reverb\t1\t"));
    assert!(text.contains("audio\t1\t2\t0"));
    assert!(text.contains("out\t2"));
}

#[test]
fn builder_catalog_exposes_real_port_types_and_opt_in_modulation() {
    let f = Fixture::new();
    let result = Command::new(env!("CARGO_BIN_EXE_rove-runtime"))
        .args(["arrangement", "catalog", f.path.to_str().expect("path")])
        .output()
        .expect("command");
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let text = String::from_utf8(result.stdout).expect("text");
    assert!(text.contains("package\tadsr\t1\tADSR\t0\t0\n"));
    assert!(text.contains("port\tadsr\t1\tin\tgate\tGate\n"));
    assert!(text.contains("port\tadsr\t1\tout\tenvelope\tCv\n"));
    assert!(text.contains("mod-target\treference_poly\t1\tgain\n"));
    assert!(!text.contains("mod-target\tstereo_delay"));
    assert!(!text.contains("mod-target\tstereo_reverb"));
}
