//! The rules of the pool, measured: key lock, sync, merge, predators, the current, determinism and the progression played
//! with a script of real pad presses and real stick pushes.

use super::model::*;

const DT: f32 = 0.005;

fn ctl() -> Controls {
    Controls { bpm: 120.0, ..Controls::default() }
}

fn run(p: &mut Pool, c: &Controls, secs: f32, log: &mut Vec<NoteEvent>) {
    let mut out = EventBuf::new();
    for _ in 0..(secs / DT).round() as usize {
        out.clear();
        p.step(DT, c, &mut out);
        log.extend_from_slice(out.as_slice());
    }
}

fn run_beats(p: &mut Pool, c: &Controls, beats: f32, log: &mut Vec<NoteEvent>) {
    run(p, c, beats * 60.0 / c.bpm, log);
}

fn wake(p: &mut Pool, c: &Controls, pad: usize) -> Vec<NoteEvent> {
    let mut o = EventBuf::new();
    p.wake(pad, c, &mut o);
    o.as_slice().to_vec()
}

/// Wakes `a` and `b` if they sleep and puts `b` against `a`, clocks together.
fn pair_up(p: &mut Pool, c: &Controls, a: usize, b: usize) {
    for k in [a, b] {
        if !p.c[k].alive {
            wake(p, c, k);
        }
    }
    let (x, y) = (p.c[a].x, p.c[a].y);
    p.c[b].x = if x > 0.8 { x - 0.1 } else { x + 0.1 };
    p.c[b].y = y;
    p.c[b].vx = 0.0;
    p.c[b].vy = 0.0;
    p.c[b].t = p.c[a].t;
}

fn follow(c: &mut Controls, p: &Pool) {
    c.level = p.progress.unlocked.max(1);
}

#[test]
fn pads_are_where_they_sit_on_the_pool() {
    assert_eq!(pad_home(0), (0.125, 0.125), "top-left pad, top-left of the pool");
    assert_eq!(pad_home(3), (0.875, 0.125), "top-right");
    assert_eq!(pad_home(12), (0.125, 0.875), "bottom-left");
    for pad in 0..16 {
        let (x, y) = pad_home(pad);
        assert_eq!(pad_at(x, y), pad);
    }
}

#[test]
fn every_note_is_in_the_key_for_all_scales_keys_and_moods() {
    let mut notes = 0usize;
    for scale in 0..8 {
        for key in 0..12u8 {
            for mood in [0.0f32, 0.35, 0.7, 1.0] {
                let mut p = Pool::new(7 + key as u32);
                let mut c = Controls { bpm: 150.0, key, scale, mood, level: 6, ..Controls::default() };
                let mut log = Vec::new();
                for pad in 0..16 {
                    log.extend(wake(&mut p, &c, pad));
                }
                for _ in 0..4 {
                    p.summon(&c);
                }
                for k in 0..1200 {
                    let t = k as f32 * DT;
                    c.stick = [(t * 1.1).sin(), (t * 0.7).cos()];
                    let mut out = EventBuf::new();
                    p.step(DT, &c, &mut out);
                    log.extend_from_slice(out.as_slice());
                }
                assert!(log.len() > 20, "scale {scale} key {key} mood {mood}: only {} notes", log.len());
                for e in &log {
                    for k in 0..e.n as usize {
                        assert!(in_key(e.notes[k], e.key, e.scale as usize), "note {} is not in key {} scale {} (voice {:?}, size {})", e.notes[k], e.key, e.scale, e.voice, e.size);
                    }
                    assert_eq!(e.scale as usize, scale);
                }
                notes += log.len();
            }
        }
    }
    assert!(notes > 20_000, "{notes} notes checked");
}

