use rove_runtime::{
    builtins,
    project::{Connection, Project},
    session::{self, SessionError},
};
use rove_sdk::midi::NoteEvent;

#[test]
fn compiled_session_routes_notes_and_settings_to_the_selected_output() {
    let registry = builtins::registry().expect("registry");
    let mut project = Project::default();
    let synth = project.add(&registry, "reference_poly").expect("synth");
    let delay = project.add(&registry, "stereo_delay").expect("delay");
    project
        .state_mut(delay)
        .expect("state")
        .set("mix", 0.0)
        .expect("mix");
    project
        .connect(Connection {
            from: synth,
            to: delay,
            delayed: false,
        })
        .expect("edge");
    project.set_output(Some(delay)).expect("output");
    let mut session = session::prepare(&project, &registry, rove_sdk::TARGET).expect("session");
    let note = session
        .bindings
        .note(
            synth,
            32,
            NoteEvent::On {
                channel: 0,
                key: 69,
                velocity: 127,
            },
        )
        .expect("note");
    let (mut l, mut r) = ([1.0; 128], [1.0; 128]);
    assert_eq!(
        session
            .graph
            .process_events(&mut l, &mut r, &[note])
            .expect("render")
            .accepted,
        1
    );
    assert_eq!(l[..32], [0.0; 32]);
    assert!(l[32..].iter().any(|v| v.abs() > 0.001));
    assert_eq!(l, r);
    let gain = session
        .bindings
        .parameter(synth, "gain", 0, 0.0)
        .expect("gain");
    for i in 0..3 {
        l.fill(0.0);
        r.fill(0.0);
        let events = if i == 0 {
            core::slice::from_ref(&gain)
        } else {
            &[]
        };
        session
            .graph
            .process_events(&mut l, &mut r, events)
            .expect("render");
    }
    assert_eq!(l, [0.0; 128]);
}

#[test]
fn endpoint_validation_and_prepare_only_parameters_are_enforced() {
    let registry = builtins::registry().expect("registry");
    let mut project = Project::default();
    assert!(matches!(
        session::prepare(&project, &registry, rove_sdk::TARGET),
        Err(SessionError::MissingOutput)
    ));
    let synth = project.add(&registry, "reference_poly").expect("synth");
    let reverb = project.add(&registry, "stereo_reverb").expect("effect");
    assert!(project.set_input(Some(synth)).is_err());
    project.set_input(Some(reverb)).expect("input");
    project.set_output(Some(reverb)).expect("output");
    let mut session = session::prepare(&project, &registry, rove_sdk::TARGET).expect("session");
    assert_eq!(
        session.bindings.parameter(reverb, "decay_seconds", 0, 3.0),
        Err(SessionError::PrepareRequired)
    );
    assert_eq!(
        session.bindings.parameter(reverb, "mix", 0, 2.0),
        Err(SessionError::InvalidValue)
    );
    assert_eq!(
        session
            .bindings
            .note(reverb, 0, NoteEvent::AllNotesOff { channel: 0 }),
        Err(SessionError::UnsupportedNote)
    );
    let (mut l, mut r) = ([0.5; 128], [-0.5; 128]);
    session.graph.process(&mut l, &mut r).expect("render");
    assert!(l.iter().all(|v| (*v - 0.3).abs() < 1e-6));
    assert!(project.remove(reverb).is_some());
    assert_eq!(project.input(), None);
    assert_eq!(project.output(), None);
}
