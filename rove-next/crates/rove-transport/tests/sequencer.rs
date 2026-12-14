use rove_transport::sequencer::{
    euclidean, Edge, Error, Events, Pattern, Sequencer, Step, LANES, MAX_BLOCK,
};

fn pattern() -> Pattern {
    let mut pattern = Pattern::default();
    pattern.lanes[0].steps[0] = Step {
        velocity: 127,
        probability: 100,
    };
    pattern.lanes[0].steps[1] = Step {
        velocity: 90,
        probability: 100,
    };
    pattern
}

fn collect(seq: &mut Sequencer, frames: u32, block: u32) -> Vec<(u64, u8, Edge)> {
    let mut output = Events::default();
    let mut events = Vec::new();
    let mut remaining = frames;
    while remaining > 0 {
        let start = seq.frame();
        let size = remaining.min(block);
        seq.advance(size, &mut output).expect("advance");
        events.extend(
            output
                .as_slice()
                .iter()
                .map(|e| (start + u64::from(e.offset), e.lane, e.edge)),
        );
        remaining -= size;
    }
    events
}

#[test]
fn sixteenth_notes_have_exact_sample_offsets_and_boundary_ownership() {
    let mut seq = Sequencer::new(48000, 120.0, pattern()).expect("sequencer");
    seq.start();
    assert_eq!(
        collect(&mut seq, 12000, 128),
        vec![
            (0, 0, Edge::On(127)),
            (3000, 0, Edge::Off),
            (6000, 0, Edge::On(90)),
            (9000, 0, Edge::Off),
        ]
    );
    let mut seq = Sequencer::new(48000, 120.0, pattern()).expect("sequencer");
    seq.start();
    assert_eq!(collect(&mut seq, 6000, 128).len(), 2);
    assert_eq!(collect(&mut seq, 1, 1), vec![(6000, 0, Edge::On(90))]);
}

#[test]
fn tempo_continuity_swing_and_stop_releases() {
    let mut p = pattern();
    p.swing_ticks = 120;
    let mut seq = Sequencer::new(48000, 120.0, p).expect("sequencer");
    seq.start();
    assert_eq!(collect(&mut seq, 1500, 128), vec![(0, 0, Edge::On(127))]);
    assert!(seq.set_pattern(p).is_err());
    let beat = seq.beat();
    seq.set_bpm(60.0).expect("tempo");
    assert_eq!(seq.beat(), beat);
    // Off at beat 0.125 (4500 frames total); the swung second
    // step at beat 0.375 is 16500 frames from the initial start.
    assert_eq!(
        collect(&mut seq, 15001, 127),
        vec![(4500, 0, Edge::Off), (16500, 0, Edge::On(90))]
    );
    let mut out = Events::default();
    seq.stop(&mut out).expect("stop");
    assert_eq!(out.as_slice().len(), 1);
    assert_eq!(out.as_slice()[0].edge, Edge::Off);
    assert!(!seq.running());
    let frame = seq.frame();
    seq.advance(128, &mut out).expect("stopped");
    assert!(out.as_slice().is_empty());
    assert_eq!(seq.frame(), frame);
    seq.start();
    assert_eq!(collect(&mut seq, 1, 1), vec![(0, 0, Edge::On(127))]);
}

#[test]
fn probability_is_seeded_and_independent_of_block_partition() {
    let mut p = Pattern {
        seed: 12345,
        swing_ticks: 97,
        ..Pattern::default()
    };
    for lane in &mut p.lanes {
        lane.steps.fill(Step {
            velocity: 100,
            probability: 43,
        });
    }
    p.lanes[0].steps.fill(Step {
        velocity: 100,
        probability: 0,
    });
    let mut a = Sequencer::new(44100, 137.0, p).expect("a");
    let mut b = Sequencer::new(44100, 137.0, p).expect("b");
    a.start();
    b.start();
    let x = collect(&mut a, 200_000, 128);
    let y = collect(&mut b, 200_000, 997);
    assert_eq!(x, y);
    assert!(x.iter().all(|event| event.1 != 0));
    assert!(x.iter().any(|event| matches!(event.2, Edge::On(_))));
    assert!(x.iter().any(|event| matches!(event.2, Edge::Off)));
}

#[test]
fn dense_patterns_have_bounded_output_and_off_precedes_on() {
    let mut p = Pattern {
        swing_ticks: 120,
        ..Pattern::default()
    };
    for lane in &mut p.lanes {
        lane.steps.fill(Step {
            velocity: 127,
            probability: 100,
        });
    }
    let mut seq = Sequencer::new(8000, 300.0, p).expect("sequencer");
    seq.start();
    let mut out = Events::default();
    for _ in 0..16 {
        seq.advance(MAX_BLOCK, &mut out).expect("dense block");
        assert!(out.as_slice().windows(2).all(|pair| {
            pair[0].offset < pair[1].offset
                || (pair[0].offset == pair[1].offset
                    && !(matches!(pair[0].edge, Edge::On(_))
                        && pair[1].edge == Edge::Off))
        }));
    }
    seq.stop(&mut out).expect("stop");
    assert!(out.as_slice().len() <= LANES);
    seq.start();
    let frame = seq.frame();
    assert_eq!(seq.advance(MAX_BLOCK + 1, &mut out), Err(Error::InvalidBlock));
    assert_eq!(seq.frame(), frame);
    assert!(out.as_slice().is_empty());
    assert!(seq.set_bpm(f64::NAN).is_err());
    assert!(Sequencer::new(7999, 120.0, p).is_err());
}

#[test]
fn euclidean_pulses_and_rotation() {
    for length in 1..=16 {
        for pulses in 0..=length {
            for rotation in 0..length {
                let steps = euclidean(length, pulses, rotation).expect("valid");
                assert_eq!(steps.iter().filter(|&&on| on).count(), usize::from(pulses));
                assert!(steps[usize::from(length)..].iter().all(|&on| !on));
            }
        }
    }
    assert_eq!(
        &euclidean(8, 3, 0).expect("pattern")[..8],
        &[true, false, false, true, false, false, true, false]
    );
    assert_eq!(
        &euclidean(8, 3, 1).expect("rotation")[..8],
        &[false, true, false, false, true, false, false, true]
    );
    assert!(euclidean(0, 0, 0).is_none());
    assert!(euclidean(8, 9, 0).is_none());
}
