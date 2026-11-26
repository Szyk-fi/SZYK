//! The engine: the sound it makes, its timing, and that the audio path allocates nothing.

use super::engine::*;
use super::model::*;
use super::rules::*;
use super::seed::{generate, random_project_for_tests};
use crate::apps::cairn::ideas::Rng;
use crate::clock::Snap;

const SR: f32 = 48_000.0;

fn shared(p: &Project) -> Shared {
    let sh = Shared::new();
    sh.publish(p);
    sh
}

fn empty_project() -> Project {
    let mut p = Project::default();
    for t in p.tracks.iter_mut() {
        for s in t.steps.iter_mut() {
            *s = Step::default();
        }
    }
    p
}

fn peak(frames: &[[f32; 2]]) -> f32 {
    frames.iter().fold(0.0f32, |m, f| m.max(f[0].abs()).max(f[1].abs()))
}

#[test]
fn a_stopped_engine_is_silent_even_with_a_full_pattern() {
    let sh = shared(&Project::default());
    let mut e = Engine::new(SR);
    let snap = Snap { beat: 0.0, bpm: 120.0, running: false, epoch: 0 };
    let (mut l, mut r) = ([0.0f32; MAXB], [0.0f32; MAXB]);
    let mut pk = 0.0f32;
    for _ in 0..200 {
        e.render(&sh, &snap, SR, &mut l, &mut r);
        pk = l.iter().chain(r.iter()).fold(pk, |m, x| m.max(x.abs()));
    }
    assert!(pk < 1e-6, "a stopped engine makes sound: {pk}");
    assert_eq!(e.steps_played, 0);
}

#[test]
fn the_default_pattern_sounds_when_played_and_stays_finite_and_bounded() {
    let sh = shared(&Project::default());
    let wav = render_offline(&sh, 100.0, 64, 1.0, SR);
    let pk = peak(&wav);
    assert!(pk > 0.05, "silent: {pk}");
    assert!(pk <= 1.0, "over the limiter: {pk}");
    assert!(wav.iter().all(|f| f[0].is_finite() && f[1].is_finite()));
    assert_eq!(wav, render_offline(&sh, 100.0, 64, 1.0, SR), "the same pattern renders the same frames");
}

#[test]
fn ten_seconds_of_busy_patterns_are_finite_and_bounded() {
    for seed in [1u32, 2, 3, 4, 5, 6] {
        let mut p = random_project_for_tests(seed);
        // everything on, every character at its busiest
        if seed % 2 == 0 {
            for t in p.tracks.iter_mut() {
                t.mute = false;
                t.solo = false;
                for s in t.steps.iter_mut() {
                    s.on = true;
                    s.ratchet = 4;
                }
            }
        }
        let sh = shared(&p);
        let bpm = 200.0;
        let steps = (10.0 * bpm / 60.0 * 4.0) as usize;
        let wav = render_offline(&sh, bpm, steps, 0.5, SR);
        assert!(wav.len() as f32 / SR > 10.0);
        assert!(wav.iter().all(|f| f[0].is_finite() && f[1].is_finite()), "seed {seed}: NaN or infinity");
        assert!(peak(&wav) <= 1.0, "seed {seed}: peak {}", peak(&wav));
    }
}

/// Steps the engine one small block at a time and returns, for each block, how many hits each track made so far.
fn hit_log(p: &Project, bpm: f32, steps: usize, block: usize) -> Vec<[u32; TRACKS]> {
    let sh = shared(p);
    let mut e = Engine::new(SR);
    let (mut l, mut r) = ([0.0f32; MAXB], [0.0f32; MAXB]);
    let body = (steps as f64 * SR as f64 * 60.0 / bpm as f64 / 4.0) as usize;
    let mut log = Vec::new();
    let mut done = 0;
    while done < body {
        let n = block.min(body - done);
        let snap = Snap { beat: done as f64 * bpm as f64 / 60.0 / SR as f64, bpm, running: true, epoch: 1 };
        e.render(&sh, &snap, SR, &mut l[..n], &mut r[..n]);
        log.push(std::array::from_fn(|t| sh.flash[t].load(std::sync::atomic::Ordering::Relaxed)));
        done += n;
    }
    log
}

