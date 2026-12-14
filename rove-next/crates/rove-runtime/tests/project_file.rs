use rove_runtime::{
    builtins,
    project::{Connection, Project},
    project_file::{self, FileError},
    session,
};
use rove_sdk::midi::NoteEvent;
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

fn fixture() -> Project {
    let registry = builtins::registry().expect("registry");
    let mut project = Project::default();
    let synth = project.add(&registry, "reference_poly").expect("synth");
    let discarded = project.add(&registry, "stereo_delay").expect("unused");
    let delay = project.add(&registry, "stereo_delay").expect("delay");
    assert!(project.remove(discarded).is_some());
    let last = project.add(&registry, "stereo_reverb").expect("unused");
    assert!(project.remove(last).is_some());
    project
        .state_mut(delay)
        .expect("state")
        .set("time_ms", 2.0)
        .expect("time");
    project
        .connect(Connection {
            from: synth,
            to: delay,
            delayed: false,
        })
        .expect("edge");
    project.set_output(Some(delay)).expect("output");
    project
}

fn render(project: &Project) -> Vec<f32> {
    let registry = builtins::registry().expect("registry");
    let mut session = session::prepare(project, &registry, rove_sdk::TARGET).expect("session");
    let note = session
        .bindings
        .note(
            0,
            7,
            NoteEvent::On {
                channel: 0,
                key: 60,
                velocity: 127,
            },
        )
        .expect("note");
    let (mut l, mut r) = (vec![0.0; 1024], vec![0.0; 1024]);
    for (i, (a, b)) in l.chunks_mut(128).zip(r.chunks_mut(128)).enumerate() {
        let events = if i == 0 {
            core::slice::from_ref(&note)
        } else {
            &[]
        };
        session.graph.process_events(a, b, events).expect("render");
    }
    assert!(l.iter().any(|v| v.abs() > 0.001));
    assert_eq!(l, r);
    l
}

#[test]
fn round_trip_preserves_ids_deleted_id_highwater_and_audio() {
    let registry = builtins::registry().expect("registry");
    let project = fixture();
    let text = project_file::encode(&project).expect("encode");
    let mut restored = project_file::decode(&registry, &text).expect("decode");
    assert_eq!(project_file::encode(&restored).expect("encode"), text);
    assert_eq!(render(&project), render(&restored));
    assert_eq!(
        restored.add(&registry, "reference_poly").expect("instance"),
        4
    );
}

#[test]
fn malformed_projects_never_replace_existing_state() {
    let registry = builtins::registry().expect("registry");
    let original = fixture();
    let text = project_file::encode(&original).expect("encode");
    for invalid in [
        text.replace("ROVE-PROJECT 1", "ROVE-PROJECT 9"),
        text.replace("next 4", "next 2"),
        text.replace("output 2", "output 999"),
        text.replace("input -", "input 0"),
        text.replace("instance 2", "instance 0"),
        text.replace("time_ms=2", "time_ms=NaN"),
        format!("{text}edge 0 2 0\n"),
        format!("{text}edge 2 2 0\n"),
        format!("{text}edge 0 2 3\n"),
    ] {
        assert!(
            project_file::decode(&registry, &invalid).is_err(),
            "{invalid}"
        );
    }
    assert_eq!(project_file::encode(&original).expect("encode"), text);
}

static TEMP: AtomicU64 = AtomicU64::new(0);
struct TestDir(PathBuf);

impl TestDir {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "rove-next-test-{}-{}",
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

#[test]
fn file_save_replaces_atomically_and_load_is_bounded() {
    let dir = TestDir::new();
    let path = dir.0.join("session.rove");
    let registry = builtins::registry().expect("registry");
    let mut project = fixture();
    project_file::save_atomic(&project, &path).expect("save");
    project
        .state_mut(2)
        .expect("state")
        .set("mix", 0.8)
        .expect("mix");
    project_file::save_atomic(&project, &path).expect("replace");
    let loaded = project_file::load(&registry, &path).expect("load");
    assert_eq!(
        project_file::encode(&loaded).expect("encode"),
        project_file::encode(&project).expect("encode")
    );
    assert_eq!(fs::read_dir(&dir.0).expect("directory").count(), 1);
    let oversized = dir.0.join("oversized.rove");
    fs::File::create(&oversized)
        .expect("file")
        .set_len(project_file::MAX_BYTES as u64 + 1)
        .expect("size");
    assert!(matches!(
        project_file::load(&registry, &oversized),
        Err(FileError::TooLarge)
    ));
}
