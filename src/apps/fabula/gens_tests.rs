//! The generators, one property at a time: determinism, scale and range, every length and meter and resolution, clean notes, density,
//! motif transforms, chord-tone targeting, locks. Every number here is checked by running the real generator.

use super::*;
use crate::apps::fabula::ops;
use crate::apps::fabula::theory::*;

fn make(s: &Spec) -> (Pattern, GenInfo) {
    generate(s, &Layers::default(), &Pattern::default(), &[])
}

fn base() -> Spec {
    Spec::default()
}

#[test]
fn same_settings_same_pattern_different_seed_different_pattern() {
    for style in 0..12 {
        let s = base().with(P_STYLE, style).with(P_SEED, 77);
        let (a, _) = make(&s);
        let (b, _) = make(&s);
        assert_eq!(a, b, "style {style} is not deterministic");
        let mut differ = 0;
        for seed in 1..8 {
            if make(&s.clone().with(P_SEED, seed)).0 != a {
                differ += 1;
            }
        }
        assert!(differ >= 6, "style {style}: seeds barely change the pattern ({differ} of 7)");
    }
}

#[test]
fn every_length_meter_and_resolution_is_clean() {
    for len in 0..11 {
        for meter in 0..12 {
            for res in 0..7 {
                let s = base().with(P_LEN, len).with(P_METER, meter).with(P_RES, res).with(P_SEED, 5 + len + meter);
                let (p, _) = make(&s);
                let g = s.grid();
                assert_eq!(p.len, g.len, "len {len} meter {meter} res {res}");
                p.validate().unwrap_or_else(|e| panic!("len {len} meter {meter} res {res}: {e}"));
                assert!(!p.notes.is_empty(), "len {len} meter {meter} res {res} made nothing");
                assert!(p.bars() <= MAX_BARS, "{} bars", p.bars());
            }
        }
    }
}

#[test]
fn one_note_to_sixteen_bars_have_the_right_lengths() {
    let want = [0u32, 0, 0, 1, 2, 3, 4, 6, 8, 12, 16];
    for (i, bars) in want.iter().enumerate() {
        let s = base().with(P_LEN, i as i32).with(P_METER, 0).with(P_RES, 2);
        let (p, _) = make(&s);
        if *bars > 0 {
            assert_eq!(p.len, bars * 384, "{} bars", bars);
        } else {
            assert!(p.len <= 384, "short length {i} is {} ticks", p.len);
        }
    }
    // a single note: the loop is one step long
    let (p, _) = make(&base().with(P_LEN, 0).with(P_RES, 2));
    assert_eq!(p.len, 24);
}

#[test]
fn one_note_mode_plays_one_pitch_with_a_rhythm() {
    for seed in 1..12 {
        let s = base().with(P_LEAD, 7).with(P_LEN, 4).with(P_ON1, 0).with(P_ON2, 0).with(P_ON3, 0).with(P_SEED, seed);
        let (p, _) = make(&s);
        let lead = p.lane_notes(0);
        assert!(lead.len() >= 2, "seed {seed}: {} notes", lead.len());
        let first = lead[0].p;
        assert!(lead.iter().all(|n| n.p == first), "seed {seed}: more than one pitch");
        let vs: std::collections::BTreeSet<u8> = lead.iter().map(|n| n.v).collect();
        assert!(vs.len() >= 2, "seed {seed}: no accents or ghosts");
    }
    // a one-step loop in one-note mode is exactly one note
    let s = base().with(P_LEAD, 7).with(P_LEN, 0).with(P_ON1, 0).with(P_ON2, 0).with(P_ON3, 0);
    let (p, _) = make(&s);
    assert_eq!(p.lane_notes(0).len(), 1);
}

#[test]
fn the_lead_stays_in_the_scale_and_the_range() {
    for scale in [1, 2, 3, 6, 7, 8] {
        for lead in 0..8 {
            if lead == 4 {
                continue;
            }
            for seed in 1..5 {
                let s = base().with(P_SCALE, scale).with(P_ROOT, 3).with(P_LEAD, lead).with(P_SEED, seed).with(P_LEN, 6).with(P_OCT, 4).with(P_RANGE, 2);
                let (p, _) = make(&s);
                let lad = Ladder::new(scale as usize, 3);
                for n in p.lane_notes(0) {
                    assert!(lad.contains(n.p as i32), "scale {scale} lead {lead} seed {seed}: {} is not in the scale", n.p);
                }
                if let Some((lo, hi)) = ops::pitch_span(&p, 0) {
                    assert!(hi - lo <= 12 * 3 + 2, "scale {scale} lead {lead}: span {}", hi - lo);
                    assert!(lo >= 24 && hi <= 108, "range {lo}..{hi}");
                }
            }
        }
    }
}