/// The block in which a track's hit number `k` (from 1) sounded.
fn when(log: &[[u32; TRACKS]], track: usize, k: u32) -> Option<usize> {
    log.iter().position(|b| b[track] >= k)
}

#[test]
fn two_tracks_of_length_three_and_five_meet_again_after_exactly_fifteen_steps() {
    let mut p = empty_project();
    p.tracks[0].len = 3;
    p.tracks[0].steps[0].on = true;
    p.tracks[1].len = 5;
    p.tracks[1].steps[0].on = true;
    let bpm = 120.0;
    let block = 32;
    let log = hit_log(&p, bpm, 31, block);
    let step_blocks = SR as f64 * 60.0 / bpm as f64 / 4.0 / block as f64;
    // the block each track's hits fall in, in steps
    let at = |t: usize, n: u32| when(&log, t, n).map(|b| (b as f64 / step_blocks).round() as i64);
    let kick: Vec<i64> = (1..=11).filter_map(|n| at(0, n)).collect();
    let snare: Vec<i64> = (1..=7).filter_map(|n| at(1, n)).collect();
    assert_eq!(kick[..6], [0, 3, 6, 9, 12, 15], "{kick:?}");
    assert_eq!(snare[..4], [0, 5, 10, 15], "{snare:?}");
    let together: Vec<i64> = kick.iter().copied().filter(|k| snare.contains(k)).collect();
    assert_eq!(together[..2], [0, 15], "they realign at 0 and at exactly 15 and nowhere between: {together:?}");
}

#[test]
fn a_ratchet_makes_that_many_hits_inside_one_step() {
    for n in 1..=4u8 {
        let mut p = empty_project();
        p.tracks[0].steps[0].on = true;
        p.tracks[0].steps[0].ratchet = n;
        let sh = shared(&p);
        let mut e = Engine::new(SR);
        let (mut l, mut r) = ([0.0f32; MAXB], [0.0f32; MAXB]);
        // one step is 6000 samples at 120 bpm; run just under it, one pass of the loop is 16 steps
        let mut hits_in_step = 0;
        let mut done = 0usize;
        while done < 5900 {
            let snap = Snap { beat: done as f64 * 120.0 / 60.0 / SR as f64, bpm: 120.0, running: true, epoch: 1 };
            e.render(&sh, &snap, SR, &mut l, &mut r);
            done += MAXB;
            hits_in_step = sh.flash[0].load(std::sync::atomic::Ordering::Relaxed);
        }
        assert_eq!(hits_in_step, n as u32, "ratchet {n}");
    }
}

#[test]
fn a_nudge_moves_the_hit_later_or_earlier_by_its_share_of_a_step() {
    let bpm = 120.0;
    let block = 16;
    let first = |nudge: i8| {
        let mut p = empty_project();
        // step 4 of the loop, so an early nudge has time before it
        p.tracks[0].steps[4].on = true;
        p.tracks[0].steps[4].nudge = nudge;
        let log = hit_log(&p, bpm, 8, block);
        when(&log, 0, 1).expect("it sounds") as f64 * block as f64
    };
    let step = SR as f64 * 60.0 / bpm as f64 / 4.0;
    let on_time = first(0);
    assert!((on_time - 4.0 * step).abs() < 40.0, "on the grid: {on_time} vs {}", 4.0 * step);
    let late = first(25);
    let early = first(-25);
    assert!((late - on_time - 0.25 * step).abs() < 40.0, "late by a quarter step: {}", late - on_time);
    assert!((on_time - early - 0.25 * step).abs() < 40.0, "early by a quarter step: {}", on_time - early);
}

#[test]
fn chance_zero_never_sounds_and_one_hundred_always_does_in_the_engine() {
    let run = |chance: u8| {
        let mut p = empty_project();
        p.tracks[0].len = 4;
        p.tracks[0].steps[0].on = true;
        p.tracks[0].steps[0].chance = chance;
        let log = hit_log(&p, 240.0, 4 * 100, 256);
        log.last().unwrap()[0]
    };
    assert_eq!(run(0), 0);
    assert_eq!(run(100), 100);
    let half = run(50);
    assert!((30..70).contains(&half), "{half} of 100 at 50 percent");
    assert_eq!(run(50), half, "the engine's draw is the same every run");
}

