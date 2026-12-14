use rove_runtime::{
    audio_timing::{RenderTiming, DEADLINE_NS},
    pcm_queue::{Error, PcmQueue, CAPACITY_FRAMES},
};

#[test]
fn timing_counts_deadline_misses_and_bounds_percentiles() {
    let mut timing = RenderTiming::default();
    assert_eq!(timing.summary().blocks, 0);
    for _ in 0..95 {
        timing.record(100_001);
    }
    for _ in 0..4 {
        timing.record(DEADLINE_NS);
    }
    timing.record(20_000_000);
    let s = timing.summary();
    assert_eq!(s.blocks, 100);
    assert_eq!(s.misses, 1);
    assert_eq!(s.p95_upper_ns, 200_000);
    assert_eq!(s.p99_upper_ns, 2_700_000);
    assert_eq!(s.max_ns, 20_000_000);
    assert_eq!(
        s.mean_ns,
        (95 * 100_001 + 4 * DEADLINE_NS + 20_000_000) / 100
    );
}

#[test]
fn queue_wraps_preserves_stereo_and_silences_missing_frames() {
    let mut queue = PcmQueue::default();
    let l = [0.25; CAPACITY_FRAMES];
    let r = [-0.5; CAPACITY_FRAMES];
    queue.push(&l, &r).expect("fill");
    assert_eq!(queue.push(&[0.0], &[0.0]), Err(Error::Full));
    let (mut left, mut right) = ([0.0; 3], [0.0; 3]);
    queue.pull(&mut left, &mut right).expect("first");
    assert_eq!(left, [0.25; 3]);
    assert_eq!(right, [-0.5; 3]);
    queue.push(&[0.75; 3], &[-0.25; 3]).expect("wrap");
    let (mut rest_l, mut rest_r) = ([0.0; CAPACITY_FRAMES], [0.0; CAPACITY_FRAMES]);
    queue.pull(&mut rest_l, &mut rest_r).expect("rest");
    assert_eq!(&rest_l[CAPACITY_FRAMES - 3..], &[0.75; 3]);
    assert_eq!(&rest_r[CAPACITY_FRAMES - 3..], &[-0.25; 3]);
    queue.push(&[0.1], &[0.2]).expect("one");
    queue.pull(&mut left, &mut right).expect("underrun");
    assert_eq!(left, [0.1, 0.0, 0.0]);
    assert_eq!(right, [0.2, 0.0, 0.0]);
    assert_eq!(queue.queued(), 0);
    assert_eq!(queue.stats().overruns, 1);
    assert_eq!(queue.stats().underruns, 1);
    assert_eq!(queue.stats().silent, 2);
    assert_eq!(queue.stats().high_water, CAPACITY_FRAMES);
    assert_eq!(queue.stats().pushed, queue.stats().delivered);
    assert_eq!(queue.push(&[f32::NAN], &[0.0]), Err(Error::InvalidBuffer));
}