#[test]
fn touching_creatures_phase_lock_within_a_few_pulses_and_apart_ones_do_not() {
    let c = ctl();
    let mut p = Pool::new(3);
    wake(&mut p, &c, 5);
    wake(&mut p, &c, 6);
    for k in [5, 6] {
        p.c[k].y = 0.5;
    }
    p.c[5].x = 0.5;
    p.c[6].x = 0.6; // touching: 0.1 < 0.06 + 0.06
    p.c[5].delta = 0.05;
    p.c[6].delta = -0.05;
    p.c[6].t = p.c[5].t + 0.37;
    let start = p.clock_gap(5, 6);
    assert!((start - 0.37).abs() < 1e-6);
    // the same two creatures kept apart
    let mut far = Pool::new(3);
    wake(&mut far, &c, 0);
    wake(&mut far, &c, 15);
    far.c[0].delta = 0.05;
    far.c[15].delta = -0.05;
    far.c[15].t = far.c[0].t + 0.37;
    let mut log = Vec::new();
    let mut gaps = Vec::new();
    for _ in 0..6 {
        run_beats(&mut p, &c, 0.5, &mut log);
        gaps.push(p.clock_gap(5, 6));
    }
    assert_eq!(p.c[5].bond, 1 << 6, "they are bonded");
    assert!(gaps[5] < 0.03, "after 3 beats (6 pulses) the clocks are {:.3} beats apart", gaps[5]);
    assert!(gaps[1] < gaps[0] && gaps[5] < gaps[0] * 0.5, "the gap closes: {gaps:?}");
    run_beats(&mut far, &c, 3.0, &mut log);
    assert_eq!(far.c[0].bond, 0);
    let g = far.clock_gap(0, 15);
    assert!(g > 0.04, "apart, they stay loose ({g:.3} beats)");
    assert!(p.c[5].lock > 0.5 && far.c[0].lock < 0.01, "touching settles the pulse");
}

#[test]
fn a_pair_that_stays_synced_for_a_bar_merges_into_a_bigger_voice() {
    let c = ctl();
    let mut p = Pool::new(11);
    pair_up(&mut p, &c, 5, 6);
    let (la, lb) = (p.c[5].pat.len as usize, p.c[6].pat.len as usize);
    let (sa, sb) = (p.c[5].species, p.c[6].species);
    let mut log = Vec::new();
    run_beats(&mut p, &c, 3.5, &mut log);
    assert!(p.c[5].alive && p.c[6].alive, "not merged before a bar");
    assert_eq!(p.progress.merges, 0);
    run_beats(&mut p, &c, 1.5, &mut log);
    assert!(p.c[5].alive && !p.c[6].alive, "the pair is one creature, in the lower pad");
    let m = p.c[5];
    assert_eq!(m.size, 1);
    assert_eq!(m.voice(), Voice::Rich);
    assert_eq!(m.species, sa);
    assert_eq!(m.partner, sb);
    assert_eq!(m.pat.len as usize, la + lb, "the longer pattern is the two end to end");
    assert_eq!(p.progress.merges, 1);
    let flourish: Vec<_> = log.iter().filter(|e| e.merge).collect();
    assert_eq!(flourish.len(), 1);
    assert_eq!(flourish[0].voice, Voice::Rich);
    assert_eq!(flourish[0].n, 2, "a size-1 merge plays a third");
    // and it can merge again: a triad, then a seventh
    for (slot, size, notes) in [(9usize, 2u8, 3u8), (10, 3, 4)] {
        wake(&mut p, &c, slot);
        let (x, y) = (p.c[5].x, p.c[5].y);
        p.c[slot].x = x + 0.1;
        p.c[slot].y = y;
        p.c[slot].t = p.c[5].t;
        let mut log = Vec::new();
        run_beats(&mut p, &c, 5.5, &mut log);
        assert_eq!(p.c[5].size, size, "merged again");
        let f: Vec<_> = log.iter().filter(|e| e.merge).collect();
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].n, notes);
        assert_eq!(f[0].voice, Voice::Rich);
    }
    assert_eq!(p.progress.max_size, 3);
    // the merged creature plays chords through the rich voice
    let mut log = Vec::new();
    run_beats(&mut p, &c, 8.0, &mut log);
    assert!(log.iter().all(|e| e.voice == Voice::Rich && e.n == 4));
    assert!(!log.is_empty());
}

