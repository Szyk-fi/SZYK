use rove_dsp::plaits::virtual_analog::{detuning, Parameters, VirtualAnalog};

#[test]
fn detuning_is_symmetric() {
    assert_eq!(detuning(0.5), Some(0.0));
    let lo = detuning(0.0).expect("low");
    let hi = detuning(1.0).expect("high");
    assert!((hi - 24.01).abs() < 0.001);
    assert!((hi + lo).abs() < 0.001);
    assert_eq!(detuning(f32::NAN), None);
}

#[test]
fn main_and_aux_render_and_reject_invalid_controls() {
    let mut engine = VirtualAnalog::new(48_000).expect("engine");
    let mut copy = engine;
    let mut out = [0.0; 128];
    let mut aux = [0.0; 128];
    let mut reference = [0.0; 128];
    let mut reference_aux = [0.0; 128];
    let mut p = Parameters {
        note: 60.0,
        harmonics: 0.7,
        timbre: 0.8,
        morph: 0.4,
    };
    for _ in 0..16 {
        engine.render(p, &mut out, &mut aux).expect("render");
        copy.render(p, &mut reference, &mut reference_aux)
            .expect("render");
        assert_eq!(out, reference);
        assert_eq!(aux, reference_aux);
        assert!(out.iter().chain(&aux).all(|x| x.is_finite()));
    }
    assert!(out.iter().any(|x| x.abs() > 0.01));
    assert!(aux.iter().any(|x| x.abs() > 0.01));
    p.harmonics = f32::NAN;
    assert_eq!(engine.render(p, &mut out, &mut aux), None);
    assert_eq!(out, reference);
    assert_eq!(aux, reference_aux);
}
