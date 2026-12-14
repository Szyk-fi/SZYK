use rove_transport::{
    rhythm::{self, Cond, Context, Gen, Rhythm, M_CHANCE, M_TEXTURE},
    rhythm_clock::{Pattern, RhythmClock, Strikes},
};

fn calm(morph: f32) -> Context {
    Context {
        morph,
        seed: 9,
        conductor: Cond {
            chaos: 0.0,
            ..Cond::default()
        },
    }
}

#[test]
fn legacy_generator_morph_endpoints_and_polymeter() {
    let lane = Rhythm {
        a: Gen::new(7, 3, 0),
        b: Gen::new(11, 5, 2),
        ..Rhythm::default()
    };
    assert_eq!(lane.length(0.0), 7);
    assert_eq!(lane.length(1.0), 11);
    for (morph, length, hits) in [(0.0, 7, 3), (1.0, 11, 5)] {
        let ctx = calm(morph);
        for cycle in 0..5 {
            let count = (0..length)
                .filter(|s| lane.step(ctx, 0, cycle * length + s).expect("step").hit)
                .count();
            assert_eq!(count, hits);
        }
    }
    let empty = Rhythm {
        a: Gen::new(16, 0, 0),
        b: Gen::new(16, 16, 0),
        ..Rhythm::default()
    };
    for pos in 0..16 {
        let mut was_hit = false;
        for i in 0..=100 {
            let hit = empty
                .step(calm(i as f32 / 100.0), 2, pos)
                .expect("step")
                .hit;
            assert!(!was_hit || hit);
            was_hit = hit;
        }
        assert!(was_hit);
    }
}

#[test]
fn density_chance_recording_and_texture_contract() {
    let mut lane = Rhythm {
        a: Gen {
            chance: 0.4,
            ..Gen::default()
        },
        mode: M_CHANCE,
        ..Rhythm::default()
    };
    let count = |density| {
        let mut ctx = calm(0.0);
        ctx.conductor.density = density;
        (0..512)
            .filter(|s| lane.step(ctx, 1, *s).expect("step").hit)
            .count()
    };
    assert!(count(0.1) < count(0.5));
    assert!(count(0.5) < count(0.9));
    lane.a.chance = 0.0;
    lane.recorded = 1 << 3;
    lane.recorded_accents = 1 << 3;
    let hit = lane.step(calm(0.0), 1, 3).expect("recorded");
    assert!(hit.hit && hit.accent);
    assert_eq!(hit.vel, 1.0);
    lane.mode = M_TEXTURE;
    assert!(!lane.step(calm(0.0), 1, 3).expect("texture").hit);
    assert!(lane.step(calm(f32::NAN), 1, 3).is_none());
    assert!(lane.step(calm(0.0), 8, 3).is_none());
    assert!(!rhythm::euclid(usize::MAX, 1, 0, 0));
    for seed in 0..50 {
        assert_eq!(
            rhythm::mutate(&lane.a, seed),
            rhythm::mutate(&lane.a, seed).sane()
        );
    }
}

fn collect(clock: &mut RhythmClock, frames: u32, size: u32) -> Vec<(u64, u8, u8)> {
    let mut out = Strikes::default();
    let mut all = Vec::new();
    let mut remaining = frames;
    while remaining > 0 {
        let block = remaining.min(size);
        let start = clock.frame();
        clock.advance(block, &mut out).expect("advance");
        all.extend(
            out.as_slice()
                .iter()
                .map(|s| (start + u64::from(s.offset), s.lane, s.velocity)),
        );
        remaining -= block;
    }
    all
}

#[test]
fn delayed_ratchets_are_deterministic_and_bounded() {
    let g = Gen {
        steps: 7,
        hits: 7,
        chance: 1.0,
        ratchet: 1.0,
        nudge: 0.5,
        human: 0.0,
        ..Gen::default()
    };
    let lane = Rhythm {
        a: g,
        b: g,
        ..Rhythm::default()
    };
    let p = Pattern {
        lanes: [lane; 8],
        context: calm(0.0),
        swing: 120,
    };
    let mut a = RhythmClock::new(48000, 120.0, p).expect("a");
    let mut b = RhythmClock::new(48000, 120.0, p).expect("b");
    a.start();
    b.start();
    let x = collect(&mut a, 96000, 128);
    let y = collect(&mut b, 96000, 997);
    assert_eq!(x, y);
    assert!(x.iter().all(|e| e.0 >= 2250 && e.2 > 0));
    assert!(x.iter().filter(|e| e.0 < 9000 && e.1 == 0).count() >= 2);
    a.stop();
    assert!(collect(&mut a, 128, 128).is_empty());
    a.start();
    assert_eq!(collect(&mut a, 96000, 4096), x);
    let mut dense = RhythmClock::new(8000, 300.0, p).expect("dense");
    dense.start();
    let dense = collect(&mut dense, 65536, 4096);
    assert!(!dense.is_empty());
    assert!(dense.windows(2).all(|p| p[0].0 <= p[1].0));
}
