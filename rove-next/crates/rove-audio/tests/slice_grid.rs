use rove_audio::{
    analysis::{analyze, beat_grid, slicing, Pitch, Tempo},
    sample::Sample,
};

fn tone() -> Sample {
    let frames = (0..48000)
        .map(|i| {
            let v = (core::f64::consts::TAU * 440.0 * f64::from(i) / 48000.0).sin() as f32 * 0.5;
            [v, -v]
        })
        .collect();
    Sample::new(48000, frames).expect("sample")
}

#[test]
fn slices_cover_every_source_frame_and_suggest_tuning() {
    let sample = tone();
    let mut report = analyze(&sample).expect("analysis");
    report.onsets = vec![10, 12000, 12010, 24000, 36000, 47999];
    let regions = slicing::plan(&sample, &report, 100).expect("plan");
    assert_eq!(regions.len(), 4);
    assert_eq!(regions.first().expect("first").start, 0);
    assert_eq!(regions.last().expect("last").end, 48000);
    for pair in regions.windows(2) {
        assert_eq!(pair[0].end, pair[1].start);
    }
    for region in &regions {
        assert!(region.end - region.start >= 4800);
        let root = region.root.expect("root");
        assert_eq!(root.midi, 69);
        assert!(root.correction_cents.abs() < 5.0);
    }
    let root = slicing::root_note(Pitch {
        hz: 445.0,
        midi: 69.2,
        periodicity: 0.95,
    })
    .expect("root");
    assert!((root.correction_cents + 20.0).abs() < 1e-8);
    assert!(slicing::root_note(Pitch {
        hz: 440.0,
        midi: 69.0,
        periodicity: 0.5
    })
    .is_none());
    report.onsets = vec![20000, 10000];
    assert_eq!(
        slicing::plan(&sample, &report, 100),
        Err(slicing::Error::Invalid)
    );
    report.onsets = (2000..47000).step_by(2000).collect();
    assert_eq!(
        slicing::plan(&sample, &report, 10),
        Err(slicing::Error::Capacity)
    );
}

#[test]
fn grid_phase_is_robust_to_small_jitter_and_rejects_mixed_pulses() {
    let sample = Sample::new(48000, vec![[0.0; 2]; 240000]).expect("sample");
    let mut report = analyze(&sample).expect("analysis");
    report.tempo = Some(Tempo {
        bpm: 120.0,
        regularity: 1.0,
    });
    report.onsets = (0..10).map(|i| 12000 + 24000 * i + (i % 3) * 10).collect();
    let grid = beat_grid::estimate(&report).expect("grid");
    assert_eq!(grid.beats.len(), 10);
    assert!((grid.phase - 12010.0).abs() < 1e-6);
    assert_eq!(grid.alignment, 1.0);
    for pair in grid.beats.windows(2) {
        assert_eq!(pair[1] - pair[0], 24000);
    }
    report.onsets = (0..10).map(|i| 12000 + i * 12000).collect();
    assert!(beat_grid::estimate(&report).is_none());
    report.tempo = None;
    assert!(beat_grid::estimate(&report).is_none());
}
