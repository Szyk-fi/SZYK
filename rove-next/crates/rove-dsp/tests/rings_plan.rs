use rove_dsp::rings::{plan, Patch, MODES};

fn patch() -> Patch {
    Patch {
        structure: 0.25,
        brightness: 0.5,
        damping: 0.5,
        position: 0.3,
    }
}

#[test]
fn plans_preserve_fundamental_and_reject_invalid_values() {
    let p = plan(0.005, patch()).expect("plan");
    assert_eq!(p.len(), MODES);
    assert_eq!(p.mode(0).expect("fundamental").frequency(), 0.005);
    assert!(plan(0.0, patch()).is_none());
    assert!(plan(
        0.005,
        Patch {
            structure: f32::NAN,
            ..patch()
        }
    )
    .is_none());
}

#[test]
fn damping_lookup_endpoints_and_nyquist_limits() {
    let low = plan(
        0.005,
        Patch {
            damping: 0.0,
            ..patch()
        },
    )
    .expect("low");
    let high = plan(
        0.005,
        Patch {
            damping: 1.0,
            ..patch()
        },
    )
    .expect("high");
    assert_eq!(low.mode(0).expect("mode").q(), 3.5);
    assert_eq!(high.mode(0).expect("mode").q(), 25_001.0);
    let limited = plan(0.2, patch()).expect("limited");
    assert!(limited.len() < MODES);
    assert!((0..limited.len()).all(|i| limited.mode(i).expect("mode").frequency() < 0.49));
}
