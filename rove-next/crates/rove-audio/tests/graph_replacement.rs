use rove_audio::{
    exchange::Poll,
    graph::{
        replacement::{self, Proposal},
        BuildError, Graph,
    },
};
use rove_sdk::{AudioConfig, PrepareError, Processor, TARGET};

struct Constant(f32);
impl Processor for Constant {
    fn prepare(&mut self, _: AudioConfig) -> Result<(), PrepareError> {
        Ok(())
    }
    fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        l.fill(self.0);
        r.fill(-self.0);
    }
}

fn graph(count: usize, value: f32, config: AudioConfig) -> Graph {
    let nodes = (0..count)
        .map(|_| Box::new(Constant(value)) as Box<dyn Processor>)
        .collect();
    Graph::new(config, nodes, &[], 0, count - 1).expect("graph")
}

#[test]
fn node_add_remove_handoff_is_bounded_and_does_not_allocate_or_free() {
    let mut active = graph(1, 0.5, TARGET);
    let (mut control, mut audio) = replacement::channel();
    assert!(control
        .submit(Proposal {
            graph: graph(3, -0.5, TARGET),
            frames: 5
        })
        .is_ok());
    let (mut l, mut r) = ([0.0; 4], [0.0; 4]);
    active.process(&mut l, &mut r).expect("old");
    let measured = allocation_counter::measure(|| {
        assert_eq!(audio.poll(&mut active), Poll::Installed);
        active.process(&mut l[..2], &mut r[..2]).expect("first");
        assert_eq!(&l[..2], &[0.5, 0.25]);
        active.process(&mut l, &mut r).expect("rest");
        assert_eq!(l, [0.0, -0.25, -0.5, -0.5]);
        assert_eq!(r, [0.0, 0.25, 0.5, 0.5]);
    });
    assert_eq!(measured.count_total, 0);
    assert_eq!(measured.count_current, 0);
    let old = control.collect().expect("old graph");
    assert_eq!(old.result, Ok(()));
    assert!(control
        .submit(Proposal {
            graph: old.graph,
            frames: 2
        })
        .is_ok());
    assert_eq!(audio.poll(&mut active), Poll::Installed);
    active.process(&mut l, &mut r).expect("remove");
    assert_eq!(l, [-0.5, 0.5, 0.5, 0.5]);
    drop(control.collect().expect("retired"));
    let incompatible = AudioConfig {
        sample_rate: 44100,
        ..TARGET
    };
    assert!(control
        .submit(Proposal {
            graph: graph(1, 0.0, incompatible),
            frames: 2
        })
        .is_ok());
    assert_eq!(audio.poll(&mut active), Poll::Rejected);
    assert_eq!(
        control.collect().expect("rejected").result,
        Err(BuildError::IncompatibleRouting)
    );
    active.process(&mut l, &mut r).expect("unchanged");
    assert_eq!(l, [0.5; 4]);
}
