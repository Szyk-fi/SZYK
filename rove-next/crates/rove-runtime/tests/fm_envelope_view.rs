use rove_runtime::{builtins, fm_app::envelope::EnvelopeView};

#[test]
fn envelope_views_resolve_inherited_and_explicit_targets_for_all_seven_envelopes() {
    let registry = builtins::registry().expect("registry");
    let mut state = registry.defaults("fm_six").expect("state");
    for operator in 1..=6 {
        let page = format!("op{operator}");
        let shape = EnvelopeView::from_state(&state, &page).expect("envelope");
        assert_eq!(shape.operator, operator);
        assert_eq!(shape.inherited, 255);
        assert!(shape.rates.into_iter().chain(shape.levels).all(|v| v <= 99));
    }
    let initial = EnvelopeView::from_state(&state, "op6").expect("factory");
    state.set("op6_rate1", 23.0).expect("rate");
    state.set("op6_level4", 77.0).expect("level");
    let edited = EnvelopeView::from_state(&state, "op6").expect("edited");
    assert_eq!(edited.rates[0], 23);
    assert_eq!(edited.levels[3], 77);
    assert_eq!(edited.inherited, 126);
    assert_eq!(edited.rates[1..], initial.rates[1..]);
    assert_eq!(edited.levels[..3], initial.levels[..3]);
    assert!(edited.wire().starts_with("@eg=6:126:23:"));
    state.set("pitch_rate2", 0.0).expect("pitch rate");
    state.set("pitch_level3", 99.0).expect("pitch level");
    let pitch = EnvelopeView::from_state(&state, "pitch_env").expect("pitch");
    assert_eq!(pitch.operator, 0);
    assert_eq!(pitch.rates[1], 0);
    assert_eq!(pitch.levels[2], 99);
    assert_eq!(pitch.inherited, 189);
    assert!(EnvelopeView::from_state(&state, "op7").is_none());
    assert!(EnvelopeView::from_state(&state, "play").is_none());
    assert!(
        EnvelopeView::from_state(&registry.defaults("reference_poly").expect("other"), "op6")
            .is_none()
    );
}
