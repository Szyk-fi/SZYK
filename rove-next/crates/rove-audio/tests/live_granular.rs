use rove_audio::{
    capture::Capture,
    granular::Envelope,
    live_granular::{LiveError, LiveGranular, LiveSpec},
};

fn spec() -> LiveSpec {
    LiveSpec {
        delay: 7,
        duration: 5,
        speed: 1.0,
        gain: 1.0,
        pan: 0.0,
        envelope: Envelope::Triangle,
    }
}

#[test]
fn absolute_history_and_fractional_reads() {
    let mut capture = Capture::new(4).expect("capture");
    assert_eq!(capture.read(0), None);
    for i in 0..6 {
        assert!(capture.record([i as f32 / 8.0; 2]));
    }
    assert_eq!(capture.oldest(), 2);
    assert_eq!(capture.head(), 6);
    assert_eq!(capture.read(1), None);
    assert_eq!(capture.read(2), Some([0.25; 2]));
    assert_eq!(capture.interpolate(4, 0.5), Some([0.5625; 2]));
    assert_eq!(capture.interpolate(5, 0.5), None);
    capture.set_frozen(true);
    assert!(!capture.record([1.0; 2]));
    assert_eq!(capture.head(), 6);
}

#[test]
fn reads_precede_recording() {
    let mut live = LiveGranular::new(16).expect("engine");
    assert_eq!(live.spawn(spec()), Err(LiveError::History));
    for i in 0..8 {
        live.tick([i as f32 / 8.0; 2]);
    }
    assert_eq!(live.spawn(spec()), Ok(()));
    for value in [0.0, 0.0625, 0.25, 0.1875, 0.0] {
        assert_eq!(live.tick([1.0; 2]), [value; 2]);
    }
    assert_eq!(live.active(), 0);
    assert_eq!(live.captured(), 13);
    assert_eq!(live.dropped(), 0);
}

#[test]
fn freeze_reverse_and_safe_resume() {
    let mut live = LiveGranular::new(8).expect("engine");
    for i in 0..8 {
        live.tick([i as f32 / 8.0; 2]);
    }
    let reverse = LiveSpec {
        delay: 3,
        speed: -1.0,
        ..spec()
    };
    assert_eq!(live.spawn(reverse), Err(LiveError::History));
    assert!(live.set_frozen(true));
    assert_eq!(live.spawn(reverse), Ok(()));
    assert!(!live.set_frozen(false));
    for value in [0.0, 0.1875, 0.25, 0.0625, 0.0] {
        assert_eq!(live.tick([1.0; 2]), [value; 2]);
    }
    assert!(live.frozen());
    assert!(live.set_frozen(false));
    assert_eq!(live.active(), 0);
}

#[test]
fn overlap_normalization_and_pool_capacity() {
    let mut live = LiveGranular::new(32).expect("engine");
    for _ in 0..16 {
        live.tick([0.5; 2]);
    }
    assert!(live.set_feedback(0.9));
    assert!(!live.set_feedback(1.0));
    assert!(live.set_frozen(true));
    for _ in 0..64 {
        assert_eq!(live.spawn(spec()), Ok(()));
    }
    assert_eq!(live.spawn(spec()), Err(LiveError::Full));
    assert_eq!(live.dropped(), 1);
    assert_eq!(live.tick([0.0; 2]), [0.0; 2]);
    assert_eq!(live.tick([0.0; 2]), [0.5; 2]);
    assert_eq!(live.tick([0.0; 2]), [0.5; 2]);
    assert!(live.set_frozen(false));
    for _ in 0..16 {
        assert!(live.tick([1.0; 2]).iter().all(|x| x.abs() <= 1.0));
    }
}

#[test]
fn no_future_or_overwritten_samples() {
    let mut live = LiveGranular::new(8).expect("engine");
    for _ in 0..8 {
        live.tick([0.5; 2]);
    }
    let future = LiveSpec {
        delay: 0,
        ..spec()
    };
    assert_eq!(live.spawn(future), Err(LiveError::History));
    let slow = LiveSpec {
        speed: 0.125,
        ..spec()
    };
    assert_eq!(live.spawn(slow), Err(LiveError::History));
    assert!(live.set_frozen(true));
    assert_eq!(live.spawn(slow), Ok(()));
    assert!(!live.set_frozen(false));
    for _ in 0..5 {
        live.tick([0.0; 2]);
    }
    assert!(live.set_frozen(false));
}