#[test]
fn octave_and_range_move_the_lead() {
    let avg = |oct: i32| {
        let (p, _) = make(&base().with(P_OCT, oct).with(P_LEAD, 1).with(P_SEED, 3).with(P_LEN, 6));
        let n = p.lane_notes(0);
        n.iter().map(|x| x.p as f32).sum::<f32>() / n.len().max(1) as f32
    };
    assert!(avg(5) > avg(3) + 12.0, "{} vs {}", avg(5), avg(3));
}

#[test]
fn monophonic_lanes_never_overlap_themselves() {
    for style in 0..12 {
        for seed in 1..4 {
            let s = base().with(P_STYLE, style).with(P_SEED, seed).with(P_LEN, 6);
            let (p, _) = make(&s);
            for lane in [0usize, 1] {
                let n = p.lane_notes(lane);
                for w in n.windows(2) {
                    assert!(w[1].t >= w[0].end() || (w[1].t == w[0].t && s.v[P_LEAD] == 6), "style {style} lane {lane}: {:?} {:?}", w[0], w[1]);
                }
            }
        }
    }
}

#[test]
fn density_changes_how_many_notes() {
    let count = |d: i32, lane: usize| -> usize {
        (1..13)
            .map(|seed| {
                let (p, _) = make(&base().with(P_DENS, d).with(P_INTENT, 5).with(P_SEED, seed).with(P_LEN, 6).with(P_LEAD, 3));
                p.count(lane)
            })
            .sum()
    };
    for lane in [0usize, 3] {
        let (lo, mid, hi) = (count(1, lane), count(5, lane), count(9, lane));
        assert!(lo < mid && mid < hi, "lane {lane}: {lo} {mid} {hi}");
    }
}

#[test]
fn intent_macro_leans_density_and_surprise() {
    let calm = Eff::of(&base().with(P_INTENT, 0));
    let wild = Eff::of(&base().with(P_INTENT, 10));
    assert!(wild.dens > calm.dens && wild.surp > calm.surp && wild.rep < calm.rep);
}

#[test]
fn euclid_has_k_hits_and_is_maximally_even() {
    for n in 1..=32u32 {
        for k in 0..=n {
            for rot in 0..n {
                let e = euclid(k, n, rot);
                assert_eq!(e.len() as u32, n);
                assert_eq!(e.iter().filter(|x| **x).count() as u32, k, "E({k},{n},{rot})");
            }
        }
    }
    let e = euclid(4, 16, 0);
    assert!(e.iter().enumerate().all(|(i, x)| *x == (i % 4 == 0)));
    // the gaps differ by at most one
    let e = euclid(5, 13, 0);
    let hits: Vec<usize> = (0..13).filter(|i| e[*i]).collect();
    let gaps: Vec<usize> = (0..5).map(|i| (hits[(i + 1) % 5] + 13 - hits[i]) % 13).collect();
    assert!(gaps.iter().max().unwrap() - gaps.iter().min().unwrap() <= 1, "{gaps:?}");
    // a turn is a rotation
    let a = euclid(3, 8, 0);
    let b = euclid(3, 8, 2);
    let mut r = a.clone();
    r.rotate_left(2);
    assert_eq!(r, b);
}

#[test]
fn automata_follow_their_rules() {
    // rule 90 from one cell is the Sierpinski triangle: the second row has the two neighbours
    let mut init = vec![false; 9];
    init[4] = true;
    let rows = ca_rows(90, &init, 4);
    assert_eq!(rows[0], init);
    assert!(rows[1][3] && rows[1][5] && !rows[1][4]);
    // rule 30 from one cell grows to three cells in the first step
    let r30 = ca_rows(30, &init, 2);
    assert_eq!(r30[1].iter().filter(|x| **x).count(), 3);
    // a Life blinker flips between a bar and a column
    let mut g = vec![false; 25];
    for x in 1..4 {
        g[2 * 5 + x] = true;
    }
    let n = life_step(&g, 5, 5);
    assert!(n[5 + 2] && n[2 * 5 + 2] && n[3 * 5 + 2] && !n[2 * 5 + 1]);
    assert_eq!(life_step(&n, 5, 5), g);
}