#[test]
fn bonded_creatures_play_louder_and_resolve_to_chord_tones_loose_ones_do_not() {
    let n = scale_intervals(0).len() as i32;
    let chord_tone = |deg: i32| matches!(deg.rem_euclid(n), 0 | 2 | 4);
    let (mut loose_all, mut loose_chord, mut synced_chord, mut synced_all) = (0, 0, 0, 0);
    let (mut vel_loose, mut vel_synced) = (Vec::new(), Vec::new());
    let mut bad: Vec<(i32, Species, f32, u8)> = Vec::new();
    for pad in 0..16 {
        for synced in [false, true] {
            let c = Controls { bpm: 160.0, mood: 1.0, ..Controls::default() };
            let mut p = Pool::new(100 + pad as u32);
            wake(&mut p, &c, pad);
            if p.c[pad].species == Species::Pad {
                continue;
            }
            let mut log = Vec::new();
            for _ in 0..1600 {
                p.c[pad].lock = if synced { 1.0 } else { 0.0 };
                let mut out = EventBuf::new();
                p.step(DT, &c, &mut out);
                log.extend_from_slice(out.as_slice());
            }
            for e in &log {
                let base = e.deg - p.c[pad].species.octave() * n;
                if synced {
                    synced_all += 1;
                    synced_chord += chord_tone(base) as i32;
                    if !chord_tone(base) {
                        bad.push((base, p.c[pad].species, e.vel, e.size));
                    }
                    vel_synced.push(e.vel);
                } else {
                    loose_all += 1;
                    loose_chord += chord_tone(base) as i32;
                    vel_loose.push(e.vel);
                }
            }
        }
    }
    assert!(synced_all > 50 && loose_all > 50);
    assert_eq!(synced_chord, synced_all, "synced notes are all chord tones: {:?}", &bad[..bad.len().min(6)]);
    assert!(loose_chord < loose_all, "loose creatures keep some colour notes in a lively mood ({loose_chord} of {loose_all})");
    let mean = |v: &[f32]| v.iter().sum::<f32>() / v.len() as f32;
    assert!(mean(&vel_loose) < mean(&vel_synced) * 0.8, "unsynced is quieter: {} against {}", mean(&vel_loose), mean(&vel_synced));
}

fn beside(p: &mut Pool, slot: usize, pad: usize) {
    p.preds[slot].active = true;
    p.preds[slot].x = p.c[pad].x;
    p.preds[slot].y = p.c[pad].y;
}

#[test]
fn the_hush_predator_mutes_what_it_touches() {
    let c = Controls { level: 3, mood: 1.0, ..ctl() };
    let count = |hush: bool| {
        let mut p = Pool::new(5);
        wake(&mut p, &c, 5);
        if hush {
            beside(&mut p, Kind::Hush.index(), 5);
        }
        let mut log = Vec::new();
        run_beats(&mut p, &c, 8.0, &mut log);
        (log.len(), p.progress.pred_eats)
    };
    let (free, _) = count(false);
    let (muted, eats) = count(true);
    assert!(free >= 8, "it plays when left alone ({free})");
    assert_eq!(muted, 0, "it is silent under the hush");
    assert_eq!(eats, 1);
}

#[test]
fn the_lift_predator_raises_the_notes_two_steps_of_the_scale() {
    let c = Controls { level: 3, mood: 1.0, ..ctl() };
    let play = |lift: bool| {
        let mut p = Pool::new(5);
        wake(&mut p, &c, 5);
        if lift {
            beside(&mut p, Kind::Lift.index(), 5);
        }
        let mut log = Vec::new();
        run_beats(&mut p, &c, 6.0, &mut log);
        log
    };
    let (a, b) = (play(false), play(true));
    assert_eq!(a.len(), b.len());
    assert!(a.len() >= 6);
    for (x, y) in a.iter().zip(&b) {
        assert_eq!(y.deg, x.deg + 2);
        assert_eq!(y.notes[0], degree_midi(y.key, y.scale as usize, x.deg + 2));
        assert!(in_key(y.notes[0], y.key, y.scale as usize));
    }
}

