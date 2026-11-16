//! The rules of L3, and the plan of one step. Pure functions on fixed arrays: no allocation, no locks, no panics, so the
//! audio thread can call them. A rule never writes back into the stored steps; it takes a copy of them, changes the copy
//! and hands it on.

use super::model::*;
use crate::apps::cairn::ideas::Rng;

pub type Pat = [Step; MAXLEN];

/// A pattern of plain, switched-off steps.
pub const EMPTY: Pat = [Step { on: false, deg: 0, ratchet: 1, chance: 100, cond: Cond::Always, nudge: 0 }; MAXLEN];

/// Whether step `i` of a Euclidean pattern of `hits` in `len` steps, rotated right by `rot`, is a hit. Exactly `hits`
/// steps are hits, and the gaps between them differ by at most one. The first hit of an even spread lands on step 0.
pub fn euclid(hits: usize, len: usize, rot: usize, i: usize) -> bool {
    let len = len.clamp(1, MAXLEN);
    let h = hits.min(len);
    if h == 0 {
        return false;
    }
    let k = (i % len + len - rot % len + len - 1) % len;
    ((k + 1) * h) / len > (k * h) / len
}

/// A fixed order that visits every step once and spreads neighbours apart (a stride coprime to the length near the
/// golden ratio). DENSITY removes and adds steps in this order, so thin and fat meet in the same places.
fn stride(len: usize) -> usize {
    if len < 3 {
        return 1;
    }
    let mut s = ((len as f32) * 0.618).round() as usize;
    s = s.clamp(1, len - 1);
    while gcd(s, len) != 1 {
        s += 1;
        if s >= len {
            s = 1;
        }
    }
    s
}

/// The amount of the first rule that has one, moved by `delta` (a wire), within its range. `None` for a stack of
/// rules with no amount (REVERSE, MIRROR) or no active rule.
pub fn amount_target(rules: &[Rule]) -> Option<usize> {
    rules.iter().position(|r| r.active && r.kind.wire_span() > 0)
}

/// Applies one rule to the first `len` steps of `p`. Steps carry their character with them when they move.
pub fn apply_one(p: &mut Pat, len: usize, r: &Rule, delta: i32) {
    let len = len.clamp(1, MAXLEN);
    let (lo, hi, _) = r.kind.a_range();
    let a = (r.a as i32 + delta).clamp(lo.min(hi), hi.max(lo));
    match r.kind {
        RuleKind::Euclid => {
            let rot = r.b as usize;
            for i in 0..len {
                p[i].on = euclid(a.max(0) as usize, len, rot, i);
            }
        }
        RuleKind::Reverse => p[..len].reverse(),
        RuleKind::Mirror => {
            for i in (len + 1) / 2..len {
                p[i] = p[len - 1 - i];
            }
        }
        RuleKind::Shift => {
            let by = a.rem_euclid(len as i32) as usize;
            p[..len].rotate_right(by);
        }
        RuleKind::Skip => {
            let n = a.clamp(2, 8) as usize;
            for i in 0..len {
                if (i + 1) % n == 0 {
                    p[i].on = false;
                }
            }
        }
        RuleKind::Mutate => {
            if a > 0 {
                let mut rng = Rng::new(0x0057_EAFE ^ (r.b as u32 + 1).wrapping_mul(0x9E37) ^ (len as u32) << 8);
                let flip = a as f32 / 16.0 * 0.5;
                for i in 0..len {
                    if rng.chance(flip) {
                        p[i].on = !p[i].on;
                    } else if p[i].on && rng.chance(flip * 0.5) {
                        let d = (if rng.chance(0.5) { 1 } else { -1 }) * rng.range(1, 2);
                        p[i].deg = (p[i].deg as i32 + d).clamp(-DEG_LIMIT, DEG_LIMIT) as i8;
                    }
                }
            }
        }
        RuleKind::Density => {
            if a != 0 {
                let frac = a.abs() as f32 / 8.0;
                let on = p[..len].iter().filter(|s| s.on).count();
                let want = if a < 0 { on } else { len - on };
                let mut k = (want as f32 * frac).round() as usize;
                let s = stride(len);
                let mut at = 0usize;
                for _ in 0..len {
                    if k == 0 {
                        break;
                    }
                    let i = at % len;
                    at += s;
                    if a < 0 && p[i].on {
                        p[i].on = false;
                        k -= 1;
                    } else if a > 0 && !p[i].on {
                        p[i].on = true;
                        k -= 1;
                    }
                }
            }
        }
    }
}

