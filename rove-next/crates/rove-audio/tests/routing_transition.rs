use rove_audio::{
    exchange,
    graph::{Graph, PreparedRouting},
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

#[test]
fn smoothed_handoff_is_continuous_bounded_partition_independent_and_allocation_free() {
    let mut graph = Graph::new(
        TARGET,
        vec![Box::new(Constant(0.5)), Box::new(Constant(-0.5))],
        &[],
        0,
        0,
    )
    .expect("graph");
    let (mut control, mut audio) = exchange::channel();
    let plan = PreparedRouting::new(2, &[], 0, 1).expect("plan");
    assert!(control.submit(plan).is_ok());
    let (mut l, mut r) = ([0.0; 4], [0.0; 4]);
    graph.process(&mut l, &mut r).expect("old");
    assert_eq!(l, [0.5; 4]);
    let measured = allocation_counter::measure(|| {
        assert_eq!(
            audio.poll_smoothed(&mut graph, 5),
            exchange::Poll::Installed
        );
        graph.process(&mut l[..2], &mut r[..2]).expect("first");
        assert_eq!(&l[..2], &[0.5, 0.25]);
        assert_eq!(&r[..2], &[-0.5, -0.25]);
        graph.process(&mut l, &mut r).expect("rest");
        assert_eq!(l, [0.0, -0.25, -0.5, -0.5]);
        assert_eq!(r, [0.0, 0.25, 0.5, 0.5]);
    });
    assert_eq!(measured.count_total, 0);
    assert_eq!(measured.count_current, 0);
    let retired = control.collect().expect("retired");
    assert!(retired.result.is_ok());
    assert!(control.submit(retired.plan).is_ok());
    assert_eq!(audio.poll_smoothed(&mut graph, 1), exchange::Poll::Rejected);
    assert!(control.collect().expect("rejected").result.is_err());
    graph.process(&mut l, &mut r).expect("unchanged");
    assert_eq!(l, [-0.5; 4]);
}