#[test]
fn the_rush_predator_doubles_the_speed() {
    let c = Controls { level: 3, mood: 1.0, ..ctl() };
    let count = |rush: bool| {
        let mut p = Pool::new(5);
        wake(&mut p, &c, 5);
        if rush {
            beside(&mut p, Kind::Rush.index(), 5);
        }
        let mut log = Vec::new();
        run_beats(&mut p, &c, 8.0, &mut log);
        log.len() as i32
    };
    let (a, b) = (count(false), count(true));
    assert!((b - 2 * a).abs() <= 2, "{a} notes alone, {b} under the rush");
}

#[test]
fn the_echo_predator_repeats_each_note_a_beat_and_a_half_step_later_at_half_strength() {
    let c = Controls { level: 3, mood: 1.0, ..ctl() };
    let mut p = Pool::new(5);
    wake(&mut p, &c, 5);
    beside(&mut p, Kind::Echo.index(), 5);
    let mut log = Vec::new();
    run_beats(&mut p, &c, 8.0, &mut log);
    let plain: Vec<_> = log.iter().filter(|e| !e.echo).collect();
    let echoes: Vec<_> = log.iter().filter(|e| e.echo).collect();
    assert!(plain.len() >= 8);
    assert!(echoes.len() + 3 >= plain.len(), "{} notes, {} echoes", plain.len(), echoes.len());
    for e in &echoes {
        let src = plain.iter().find(|q| q.notes[0] == e.notes[0] && (q.vel * 0.5 - e.vel).abs() < 1e-6);
        assert!(src.is_some(), "an echo is a note of the creature at half strength");
    }
    assert!(echoes.iter().all(|e| in_key(e.notes[0], e.key, e.scale as usize)));
}

#[test]
fn the_current_steers_predators_onto_other_creatures() {
    let mut c = Controls { level: 3, ..ctl() };
    let mut p = Pool::new(9);
    wake(&mut p, &c, 6); // (0.625, 0.375)
    p.summon(&c);
    p.preds[0].x = 0.2;
    p.preds[0].y = 0.375;
    c.stick = [1.0, 0.0];
    let mut log = Vec::new();
    run(&mut p, &c, 1.2, &mut log);
    assert!(p.preds[0].x > 0.3, "the current moved the predator: {}", p.preds[0].x);
    c.stick = [0.0, 1.0];
    let y0 = p.preds[0].y;
    run(&mut p, &c, 1.0, &mut log);
    assert!(p.preds[0].y < y0 - 0.03, "up on the stick is up on the pool");
}

#[test]
fn the_current_moves_creatures_in_proportion_to_the_stick() {
    let shift = |s: f32, secs: f32| {
        let mut p = Pool::new(1);
        let mut c = ctl();
        wake(&mut p, &c, 5);
        let x0 = p.c[5].x;
        c.stick = [s, 0.0];
        let mut log = Vec::new();
        run(&mut p, &c, secs, &mut log);
        p.c[5].x - x0
    };
    let (half, full) = (shift(0.5, 1.0), shift(1.0, 1.0));
    assert!(half > 0.03, "half the stick moves it ({half})");
    assert!((full / half - 2.0).abs() < 0.05, "twice the stick, twice the push: {half} and {full}");
    assert!(shift(-1.0, 1.0) < -0.03, "left is left");
    assert!(shift(0.0, 1.0).abs() < 1e-6, "no stick, no push");
    // heavy species travel less than light ones in the same current
    let mut c = ctl();
    c.stick = [1.0, 0.0];
    let mut q = Pool::new(2);
    for (slot, species, y) in [(0usize, Species::Kick, 0.2f32), (1, Species::Hat, 0.8)] {
        q.c[slot].alive = true;
        q.c[slot].species = species;
        q.c[slot].x = 0.1;
        q.c[slot].y = y;
    }
    let mut log = Vec::new();
    run(&mut q, &c, 1.0, &mut log);
    assert!(q.c[1].x > q.c[0].x + 0.02, "the light hat is carried further than the heavy kick ({} and {})", q.c[1].x, q.c[0].x);
}