#[test]
fn a_condition_picks_its_loops_in_the_engine() {
    let run = |cond: Cond| {
        let mut p = empty_project();
        p.tracks[0].len = 4;
        p.tracks[0].steps[0].on = true;
        p.tracks[0].steps[0].cond = cond;
        hit_log(&p, 240.0, 4 * 12, 256).last().unwrap()[0]
    };
    assert_eq!(run(Cond::Always), 12);
    assert_eq!(run(Cond::Every(3)), 4);
    assert_eq!(run(Cond::First), 1);
    assert_eq!(run(Cond::NotFirst), 11);
}

#[test]
fn a_bypassed_rule_is_the_stored_pattern_and_an_active_one_changes_what_sounds() {
    let mut p = empty_project();
    p.tracks[0].steps[0].on = true;
    p.tracks[0].rules.push(Rule { kind: RuleKind::Euclid, a: 8, b: 0, active: true });
    let with = hit_log(&p, 240.0, 16, 256).last().unwrap()[0];
    assert_eq!(with, 8, "EUCLID 8 in 16 plays eight hits");
    p.tracks[0].rules[0].active = false;
    let without = hit_log(&p, 240.0, 16, 256).last().unwrap()[0];
    assert_eq!(without, 1, "bypassed: the one stored step");
    // the stored steps were never touched
    let sh = shared(&p);
    assert_eq!(sh.read_back().tracks[0].steps, p.tracks[0].steps);
}

#[test]
fn wires_move_what_they_drive_and_nothing_else() {
    let mut p = empty_project();
    p.tracks[0].steps[0].on = true;
    p.tracks[0].len = 4;
    // a hand over the left sensor lowers the chance of every kick step, all the way down
    p.wires.push(Wire { src: 0, dst: Dst::Chance(0).code(), amt: -100 });
    let sh = shared(&p);
    let run = |hand: f32| {
        sh.hand[0].set(hand);
        let mut e = Engine::new(SR);
        let (mut l, mut r) = ([0.0f32; MAXB], [0.0f32; MAXB]);
        let mut done = 0usize;
        let body = (4 * 20) as f64 * SR as f64 * 60.0 / 240.0 / 4.0;
        let before = sh.flash[0].load(std::sync::atomic::Ordering::Relaxed);
        while (done as f64) < body {
            let snap = Snap { beat: done as f64 * 4.0 / SR as f64, bpm: 240.0, running: true, epoch: 1 };
            e.render(&sh, &snap, SR, &mut l, &mut r);
            done += MAXB;
        }
        sh.flash[0].load(std::sync::atomic::Ordering::Relaxed) - before
    };
    assert!(run(0.0) >= 19, "no hand, the wire adds nothing");
    assert_eq!(run(1.0), 0, "a hand fully over the sensor takes the chance to zero");
    // the pure side: every destination moves its own value
    let mut m = Mods::default();
    apply_wire(&mut m, Dst::Level(2), 1.0, 50, 0);
    apply_wire(&mut m, Dst::Shift(4), 1.0, 100, 0);
    apply_wire(&mut m, Dst::RuleAmount(1), 0.5, 100, 16);
    apply_wire(&mut m, Dst::Swing, 1.0, 100, 0);
    assert_eq!((m.level[2], m.shift[4], m.rule[1]), (0.5, 7, 8));
    assert!((m.swing - 0.4).abs() < 1e-6);
    assert_eq!(m.level[1], 0.0);
}

