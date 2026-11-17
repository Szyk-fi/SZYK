//! The rules of ORRERY, tested without any sound: ratio and realignment arithmetic, patterns, keys, the evolve rules
//! (determinism, constraints, direction), and that every kind of old, damaged or unknown saved state loads.

use super::model::*;

fn kit() -> [Ring; RINGS] {
    let mut r = [Ring::OFF; RINGS];
    for k in 0..RINGS {
        r[k] = starter_ring(k);
    }
    r
}

#[test]
fn ratios_are_what_the_table_says() {
    assert_eq!(RATIOS.len(), N_RATIOS);
    assert_eq!(RATIOS[RATIO_ONE], (1, 1));
    assert_eq!(steps_per_beat(RATIO_ONE), 4.0);
    assert_eq!(steps_per_beat(3), 3.0);
    assert_eq!(steps_per_beat(5), 5.0);
    assert_eq!(steps_per_beat(8), 7.0);
    assert_eq!(revolution_beats(RATIO_ONE), (4, 1));
    assert_eq!(revolution_beats(3), (16, 3));
    assert_eq!(ratio_name(3), "3:4");
    for i in 0..N_RATIOS {
        assert!(!ratio_name(i).is_empty());
    }
}

#[test]
fn rings_realign_exactly_at_the_least_common_multiple() {
    assert_eq!(realign_beats(&[RATIO_ONE, 3]), (16, 1));
    assert_eq!(realign_beats(&[3, 5]), (16, 1));
    assert_eq!(realign_beats(&[5, 8]), (16, 1));
    assert_eq!(realign_beats(&[RATIO_ONE]), (4, 1));
    for a in 0..N_RATIOS {
        for b in 0..N_RATIOS {
            let (n, d) = realign_beats(&[a, b]);
            for &i in &[a, b] {
                let (rn, rd) = revolution_beats(i);
                let (num, den) = (n * rd, d * rn);
                assert_eq!(num % den, 0, "ratios {a} {b}: {n}/{d} is not a whole number of turns of {rn}/{rd}");
            }
        }
    }
    let (n, d) = realign_beats(&[RATIO_ONE, 3]);
    assert!((n as f64 / d as f64 / 2.0 / (16.0 / 3.0)).fract().abs() > 1e-6, "half of it is not a whole number of turns");
}

#[test]
fn patterns_euclid_rotate_and_runs() {
    assert_eq!(euclid(4), steps_mask(&[0, 4, 8, 12]));
    assert_eq!(euclid(1), 1);
    assert_eq!(euclid(16), 0xFFFF);
    for k in 1..=16 {
        assert_eq!(euclid(k).count_ones(), k, "k = {k}");
        assert_eq!(euclid(k) & 1, 1, "step 0 is a hit");
    }
    assert_eq!(rotl(1, 1), 2);
    assert_eq!(rotl(0x8000, 1), 1);
    assert_eq!(rotl(rotl(0x1234, 5), -5), 0x1234);
    assert_eq!(max_run(0), 0);
    assert_eq!(max_run(0xFFFF), 16);
    assert_eq!(max_run(0b0111), 3);
    assert_eq!(max_run(0x8001), 2, "the run wraps round the ring");
}

#[test]
fn the_plan_and_the_pad_starts_are_sound() {
    for k in 0..RINGS {
        let r = starter_ring(k);
        assert!(r.on && r.hits() >= 2, "ring {k}");
        assert_eq!(r.accent & !r.mask, 0, "accents sit on hits");
        assert!(r.hits() <= r.sound().max_hits() && max_run(r.mask) <= 3, "the starter pattern respects its own sound's rules");
    }
    let mut seen = std::collections::HashSet::new();
    for pad in 0..16 {
        let r = kick_start(pad);
        assert_eq!(r.mask & 1, 1, "every kick start has the downbeat");
        assert!(r.hits() >= 2 && r.hits() <= Sound::Kick.max_hits());
        seen.insert(r.mask);
    }
    assert_eq!(seen.len(), 16, "sixteen different grooves");
}