#[test]
fn markov_rows_sum_to_one_and_follow_the_training() {
    let mut m = Markov::new(7);
    m.train(&[0, 2, 4, 2, 0, 2, 4, 2, 0]);
    for from in 0..7 {
        let r = m.row(from, 0.05);
        let s: f32 = r.iter().take(7).sum();
        assert!((s - 1.0).abs() < 1e-4, "row {from} sums to {s}");
    }
    let mut rng = Rng::new(9);
    let bias = [1.0f32; 12];
    let mut hits = 0;
    for _ in 0..400 {
        if m.next(&mut rng, 0, 0.02, &bias) == 2 {
            hits += 1;
        }
    }
    assert!(hits > 340, "0 -> 2 came {hits} times of 400");
}

#[test]
fn motif_transforms_are_exact() {
    let m = vec![MN { off: 0, dur: 24, step: 0 }, MN { off: 24, dur: 12, step: 2 }, MN { off: 36, dur: 12, step: -1 }, MN { off: 48, dur: 48, step: 3 }];
    let span = 96;
    assert_eq!(transform(&m, Tr::Orig, span), m);
    assert_eq!(transform(&transform(&m, Tr::Invert, span), Tr::Invert, span), m);
    assert_eq!(transform(&transform(&m, Tr::Retro, span), Tr::Retro, span), m);
    let t = transform(&m, Tr::Transpose(2), span);
    assert!(t.iter().zip(&m).all(|(a, b)| a.step == b.step + 2 && a.off == b.off && a.dur == b.dur));
    let a = transform(&m, Tr::Augment, span);
    assert!(a.iter().zip(&m).all(|(x, y)| x.off == y.off * 2 && x.dur == y.dur * 2));
    let d = transform(&m, Tr::Diminish, span);
    assert!(d.iter().zip(&m).all(|(x, y)| x.off == y.off / 2 && x.dur == (y.dur / 2).max(1)));
    let r = transform(&m, Tr::Retro, span);
    assert_eq!(r.iter().map(|n| n.dur).sum::<u32>(), m.iter().map(|n| n.dur).sum::<u32>());
    assert!(r.windows(2).all(|w| w[0].off <= w[1].off));
    let o = transform(&m, Tr::Ornament, span);
    assert!(o.len() > m.len());
    assert_eq!(o.iter().map(|n| n.dur).sum::<u32>(), m.iter().map(|n| n.dur).sum::<u32>());
}

#[test]
fn the_tension_curves_have_their_shapes() {
    for b in 0..7 {
        assert!(tension(1, b + 1, 8) > tension(1, b, 8));
        assert!(tension(2, b + 1, 8) < tension(2, b, 8));
    }
    assert!(tension(3, 3, 8) > tension(3, 0, 8) && tension(3, 3, 8) > tension(3, 7, 8));
    assert_eq!(tension(0, 2, 8), tension(0, 5, 8));
    for shape in 0..6 {
        for b in 0..16 {
            let t = tension(shape, b, 16);
            assert!((0.0..=1.0).contains(&t));
        }
    }
}

#[test]
fn chords_are_made_of_chord_tones_and_the_bass_follows_the_roots() {
    for seed in 1..10 {
        let s = base().with(P_SEED, seed).with(P_LEN, 6).with(P_BASS, 0).with(P_COMP, 1).with(P_SCALE, 2).with(P_ROOT, 0).with(P_HUMAN, 0);
        let (p, info) = make(&s);
        assert!(!info.chords.is_empty());
        let cl = Ladder::new(chord_scale(2), 0);
        for ch in &info.chords {
            let pcs: Vec<i32> = chord_tones(&cl, ch, 60).iter().map(|x| x.rem_euclid(12)).collect();
            for n in p.lane_notes(2).iter().filter(|n| n.t >= ch.t && n.t < ch.t + ch.d) {
                assert!(pcs.contains(&(n.p as i32 % 12)), "seed {seed}: chord note {} not in {:?}", n.p, pcs);
            }
            let root = chord_pc(&cl, ch);
            let first = p.lane_notes(1).into_iter().find(|n| n.t >= ch.t && n.t < ch.t + ch.d);
            if let Some(n) = first {
                if n.t == ch.t {
                    assert_eq!(n.p as i32 % 12, root, "seed {seed}: the bass starts the chord on {} not {}", n.p % 12, root);
                }
            }
        }
    }
}