/// The steps a track really plays: its stored steps with every active rule applied in order. `delta` is a wire's move of
/// the amount of the first rule that has one.
pub fn effective(steps: &[Step], len: usize, rules: &[Rule], delta: i32, out: &mut Pat) {
    let len = len.clamp(1, MAXLEN);
    *out = EMPTY;
    let n = steps.len().min(len);
    out[..n].copy_from_slice(&steps[..n]);
    let target = amount_target(rules);
    for (i, r) in rules.iter().enumerate() {
        if r.active {
            apply_one(out, len, r, if Some(i) == target { delta } else { 0 });
        }
    }
}

/// Whether a step sounds this time: it is on, its condition passes in loop `lp`, and its chance comes up. A chance of 0
/// never sounds and 100 always does (with no draw), whatever the generator holds. `extra` is a wire's change of the
/// chance, in percent.
pub fn fires(s: &Step, lp: u64, extra: i32, rng: &mut Rng) -> bool {
    if !s.on || !s.cond.passes(lp) {
        return false;
    }
    let c = (s.chance as i32 + extra).clamp(0, 100);
    if c >= 100 {
        return true;
    }
    if c <= 0 {
        return false;
    }
    rng.unit() * 100.0 < c as f32
}

/// The hits of one step: `ratchet` hits spread over the step, hit `k` at `k / ratchet` of the step, plus the nudge.
/// Returns (offset in steps, velocity 0 to 127) of hit `k`. A ratchet rolls: each hit a little softer than the first.
pub fn hit_of(s: &Step, k: usize) -> (f32, u8) {
    let n = s.ratchet.clamp(1, 4) as usize;
    let off = k as f32 / n as f32 + s.nudge as f32 / 100.0;
    let vel = if n == 1 { 100 } else { (104 - 9 * k.min(3)) as u8 };
    (off, vel)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pattern(on: &[usize]) -> Pat {
        let mut p = EMPTY;
        for &i in on {
            p[i].on = true;
        }
        p
    }
    fn ons(p: &Pat, len: usize) -> Vec<usize> {
        (0..len).filter(|i| p[*i].on).collect()
    }

    #[test]
    fn euclid_has_exactly_the_hits_asked_and_spreads_them_evenly() {
        for len in 1..=MAXLEN {
            for hits in 0..=len {
                for rot in [0usize, 1, 3, 7, 31] {
                    let on: Vec<usize> = (0..len).filter(|i| euclid(hits, len, rot, *i)).collect();
                    assert_eq!(on.len(), hits, "len {len} hits {hits} rot {rot}");
                    if hits >= 2 {
                        let gaps: Vec<usize> = (0..hits).map(|k| (on[(k + 1) % hits] + len - on[k]) % len).map(|g| if g == 0 { len } else { g }).collect();
                        let (lo, hi) = (gaps.iter().min().unwrap(), gaps.iter().max().unwrap());
                        assert!(hi - lo <= 1, "len {len} hits {hits} rot {rot}: gaps {gaps:?}");
                    }
                }
            }
        }
        // four in sixteen is four on the floor, five in eight the classic cinquillo shape
        assert_eq!((0..16).filter(|i| euclid(4, 16, 0, *i)).collect::<Vec<_>>(), vec![0, 4, 8, 12]);
        assert_eq!((0..16).filter(|i| euclid(4, 16, 2, *i)).collect::<Vec<_>>(), vec![2, 6, 10, 14], "rotate moves every hit right");
    }

    #[test]
    fn a_euclid_rule_replaces_the_hits_and_keeps_the_stored_steps_untouched() {
        let stored = pattern(&[1, 2, 3]);
        let mut out = EMPTY;
        effective(&stored, 16, &[Rule { kind: RuleKind::Euclid, a: 4, b: 0, active: true }], 0, &mut out);
        assert_eq!(ons(&out, 16), vec![0, 4, 8, 12]);
        assert_eq!(ons(&stored, 16), vec![1, 2, 3], "the stored pattern is never destroyed");
    }

    #[test]
    fn reverse_mirror_shift_skip_do_what_they_say() {
        let base = pattern(&[0, 1, 5]);
        let mut p = base;
        apply_one(&mut p, 8, &Rule::new(RuleKind::Reverse), 0);
        assert_eq!(ons(&p, 8), vec![2, 6, 7], "reverse: step i becomes step 7 - i");
        let mut p = base;
        apply_one(&mut p, 8, &Rule::new(RuleKind::Mirror), 0);
        assert_eq!(ons(&p, 8), vec![0, 1, 6, 7], "mirror: the first half, then the first half backwards");
        let mut p = base;
        apply_one(&mut p, 9, &Rule::new(RuleKind::Mirror), 0);
        assert_eq!(ons(&p, 9), vec![0, 1, 7, 8], "an odd length keeps its middle step");
        let mut p = base;
        apply_one(&mut p, 8, &Rule { kind: RuleKind::Shift, a: 3, b: 0, active: true }, 0);
        assert_eq!(ons(&p, 8), vec![0, 3, 4], "shift: every step moves 3 to the right and wraps");
        let mut p = base;
        apply_one(&mut p, 8, &Rule { kind: RuleKind::Shift, a: -1, b: 0, active: true }, 0);
        assert_eq!(ons(&p, 8), vec![0, 4, 7], "a negative shift moves left");
        let mut p = pattern(&[0, 1, 2, 3, 4, 5, 6, 7]);
        apply_one(&mut p, 8, &Rule { kind: RuleKind::Skip, a: 4, b: 0, active: true }, 0);
        assert_eq!(ons(&p, 8), vec![0, 1, 2, 4, 5, 6], "every fourth step is silenced");
    }

    #[test]
    fn a_shape_travels_with_its_step() {
        let mut stored = pattern(&[1]);
        stored[1].ratchet = 3;
        stored[1].deg = 2;
        let mut out = EMPTY;
        effective(&stored, 8, &[Rule { kind: RuleKind::Shift, a: 2, b: 0, active: true }], 0, &mut out);
        assert_eq!(ons(&out, 8), vec![3]);
        assert_eq!((out[3].ratchet, out[3].deg), (3, 2));
    }

    #[test]
    fn density_thins_and_fattens_and_zero_changes_nothing() {
        let sixteen: Vec<usize> = (0..16).filter(|i| i % 2 == 0).collect();
        let base = pattern(&sixteen);
        let count = |a: i8| {
            let mut p = base;
            apply_one(&mut p, 16, &Rule { kind: RuleKind::Density, a, b: 0, active: true }, 0);
            p[..16].iter().filter(|s| s.on).count()
        };
        assert_eq!(count(0), 8);
        assert_eq!(count(-4), 4, "half of the eight hits go");
        assert_eq!(count(-8), 0);
        assert_eq!(count(4), 12, "half of the eight rests fill");
        assert_eq!(count(8), 16);
        for a in -8..=8i8 {
            assert!(count(a) <= 16);
        }
        // thin only removes, fat only adds
        let mut thin = base;
        apply_one(&mut thin, 16, &Rule { kind: RuleKind::Density, a: -3, b: 0, active: true }, 0);
        assert!(thin[..16].iter().zip(&base[..16]).all(|(t, b)| !t.on || b.on));
        let mut fat = base;
        apply_one(&mut fat, 16, &Rule { kind: RuleKind::Density, a: 3, b: 0, active: true }, 0);
        assert!(fat[..16].iter().zip(&base[..16]).all(|(f, b)| f.on || !b.on));
    }

    #[test]
    fn mutate_is_deterministic_per_seed_and_a_little_changes_a_little() {
        let base = pattern(&[0, 4, 8, 12]);
        let run = |a: i8, seed: u8| {
            let mut p = base;
            apply_one(&mut p, 16, &Rule { kind: RuleKind::Mutate, a, b: seed, active: true }, 0);
            p
        };
        assert_eq!(run(6, 9), run(6, 9), "the same seed gives the same changes");
        assert_eq!(run(0, 9), base, "no amount, no change");
        let differing = |p: &Pat| (0..16).filter(|i| p[*i].on != base[*i].on).count();
        let seeds_that_differ = (0..32u8).filter(|s| run(6, *s) != run(6, 0)).count();
        assert!(seeds_that_differ > 20, "different seeds give different changes ({seeds_that_differ})");
        let little: usize = (0..32u8).map(|s| differing(&run(2, s))).sum();
        let lot: usize = (0..32u8).map(|s| differing(&run(16, s))).sum();
        assert!(little < lot, "a bigger amount changes more ({little} < {lot})");
        assert!(lot > 32 * 2 && little < 32 * 6, "{little} {lot}");
    }

    #[test]
    fn every_rule_is_deterministic_and_bypass_restores_the_stored_pattern_exactly() {
        let mut stored = pattern(&[0, 3, 6, 9, 12]);
        stored[3].ratchet = 2;
        stored[6].chance = 40;
        stored[9].deg = -3;
        for kind in RULE_KINDS {
            for a in [kind.a_range().0, kind.a_range().1, kind.a_range().2] {
                let r = Rule { kind, a: a as i8, b: 5, active: true };
                let (mut x, mut y) = (EMPTY, EMPTY);
                effective(&stored, 16, &[r], 0, &mut x);
                effective(&stored, 16, &[r], 0, &mut y);
                assert_eq!(x, y, "{kind:?} {a} is deterministic");
                let mut off = r;
                off.active = false;
                let mut z = EMPTY;
                effective(&stored, 16, &[off], 0, &mut z);
                assert_eq!(&z[..16], &stored[..16], "{kind:?} bypassed leaves the stored pattern exactly");
            }
        }
        // a stack of four applies in order, and each can be bypassed on its own
        let stack = [Rule::new(RuleKind::Shift), Rule::new(RuleKind::Density), Rule::new(RuleKind::Mutate), Rule::new(RuleKind::Reverse)];
        let mut all = EMPTY;
        effective(&stored, 16, &stack, 0, &mut all);
        let mut some = stack;
        some[1].active = false;
        let mut part = EMPTY;
        effective(&stored, 16, &some, 0, &mut part);
        assert_ne!(all, part);
        let mut none = stack;
        for r in none.iter_mut() {
            r.active = false;
        }
        let mut raw = EMPTY;
        effective(&stored, 16, &none, 0, &mut raw);
        assert_eq!(&raw[..16], &stored[..16]);
    }

    #[test]
    fn a_wire_moves_the_amount_of_the_first_rule_that_has_one() {
        let stored = pattern(&[]);
        let rules = [Rule::new(RuleKind::Reverse), Rule { kind: RuleKind::Euclid, a: 4, b: 0, active: true }];
        assert_eq!(amount_target(&rules), Some(1));
        let mut out = EMPTY;
        effective(&stored, 16, &rules, 4, &mut out);
        assert_eq!(ons(&out, 16).len(), 8);
        effective(&stored, 16, &rules, -100, &mut out);
        assert_eq!(ons(&out, 16).len(), 0, "the amount stays in its range");
        assert_eq!(amount_target(&[Rule::new(RuleKind::Mirror)]), None);
    }

    #[test]
    fn chance_zero_never_and_one_hundred_always_and_in_between_is_a_fair_coin() {
        let mut rng = Rng::new(7);
        let mut s = Step { on: true, ..Step::default() };
        assert!((0..2000).all(|_| fires(&s, 0, 0, &mut rng)));
        s.chance = 0;
        assert!(!(0..2000).any(|_| fires(&s, 0, 0, &mut rng)));
        s.chance = 50;
        let n = (0..4000).filter(|_| fires(&s, 0, 0, &mut rng)).count();
        assert!((1800..2200).contains(&n), "{n} of 4000 at 50 percent");
        s.chance = 25;
        let n = (0..4000).filter(|_| fires(&s, 0, 0, &mut rng)).count();
        assert!((800..1200).contains(&n), "{n} of 4000 at 25 percent");
        // a wire lifts or lowers it, and the ends stay exact
        s.chance = 50;
        assert!((0..500).all(|_| fires(&s, 0, 50, &mut rng)));
        assert!(!(0..500).any(|_| fires(&s, 0, -50, &mut rng)));
        // the same seed gives the same run
        let run = |seed| {
            let mut r = Rng::new(seed);
            (0..64).map(|_| fires(&s, 0, 0, &mut r)).collect::<Vec<_>>()
        };
        assert_eq!(run(3), run(3));
        // off is never, whatever the chance
        s.on = false;
        s.chance = 100;
        assert!(!fires(&s, 0, 0, &mut rng));
    }

    #[test]
    fn a_condition_gates_the_loops_it_names() {
        let mut rng = Rng::new(1);
        let mut s = Step { on: true, cond: Cond::Every(2), ..Step::default() };
        let loops: Vec<u64> = (0..8).filter(|l| fires(&s, *l, 0, &mut rng)).collect();
        assert_eq!(loops, vec![0, 2, 4, 6]);
        s.cond = Cond::First;
        assert_eq!((0..8).filter(|l| fires(&s, *l, 0, &mut rng)).count(), 1);
        s.cond = Cond::NotFirst;
        assert_eq!((0..8).filter(|l| fires(&s, *l, 0, &mut rng)).count(), 7);
    }

    #[test]
    fn a_ratchet_gives_that_many_hits_inside_the_step() {
        for n in 1..=4u8 {
            let s = Step { on: true, ratchet: n, ..Step::default() };
            let hits: Vec<(f32, u8)> = (0..n as usize).map(|k| hit_of(&s, k)).collect();
            assert_eq!(hits.len(), n as usize);
            assert!(hits.iter().all(|(o, _)| (0.0..1.0).contains(o)), "{hits:?}");
            assert!(hits.windows(2).all(|w| w[1].0 > w[0].0), "evenly rolled, in order");
            assert!(hits.windows(2).all(|w| w[1].1 <= w[0].1), "softer as it rolls");
        }
        let s = Step { on: true, nudge: -25, ..Step::default() };
        assert_eq!(hit_of(&s, 0).0, -0.25);
    }
}
