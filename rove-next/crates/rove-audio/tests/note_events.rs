use rove_audio::{
    graph::{
        events::{ControlEvent, TimedEvent},
        Graph, ParameterRoute,
    },
    BlockError,
};
use rove_bridge::ParameterEvent;
use rove_sdk::{midi::NoteEvent, AudioConfig, PrepareError, Processor};

#[derive(Default)]
struct Gate {
    held: bool,
    level: f32,
}

impl Processor for Gate {
    fn prepare(&mut self, _: AudioConfig) -> Result<(), PrepareError> {
        Ok(())
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        let value = if self.held { self.level } else { 0.0 };
        left.fill(value);
        right.fill(value);
    }

    fn note(&mut self, event: NoteEvent) -> bool {
        self.held = matches!(event, NoteEvent::On { .. });
        true
    }

    fn set_parameter(&mut self, _: u32, value: f32) -> bool {
        self.level = value;
        true
    }
}

#[test]
fn notes_and_parameters_share_sample_order_without_allocations() {
    let mut graph =
        Graph::new(rove_sdk::TARGET, vec![Box::new(Gate::default())], &[], 0, 0).expect("graph");
    graph
        .configure_parameters(vec![ParameterRoute {
            node: 0,
            local_id: 0,
        }])
        .expect("routes");
    let on = NoteEvent::On {
        channel: 0,
        key: 60,
        velocity: 100,
    };
    let events = [
        TimedEvent {
            offset: 2,
            event: ControlEvent::Note { node: 0, event: on },
        },
        TimedEvent {
            offset: 2,
            event: ControlEvent::Parameter(ParameterEvent {
                slot: 0,
                value: 0.5,
            }),
        },
        TimedEvent {
            offset: 5,
            event: ControlEvent::Note {
                node: 0,
                event: NoteEvent::Off {
                    channel: 0,
                    key: 60,
                },
            },
        },
    ];
    let (mut l, mut r) = ([0.0; 8], [0.0; 8]);
    let measured = allocation_counter::measure(|| {
        let report = graph
            .process_events(&mut l, &mut r, &events)
            .expect("render");
        assert_eq!(report.accepted, 3);
    });
    assert_eq!(l, [0.0, 0.0, 0.5, 0.5, 0.5, 0.0, 0.0, 0.0]);
    assert_eq!(r, l);
    assert_eq!(measured.count_total, 0);
    assert_eq!(measured.count_current, 0);

    let invalid = [TimedEvent {
        offset: 0,
        event: ControlEvent::Note {
            node: 0,
            event: NoteEvent::Off {
                channel: 16,
                key: 60,
            },
        },
    }];
    assert_eq!(
        graph.process_events(&mut l, &mut r, &invalid),
        Err(BlockError::InvalidEvents)
    );
}
