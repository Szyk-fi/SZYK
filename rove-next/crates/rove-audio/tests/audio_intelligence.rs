use rove_audio::analysis::{
    analyze,
    characterize::{tags, Descriptor, Tag, DIMENSIONS, FEATURE_VERSION},
    inference::{Classifier, Error, MAX_HIDDEN},
    key::{estimate, Mode},
};
use rove_audio::sample::Sample;

#[test]
fn key_profiles_rotate_and_reject_insufficient_evidence() {
    let c = [
        1.0, 0.0, 0.35, 0.0, 0.75, 0.4, 0.0, 0.8, 0.0, 0.35, 0.0, 0.3,
    ];
    let major = estimate(&c).expect("C major");
    assert_eq!((major.tonic, major.mode), (0, Mode::Major));
    let mut minor = [
        1.0, 0.0, 0.35, 0.75, 0.0, 0.4, 0.0, 0.8, 0.35, 0.0, 0.3, 0.0,
    ];
    minor.rotate_right(9);
    let minor = estimate(&minor).expect("A minor");
    assert_eq!((minor.tonic, minor.mode), (9, Mode::Minor));
    assert!(estimate(&[1.0; 12]).is_none());
    assert!(estimate(&[0.0; 12]).is_none());
    assert!(estimate(&[f64::NAN; 12]).is_none());
    assert!(estimate(&[1.0, 0.0, 0.0, 0.0, 0.75, 0.0, 0.0, 0.8, 0.0, 0.0, 0.0, 0.0]).is_none());
}

fn tone(hz: f64, gain: f64) -> Sample {
    let frames = (0..12000)
        .map(|i| {
            let value = (core::f64::consts::TAU * hz * f64::from(i) / 48000.0).sin() * gain;
            [value as f32; 2]
        })
        .collect();
    Sample::new(48000, frames).expect("sample")
}

#[test]
fn descriptors_rank_similar_tones_and_reject_silence() {
    let a = analyze(&tone(440.0, 0.5)).expect("analysis");
    let b = analyze(&tone(440.0, 0.25)).expect("analysis");
    let c = analyze(&tone(1000.0, 0.5)).expect("analysis");
    let x = Descriptor::from_report(&a).expect("descriptor");
    let y = Descriptor::from_report(&b).expect("descriptor");
    let z = Descriptor::from_report(&c).expect("descriptor");
    assert_eq!(x.distance(&x), 0.0);
    assert_eq!(x.distance(&y), y.distance(&x));
    assert!(x.distance(&y) < x.distance(&z));
    assert!(tags(&a).contains(&Tag::Tonal));
    assert!(tags(&a).contains(&Tag::Short));
    let silent =
        analyze(&Sample::new(48000, vec![[0.0; 2]; 8192]).expect("sample")).expect("analysis");
    assert_eq!(tags(&silent), vec![Tag::Silent]);
    assert!(Descriptor::from_report(&silent).is_none());
    assert!(Descriptor::new([f64::NAN; DIMENSIONS]).is_none());
}

#[test]
fn dense_classifier_matches_known_logits_and_rejects_bad_models() {
    let mut weights = [0.0; DIMENSIONS];
    weights[0] = 2.0;
    let mut out = [0.0; MAX_HIDDEN];
    out[0] = 1.0;
    let model = Classifier::new(
        FEATURE_VERSION,
        vec![weights],
        vec![0.0],
        vec![[0.0; MAX_HIDDEN], out],
        vec![0.0; 2],
    )
    .expect("model");
    let mut input = [0.0; DIMENSIONS];
    input[0] = 0.5;
    let input = Descriptor::new(input).expect("input");
    let result = model.predict(&input).expect("prediction");
    assert_eq!(result.class, 1);
    assert!((result.score - 0.7310585786300049).abs() < 1e-12);
    assert!((result.margin - 0.4621171572600098).abs() < 1e-12);
    assert!(matches!(
        Classifier::new(99, vec![weights], vec![0.0], vec![out; 2], vec![0.0; 2],),
        Err(Error::FeatureVersion)
    ));
    assert!(matches!(
        Classifier::new(
            FEATURE_VERSION,
            vec![weights],
            vec![f64::NAN],
            vec![out; 2],
            vec![0.0; 2],
        ),
        Err(Error::Coefficient)
    ));
    out[1] = 1.0;
    assert!(matches!(
        Classifier::new(
            FEATURE_VERSION,
            vec![weights],
            vec![0.0],
            vec![out; 2],
            vec![0.0; 2],
        ),
        Err(Error::Shape)
    ));
}
