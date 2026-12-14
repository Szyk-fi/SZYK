use rove_runtime::{builtins, fm_app::topology::Topology};

#[test]
fn topology_is_derived_from_resolved_patch_and_scalar_routing() {
    let registry = builtins::registry().expect("registry");
    let mut state = registry.defaults("fm_six").expect("state");
    let initial = Topology::from_state(&state).expect("factory routing");
    assert!(initial.inherited);
    state.set("algorithm", 0.0).expect("algorithm");
    let first = Topology::from_state(&state).expect("routing");
    assert!(!first.inherited);
    assert_eq!(first.inputs, [0, 1, 2, 4, 0, 16]);
    assert_eq!(first.carriers, 40);
    assert_eq!(first.self_feedback, 1);
    state.set("algorithm", 15.0).expect("algorithm");
    assert_eq!(
        Topology::from_state(&state).expect("parallel buses").inputs,
        [0, 1, 0, 4, 0, 26]
    );
    for algorithm in 0..32 {
        state.set("algorithm", algorithm as f32).expect("set");
        let route = Topology::from_state(&state).expect("routing");
        assert_eq!(route.algorithm, algorithm);
        assert!(route.carriers > 0 && route.carriers <= 63);
        assert!(route.self_feedback.count_ones() <= 1);
        for (index, mask) in route.inputs.into_iter().enumerate() {
            assert!(mask < 1 << index);
        }
    }
    let last = Topology::from_state(&state).expect("last");
    assert_eq!(last.inputs, [0; 6]);
    assert_eq!(last.carriers, 63);
    assert_eq!(last.self_feedback, 1);
    state.set("algorithm", -1.0).expect("inherit");
    assert_eq!(Topology::from_state(&state), Some(initial));
    assert!(Topology::from_state(&registry.defaults("reference_poly").expect("other")).is_none());
}
