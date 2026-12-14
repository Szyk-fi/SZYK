use rove_runtime::{
    builtins,
    project::{Connection, Project, ProjectError},
};

fn edge(from: u64, to: u64, delayed: bool) -> Connection {
    Connection { from, to, delayed }
}

#[test]
fn projects_have_stable_instance_ids_and_independent_controls() {
    let registry = builtins::registry().expect("registry");
    let mut project = Project::default();
    let a = project.add(&registry, "stereo_delay").expect("instance");
    let b = project.add(&registry, "stereo_delay").expect("instance");
    assert_ne!(a, b);
    project
        .state_mut(a)
        .expect("state")
        .set("time_ms", 100.0)
        .expect("time");
    assert_eq!(project.state(b).expect("state").get("time_ms"), Some(250.0));
    project.connect(edge(a, b, false)).expect("connection");
    assert!(project.remove(a).is_some());
    assert_eq!(project.connections().count(), 0);
    let c = project.add(&registry, "stereo_delay").expect("instance");
    assert!(c > b);
    assert!(project.state(a).is_none());
}

#[test]
fn project_rejects_bad_endpoints_and_cycles_but_accepts_delayed_feedback() {
    let registry = builtins::registry().expect("registry");
    let mut project = Project::default();
    let synth = project.add(&registry, "reference_poly").expect("instance");
    let a = project.add(&registry, "stereo_delay").expect("instance");
    let b = project.add(&registry, "stereo_reverb").expect("instance");
    assert_eq!(
        project.connect(edge(a, synth, false)),
        Err(ProjectError::InvalidDestination)
    );
    assert_eq!(
        project.connect(edge(999, a, false)),
        Err(ProjectError::UnknownInstance)
    );
    project.connect(edge(synth, a, false)).expect("connection");
    project.connect(edge(a, b, false)).expect("connection");
    assert_eq!(
        project.connect(edge(a, b, true)),
        Err(ProjectError::DuplicateConnection)
    );
    assert_eq!(project.connect(edge(b, a, false)), Err(ProjectError::Cycle));
    assert_eq!(project.connect(edge(a, a, false)), Err(ProjectError::Cycle));
    project.connect(edge(b, a, true)).expect("delayed");
    assert_eq!(project.connections().count(), 3);
    assert!(project.disconnect(edge(b, a, true)));
    assert_eq!(project.connections().count(), 2);
}
