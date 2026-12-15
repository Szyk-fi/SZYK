use rove_audio::{
    granular::Envelope,
    live_granular::LiveSpec,
    texture::{Schedule, Texture},
};

fn grain() -> LiveSpec {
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
fn scheduler_is_deterministic_and_counts_rejected_history() {
    let mut a = Texture::new(48000, 64, 42).expect("texture");
    let mut b = Texture::new(48000, 64, 42).expect("texture");
    let schedule = Schedule {
        grain: grain(),
        period: 3,
        delay_jitter: 2,
        stereo_spread: 0.5,
        reverse_probability: 0.25,
    };
    assert!(a.set_schedule(Some(schedule)));
    assert!(b.set_schedule(Some(schedule)));
    assert!(!a.set_schedule(Some(Schedule {
        period: 0,
        ..schedule
    })));
    for i in 0..1024 {
        let input = [((i % 31) as f32 / 31.0) - 0.5; 2];
        assert_eq!(a.tick(input), b.tick(input));
    }
    assert_eq!(a.counts(), b.counts());
    assert!(a.counts().spawned > 0);
    assert!(a.counts().history_rejected > 0);
}

#[test]
fn pending_resume_waits_for_grains() {
    let mut effect = Texture::new(48000, 8, 42).expect("texture");
    for _ in 0..8 {
        effect.tick([0.5; 2]);
    }
    effect.request_freeze(true);
    effect
        .trigger(LiveSpec {
            delay: 3,
            speed: -1.0,
            ..grain()
        })
        .expect("reverse");
    effect.request_freeze(false);
    assert!(effect.resume_pending());
    assert!(effect.frozen());
    assert!(effect.trigger(grain()).is_err());
    for _ in 0..6 {
        effect.tick([0.0; 2]);
    }
    assert!(!effect.resume_pending());
    assert!(!effect.frozen());
}

#[test]
fn dry_mix_and_parameter_validation() {
    let mut effect = Texture::new(48000, 32, 42).expect("texture");
    assert!(effect.set_mix(0.0, 0));
    assert!(!effect.set_mix(f32::NAN, 1));
    assert!(!effect.set_diffusion(0.9, 0.5, 0));
    assert_eq!(effect.tick([0.25, -0.5]), [0.25, -0.5]);
}