#[test]
fn a_fixed_seed_gives_the_same_pool_and_another_seed_a_different_one() {
    let play = |seed: u32| {
        let mut p = Pool::new(seed);
        let mut c = Controls { bpm: 140.0, level: 3, ..Controls::default() };
        let mut log = Vec::new();
        for k in 0..10 {
            wake(&mut p, &c, k);
            c.stick = [(k as f32 * 0.7).sin(), (k as f32).cos()];
            run(&mut p, &c, 0.7, &mut log);
        }
        log.iter().map(|e| (e.slot, e.notes[0], e.vel.to_bits(), e.n)).collect::<Vec<_>>()
    };
    assert_eq!(play(42), play(42));
    assert_ne!(play(42), play(43));
}

#[test]
fn the_early_levels_hold_back_species_predators_and_the_tide() {
    let mut p = Pool::new(1);
    let c1 = ctl();
    let seen: Vec<Species> = (0..16).map(|pad| p.species_for(pad, &c1)).collect();
    assert!(seen.iter().all(|s| matches!(s, Species::Pluck | Species::Bell)), "level 1 has two species: {seen:?}");
    assert!(seen.contains(&Species::Pluck) && seen.contains(&Species::Bell));
    let c2 = Controls { level: 2, ..ctl() };
    let two: std::collections::HashSet<usize> = (0..16).map(|pad| p.species_for(pad, &c2).index()).collect();
    assert_eq!(two.len(), 5, "level 2 has five");
    assert!(p.summon(&c2).is_none(), "no predators before level 3");
    let mut log = Vec::new();
    run_beats(&mut p, &c2, 40.0, &mut log);
    assert_eq!(p.progress.tide_cycles, 0, "no tide before level 3");
    // a species that is not unlocked is not given even when picked
    let c = Controls { species: Some(Species::Bass), ..c1 };
    assert_ne!(p.species_for(0, &c), Species::Bass);
    let c4 = Controls { species: Some(Species::Bass), level: 4, ..c1 };
    assert_eq!(p.species_for(0, &c4), Species::Bass);
}

#[test]
fn free_play_has_everything_and_leaves_the_saved_level_alone() {
    let c = Controls { free: true, level: 6, ..ctl() };
    let mut p = Pool::new(4);
    let all: std::collections::HashSet<usize> = (0..16).map(|pad| p.species_for(pad, &c).index()).collect();
    assert_eq!(all.len(), 8, "every species");
    for _ in 0..4 {
        assert!(p.summon(&c).is_some() || p.preds.iter().all(|q| q.active));
    }
    assert!(p.preds.iter().all(|q| q.active), "all four predators");
    pair_up(&mut p, &c, 5, 6);
    let mut log = Vec::new();
    run_beats(&mut p, &c, 6.0, &mut log);
    assert!(p.progress.merges >= 1);
    assert_eq!(p.progress.unlocked, 1, "free play does not move the saved level");
}

#[test]
fn the_undertow_answers_in_key_from_level_four() {
    let c = Controls { level: 4, ..ctl() };
    let mut p = Pool::new(8);
    for pad in [1usize, 2, 7] {
        wake(&mut p, &c, pad);
    }
    let mut log = Vec::new();
    run_beats(&mut p, &c, 24.0, &mut log);
    let ans: Vec<_> = log.iter().filter(|e| e.answer).collect();
    assert!(ans.len() >= 3, "{} answers", ans.len());
    assert!(ans.iter().all(|e| e.voice == Voice::Bass && e.notes[0] < 60 && in_key(e.notes[0], e.key, e.scale as usize)));
    let lens: std::collections::HashSet<u8> = p.c.iter().filter(|c| c.alive).map(|c| c.pat.len).collect();
    assert!(lens.len() >= 2, "different pattern lengths from level 4: {lens:?}");
}

