//! Reference vectors generated from the pinned stmlib scalar equations.
//! See specs/mutable-dsp.md for precision and delay ordering differences.
use rove_dsp::{
    delay::DelayCursor,
    filter::{StateVariable, SvfCoefficients},
};

fn number(field: &str) -> f32 {
    field.parse().expect("reference value")
}

#[test]
fn shared_svf_tracks_upstream_scalar_equations() {
    let mut previous = None;
    let mut filter = None;
    let mut frames = 0;
    for row in include_str!("fixtures/stmlib_svf.tsv").lines().skip(1) {
        let fields: Vec<_> = row.split('\t').collect();
        let [case, g, damping, input, low, band, high] = fields.as_slice() else {
            panic!("invalid reference row");
        };
        if previous != Some(*case) {
            let coefficients = SvfCoefficients::new(
                f64::from(number(g)),
                f64::from(number(damping)),
            )
            .expect("coefficients");
            filter = Some(StateVariable::new(coefficients));
            previous = Some(*case);
        }
        let output = filter.as_mut().expect("filter").tick(number(input));
        for (actual, expected) in [(output.low, low), (output.band, band), (output.high, high)] {
            assert!(
                (actual - number(expected)).abs() <= 0.00005,
                "case {case}, frame {frames}: {actual} != {expected}"
            );
        }
        frames += 1;
    }
    assert_eq!(frames, 768);
}

#[test]
fn shared_delay_tracks_causal_upstream_linear_reads() {
    let mut previous = None;
    let mut storage = [0.0; 16];
    let mut cursor = DelayCursor::default();
    let mut frames = 0;
    for row in include_str!("fixtures/stmlib_delay.tsv").lines().skip(1) {
        let fields: Vec<_> = row.split('\t').collect();
        let [case, input, delay, feedback, expected] = fields.as_slice() else {
            panic!("invalid reference row");
        };
        if previous != Some(*case) {
            cursor.reset(&mut storage);
            previous = Some(*case);
        }
        let actual = cursor
            .tick(
                &mut storage,
                number(input),
                f64::from(number(delay)),
                number(feedback),
            )
            .expect("valid delay");
        assert!(
            (actual - number(expected)).abs() <= 0.000001,
            "case {case}, frame {frames}: {actual} != {expected}"
        );
        frames += 1;
    }
    assert_eq!(frames, 384);
}
