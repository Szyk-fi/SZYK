use rove_audio::{
    legacy_adsr::LegacyAdsr,
    signal_graph::{Connection, Endpoint, Error, SignalGraph},
};
use rove_sdk::{
    signal::{Kind, Port, SignalProcessor},
    AudioConfig, PrepareError,
};

const CV: [Port; 1] = [Port {
    id: "cv",
    kind: Kind::Cv,
}];
const GATE: [Port; 1] = [Port {
    id: "gate",
    kind: Kind::Gate,
}];

struct Pass(bool);

impl SignalProcessor for Pass {
    fn inputs(&self) -> &'static [Port] {
        if self.0 {
            &GATE
        } else {
            &CV
        }
    }
    fn outputs(&self) -> &'static [Port] {
        self.inputs()
    }
    fn prepare(&mut self, _: AudioConfig) -> Result<(), PrepareError> {
        Ok(())
    }
    fn tick(&mut self, input: &[f32], output: &mut [f32]) {
        output.copy_from_slice(input);
    }
}

fn ep(node: usize, port: usize) -> Endpoint {
    Endpoint { node, port }
}
fn edge(from: Endpoint, to: Endpoint, delayed: bool) -> Connection {
    Connection { from, to, delayed }
}

#[test]
fn typed_gate_drives_adsr_and_cv_propagates_in_the_same_sample() {
    let mut graph = SignalGraph::new(
        rove_sdk::TARGET,
        vec![
            Box::new(Pass(true)),
            Box::new(LegacyAdsr::default()),
            Box::new(Pass(false)),
        ],
        &[
            edge(ep(0, 0), ep(1, 0), false),
            edge(ep(1, 0), ep(2, 0), false),
        ],
    )
    .expect("graph");
    assert_eq!(graph.set_input(ep(0, 0), 0.5), Err(Error::InvalidValue));
    assert_eq!(graph.set_input(ep(1, 0), 1.0), Err(Error::DrivenInput));
    assert!(graph.set_control(1, 0, 0.0));
    graph.set_input(ep(0, 0), 1.0).expect("gate");
    let measured = allocation_counter::measure(|| {
        for _ in 0..128 {
            graph.tick();
            assert_eq!(graph.output(ep(1, 0)), graph.output(ep(2, 0)));
        }
    });
    assert!(graph.output(ep(2, 0)).expect("output") > 0.9);
    assert_eq!(measured.count_total, 0);
    assert_eq!(measured.count_current, 0);
}

#[test]
fn type_errors_and_instant_cycles_are_rejected() {
    assert!(matches!(
        SignalGraph::new(
            rove_sdk::TARGET,
            vec![Box::new(Pass(false)), Box::new(Pass(true))],
            &[edge(ep(0, 0), ep(1, 0), false)]
        ),
        Err(Error::KindMismatch)
    ));
    assert!(matches!(
        SignalGraph::new(
            rove_sdk::TARGET,
            vec![Box::new(Pass(false))],
            &[edge(ep(0, 0), ep(0, 0), false)]
        ),
        Err(Error::Graph(_))
    ));
    assert!(matches!(
        SignalGraph::new(
            rove_sdk::TARGET,
            vec![Box::new(Pass(false)), Box::new(Pass(false))],
            &[
                edge(ep(0, 0), ep(1, 0), false),
                edge(ep(0, 0), ep(1, 0), true)
            ]
        ),
        Err(Error::DrivenInput)
    ));
}

#[test]
fn delayed_control_edge_is_exactly_one_sample() {
    let mut graph = SignalGraph::new(
        rove_sdk::TARGET,
        vec![Box::new(Pass(false)), Box::new(Pass(false))],
        &[edge(ep(0, 0), ep(1, 0), true)],
    )
    .expect("graph");
    for (input, expected) in [(0.25, 0.0), (0.5, 0.25), (-1.0, 0.5), (0.0, -1.0)] {
        graph.set_input(ep(0, 0), input).expect("input");
        graph.tick();
        assert_eq!(graph.output(ep(1, 0)), Some(expected));
    }
}