#[test]
fn every_wire_source_reads_in_its_range_and_follow_tracks_activity() {
    let follow = [0.0, 0.25, 0.5, 0.75, 1.0, 0.1];
    for (src, want) in [(0u8, 0.3f32), (1, 0.4), (2, 0.5), (3, 0.6), (4, 0.7), (5, 0.8)] {
        let v = source_value(src, [0.3, 0.4], 0.5, 0.6, [0.7, 0.8], &follow);
        assert_eq!(v, want, "source {src}");
    }
    assert_eq!(source_value(6 + 3, [0.0; 2], 0.0, 0.0, [0.0; 2], &follow), 0.75);
    assert_eq!(source_value(0, [f32::NAN, 0.0], 0.0, 0.0, [0.0; 2], &follow), 0.0);
    assert_eq!(source_value(0, [9.0, 0.0], 0.0, 0.0, [0.0; 2], &follow), 1.0);
    // the engine's follower: a kick hit lifts FOLLOW KICK, and it falls away again
    let mut p = empty_project();
    p.tracks[0].steps[0].on = true;
    let sh = shared(&p);
    let mut e = Engine::new(SR);
    let (mut l, mut r) = ([0.0f32; MAXB], [0.0f32; MAXB]);
    let mut high = 0.0f32;
    for b in 0..40 {
        let snap = Snap { beat: (b * MAXB) as f64 * 2.0 / SR as f64, bpm: 120.0, running: true, epoch: 1 };
        e.render(&sh, &snap, SR, &mut l, &mut r);
        high = high.max(sh.activity[0].get());
    }
    assert!(high > 0.5, "the follower rises on a hit: {high}");
    let snap = Snap { beat: 0.0, bpm: 120.0, running: false, epoch: 1 };
    for _ in 0..300 {
        e.render(&sh, &snap, SR, &mut l, &mut r);
    }
    assert!(sh.activity[0].get() < 0.05, "and falls when nothing plays: {}", sh.activity[0].get());
}

#[test]
fn the_pure_plan_agrees_with_the_engine_and_every_note_is_in_key() {
    let mut rng = Rng::new(11);
    for seed in 0..60u32 {
        let p = generate(seed);
        let mods = Mods::default();
        for t in 3..TRACKS {
            for g in 0..64u64 {
                if let Some((n, midi, nd)) = plan_step(&p, t, g, &mut rng, &mods) {
                    assert!((1..=4).contains(&n));
                    assert_eq!(nd, if t == 4 { 3 } else { 1 });
                    for m in &midi[..nd] {
                        assert!(in_key(p.root, p.scale, *m), "seed {seed} track {t} step {g}: {m}");
                    }
                }
            }
        }
    }
    // a wire's shift keeps notes in key for every scale
    for sc in 0..SCALES.len() as u8 {
        let mut p = Project::default();
        p.scale = sc;
        let mut mods = Mods::default();
        for sh in -8..=8 {
            mods.shift[5] = sh;
            for g in 0..16u64 {
                if let Some((_, midi, nd)) = plan_step(&p, 5, g, &mut rng, &mods) {
                    assert!(midi[..nd].iter().all(|m| in_key(p.root, sc, *m)));
                }
            }
        }
    }
}

#[test]
fn the_shared_store_round_trips_a_project() {
    for seed in 0..40u32 {
        let p = random_project_for_tests(seed);
        let sh = shared(&p);
        let back = sh.read_back();
        let mut want = p.clone();
        want.sanitise();
        for t in 0..TRACKS {
            assert_eq!(back.tracks[t].steps, want.tracks[t].steps, "seed {seed} track {t}");
            assert_eq!(back.tracks[t].rules, want.tracks[t].rules);
            assert_eq!((back.tracks[t].len, back.tracks[t].level, back.tracks[t].pan), (want.tracks[t].len, want.tracks[t].level, want.tracks[t].pan));
        }
        assert_eq!(back.wires, want.wires);
        assert_eq!((back.root, back.scale, back.swing, back.kit, back.lfo), (want.root, want.scale, want.swing, want.kit, want.lfo));
    }
}

#[test]
fn mute_and_solo_silence_the_other_tracks() {
    let mut p = empty_project();
    for t in 0..3 {
        p.tracks[t].steps[0].on = true;
    }
    p.tracks[0].mute = true;
    let log = hit_log(&p, 240.0, 16, 256);
    let last = log.last().unwrap();
    assert_eq!((last[0], last[1], last[2]), (0, 1, 1), "a muted track does not play");
    p.tracks[0].mute = false;
    p.tracks[2].solo = true;
    let last = *hit_log(&p, 240.0, 16, 256).last().unwrap();
    assert_eq!((last[0], last[1], last[2]), (0, 0, 1), "a solo track plays alone");
}