#[test]
fn the_tide_changes_the_key_at_level_five_and_every_note_follows() {
    let c = Controls { level: 5, bpm: 220.0, ..ctl() };
    let mut p = Pool::new(8);
    for pad in [1usize, 2, 7, 9] {
        wake(&mut p, &c, pad);
    }
    let mut log = Vec::new();
    run_beats(&mut p, &c, 32.0 * 3.0 + 4.0, &mut log);
    let keys: std::collections::BTreeSet<u8> = log.iter().map(|e| e.key).collect();
    assert!(keys.len() >= 3, "the key walked: {keys:?}");
    assert!(keys.is_subset(&[0u8, 5, 7].into_iter().collect()), "only the tide's keys: {keys:?}");
    for e in &log {
        for k in 0..e.n as usize {
            assert!(in_key(e.notes[k], e.key, e.scale as usize));
        }
    }
    assert!(p.progress.tide_cycles >= 3);
}

#[test]
fn the_conductor_moves_the_pool_through_a_progression_and_the_current_can_push_it() {
    let mut c = Controls { level: 5, ..ctl() };
    let mut p = Pool::new(8);
    wake(&mut p, &c, 5);
    let mut seen = std::collections::BTreeSet::new();
    let mut log = Vec::new();
    for _ in 0..80 {
        run_beats(&mut p, &c, 1.0, &mut log);
        seen.insert(p.chord_root);
    }
    assert!(seen.len() >= 3, "the chords it visited: {seen:?}");
    assert!(log.iter().any(|e| e.deg != 0), "the chord shifts the notes");
    // pushed by the stick the conductor leaves its orbit
    let before = p.cond;
    c.stick = [1.0, 0.0];
    run(&mut p, &c, 2.0, &mut log);
    assert!(p.cond != before);
}

#[test]
fn the_loop_memory_replays_what_the_pool_played_in_key_a_little_fainter_each_lap() {
    let c = Controls { level: 6, bpm: 220.0, ..ctl() };
    let mut p = Pool::new(8);
    for pad in [1usize, 2, 7, 9] {
        wake(&mut p, &c, pad);
    }
    let mut log = Vec::new();
    run_beats(&mut p, &c, 64.0 * 2.0 + 8.0, &mut log);
    let rep: Vec<_> = log.iter().filter(|e| e.replay).collect();
    assert!(rep.len() >= 20, "{} replayed notes", rep.len());
    assert!(rep.iter().all(|e| in_key(e.notes[0], e.key, e.scale as usize)));
    assert!(p.laps >= 2 && p.progress.loops >= 2);
    assert!(p.memory() > 0);
}

