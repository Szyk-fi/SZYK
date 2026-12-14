use rove_audio::graph::combined::Event;
use rove_runtime::{
    builtins, combined_session,
    patch::{CvPatch, ModPatch},
    project::{Project, ProjectError},
    project_file,
    registry::Registry,
    session,
};
use rove_sdk::midi::NoteEvent;

fn fixture(registry: &Registry) -> Project {
    let mut p = Project::default();
    let synth = p.add(registry, "reference_poly").expect("synth");
    let env = p.add(registry, "adsr").expect("ADSR");
    let second = p.add(registry, "adsr").expect("second ADSR");
    p.state_mut(synth)
        .expect("state")
        .set("gain", 0.0)
        .expect("gain");
    p.state_mut(env)
        .expect("state")
        .set("attack", 0.0)
        .expect("attack");
    p.connect_cv(CvPatch {
        from: env,
        output: "envelope".into(),
        to: second,
        input: "sustain".into(),
        delayed: false,
    })
    .expect("CV");
    p.connect_modulation(ModPatch {
        from: env,
        output: "envelope".into(),
        to: synth,
        control: "gain".into(),
        depth: 1.0,
    })
    .expect("mod");
    p.set_output(Some(synth)).expect("output");
    p
}

fn render(project: &Project, registry: &Registry) -> Vec<f32> {
    let mut prepared =
        combined_session::prepare(project, registry, rove_sdk::TARGET).expect("combined");
    let events = [
        Event::Audio(
            prepared
                .audio
                .note(
                    0,
                    0,
                    NoteEvent::On {
                        channel: 0,
                        key: 69,
                        velocity: 127,
                    },
                )
                .expect("note"),
        ),
        prepared.input(1, "gate", 17, 1.0).expect("gate"),
        prepared.control(2, "attack", 17, 0.0).expect("dial"),
        prepared.input(2, "gate", 17, 1.0).expect("gate"),
    ];
    let (mut l, mut r) = (vec![0.0; 512], vec![0.0; 512]);
    for (i, (a, b)) in l.chunks_mut(128).zip(r.chunks_mut(128)).enumerate() {
        let events = if i == 0 { events.as_slice() } else { &[] };
        let report = prepared.graph.process(a, b, events).expect("render");
        assert_eq!(report.accepted, events.len());
    }
    assert_eq!(l, r);
    assert_eq!(l[..17], [0.0; 17]);
    assert!(l.iter().any(|v| v.abs() > 0.01));
    assert!(prepared.output(2, "envelope").expect("level") > 0.0);
    l
}

#[test]
fn cv_project_round_trip_preserves_named_patches_and_audio() {
    let registry = builtins::registry().expect("registry");
    let project = fixture(&registry);
    assert!(matches!(
        session::prepare(&project, &registry, rove_sdk::TARGET),
        Err(session::SessionError::CombinedRequired)
    ));
    let encoded = project_file::encode(&project).expect("encode");
    assert!(encoded.starts_with("ROVE-PROJECT 2"));
    let restored = project_file::decode(&registry, &encoded).expect("decode");
    assert_eq!(project_file::encode(&restored).expect("encode"), encoded);
    assert_eq!(render(&project, &registry), render(&restored, &registry));
}

#[test]
fn cv_validation_rejects_bad_types_cycles_and_cleans_up_removed_instances() {
    let registry = builtins::registry().expect("registry");
    let mut project = fixture(&registry);
    let invalid = CvPatch {
        from: 1,
        output: "envelope".into(),
        to: 2,
        input: "gate".into(),
        delayed: false,
    };
    assert_eq!(project.connect_cv(invalid), Err(ProjectError::InvalidPatch));
    assert_eq!(
        project.connect_cv(CvPatch {
            from: 2,
            output: "envelope".into(),
            to: 1,
            input: "attack".into(),
            delayed: false
        }),
        Err(ProjectError::Cycle)
    );
    assert_eq!(
        project.set_output(Some(1)),
        Err(ProjectError::InvalidDestination)
    );
    let text = project_file::encode(&project).expect("encode");
    for invalid in [
        text.replace("ROVE-PROJECT 2", "ROVE-PROJECT 1"),
        text.replace("mod 1 envelope 0 gain 1", "mod 1 envelope 0 gain NaN"),
        text.replace("cv 1 envelope 2 sustain 0", "cv 1 envelope 2 gate 0"),
    ] {
        assert!(project_file::decode(&registry, &invalid).is_err());
    }
    assert!(project.remove(1).is_some());
    assert!(project.cv_patches().is_empty());
    assert!(project.modulation_patches().is_empty());
}
