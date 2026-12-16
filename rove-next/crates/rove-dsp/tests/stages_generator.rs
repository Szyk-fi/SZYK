use rove_dsp::{
    stages::{warp_phase, Generator, Kind, Program, Segment, SEGMENTS},
    stmlib::Gate,
};

#[test]
fn warp_has_exact_endpoints_and_correct_curvature() {
    for curve in [0.0, 0.25, 0.5, 0.75, 1.0] {
        assert_eq!(warp_phase(0.0, curve), Some(0.0));
        assert_eq!(warp_phase(1.0, curve), Some(1.0));
    }
    assert_eq!(warp_phase(0.5, 0.5), Some(0.5));
    assert!(warp_phase(0.5, 0.0).expect("curve") < 0.5);
    assert!(warp_phase(0.5, 1.0).expect("curve") > 0.5);
    assert_eq!(warp_phase(f32::NAN, 0.5), None);
}

#[test]
fn segment_timing_sustain_loop_and_reset_are_sample_counted() {
    let ramp = Segment::new(Kind::Ramp, 1.0, 4, 0.5).expect("ramp");
    let step = Segment::new(Kind::Step, 0.0, 4, 0.5).expect("step");
    let mut segments = [ramp; SEGMENTS];
    segments[1] = step;
    let p = Program::new(segments, 2, true, Some(0)).expect("program");
    let mut g = Generator::default();
    assert_eq!(g.tick(&p, Gate::Rising, false).value, 0.25);
    for expected in [0.5, 0.75, 1.0, 1.0] {
        assert_eq!(g.tick(&p, Gate::High, false).value, expected);
    }
    let released = g.tick(&p, Gate::Falling, false);
    assert_eq!(released.value, 1.0);
    let next = g.tick(&p, Gate::Low, false);
    assert_eq!(next.value, 0.0);
    assert!(next.complete);
    assert_eq!(g.tick(&p, Gate::Low, false).value, 0.25);
    assert_eq!(g.tick(&p, Gate::Low, true).value, 0.0);
    assert_eq!(g.tick(&p, Gate::Low, false).value, 0.0);
}
