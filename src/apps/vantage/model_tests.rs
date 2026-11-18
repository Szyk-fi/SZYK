//! Vantage's rules: response curves, the sensor window, scale quantising, chords, arpeggios, the hand follower.

use super::model::*;

#[test]
fn every_curve_maps_zero_and_one_to_the_ends_and_never_leaves_the_range() {
    for i in 0..5 {
        let c = Curve::from_index(i);
        let (a, b) = (c.apply(0.0), c.apply(1.0));
        if c == Curve::Reverse {
            assert_eq!((a, b), (1.0, 0.0));
        } else {
            assert_eq!((a, b), (0.0, 1.0), "{c:?}");
        }
        for k in 0..=100 {
            let y = c.apply(k as f32 / 100.0);
            assert!((0.0..=1.0).contains(&y), "{c:?} gave {y}");
        }
        for bad in [f32::NAN, f32::INFINITY, -5.0, 9.0] {
            assert!((0.0..=1.0).contains(&c.apply(bad)), "{c:?} with {bad}");
        }
    }
    // the shapes: ease-in is below the line, ease-out above, the S crosses at the middle
    assert!(Curve::EaseIn.apply(0.5) < 0.5 && Curve::EaseOut.apply(0.5) > 0.5);
    assert!((Curve::S.apply(0.5) - 0.5).abs() < 1e-6);
}

#[test]
fn the_window_spreads_the_sensors_useful_part_over_zero_to_one() {
    let w = Window::from_settings(0, 0);
    assert_eq!(w.norm(0.0), 0.0);
    assert_eq!(w.norm(1.0), 1.0);
    let tight = Window::from_settings(5, 4);
    assert_eq!(tight.norm(tight.far), 0.0);
    assert_eq!(tight.norm(tight.near), 1.0);
    assert!(tight.norm(0.5) > w.norm(0.5), "a tighter window is more sensitive in the middle");
    for raw in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -1.0, 7.0] {
        let n = tight.norm(raw);
        assert!((0.0..=1.0).contains(&n), "{raw} -> {n}");
    }
    assert_eq!(sane(f32::NAN), 0.0);
}

#[test]
fn pitch_runs_from_the_low_note_over_the_range_in_octaves() {
    assert_eq!(pitch_of(0.0, Curve::Linear, 48, 2), 48.0);
    assert_eq!(pitch_of(1.0, Curve::Linear, 48, 2), 72.0);
    assert_eq!(pitch_of(1.0, Curve::Linear, 36, 5), 96.0);
    assert_eq!(pitch_of(0.5, Curve::Linear, 48, 1), 54.0);
}

#[test]
fn quantising_lands_on_scale_notes_only_and_holds_them_with_hysteresis() {
    for scale in 1..SCALE_COUNT {
        for root in [0, 3, 7, 11] {
            let m = ScaleMask::new(scale, root);
            for k in 0..=240 {
                let s = 36.0 + k as f32 * 0.1;
                let q = quantise(&m, s, None);
                assert!(m.has(q), "scale {scale} root {root}: {q} for {s}");
                assert!((q as f32 - s).abs() <= 6.0 + 1e-3, "nearest, not far: scale {scale} {q} for {s}");
            }
        }
    }
    // major pentatonic on C: 60 is in, 61 is not, 62 is
    let m = ScaleMask::new(7, 0);
    assert!(m.has(60) && m.has(62) && !m.has(61) && !m.has(65));
    // hysteresis: sitting just past the halfway point between 60 and 62 does not flip, clearly past does
    assert_eq!(quantise(&m, 61.05, Some(60)), 60);
    assert_eq!(quantise(&m, 61.4, Some(60)), 62);
    assert_eq!(quantise(&m, 60.95, Some(62)), 62);
    assert_eq!(quantise(&m, 60.5, Some(62)), 60);
}

#[test]
fn stepping_a_scale_walks_its_degrees() {
    let m = ScaleMask::new(2, 0); // C major
    assert_eq!(m.step(60, 1), 62);
    assert_eq!(m.step(60, 3), 65);
    assert_eq!(m.step(60, 7), 72);
    assert_eq!(m.step(60, -1), 59);
    assert!(m.count_in(60, 72) >= 7);
}

#[test]
fn chords_are_made_of_scale_notes_and_ascend() {
    let mut out = [0i32; 4];
    for scale in [2, 3, 7] {
        let m = ScaleMask::new(scale, 0);
        for kind in 0..CHORDS.len() as i32 {
            for spread in [false, true] {
                let n = chord_notes(&m, scale, 60, kind, spread, &mut out);
                assert!((1..=4).contains(&n), "scale {scale} kind {kind}");
                for w in out[..n].windows(2) {
                    assert!(w[1] >= w[0], "ascending {out:?}");
                }
                for x in &out[..n] {
                    assert!((0..=127).contains(x), "in MIDI range {x}");
                }
            }
        }
    }
    // a major triad on C is C E G
    let m = ScaleMask::new(2, 0);
    let n = chord_notes(&m, 2, 60, 0, false, &mut out);
    assert_eq!(&out[..n.min(3)], &[60, 64, 67]);
}

