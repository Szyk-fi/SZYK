use rove_audio::{
    graph::{
        combined::{Combined, Error, Event, ModulationRoute},
        events::{ControlEvent, TimedEvent},
        Graph, ParameterRoute,
    },
    legacy_adsr::LegacyAdsr,
    reference_synth::ReferenceSynth,
    signal_graph::{Endpoint, SignalGraph},
    BlockError,
};
use rove_sdk::{midi::NoteEvent, signal::SignalProcessor, AudioConfig, Processor};

const OUT: Endpoint = Endpoint { node: 0, port: 0 };
const NOTE: NoteEvent = NoteEvent::On {
    channel: 0,
    key: 69,
    velocity: 127,
};

fn audio(base: f32, config: AudioConfig) -> Graph {
    let mut graph = Graph::new(
        config,
        vec![Box::new(ReferenceSynth::with_gain(base).expect("gain"))],
        &[],
        0,
        0,
    )
    .expect("audio");
    graph
        .configure_parameters(vec![ParameterRoute {
            node: 0,
            local_id: 0,
        }])
        .expect("routes");
    graph
}

fn signals(config: AudioConfig) -> SignalGraph {
    SignalGraph::new(config, vec![Box::new(LegacyAdsr::default())], &[]).expect("signals")
}

fn route(depth: f32) -> ModulationRoute {
    ModulationRoute {
        source: OUT,
        slot: 0,
        depth,
    }
}

fn note(offset: usize) -> Event {
    Event::Audio(TimedEvent {
        offset,
        event: ControlEvent::Note {
            node: 0,
            event: NOTE,
        },
    })
}

fn gate(offset: usize, value: f32) -> Event {
    Event::SignalInput {
        offset,
        endpoint: OUT,
        value,
    }
}

fn render(block: usize) -> Vec<f32> {
    let config = AudioConfig {
        sample_rate: 48000,
        max_frames: 512,
    };
    let mut graph =
        Combined::new(audio(0.0, config), signals(config), vec![route(1.0)]).expect("combined");
    let absolute = [
        note(0),
        Event::SignalControl {
            offset: 0,
            node: 0,
            id: 0,
            value: 0.0,
        },
        gate(37, 1.0),
        gate(511, 0.0),
    ];
    let (mut l, mut r) = (vec![0.0; 1024], vec![0.0; 1024]);
    for (i, (a, b)) in l.chunks_mut(block).zip(r.chunks_mut(block)).enumerate() {
        let start = i * block;
        let local: Vec<_> = absolute
            .iter()
            .filter_map(|&e| {
                let offset = match e {
                    Event::Audio(e) => e.offset,
                    Event::SignalInput { offset, .. } | Event::SignalControl { offset, .. } => {
                        offset
                    }
                };
                if !(start..start + a.len()).contains(&offset) {
                    return None;
                }
                let offset = offset - start;
                Some(match e {
                    Event::Audio(e) => Event::Audio(TimedEvent { offset, ..e }),
                    Event::SignalInput {
                        endpoint, value, ..
                    } => Event::SignalInput {
                        offset,
                        endpoint,
                        value,
                    },
                    Event::SignalControl {
                        node, id, value, ..
                    } => Event::SignalControl {
                        offset,
                        node,
                        id,
                        value,
                    },
                })
            })
            .collect();
        let measured = allocation_counter::measure(|| {
            let report = graph.process(a, b, &local).expect("render");
            assert_eq!(report.accepted, local.len());
            assert_eq!(report.rejected, 0);
        });
        assert_eq!(measured.count_total, 0);
        assert_eq!(measured.count_current, 0);
    }
    assert_eq!(l, r);
    l
}

#[test]
fn legacy_adsr_modulates_audio_sample_accurately_without_allocating() {
    let reference = render(1);
    assert_eq!(reference[..37], [0.0; 37]);
    assert!(reference[37..511].iter().any(|v| v.abs() > 0.02));
    for block in [16, 64, 128, 512] {
        assert_eq!(render(block), reference);
    }
    // Independent sequential processor reference, no combined graph or routing.
    let mut synth = ReferenceSynth::with_gain(1.0).expect("gain");
    synth.prepare(rove_sdk::TARGET).expect("prepare");
    assert!(synth.note(NOTE));
    let mut env = LegacyAdsr::default();
    env.prepare(rove_sdk::TARGET).expect("prepare");
    assert!(env.set_control(0, 0.0));
    for (i, &actual) in reference.iter().enumerate() {
        let mut level = [0.0];
        let held = if (37..511).contains(&i) { 1.0 } else { 0.0 };
        env.tick(&[held, 0.0, 0.0, 0.0, 0.0, 0.0], &mut level);
        let (mut l, mut r) = ([0.0], [0.0]);
        synth.process(&mut l, &mut r);
        assert!((actual - l[0] * level[0]).abs() < 1e-7);
    }
}

#[test]
fn base_controls_survive_modulation_and_zero_offset_restores_base() {
    let mut synth = ReferenceSynth::with_gain(0.25).expect("gain");
    synth.prepare(rove_sdk::TARGET).expect("prepare");
    assert!(synth.note(NOTE));
    assert!(synth.set_modulation(0, -1.0));
    let (mut l, mut r) = ([0.0; 128], [0.0; 128]);
    synth.process(&mut l, &mut r);
    assert_eq!(l, [0.0; 128]);
    assert!(synth.set_parameter(0, 0.5));
    for _ in 0..3 {
        synth.process(&mut l, &mut r);
    }
    assert_eq!(l, [0.0; 128]);
    assert!(!synth.set_modulation(0, f32::NAN));
    assert!(synth.set_modulation(0, 0.0));
    synth.process(&mut l, &mut r);
    assert!(l.iter().any(|v| v.abs() > 0.01));
    assert!(l.iter().all(|v| v.abs() <= 0.5 / 16.0));
}

#[test]
fn invalid_routes_and_schedules_are_rejected() {
    let config = rove_sdk::TARGET;
    assert!(matches!(
        Combined::new(audio(0.0, config), signals(config), vec![route(1.1)]),
        Err(Error::InvalidDepth)
    ));
    assert!(matches!(
        Combined::new(
            audio(0.0, config),
            signals(config),
            vec![route(0.5), route(-0.5)]
        ),
        Err(Error::Duplicate)
    ));
    assert!(matches!(
        Combined::new(
            audio(0.0, config),
            signals(config),
            vec![ModulationRoute {
                slot: 1,
                ..route(1.0)
            }]
        ),
        Err(Error::InvalidDestination)
    ));
    assert!(matches!(
        Combined::new(
            audio(0.0, config),
            signals(config),
            vec![ModulationRoute {
                source: Endpoint { node: 0, port: 1 },
                ..route(1.0)
            }]
        ),
        Err(Error::InvalidSource)
    ));
    let mut graph =
        Combined::new(audio(0.0, config), signals(config), vec![route(1.0)]).expect("combined");
    let (mut l, mut r) = ([1.0; 128], [1.0; 128]);
    assert_eq!(
        graph.process(&mut l, &mut r, &[gate(0, 1.0), note(128)]),
        Err(BlockError::InvalidEvents)
    );
    assert_eq!(graph.signal_output(OUT), Some(0.0));
    assert_eq!(l, [0.0; 128]);
    assert_eq!(r, l);
    let report = graph
        .process(&mut l, &mut r, &[gate(0, 0.5)])
        .expect("render");
    assert_eq!(report.rejected, 1);
    assert_eq!(graph.signal_output(OUT), Some(0.0));
}