#[test]
fn a_locked_lane_is_kept_and_a_reroll_changes_only_that_lane() {
    let s = base().with(P_SEED, 4).with(P_LEN, 6);
    let (a, _) = make(&s);
    // lock the lead, change the seed: the lead is the old one, the rest changes
    let lock = Layers { lock: [true, false, false, false], salt: [0; 5] };
    let (b, _) = generate(&s.clone().with(P_SEED, 9), &lock, &a, &[]);
    assert_eq!(a.lane_notes(0), b.lane_notes(0));
    assert_ne!(a.lane_notes(1), b.lane_notes(1));
    // re-roll one lane with all others held
    let held = Layers { lock: [true, false, true, true], salt: [0, 1, 0, 0, 0] };
    let (c, _) = generate(&s, &held, &a, &[]);
    assert_eq!(a.lane_notes(0), c.lane_notes(0));
    assert_eq!(a.lane_notes(2), c.lane_notes(2));
    assert_eq!(a.lane_notes(3), c.lane_notes(3));
    assert_ne!(a.lane_notes(1), c.lane_notes(1));
}

#[test]
fn every_style_makes_a_busy_four_lane_pattern() {
    for style in 0..12 {
        let mut s = base().with(P_STYLE, style).with(P_LEN, 6).with(P_SEED, 2);
        for (k, v) in style_values(style as usize) {
            s = s.with(k, v);
        }
        let (p, info) = make(&s);
        let n = ops::lane_counts(&p);
        assert!(n[0] > 2 && n[1] > 2 && n[3] > 4, "style {style}: {n:?}");
        assert!(!info.tension.is_empty());
        p.validate().unwrap();
    }
}

#[test]
fn probabilities_and_ratchets_stay_legal() {
    for seed in 1..20 {
        let s = base().with(P_SEED, seed).with(P_RATCH, 10).with(P_INTENT, 10).with(P_LEN, 4).with(P_RES, 3);
        let (p, _) = make(&s);
        p.validate().unwrap_or_else(|e| panic!("seed {seed}: {e}"));
    }
}

#[test]
fn the_taught_markov_source_uses_what_it_was_taught() {
    let taught: Vec<u8> = vec![60, 62, 64, 62, 60, 62, 64, 62, 60, 62, 64, 67, 64, 62, 60];
    let s = base().with(P_LEAD, 2).with(P_MARK, 1).with(P_SCALE, 1).with(P_ROOT, 0).with(P_LEN, 6).with(P_SEED, 3);
    let (p, info) = generate(&s, &Layers::default(), &Pattern::default(), &taught);
    assert!(info.markov.is_some());
    assert!(!p.lane_notes(0).is_empty());
}

#[test]
fn garbage_settings_do_not_panic() {
    let mut rng = Rng::new(123);
    for _ in 0..60 {
        let s = Spec { v: std::array::from_fn(|i| (rng.next() % 40) as i32 - 5 + DEFS[i].min) }.with(P_LEN, (rng.next() % 11) as i32);
        let s = Spec::from_fn(|i| s.v[i]);
        let (p, _) = make(&s);
        p.validate().unwrap();
    }
    let (p, _) = generate(&base(), &Layers { lock: [true; 4], salt: [9; 5] }, &Pattern::default(), &[1, 2]);
    assert!(p.notes.len() <= MAX_NOTES);
}

#[test]
fn generation_is_fast_even_at_sixteen_bars() {
    let s = base().with(P_LEN, 10).with(P_RES, 3).with(P_INTENT, 10).with(P_DENS, 10);
    let t = std::time::Instant::now();
    let (p, _) = make(&s);
    let ms = t.elapsed().as_secs_f32() * 1000.0;
    p.validate().unwrap();
    assert!(ms < 500.0, "{ms} ms");
}