#[test]
fn the_levels_unlock_from_real_events_in_a_played_script() {
    let mut c = Controls { bpm: 180.0, mood: 0.6, ..Controls::default() };
    let mut p = Pool::new(21);
    let mut log = Vec::new();
    let mut fired_at = Vec::new();
    let mut go = |p: &mut Pool, c: &mut Controls, beats: f32, log: &mut Vec<NoteEvent>, fired_at: &mut Vec<u8>| {
        let mut out = EventBuf::new();
        let n = (beats * 60.0 / c.bpm / DT).round() as usize;
        for _ in 0..n {
            out.clear();
            follow(c, p);
            p.step(DT, c, &mut out);
            log.extend_from_slice(out.as_slice());
            if p.unlocked_now {
                fired_at.push(p.progress.unlocked);
            }
        }
    };
    assert_eq!(p.progress.unlocked, 1);
    // level 1 -> 2: a first merge
    pair_up(&mut p, &c, 5, 6);
    go(&mut p, &mut c, 3.0, &mut log, &mut fired_at);
    assert_eq!(p.progress.unlocked, 1, "no merge yet, no new level");
    go(&mut p, &mut c, 3.0, &mut log, &mut fired_at);
    assert_eq!(p.progress.merges, 1);
    assert_eq!(p.progress.unlocked, 2, "a first merge opens level 2");
    // level 2 -> 3: a second merge and eight synced bars
    pair_up(&mut p, &c, 9, 10);
    go(&mut p, &mut c, 6.0, &mut log, &mut fired_at);
    assert_eq!(p.progress.merges, 2);
    assert_eq!(p.progress.unlocked, 2, "two merges are not enough on their own ({} synced bars)", p.progress.synced_bars);
    go(&mut p, &mut c, 4.0 * 10.0, &mut log, &mut fired_at);
    assert!(p.progress.synced_bars >= 8);
    assert_eq!(p.progress.unlocked, 3, "two merges and eight synced bars open level 3");
    // level 3 -> 4: a chord (size 2) and two kinds of predator
    pair_up(&mut p, &c, 5, 6);
    go(&mut p, &mut c, 6.0, &mut log, &mut fired_at);
    assert!(p.progress.max_size >= 2, "a triad");
    assert_eq!(p.progress.unlocked, 3, "a chord alone is not enough");
    for k in 0..2 {
        p.summon(&c);
        beside(&mut p, k, 5);
        go(&mut p, &mut c, 1.0, &mut log, &mut fired_at);
    }
    assert!(p.progress.pred_kinds.count_ones() >= 2);
    assert_eq!(p.progress.unlocked, 4, "a chord and two predators open level 4");
    // level 4 -> 5: eight bars of polymeter and two tides
    for pad in [0usize, 1, 2, 3, 12, 13, 14, 15] {
        wake(&mut p, &c, pad);
    }
    go(&mut p, &mut c, 4.0 * 70.0, &mut log, &mut fired_at);
    assert!(p.progress.poly_bars >= 8 && p.progress.tide_cycles >= 2);
    assert!(p.progress.unlocked >= 5, "eight bars of polymeter and two tides open level 5");
    assert!(fired_at.contains(&5), "level 5 was announced: {fired_at:?}");
    // level 5 -> 6: a seventh and sixteen conducted bars (the crowd above may already have made both)
    for _ in 0..12 {
        if p.progress.max_size >= 3 || p.progress.unlocked >= 6 {
            break;
        }
        let big = (0..SLOTS).filter(|i| p.c[*i].alive).max_by_key(|i| p.c[*i].size).unwrap();
        let free = (0..SLOTS).find(|i| !p.c[*i].alive).unwrap();
        wake(&mut p, &c, free);
        p.c[free].x = if p.c[big].x > 0.8 { p.c[big].x - 0.1 } else { p.c[big].x + 0.1 };
        p.c[free].y = p.c[big].y;
        p.c[free].t = p.c[big].t;
        for _ in 0..8 {
            p.c[free].x = if p.c[big].x > 0.8 { p.c[big].x - 0.1 } else { p.c[big].x + 0.1 };
            p.c[free].y = p.c[big].y;
            go(&mut p, &mut c, 1.0, &mut log, &mut fired_at);
        }
    }
    assert_eq!(p.progress.max_size, 3, "a seventh");
    assert!(p.progress.max_size >= 3);
    go(&mut p, &mut c, 4.0 * 20.0, &mut log, &mut fired_at);
    assert!(p.progress.conducted_bars >= 16);
    assert_eq!(p.progress.unlocked, 6, "a seventh and sixteen conducted bars open level 6");
    assert_eq!(fired_at, vec![2, 3, 4, 5, 6], "each level announced once, in order");
    // the top is the top
    go(&mut p, &mut c, 40.0, &mut log, &mut fired_at);
    assert_eq!(p.progress.unlocked, MAX_LEVEL);
    assert!(Progress::new().goals(6).is_empty());
}

#[test]
fn what_has_been_done_survives_a_round_trip_and_a_bad_file_is_made_safe() {
    let mut p = Progress::new();
    p.merges = 3;
    p.synced_bars = 11;
    p.max_size = 2;
    p.pred_kinds = 0b0101;
    p.unlocked = 3;
    let text = serde_json::to_string(&p).unwrap();
    let q: Progress = serde_json::from_str(&text).unwrap();
    assert_eq!(p, q);
    let wild = Progress { unlocked: 200, max_size: 9, pred_kinds: 0xFF, ..Progress::default() }.sanitised();
    assert_eq!((wild.unlocked, wild.max_size, wild.pred_kinds), (MAX_LEVEL, 3, 15));
    assert_eq!(Progress::default().sanitised().unlocked, 1);
    let g = Progress::new().goals(1);
    assert_eq!(g.len(), 1);
    assert_eq!((g[0].have, g[0].need), (0, 1));
}
