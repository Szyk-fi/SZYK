use rove_audio::fm_instrument::{editor, factory};
use rove_runtime::{
    app_host::{snapshot, Host},
    author, builtins,
    cartridge::Cartridge,
    cartridge_store::Store,
    fm_app, preset,
};
use rove_sdk::{midi::NoteEvent, TARGET};
use std::{fs, path::PathBuf, process::Command};

struct Fixture(PathBuf);

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn fixture(label: &str) -> Fixture {
    let path = std::env::temp_dir().join(format!("rove-fm-{label}-{}", std::process::id()));
    fs::create_dir(&path).expect("directory");
    Fixture(path)
}

#[test]
fn shipped_fm_cartridge_is_editable_and_plays_in_the_live_host() {
    let registry = builtins::registry().expect("registry");
    let source = include_str!("../../../app-maker/examples/fm_six.rovesrc");
    let package = author::compile(&registry, source).expect("compile");
    let shipped = Cartridge::decode(
        &registry,
        include_str!("../../../cartridges/fm_six.roveapp"),
    )
    .expect("shipped");
    assert_eq!(shipped.encode(), package.encode());
    assert_eq!(package.launch().descriptor().controls.len(), 147);
    assert_eq!(package.ui().expect("ui").pages().len(), 10);
    assert_eq!(package.ui().expect("ui").actions().len(), 8);
    let dir = fixture("host");
    let store = Store::open(&dir.0).expect("store");
    store.install(&registry, &package).expect("install");
    let mut host = Host::new().expect("host");
    let a = host.launch(&registry, &store, "fm_six", 1).expect("a");
    let b = host.launch(&registry, &store, "fm_six", 1).expect("b");
    assert!(host
        .modulation_targets()
        .any(|target| target == (a, "gain")));
    host.set(&registry, a, "factory", 1.0).expect("factory");
    host.set(&registry, a, "algorithm", 1.0).expect("algorithm");
    assert_eq!(host.state(a).expect("a").get("factory"), Some(7.0));
    assert_eq!(host.state(b).expect("b").get("factory"), Some(0.0));
    host.note(
        a,
        NoteEvent::On {
            channel: 0,
            key: 69,
            velocity: 127,
        },
    )
    .expect("note");
    host.home();
    let (mut l, mut r) = ([0.0; TARGET.max_frames], [0.0; TARGET.max_frames]);
    let mut peak = 0.0_f32;
    for _ in 0..100 {
        host.render(&mut l, &mut r).expect("render");
        peak = l.iter().fold(peak, |p, v| p.max(v.abs()));
    }
    assert!(peak > 0.0001);
    let saved = snapshot::encode(&host).expect("snapshot");
    let mut restored = snapshot::decode(&registry, &store, &saved).expect("restore");
    assert_eq!(
        preset::encode(restored.state(a).expect("restored")),
        preset::encode(host.state(a).expect("original"))
    );
    restored.render(&mut l, &mut r).expect("render");
    assert!(l.iter().all(|v| *v == 0.0));
}

#[test]
fn imported_patch_preserves_all_numeric_parameters_and_exports_tested_package() {
    let registry = builtins::registry().expect("registry");
    let original = factory::patch(4).expect("patch");
    let algorithm = editor::Address::global("algorithm").expect("algorithm");
    let patch = editor::edit(&original, &[(algorithm, 17)]).expect("edit");
    let source = fm_app::source_for_patch("imported_fm", &patch).expect("source");
    let package = author::compile(&registry, &source).expect("compile");
    let restored = fm_app::resolved_patch(&package.launch()).expect("resolve");
    assert_eq!(&patch.bytes()[..145], &restored.bytes()[..145]);
    assert_eq!(package.title(), "SINE STACK");
    assert!(fm_app::source_for_patch("../bad", &patch).is_none());
    let dir = fixture("import");
    let input = dir.0.join("input.syx");
    let output = dir.0.join("imported.roveapp");
    fs::write(
        &input,
        rove_audio::fm_instrument::sysex::encode_single(&patch, 0).expect("sysex"),
    )
    .expect("file");
    let run = || {
        Command::new(env!("CARGO_BIN_EXE_rove-runtime"))
            .args(["fm", "cartridge"])
            .arg(&input)
            .args(["0", "imported_fm"])
            .arg(&output)
            .output()
            .expect("cli")
    };
    let result = run();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(!run().status.success());
    let imported = Cartridge::decode(&registry, &fs::read_to_string(output).expect("file"))
        .expect("cartridge");
    assert_eq!(imported.encode(), package.encode());
}

#[test]
fn factory_buttons_keep_held_notes_and_performance_subscription() {
    let registry = builtins::registry().expect("registry");
    let package = author::compile(
        &registry,
        include_str!("../../../app-maker/examples/fm_six.rovesrc"),
    )
    .expect("package");
    let dir = fixture("factory-action");
    let store = Store::open(&dir.0).expect("store");
    store.install(&registry, &package).expect("install");
    let mut a = Host::new().expect("host");
    let mut b = Host::new().expect("host");
    let first = a.launch(&registry, &store, "fm_six", 1).expect("a");
    let second = b.launch(&registry, &store, "fm_six", 1).expect("b");
    a.performance_target(first, true).expect("route");
    b.performance_target(second, true).expect("route");
    let mut notes = [0; 128];
    notes[69] = 127;
    a.performance_notes(notes).expect("notes");
    b.performance_notes(notes).expect("notes");

    let (mut l, mut r) = ([0.0; TARGET.max_frames], [0.0; TARGET.max_frames]);
    let (mut x, mut y) = (l, r);
    for _ in 0..16 {
        a.render(&mut l, &mut r).expect("render");
        b.render(&mut x, &mut y).expect("render");
        assert_eq!(l, x);
        assert_eq!(r, y);
    }
    assert!(l.iter().any(|v| v.abs() > 0.0001));

    a.action(&registry, first, "factory_4").expect("factory");
    assert_eq!(a.state(first).expect("state").get("factory"), Some(4.0));
    assert_eq!(b.state(second).expect("state").get("factory"), Some(0.0));
    assert!(a.performance_routes().any(|route| route == (first, true)));
    for _ in 0..16 {
        a.render(&mut l, &mut r).expect("held voice");
        b.render(&mut x, &mut y).expect("held voice");
        assert_eq!(l, x);
        assert_eq!(r, y);
    }

    notes[72] = 100;
    a.performance_notes(notes).expect("new note");
    b.performance_notes(notes).expect("new note");
    let mut different = false;
    for _ in 0..16 {
        a.render(&mut l, &mut r).expect("new voice");
        b.render(&mut x, &mut y).expect("new voice");
        different |= l != x;
    }
    assert!(different);
    a.performance_clear().expect("release");
    b.performance_clear().expect("release");
}