#[test]
fn every_arpeggio_pattern_stays_in_range_and_visits_every_note() {
    for pattern in 0..PATTERNS.len() as i32 {
        let mut rng = 12345u32;
        let mut seen = [false; 4];
        for step in 0..400u32 {
            let i = arp_index(pattern, step, 4, &mut rng);
            assert!(i < 4, "pattern {pattern} step {step}: {i}");
            seen[i] = true;
        }
        assert!(seen.iter().all(|s| *s), "pattern {pattern} visits all four: {seen:?}");
    }
    assert_eq!(arp_index(0, 3, 1, &mut 1), 0, "one note is always that note");
    let mut notes = [0i32; 8];
    let m = ScaleMask::new(2, 0);
    let n = arp_notes(&m, 2, 60, 0, &mut notes);
    assert!((3..=8).contains(&n));
}

#[test]
fn arp_steps_follow_the_tempo_and_the_rate() {
    let a = arp_step_samples(120, 1, 48_000.0, 1.0); // an eighth at 120
    assert!((a - 12_000.0).abs() < 1.0, "{a}");
    assert!(arp_step_samples(120, 3, 48_000.0, 1.0) < a, "sixteenths are faster");
    assert!(arp_step_samples(120, 1, 48_000.0, 2.0) < a, "speed up shortens the step");
    assert!(arp_step_samples(0, 1, 48_000.0, 1.0).is_finite());
}

#[test]
fn a_hand_must_stay_gone_for_the_debounce_before_it_counts_as_gone() {
    let w = Window::from_settings(1, 1);
    let mut h = HandTrack::new();
    let dt = 1.0 / 200.0;
    assert!(!h.update(0.0, dt, &w));
    assert!(h.update(0.6, dt, &w), "a hand arrives at once");
    // a single dropped reading does not end the note
    h.update(0.0, dt, &w);
    assert!(h.update(0.6, dt, &w));
    // a real absence does, after the debounce
    let mut gone_at = None;
    for k in 0..200 {
        if !h.update(0.0, dt, &w) {
            gone_at = Some(k as f32 * dt);
            break;
        }
    }
    let t = gone_at.expect("the hand goes");
    assert!(t >= DEBOUNCE_S * 0.9 && t < DEBOUNCE_S + 0.05, "{t}");
    assert_eq!(h.v, 0.0);
}

#[test]
fn a_hand_arrives_where_it_is_not_at_the_far_end() {
    let w = Window::from_settings(1, 1);
    let mut h = HandTrack::new();
    h.update(0.8, 1.0 / 200.0, &w);
    assert!(h.v > 0.7, "{}", h.v);
}

#[test]
fn garbage_readings_are_no_hand_and_never_poison_the_follower() {
    let w = Window::from_settings(1, 1);
    let mut h = HandTrack::new();
    for raw in [f32::NAN, f32::INFINITY, -1.0, f32::NEG_INFINITY, 1e30] {
        for _ in 0..50 {
            h.update(raw, 0.005, &w);
            assert!(h.v.is_finite() && (0.0..=1.0).contains(&h.v), "{raw}: {}", h.v);
        }
    }
}

#[test]
fn the_trace_keeps_history_and_marks_missing_hands() {
    let mut t = Trace::<8>::new();
    assert_eq!(t.ago(0).0, -1.0, "empty is no hand");
    t.push(0.5, 60.0);
    t.push(f32::NAN, f32::NAN);
    t.push(0.9, 64.0);
    assert_eq!(t.ago(0), (0.9, 64.0));
    assert_eq!(t.ago(1).0, -1.0);
    assert_eq!(t.ago(2), (0.5, 60.0));
    assert_eq!(t.ago(3).0, -1.0, "beyond what is filled");
    for k in 0..30 {
        t.push(k as f32 / 30.0, 0.0);
    }
    assert_eq!(t.filled, 8);
    t.clear();
    assert_eq!(t.filled, 0);
}

#[test]
fn names_and_colours_are_sane() {
    assert_eq!(note_name(60), "C4");
    assert_eq!(note_name(69), "A4");
    assert_eq!(pitch_class_name(61), "C#");
    for n in 0..128 {
        assert!(!note_name(n).is_empty());
    }
    for k in 0..=60 {
        let h = hue_of(k as f32);
        assert!((0.0..=1.0).contains(&h), "{h}");
    }
    assert_eq!(hsv(0.0, 0.0, 1.0) & 0xFFFFFF, 0xFFFFFF);
    assert_eq!(hsv(0.3, 0.7, 0.0) & 0xFFFFFF, 0);
}

#[test]
fn the_settings_table_is_consistent() {
    assert_eq!(DEFS.len(), NP);
    for (i, d) in DEFS.iter().enumerate() {
        assert!(d.min < d.max, "{i} {}", d.label);
        assert!(d.default >= d.min && d.default <= d.max, "{i} {}", d.label);
        assert!(!d.label.to_lowercase().contains("knob"), "{}", d.label);
    }
    let mut names: Vec<&str> = DEFS.iter().map(|d| d.label).collect();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), NP, "labels are unique");
}
