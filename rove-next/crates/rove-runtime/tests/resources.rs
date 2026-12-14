use rove_runtime::{
    app_host::{snapshot, Error as HostError, Host},
    builtins,
    cartridge::{Cartridge, Icon},
    cartridge_store::Store,
    project::Project,
    resources::{self, Error, MAX_PROGRAM_INSTRUCTIONS},
    session::{self, SessionError},
};
use rove_sdk::TARGET;
use std::{fs, path::PathBuf, process::Command};

struct Fixture(PathBuf);
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn interpreted_budget_is_transactional_across_launch_resume_restore_and_graphs() {
    let dir = Fixture(std::env::temp_dir().join(format!("rove-budget-{}", std::process::id())));
    fs::create_dir(&dir.0).expect("directory");
    let registry = builtins::registry().expect("registry");
    let store = Store::open(&dir.0).expect("store");
    let code = format!("ROVE-DSP 1\n{}out 0 1\n", "copy 0 0\n".repeat(64));
    let state = registry
        .defaults("program_stereo")
        .expect("defaults")
        .with_program(&code)
        .expect("program");
    let package = Cartridge::new("max_program", 1, "Max Program", Icon::Delay, state.clone())
        .expect("package");
    store.install(&registry, &package).expect("install");
    let c = resources::capabilities(&package).expect("capabilities");
    assert!(c.interpreted && c.audio_input && c.audio_output);
    assert!(!c.note_input);
    assert_eq!(c.signal_inputs, 0);
    assert_eq!(c.program_instructions, 64);
    let output = Command::new(env!("CARGO_BIN_EXE_rove-runtime"))
        .args(["cartridge", "capabilities"])
        .arg(&dir.0)
        .args(["max_program", "1"])
        .output()
        .expect("inspect");
    assert!(output.status.success());
    let report = String::from_utf8(output.stdout).expect("UTF8");
    assert!(report.contains("program-instructions 64"));
    assert!(report.contains("network false"));

    let mut host = Host::new().expect("host");
    for id in 0..4 {
        assert_eq!(
            host.launch(&registry, &store, "max_program", 1)
                .expect("launch"),
            id
        );
    }
    assert_eq!(
        host.program_usage().expect("usage"),
        MAX_PROGRAM_INSTRUCTIONS
    );
    assert!(matches!(
        host.launch(&registry, &store, "max_program", 1),
        Err(HostError::Resources(Error::Budget))
    ));
    assert_eq!(host.focus(), Some(3));
    host.suspend(0).expect("release budget");
    let next = host
        .launch(&registry, &store, "max_program", 1)
        .expect("launch after suspend");
    assert_eq!(next, 4);
    assert!(matches!(
        host.resume(&registry, 0),
        Err(HostError::Resources(Error::Budget))
    ));
    assert!(!host.instances().find(|row| row.0 == 0).expect("instance").2);
    let saved = snapshot::encode(&host).expect("save");
    let mut restored = snapshot::decode(&registry, &store, &saved).expect("restore");
    assert_eq!(restored.program_usage().expect("usage"), 256);
    let invalid = saved.replace("instance 0 max_program 1 0 ", "instance 0 max_program 1 1 ");
    assert!(matches!(
        snapshot::decode(&registry, &store, &invalid),
        Err(snapshot::Error::Host(HostError::Resources(Error::Budget)))
    ));
    restored.close(next).expect("close");
    restored.resume(&registry, 0).expect("resume");

    let mut project = Project::default();
    for _ in 0..5 {
        let id = project.add_state(state.clone()).expect("node");
        project.set_output(Some(id)).expect("output");
    }
    assert!(matches!(
        session::prepare(&project, &registry, TARGET),
        Err(SessionError::Resources(Error::Budget))
    ));
    project.remove(4).expect("remove");
    project.set_output(Some(3)).expect("output");
    assert!(session::prepare(&project, &registry, TARGET).is_ok());
}
