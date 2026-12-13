use rove_bridge::{channel, ParameterEvent, PushError};

fn event(slot: u32) -> ParameterEvent {
    ParameterEvent {
        slot,
        value: slot as f32 * 0.25,
    }
}

#[test]
fn full_queue_preserves_fifo_and_wraps() {
    assert!(channel(3).is_none());
    let (mut tx, mut rx) = channel(4).expect("capacity");
    for start in (0..100).step_by(4) {
        for slot in start..start + 4 {
            assert_eq!(tx.try_push(event(slot)), Ok(()));
        }
        assert_eq!(tx.try_push(event(999)), Err(PushError::Full));
        for slot in start..start + 4 {
            assert_eq!(rx.try_pop(), Some(event(slot)));
        }
        assert_eq!(rx.try_pop(), None);
    }
    assert_eq!(
        tx.try_push(ParameterEvent {
            slot: 0,
            value: f32::NAN
        }),
        Err(PushError::InvalidValue)
    );
}

#[test]
fn drain_is_bounded() {
    let (mut tx, mut rx) = channel(4).expect("capacity");
    for slot in 0..4 {
        tx.try_push(event(slot)).expect("space");
    }
    let mut seen = Vec::new();
    assert_eq!(rx.drain(2, |e| seen.push(e.slot)), 2);
    assert_eq!(seen, [0, 1]);
    assert_eq!(rx.drain(usize::MAX, |e| seen.push(e.slot)), 2);
    assert_eq!(seen, [0, 1, 2, 3]);
}

#[test]
fn concurrent_transfer_preserves_every_event() {
    use std::{
        thread,
        time::{Duration, Instant},
    };
    let (mut tx, mut rx) = channel(64).expect("capacity");
    let writer = thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(10);
        for slot in 0..100_000 {
            loop {
                match tx.try_push(event(slot)) {
                    Ok(()) => break,
                    Err(PushError::Full) => {
                        assert!(Instant::now() < deadline, "writer timeout");
                        thread::yield_now();
                    }
                    Err(e) => panic!("unexpected error: {e:?}"),
                }
            }
        }
    });
    let deadline = Instant::now() + Duration::from_secs(10);
    for slot in 0..100_000 {
        loop {
            if let Some(value) = rx.try_pop() {
                assert_eq!(value, event(slot));
                break;
            }
            assert!(Instant::now() < deadline, "reader timeout");
            thread::yield_now();
        }
    }
    writer.join().expect("writer finished");
    assert_eq!(rx.try_pop(), None);
}
