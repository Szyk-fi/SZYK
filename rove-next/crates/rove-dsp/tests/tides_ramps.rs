use rove_dsp::{
    stmlib::Gate,
    tides::{
        ratios::{AUDIO, CONTROL, UNITY},
        skew, Controls, Mode, Ramps,
    },
};

fn controls(mode: Mode) -> Controls {
    Controls {
        mode,
        frequency: 0.125,
        width: [0.5; 4],
        ratios: [UNITY; 4],
        gate: Gate::Low,
        external: None,
    }
}

#[test]
fn all_pinned_ratios_and_loop_wraps_are_bounded() {
    assert_eq!(AUDIO.len(), 21);
    assert_eq!(CONTROL.len(), 21);
    assert!(AUDIO.iter().chain(&CONTROL).flatten().all(|r| r.valid()));
    let mut ramps = Ramps::default();
    let mut c = controls(Mode::Loop);
    c.ratios = CONTROL[0];
    c.gate = Gate::Rising;
    assert_eq!(ramps.step(c), Some([0.0; 4]));
    c.gate = Gate::Low;
    for _ in 0..8 {
        ramps.step(c).expect("sample");
    }
    assert_eq!(ramps.phases(), [0.0, 0.5, 0.25, 0.125]);
    assert_eq!(ramps.frequencies(), [0.125, 0.0625, 0.03125, 0.015625]);
    let before = ramps.phases();
    c.frequency = f32::NAN;
    assert!(ramps.step(c).is_none());
    assert_eq!(ramps.phases(), before);
}

#[test]
fn one_shot_and_gate_modes_preserve_endpoints() {
    let mut ramps = Ramps::default();
    let mut c = controls(Mode::AttackDecay);
    c.gate = Gate::Rising;
    assert_eq!(ramps.step(c), Some([0.125; 4]));
    c.gate = Gate::Low;
    for _ in 0..20 {
        ramps.step(c).expect("step");
    }
    assert_eq!(ramps.phases(), [1.0; 4]);
    ramps.reset();
    c.mode = Mode::AttackRelease;
    c.gate = Gate::High;
    for _ in 0..12 {
        ramps.step(c).expect("step");
    }
    assert_eq!(ramps.phases(), [0.5; 4]);
    c.gate = Gate::Falling;
    for _ in 0..12 {
        ramps.step(c).expect("step");
    }
    assert_eq!(ramps.phases(), [1.0; 4]);
    c.gate = Gate::Rising;
    assert!(ramps.step(c).expect("retrigger").iter().all(|v| *v < 0.5));
}

#[test]
fn skewed_phase_mapping_is_continuous_at_the_peak_boundary() {
    assert_eq!(skew(0.0, 0.0, 0.01, 0.25), Some(0.0));
    assert_eq!(skew(0.25, 0.0, 0.01, 0.25), Some(0.5));
    assert_eq!(skew(1.0, 0.0, 0.01, 0.25), Some(1.0));
    assert_eq!(skew(0.75, 0.5, 0.01, 0.25), Some(0.5));
    assert!(skew(0.0, 0.0, 0.0, 0.0).expect("guarded").is_finite());
    assert!(skew(f32::NAN, 0.0, 0.01, 0.5).is_none());
}
