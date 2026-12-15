use rove_audio::{
    granular::{Cloud, Envelope, GrainSpec, Granular, SpawnError, MAX_GRAINS},
    sample::Sample,
};

fn engine(frames: Vec<[f32; 2]>) -> Granular {
    Granular::new(Sample::new(48000, frames).expect("sample"), 48000, 42).expect("engine")
}

fn spec() -> GrainSpec {
    GrainSpec {
        position: 0.0,
        duration: 5,
        speed: 1.0,
        gain: 1.0,
        pan: 0.0,
        envelope: Envelope::Triangle,
    }
}

#[test]
fn forward_reverse_and_wrap() {
    let frames = vec![[0.0; 2], [0.25; 2], [0.5; 2], [0.75; 2]];
    let mut forward = engine(frames.clone());
    let mut reverse = engine(frames);
    assert_eq!(forward.spawn(spec()), Ok(()));
    assert_eq!(
        reverse.spawn(GrainSpec {
            speed: -1.0,
            ..spec()
        }),
        Ok(())
    );
    for (a, b) in [0.0, 0.125, 0.5, 0.375, 0.0]
        .into_iter()
        .zip([0.0, 0.375, 0.5, 0.125, 0.0])
    {
        assert_eq!(forward.tick(), [a; 2]);
        assert_eq!(reverse.tick(), [b; 2]);
    }
    assert_eq!(forward.active(), 0);
    assert_eq!(reverse.active(), 0);
}

#[test]
fn envelopes_and_stereo_balance() {
    for shape in [Envelope::Triangle, Envelope::Hann, Envelope::Parabolic] {
        let mut grain = engine(vec![[0.5, -0.5]; 8]);
        assert_eq!(
            grain.spawn(GrainSpec {
                envelope: shape,
                pan: 1.0,
                ..spec()
            }),
            Ok(())
        );
        assert_eq!(grain.tick(), [0.0; 2]);
        assert!(grain.tick()[1] < 0.0);
        assert_eq!(grain.tick(), [0.0, -0.5]);
        assert!(grain.tick()[1] < 0.0);
        assert_eq!(grain.tick(), [0.0; 2]);
        assert_eq!(grain.tick(), [0.0; 2]);
    }
}

#[test]
fn bounded_pool_and_invalid_controls() {
    let mut grain = engine(vec![[0.25; 2]; 8]);
    for _ in 0..MAX_GRAINS {
        assert_eq!(grain.spawn(spec()), Ok(()));
    }
    assert_eq!(grain.spawn(spec()), Err(SpawnError::Full));
    assert_eq!(grain.dropped(), 1);
    assert_eq!(
        grain.spawn(GrainSpec {
            position: f64::NAN,
            ..spec()
        }),
        Err(SpawnError::Invalid)
    );
    assert_eq!(grain.active(), MAX_GRAINS);
    for _ in 0..5 {
        grain.tick();
    }
    assert_eq!(grain.active(), 0);
    assert_eq!(grain.spawn(spec()), Ok(()));
}

#[test]
fn cloud_is_partition_invariant_and_seeded() {
    let frames: Vec<_> = (0..256)
        .map(|i| [i as f32 / 256.0, -(i as f32 / 256.0)])
        .collect();
    let mut a = engine(frames.clone());
    let mut b = engine(frames);
    let cloud = Cloud {
        grain: GrainSpec {
            position: 100.0,
            duration: 64,
            gain: 0.1,
            ..spec()
        },
        period: 7,
        position_jitter: 80.0,
        speed_jitter: 0.5,
        stereo_spread: 0.8,
        reverse_probability: 0.25,
    };
    assert!(a.set_cloud(Some(cloud)));
    assert!(b.set_cloud(Some(cloud)));
    assert!(!a.set_cloud(Some(Cloud {
        period: 0,
        ..cloud
    })));
    let expected: Vec<_> = (0..1024).map(|_| a.tick()).collect();
    let mut actual = Vec::new();
    for block in (0..1024).step_by(37) {
        actual.extend((block..(block + 37).min(1024)).map(|_| b.tick()));
    }
    assert_eq!(actual, expected);
    assert!(actual.iter().flatten().all(|x| x.is_finite()));
    assert!(actual.iter().flatten().any(|x| x.abs() > 0.01));
    assert!(a.set_cloud(None));
    for _ in 0..64 {
        a.tick();
    }
    assert_eq!(a.active(), 0);
}

#[test]
fn fractional_speed_accounts_for_source_rate() {
    let frames = vec![[0.0; 2], [0.5; 2], [1.0; 2], [0.5; 2]];
    let sample = Sample::new(24000, frames).expect("sample");
    let mut grain = Granular::new(sample, 48000, 42).expect("engine");
    assert_eq!(grain.spawn(spec()), Ok(()));
    assert_eq!(grain.tick(), [0.0; 2]);
    assert_eq!(grain.tick(), [0.125; 2]);
    assert_eq!(grain.tick(), [0.5; 2]);
}
