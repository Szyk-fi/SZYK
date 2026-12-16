use rove_dsp::elements::{plan, Flow, Patch, MODES};

#[test]
fn flow_matches_independent_reference_and_rejects_invalid_controls() {
    let mut flow = Flow::new(42);
    let mut state = 42u32;
    let mut particle = 0.5f32;
    for parameter in [0.0f32, 0.3, 0.7, 1.0] {
        let scale = parameter * parameter * parameter * parameter;
        for _ in 0..128 {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let sample = state as f32 / 4_294_967_296.0;
            if sample < 0.0001 + scale * 0.125 {
                particle = -particle;
            }
            let expected = particle + (sample - 0.5 - particle) * scale;
            assert_eq!(flow.tick(f32::NAN), None);
            assert_eq!(flow.tick(parameter), Some(expected));
        }
    }
}

#[test]
fn modal_plan_retains_elements_damping_scaling() {
    let patch = Patch {
        structure: 0.25,
        brightness: 0.5,
        damping: 1.0,
        position: 0.3,
    };
    let p = plan(0.002, patch).expect("plan");
    assert_eq!(p.len(), MODES);
    let q = p.mode(0).expect("mode").q();
    assert!((1500.0..1700.0).contains(&q));
    assert!(plan(
        0.002,
        Patch {
            damping: 1.1,
            ..patch
        }
    )
    .is_none());
}