#[test]
fn key_lock_every_tuned_note_is_in_the_key() {
    for idx in 1..=24u8 {
        let (tonic, minor) = key_of(idx);
        for snd in SOUNDS.iter().copied().filter(|s| s.tuned()) {
            for step in 0..16 {
                for degree in 0..8u8 {
                    let n = note_of(snd, step, degree, tonic, minor);
                    if snd == Sound::Kick {
                        assert_eq!(n as i32 % 12, tonic as i32, "the kick sits on the tonic");
                    } else {
                        assert!(in_scale(n, tonic, minor), "{} step {step} degree {degree} key {idx}: note {n}", snd.name());
                    }
                }
            }
        }
    }
    let a = note_of(Sound::Marimba, 0, 0, 0, false);
    let b = note_of(Sound::Marimba, 0, 0, 7, false);
    assert_ne!(a, b);
    assert_eq!(key_name(1), "C MAJ");
    assert!(key_name(0).starts_with("SONG"));
}

fn run(seed: u32, rings: &[Ring; RINGS], amount: f32, drift: f32, events: u32) -> Vec<[Ring; RINGS]> {
    let mut cur = *rings;
    let mut out = vec![cur];
    for n in 0..events {
        let mut d = Draw::new(seed, n, 7);
        evolve_once(&mut cur, amount, drift, &mut d);
        out.push(cur);
    }
    out
}

#[test]
fn evolve_is_deterministic_by_seed_and_the_seed_matters() {
    let a = run(5, &kit(), 0.7, 0.0, 60);
    let b = run(5, &kit(), 0.7, 0.0, 60);
    assert_eq!(a, b, "the same seed writes the same music");
    let c = run(6, &kit(), 0.7, 0.0, 60);
    assert_ne!(a.last(), c.last(), "another seed goes elsewhere");
    let mut x = Draw::new(1, 2, 3);
    let mut y = Draw::new(1, 2, 3);
    for _ in 0..20 {
        assert_eq!(x.next(), y.next());
    }
    for n in 0..200 {
        let r = roll(9, n % 6, n as u32);
        assert!((0.0..1.0).contains(&r));
        assert_eq!(r, roll(9, n % 6, n as u32));
    }
}

fn check_rules(before: &[Ring; RINGS], after: &[Ring; RINGS], what: &str) {
    for k in 0..RINGS {
        let (b, a) = (&before[k], &after[k]);
        assert_eq!(b.on, a.on, "{what}: ring {k} on/off never changes");
        assert_eq!(b.sound, a.sound, "{what}: sounds never change");
        assert_eq!(b.chance, a.chance);
        assert_eq!(b.mix, a.mix);
        if b.lock {
            assert_eq!(b, a, "{what}: a locked ring is left alone");
        }
        if !b.on {
            continue;
        }
        let anchors = a.sound().anchors();
        assert_eq!(b.mask & anchors, a.mask & anchors, "{what}: ring {k} keeps its backbeat");
        assert!(a.hits() >= 1, "{what}: ring {k} never goes silent");
        assert!(a.hits() <= a.sound().max_hits().max(b.hits()), "{what}: ring {k} density bound ({} hits)", a.hits());
        assert!(max_run(a.mask) <= max_run(b.mask).max(3), "{what}: ring {k} no stuck run ({:016b})", a.mask);
        assert_eq!(a.accent & !a.mask, 0, "{what}: accents sit on hits");
    }
}

#[test]
fn evolve_respects_its_constraints_over_thousands_of_events() {
    for seed in 0..40u32 {
        for &amount in &[0.1f32, 0.5, 1.0] {
            for &drift in &[-1.0f32, 0.0, 1.0] {
                let seq = run(seed, &kit(), amount, drift, 80);
                for w in seq.windows(2) {
                    check_rules(&w[0], &w[1], &format!("seed {seed} amount {amount} drift {drift}"));
                }
            }
        }
    }
    let mut k = kit();
    k[2].lock = true;
    let seq = run(3, &k, 1.0, 0.0, 200);
    for s in &seq {
        assert_eq!(s[2], k[2]);
    }
    let mut k = kit();
    k[3].mask = 0x7FFF;
    k[3].accent = 1;
    let seq = run(4, &k, 1.0, 1.0, 100);
    assert!(seq.last().unwrap()[3].hits() <= 15, "a ring already over the bound is not made worse");
}