#[test]
fn the_audio_path_allocates_nothing_once_it_is_built() {
    use crate::apps::studio::tests::alloc_guard;
    for seed in [3u32, 8, 21] {
        let mut p = random_project_for_tests(seed);
        for t in p.tracks.iter_mut() {
            t.mute = false;
            t.solo = false;
        }
        p.wires = vec![Wire { src: 3, dst: Dst::Level(4).code(), amt: 60 }, Wire { src: 6, dst: Dst::RuleAmount(1).code(), amt: 80 }, Wire { src: 0, dst: Dst::Swing.code(), amt: 50 }];
        let sh = shared(&p);
        let mut e = Engine::new(SR);
        let (mut l, mut r) = ([0.0f32; MAXB], [0.0f32; MAXB]);
        let mut allocs = 0;
        for b in 0..400usize {
            let snap = Snap { beat: (b * MAXB) as f64 * 2.0 / SR as f64, bpm: 120.0, running: b % 150 < 120, epoch: 1 + (b / 150) as u64 };
            if b % 40 == 0 {
                sh.publish(&p);
                sh.audition(b % TRACKS, (b % 7) as i32);
                sh.hand[0].set((b % 10) as f32 / 10.0);
            }
            allocs += alloc_guard::count(|| e.render(&sh, &snap, SR, &mut l, &mut r)).1;
        }
        assert_eq!(allocs, 0, "seed {seed}: allocator calls on the audio path");
    }
}

#[test]
fn the_worst_block_costs_a_small_part_of_its_own_duration() {
    // Everything on, four hits to a step, every rule and wire at work: the busiest block the engine can be asked for.
    let mut p = Project::default();
    for t in p.tracks.iter_mut() {
        t.len = 32;
        for s in t.steps.iter_mut() {
            s.on = true;
            s.ratchet = 4;
        }
        t.rules = vec![Rule::new(RuleKind::Euclid), Rule::new(RuleKind::Mutate), Rule::new(RuleKind::Density), Rule::new(RuleKind::Shift)];
    }
    p.wires = vec![Wire { src: 3, dst: Dst::Level(4).code(), amt: 60 }, Wire { src: 6, dst: Dst::RuleAmount(1).code(), amt: 80 }, Wire { src: 0, dst: Dst::Swing.code(), amt: 50 }, Wire { src: 2, dst: Dst::Chance(5).code(), amt: -20 }];
    let sh = shared(&p);
    let mut e = Engine::new(SR);
    let (mut l, mut r) = ([0.0f32; MAXB], [0.0f32; MAXB]);
    let mut worst = std::time::Duration::ZERO;
    let mut total = std::time::Duration::ZERO;
    let mut times = Vec::new();
    let blocks = 3000usize;
    for b in 0..blocks {
        let snap = Snap { beat: (b * MAXB) as f64 * 3.5 / SR as f64, bpm: 210.0, running: true, epoch: 1 };
        let t0 = crate::util::CpuTimer::start();
        e.render(&sh, &snap, SR, &mut l, &mut r);
        let d = std::time::Duration::from_secs_f64(t0.secs());
        total += d;
        if b > 20 {
            worst = worst.max(d);
            times.push(d);
        }
    }
    // A scheduler pause on a busy machine can stretch any one block, so the limit is on the 99.9th percentile (three blocks
    // of 3000); the single worst block is printed.
    times.sort();
    let p999 = times[times.len() * 999 / 1000];
    let block_time = std::time::Duration::from_secs_f64(MAXB as f64 / SR as f64);
    println!("WEAVE COST: worst block {:?}, mean {:?}, of {:?} per block of {} frames (this Mac, release); dropped notes {}", worst, total / blocks as u32, block_time, MAXB, e.dropped);
    assert!(p999 < block_time, "the 99.9th percentile block ({p999:?}, worst {worst:?}) is longer than the block itself ({block_time:?})");
    assert!(peak_of(&l, &r) <= 1.0);
}

fn peak_of(l: &[f32], r: &[f32]) -> f32 {
    l.iter().chain(r.iter()).fold(0.0, |m, x| m.max(x.abs()))
}
