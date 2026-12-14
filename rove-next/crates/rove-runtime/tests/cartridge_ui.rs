use rove_runtime::{
    builtins,
    cartridge::Cartridge,
    cartridge_store::Store,
    cartridge_ui::{Error, Ui},
};
use std::{
    fs,
    path::PathBuf,
    process::Command,
    sync::atomic::{AtomicU64, Ordering},
};
const PACKAGE: &str = include_str!("../../../cartridges/adsr_performance.roveapp");
static TEMP: AtomicU64 = AtomicU64::new(0);
struct Dir(PathBuf);
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn ui_pages_and_actions_roundtrip_and_isolate_candidate_state() {
    let registry = builtins::registry().expect("registry");
    let package = Cartridge::decode(&registry, PACKAGE).expect("package");
    assert_eq!(
        Cartridge::decode(&registry, &package.encode())
            .expect("roundtrip")
            .encode(),
        package.encode()
    );
    let state = package.launch();
    let ui = package.ui().expect("ui");
    assert_eq!(ui.pages()[0].controls, ["attack", "decay"]);
    assert_eq!(ui.pages()[1].controls, ["sustain", "release"]);
    assert_eq!(ui.actions().len(), 3);
    let pluck = ui.execute("pluck", &state).expect("action");
    assert_eq!(pluck.get("attack"), Some(0.0));
    assert_eq!(pluck.get("decay"), Some(0.25));
    assert_eq!(pluck.get("sustain"), Some(0.1));
    assert_eq!(state.get("attack"), Some(0.3));
    let mut longer = pluck;
    for _ in 0..20 {
        longer = ui.execute("longer", &longer).expect("action");
    }
    assert_eq!(longer.get("release"), Some(1.0));
    assert!(matches!(
        ui.execute("unknown", &state),
        Err(Error::UnknownAction)
    ));
    assert!(matches!(
        ui.execute(
            "pluck",
            &registry.defaults("reference_poly").expect("state")
        ),
        Err(Error::WrongEngine)
    ));
}

#[test]
fn malformed_or_unbounded_ui_is_rejected_at_decode() {
    let registry = builtins::registry().expect("registry");
    for invalid in [
        PACKAGE.replace("control release", "control sustain"),
        PACKAGE.replace("control release\n", ""),
        PACKAGE.replace("control release", "control unknown"),
        PACKAGE.replace("set attack 0", "call shell 0"),
        PACKAGE.replace("set attack 0", "set attack NaN"),
        PACKAGE.replace("set attack 0", "set attack 1.1"),
        PACKAGE.replace("set attack 0", &"set attack 0\n".repeat(17)),
        PACKAGE.replace("end-ui", "end-ui\ntrailing"),
        PACKAGE.replace("page tail Tail", "page onset Tail"),
        PACKAGE.replace("action swell Swell", "action pluck Swell"),
        PACKAGE.replace("action swell Swell", "action ../shell Swell"),
    ] {
        assert!(Cartridge::decode(&registry, &invalid).is_err(), "{invalid}");
    }
    let reverb = registry.defaults("stereo_reverb").expect("state");
    let text = "ROVE-UI 1\npage main Main\ncontrol decay_seconds\ncontrol damping\ncontrol mix\nend\naction decay Decay\nset decay_seconds 0.5\nend\nend-ui\n";
    assert!(matches!(
        Ui::decode(reverb.descriptor(), text),
        Err(Error::PrepareControl)
    ));
    let v1 = Cartridge::decode(&registry, include_str!("../../../cartridges/adsr.roveapp"))
        .expect("old");
    assert!(v1.ui().is_none());
    assert!(v1.encode().starts_with("ROVE-CARTRIDGE 1\n"));
}

#[test]
fn installed_ui_can_be_executed_without_modifying_cartridge_or_factory() {
    let registry = builtins::registry().expect("registry");
    let dir = Dir(std::env::temp_dir().join(format!(
        "rove-ui-{}-{}",
        std::process::id(),
        TEMP.fetch_add(1, Ordering::Relaxed)
    )));
    fs::create_dir(&dir.0).expect("directory");
    let store = Store::open(&dir.0).expect("store");
    let package = Cartridge::decode(&registry, PACKAGE).expect("package");
    store.install(&registry, &package).expect("install");
    let path = dir.0.join("adsr_performance-1.roveapp");
    let before = fs::read(&path).expect("file");
    let root = dir.0.to_str().expect("path");
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_rove-runtime"))
            .args(args)
            .output()
            .expect("run")
    };
    let output = run(&["preview", "ui", root, package.id(), "1"]);
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).expect("text");
    assert!(text.contains("page\tonset\tOnset\nmember\tonset\tattack\n"));
    assert!(text.contains("action\tpluck\tPluck\n"));
    let output = run(&[
        "preview",
        "action",
        root,
        package.id(),
        "1",
        "longer",
        "release=0.25",
    ]);
    assert!(output.status.success());
    assert_eq!(
        String::from_utf8(output.stdout).expect("text"),
        "change\trelease\t0.35\n"
    );
    assert!(!run(&[
        "preview",
        "action",
        root,
        package.id(),
        "1",
        "longer",
        "release=2"
    ])
    .status
    .success());
    assert_eq!(fs::read(path).expect("file"), before);
}
