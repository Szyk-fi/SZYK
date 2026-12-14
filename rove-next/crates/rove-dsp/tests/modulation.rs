use rove_dsp::{
    lfo::{Lfo, Shape},
    modulation::{Matrix, Route, RouteError},
};

#[test]
fn modulation_sums_before_clamping_and_keeps_destinations_independent() {
    let mut matrix = Matrix::<2, 2, 3>::default();
    for route in [
        Route {
            source: 0,
            destination: 0,
            depth: 0.8,
        },
        Route {
            source: 1,
            destination: 0,
            depth: -0.8,
        },
        Route {
            source: 1,
            destination: 1,
            depth: 0.25,
        },
    ] {
        matrix.add(route).expect("route");
    }
    let values = matrix.evaluate(&[1.0, 1.0], &[0.5, 0.5]);
    assert!((values[0] - 0.5).abs() < 1e-6);
    assert!((values[1] - 0.75).abs() < 1e-6);
    assert_eq!(
        matrix.evaluate(&[f32::NAN, 0.0], &[0.5, f32::NAN]),
        [0.5, 0.0]
    );
    assert!(matrix.remove(1, 0));
    assert!(!matrix.remove(1, 0));
    assert_eq!(matrix.evaluate(&[1.0, 0.0], &[0.5, 0.5]), [1.0, 0.5]);
}

#[test]
fn modulation_rejects_bad_routes_and_capacity_overflow() {
    let mut matrix = Matrix::<2, 1, 1>::default();
    let route = Route {
        source: 0,
        destination: 0,
        depth: 0.5,
    };
    assert_eq!(
        matrix.add(Route { source: 2, ..route }),
        Err(RouteError::InvalidIndex)
    );
    assert_eq!(
        matrix.add(Route {
            depth: f32::NAN,
            ..route
        }),
        Err(RouteError::InvalidDepth)
    );
    assert_eq!(matrix.add(route), Ok(()));
    assert_eq!(matrix.add(route), Err(RouteError::Duplicate));
    assert_eq!(
        matrix.add(Route { source: 1, ..route }),
        Err(RouteError::Full)
    );
    assert_eq!(matrix.evaluate(&[-1.0, 0.0], &[0.75]), [0.25]);
}

#[test]
fn lfo_shapes_and_seeded_random_hold_are_deterministic() {
    let mut lfo = Lfo::new(Shape::Triangle, 123);
    assert!(lfo.set_increment(0.25));
    let samples: [f32; 5] = core::array::from_fn(|_| lfo.tick());
    assert_eq!(samples, [-1.0, 0.0, 1.0, 0.0, -1.0]);
    assert!(!lfo.set_increment(f64::NAN));
    assert!(!lfo.reset(1.0));
    let mut a = Lfo::new(Shape::SampleHold, 42);
    let mut b = Lfo::new(Shape::SampleHold, 42);
    assert!(a.set_increment(0.125));
    assert!(b.set_increment(0.125));
    let first = a.tick();
    assert_eq!(first, b.tick());
    for _ in 1..8 {
        assert_eq!(a.tick(), first);
        assert_eq!(b.tick(), first);
    }
    let next = a.tick();
    assert_ne!(next, first);
    assert_eq!(next, b.tick());
    for _ in 0..1000 {
        assert_eq!(a.tick(), b.tick());
        assert!(a.reset(0.0));
        assert!(b.reset(0.0));
    }
}
