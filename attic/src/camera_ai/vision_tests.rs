//! Accuracy tests on real photographs (assets/camera/samples, see assets/camera/ATTRIBUTION.md): the networks must
//! find the hands, faces and people that are really in them, and say the right thing about them.

use super::analysis::{Analyzer, W_FACE, W_HANDS};
use super::frame::Frame;
use super::gestures::Gesture;

fn load(name: &str) -> Frame {
    let p = format!("{}/assets/camera/samples/{name}.jpg", env!("CARGO_MANIFEST_DIR"));
    Frame::from_image(&image::open(&p).unwrap_or_else(|e| panic!("{p}: {e}")).to_rgb8())
}

#[test]
fn every_labelled_hand_picture_is_read_correctly() {
    // (picture, hands in it, gesture of each)
    let cases: [(&str, usize, Gesture); 10] = [
        ("fist", 1, Gesture::Fist),
        ("pointing_up", 1, Gesture::Point),
        ("pointing_up_rotated", 1, Gesture::Point),
        ("victory", 1, Gesture::Peace),
        ("thumb_up", 1, Gesture::ThumbsUp),
        ("left_hands", 2, Gesture::Open),
        ("right_hands", 2, Gesture::Open),
        ("right_hands_rotated", 2, Gesture::Open),
        ("woman_hands", 2, Gesture::Open),
        ("pose", 0, Gesture::None),
    ];
    let mut an = Analyzer::new();
    let mut right = 0;
    for (name, n, g) in cases {
        an.reset();
        let a = an.analyze(&load(name), W_HANDS, 0.0, 320);
        let ok = a.hands.len() == n && a.hands.iter().all(|h| h.feat.gesture == g);
        if ok {
            right += 1;
        } else {
            eprintln!("{name}: expected {n} x {g:?}, got {:?}", a.hands.iter().map(|h| (h.feat.gesture, h.conf)).collect::<Vec<_>>());
        }
    }
    assert_eq!(right, cases.len(), "{right} of {} pictures read correctly", cases.len());
}

#[test]
fn hand_landmarks_sit_on_the_hand_and_the_two_hands_get_the_two_slots() {
    let mut an = Analyzer::new();
    let a = an.analyze(&load("right_hands"), W_HANDS, 0.0, 320);
    assert_eq!(a.hands.len(), 2);
    assert_eq!((a.hands[0].slot, a.hands[1].slot), (0, 1));
    assert!(a.hands[0].center[0] < a.hands[1].center[0], "slot 0 is the left hand of the picture");
    for h in &a.hands {
        assert!(h.pts.iter().all(|p| (0.0..=1.0).contains(&p[0]) && (0.0..=1.0).contains(&p[1])), "landmarks inside the picture");
        assert!(h.feat.fingers[1..].iter().all(|&f| f > 0.8), "all four fingers straight: {:?}", h.feat.fingers);
    }
}

#[test]
fn headcount_matches_the_people_in_group_photographs() {
    let mut an = Analyzer::new();
    for (name, want) in [("crew_artemis2_4", 4usize), ("crew_challenger_7", 7), ("portrait", 1), ("pose", 1)] {
        an.reset();
        let a = an.analyze(&load(name), super::analysis::W_CROWD, 0.0, 320);
        assert_eq!(a.crowd.as_ref().map(|c| c.count), Some(want), "{name}");
    }
}

#[test]
fn the_face_mesh_reads_a_frontal_smiling_face() {
    let mut an = Analyzer::new();
    let a = an.analyze(&load("portrait"), W_FACE, 0.0, 320);
    let f = a.face.expect("a face is found");
    let m = f.metrics;
    assert!(f.presence > 0.9);
    assert!(m.yaw.abs() < 0.12 && m.pitch.abs() < 0.12 && m.roll.abs() < 0.1, "frontal: yaw {} pitch {} roll {}", m.yaw, m.pitch, m.roll);
    assert!(m.smile_lift > 0.02, "smiling: lift {}", m.smile_lift);
    assert!(f.mesh.len() == 478 && f.mesh.iter().all(|p| p[0].is_finite()));
    // A face turned away reads differently: the mesh of a woman looking aside, head tilted.
    let a = an.analyze(&load("woman_hands"), W_FACE, 0.0, 320);
    let m = a.face.expect("a face").metrics;
    assert!(m.roll.abs() > 0.15, "head tilt shows in roll: {}", m.roll);
}