#[test]
fn evolve_moves_further_from_the_start_the_longer_it_runs() {
    let mean = |events: usize| -> f32 {
        let mut s = 0.0;
        for seed in 0..30u32 {
            let seq = run(seed, &kit(), 0.7, 0.0, 80);
            s += distance(&seq[0], &seq[events]) as f32;
        }
        s / 30.0
    };
    let (d0, d4, d16, d64) = (mean(0), mean(4), mean(16), mean(64));
    assert_eq!(d0, 0.0);
    assert!(d4 > d0, "{d4}");
    assert!(d16 > d4, "{d4} {d16}");
    assert!(d64 >= d16, "{d16} {d64}");
    let amt = |a: f32| -> f32 { (0..30u32).map(|s| distance(&kit(), &run(s, &kit(), a, 0.0, 12)[12]) as f32).sum::<f32>() / 30.0 };
    assert!(amt(1.0) >= amt(0.1), "{} {}", amt(0.1), amt(1.0));
    let dens = |dr: f32| -> f32 { (0..30u32).map(|s| total_hits(&run(s, &kit(), 1.0, dr, 80)[80]) as f32).sum::<f32>() / 30.0 };
    assert!(dens(1.0) > dens(-1.0), "{} {}", dens(-1.0), dens(1.0));
}

#[test]
fn every_kind_of_move_happens() {
    let mut seen = std::collections::HashSet::new();
    for seed in 0..60u32 {
        let mut cur = kit();
        for n in 0..60 {
            let mut d = Draw::new(seed, n, 7);
            if let Some(c) = evolve_once(&mut cur, 1.0, 0.0, &mut d) {
                seen.insert(c.kind as u8);
            }
        }
    }
    assert!(seen.len() >= 6, "{} kinds seen", seen.len());
}

#[test]
fn the_state_round_trips_through_params_json_and_text() {
    let mut o = Orrery::default();
    o.rings = kit();
    o.rings[1].lock = true;
    o.rings[4].chance = 60;
    o.rings[2].ratio = 8;
    o.bpm = 133;
    o.evolve = 55;
    o.drift = -35;
    o.swing = 20;
    o.seed = 777;
    o.key = 9;
    o.volume = 61;
    o.follow = true;
    o.sanitise();
    assert_eq!(Orrery::from_params(&o.params()), o);
    assert_eq!(Orrery::from_json(&o.to_json()), o);
    let save = Save { now: o, moments: [Some(o), None, Some(Orrery::default()), None], preset: 3, ring: 4 };
    assert_eq!(Save::parse(&save.to_text()), Some(save));
    for (l, n) in o.params() {
        assert!((0.0..=1.0).contains(&n), "{l} = {n}");
    }
}

#[test]
fn old_damaged_and_unknown_state_loads_without_panic() {
    let samples = [
        "",
        "{}",
        "[]",
        "null",
        "12",
        "not json at all",
        "{\"now\": 5}",
        "{\"now\": {\"rings\": 5}}",
        "{\"now\": {\"rings\": [1, 2, 3]}, \"moments\": \"x\"}",
        "{\"version\": 99, \"now\": {\"bpm\": -3, \"evolve\": 1e99, \"rings\": [{\"sound\": 77, \"mask\": -1, \"ratio\": 1000, \"chance\": \"hi\"}]}}",
        "{\"now\": {\"bpm\": null, \"seed\": 99999999999, \"key\": -4}, \"moments\": [null, 5, {}, {\"rings\": []}, {}], \"preset\": -1, \"ring\": 99}",
        "{\"unknown\": {\"deep\": [1, 2, {\"x\": null}]}}",
        "\u{0}\u{1}\u{2}",
    ];
    for s in samples {
        if let Some(save) = Save::parse(s) {
            let mut o = save.now;
            o.sanitise();
            assert_eq!(o, save.now, "already clean: {s}");
            assert!(save.ring < RINGS && save.preset < 40);
            for m in save.moments.iter().flatten() {
                for ring in m.rings.iter() {
                    assert!(ring.sound < 12 && ring.ratio < 12 && ring.chance <= 100 && ring.mix <= 100 && ring.accent & !ring.mask == 0);
                }
            }
            assert!(save.now.bpm >= MIN_BPM && save.now.bpm <= MAX_BPM);
        }
    }
    let mut o = Orrery::default();
    o.apply(&[("Nope".into(), 0.5), ("R9 On".into(), 1.0), ("R1 Zzz".into(), 1.0), ("Tempo".into(), f32::NAN), ("Evolve".into(), f32::INFINITY), ("R1 Sound".into(), 5.0), ("".into(), 0.1)]);
    assert!(o.rings[0].sound <= 11 && o.evolve <= 100 && o.bpm >= MIN_BPM);
    let old = Save::parse("{\"now\": {\"bpm\": 90}}").unwrap();
    assert_eq!(old.now.bpm, 90);
    assert_eq!(old.now.volume, DEFAULT_VOLUME);
}
