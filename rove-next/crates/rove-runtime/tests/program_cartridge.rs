use rove_audio::graph::combined::Event;
use rove_runtime::{
    arrangement::Arrangement, author, builtins, cartridge::Cartridge, cartridge_preset,
    cartridge_store::Store, combined_session, project::Connection,
};
use rove_sdk::{midi::NoteEvent, TARGET};
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};
const PACKAGE: &str = include_str!("../../../cartridges/stereo_memory.roveapp");
const SOURCE: &str = include_str!("../../../app-maker/examples/stereo_memory.rovesrc");
static TEMP: AtomicU64 = AtomicU64::new(0);
struct Dir(PathBuf);
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn executable_cartridge_compiles_installs_and_routes_with_exact_code_provenance() {
    let registry = builtins::registry().expect("registry");
    let package = Cartridge::decode(&registry, PACKAGE).expect("package");
    assert_eq!(
        author::compile(&registry, SOURCE).expect("source").encode(),
        package.encode()
    );
    assert_eq!(package.engine(), "program_stereo");
    let state = package.launch();
    let code = state.program_source().expect("program");
    assert!(code.contains("store 0 0"));
    let report = author::test(&registry, &package).expect("audition");
    assert!(report.peak > 0.01);
    let text = cartridge_preset::encode(&package, &state).expect("preset");
    assert!(cartridge_preset::decode(
        &registry,
        &package,
        &text.replace("const 5 0.5", "const 5 0.25")
    )
    .is_err());
    let wrong = state
        .clone()
        .with_program("ROVE-DSP 1\ncopy 0 0\nout 0 1\n")
        .expect("candidate");
    assert!(cartridge_preset::encode(&package, &wrong).is_err());

    let dir = Dir(std::env::temp_dir().join(format!(
        "rove-executable-{}-{}",
        std::process::id(),
        TEMP.fetch_add(1, Ordering::Relaxed)
    )));
    fs::create_dir(&dir.0).expect("directory");
    let store = Store::open(&dir.0).expect("store");
    store.install(&registry, &package).expect("install");
    let synth = Cartridge::decode(
        &registry,
        include_str!("../../../cartridges/reference_poly.roveapp"),
    )
    .expect("synth");
    store.install(&registry, &synth).expect("install");
    let mut arrangement = Arrangement::default();
    let input = arrangement
        .add(&registry, &store, synth.id(), 1)
        .expect("input");
    let fx = arrangement
        .add(&registry, &store, package.id(), 1)
        .expect("fx");
    arrangement
        .connect_audio(Connection {
            from: input,
            to: fx,
            delayed: false,
        })
        .expect("edge");
    arrangement.set_output(fx).expect("output");
    arrangement.set_control(fx, "p0", 0.25).expect("parameter");
    arrangement.validate(&registry, &store).expect("validate");
    let saved = arrangement.encode().expect("encode");
    assert!(saved.contains("ROVE-PROJECT 3"));
    let loaded = Arrangement::decode(&registry, &store, &saved).expect("load");
    assert_eq!(loaded.encode().expect("roundtrip"), saved);
    assert!(Arrangement::decode(
        &registry,
        &store,
        &saved.replace("const 5 0.5", "const 5 0.25")
    )
    .is_err());
    assert!(Arrangement::decode(
        &registry,
        &store,
        &saved.replace("ROVE-PROJECT 3", "ROVE-PROJECT 2")
    )
    .is_err());
    let mut graph =
        combined_session::prepare(loaded.project(), &registry, TARGET).expect("prepare");
    let event = Event::Audio(
        graph
            .audio
            .note(
                input,
                0,
                NoteEvent::On {
                    channel: 0,
                    key: 69,
                    velocity: 127,
                },
            )
            .expect("note"),
    );
    let (mut l, mut r) = ([0.0; 128], [0.0; 128]);
    graph
        .graph
        .process(&mut l, &mut r, &[event])
        .expect("render");
    for _ in 0..4 {
        l.fill(0.0);
        r.fill(0.0);
        graph.graph.process(&mut l, &mut r, &[]).expect("render");
    }
    assert!(l.iter().any(|v| v.abs() > 0.01));
    assert!(l.iter().chain(&r).all(|v| v.is_finite() && v.abs() <= 0.95));
}

#[test]
fn executable_package_fails_closed_for_unsupported_code_or_wrapper() {
    let registry = builtins::registry().expect("registry");
    for invalid in [
        PACKAGE.replace("mode program", "mode native"),
        PACKAGE.replace("mode program", "mode builtin"),
        PACKAGE.replace("ROVE-CARTRIDGE 3", "ROVE-CARTRIDGE 2"),
        PACKAGE.replace("ROVE-PRESET 2", "ROVE-PRESET 1"),
        PACKAGE.replace("load 3 0", "call host"),
        PACKAGE.replace("program_stereo 1", "reference_poly 1"),
        PACKAGE.replace("param 2 0", "param 2 4"),
    ] {
        assert!(Cartridge::decode(&registry, &invalid).is_err());
    }
    assert!(author::compile(
        &registry,
        &SOURCE.replace("engine program_stereo", "engine stereo_delay")
    )
    .is_err());
}
