use super::ecology::*;
use super::engine::{Biome, Settings, MAX_SINGING, SAVED};
use super::*;
use super::super::szyk_kit::Controls;

fn new_app() -> BiomeApp {
    BiomeApp::seeded(Arc::new(Clock::new()), Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()), 4242)
}

fn world(seed: u32) -> World {
    World::new(seed)
}

fn live(w: &mut World, seconds: f32) {
    for _ in 0..(seconds * 20.0) as usize {
        w.step(0.05);
    }
}

fn engine(seed: u32, s: Settings) -> Biome {
    let mut b = Biome::new(48_000.0, seed);
    b.set(&s);
    b
}

fn blocks(b: &mut Biome, seconds: f32) -> (f32, f32) {
    let mut out = vec![0.0f32; 1024];
    let (mut peak, mut sum, mut n) = (0.0f32, 0.0f64, 0usize);
    for _ in 0..(seconds * 48_000.0 / 512.0) as usize {
        b.render(&mut out, 2);
        for s in &out {
            assert!(s.is_finite() && s.abs() <= 1.0, "output must be finite and bounded: {s}");
            peak = peak.max(s.abs());
            sum += (*s as f64) * (*s as f64);
            n += 1;
        }
        assert!(b.singing() <= MAX_SINGING, "the polyphony cap holds");
    }
    (peak, (sum / n.max(1) as f64).sqrt() as f32)
}

// ---------------------------------------------------------------------------------------------------------------
// The ecology.
// ---------------------------------------------------------------------------------------------------------------

#[test]
fn ten_minutes_over_fifty_seeds_never_dies_out_and_never_explodes() {
    let mut bloomed = 0;
    let mut hunted = 0;
    for k in 0..50u32 {
        let mut w = world(k * 7919 + 3);
        let mut hunters_seen = 0usize;
        for step in 0..12_000 {
            w.step(0.05);
            let (g, h) = (w.count(Role::Grazer), w.count(Role::Hunter));
            assert!(w.alive() >= 1, "seed {k}: total extinction at step {step}");
            assert!(g <= GRAZER_CAP, "seed {k}: the grazers exploded to {g}");
            assert!(h <= 4 && w.alive() <= SLOTS && w.plants_alive() <= PLANTS, "seed {k}: {g} grazers {h} hunters");
            assert!(w.creatures.iter().all(|c| c.energy.is_finite() && c.x.is_finite() && (0.0..=1.0).contains(&c.x) && (0.0..=1.0).contains(&c.y)));
            hunters_seen = hunters_seen.max(h);
        }
        assert!(hunters_seen >= 1 && w.years >= 1, "seed {k}: hunters lived and the years turned");
        bloomed += (w.unlocked & 1 != 0) as u32;
        hunted += (w.unlocked & 2 != 0) as u32;
    }
    assert!(bloomed >= 45 && hunted >= 45, "the first bloom ({bloomed}) and the first hunt ({hunted}) come in nearly every world");
}

#[test]
fn a_harsh_world_survives_too() {
    // A cold climate, no hunters, all hunters, the fastest mutation: none of them ends the world.
    for (k, (climate, hunters, mutation)) in [(0.0, 0.5, 1.0), (1.0, 1.0, 1.0), (0.2, 1.0, 0.0), (0.5, 0.0, 0.5)].into_iter().enumerate() {
        for seed in 0..10u32 {
            let mut w = world(seed * 131 + k as u32 + 1);
            w.climate = climate;
            w.hunters = hunters;
            w.mutation = mutation;
            w.year_secs = 120.0;
            for _ in 0..12_000 {
                w.step(0.05);
                assert!(w.alive() >= 1 && w.count(Role::Grazer) <= GRAZER_CAP, "config {k} seed {seed}");
            }
        }
    }
}

#[test]
fn hunters_thin_the_grazers() {
    let mean_grazers = |hunters: f32| {
        let (mut sum, mut n, mut eaten) = (0.0, 0, 0);
        for seed in 0..12u32 {
            let mut w = world(seed * 977 + 5);
            w.hunters = hunters;
            live(&mut w, 120.0); // let it settle
            for _ in 0..(240 * 4) {
                live(&mut w, 0.25);
                sum += w.count(Role::Grazer) as f32;
                n += 1;
            }
            eaten += w.eaten;
        }
        (sum / n as f32, eaten)
    };
    let (without, eaten0) = mean_grazers(0.0);
    let (with, eaten1) = mean_grazers(1.0);
    assert!(with < without - 0.7, "hunters thin the grazers: {with:.2} with them against {without:.2} without");
    assert!(eaten1 > eaten0 + 10, "and they eat them: {eaten1} against {eaten0}");
}

#[test]
fn plants_grow_where_creatures_die() {
    let mut w = world(21);
    w.plants = [NO_PLANT; PLANTS];
    w.season = 0.2; // spring: the seeds take
    let before = w.plants_alive();
    for slot in 0..SLOTS {
        if w.creatures[slot].alive {
            w.creatures[slot].energy = -1.0; // they all starve this step
        }
    }
    w.step(0.05);
    assert!(w.died >= 5, "{} died", w.died);
    assert!(w.plants_alive() > before, "where they died, plants sprout: {}", w.plants_alive());
}

#[test]
fn a_child_gets_every_gene_from_a_parent_and_mutation_changes_some() {
    let a = Genome { melody: [0, 2, 4, 6], pace: 0, octave: 0, bright: 0.1, hollow: 0.2, soft: 0.3 };
    let b = Genome { melody: [9, 7, REST, 1], pace: 5, octave: 2, bright: 0.9, hollow: 0.8, soft: 0.7 };
    let mut w = world(7);
    w.scale = 0;
    w.mutation = 0.0;
    let (mut from_a, mut from_b) = (0, 0);
    for _ in 0..200 {
        let (c, mutant) = w.child(&a, &b);
        assert!(!mutant, "no mutation at 0");
        for k in 0..4 {
            assert!(c.melody[k] == a.melody[k] || c.melody[k] == b.melody[k], "a melody step is a parent's");
            if c.melody[k] == a.melody[k] { from_a += 1 } else { from_b += 1 }
        }
        assert!((c.pace == 0 || c.pace == 5) && (c.bright == 0.1 || c.bright == 0.9) && (c.octave == 0 || c.octave == 2));
    }
    assert!(from_a > 250 && from_b > 250, "both parents pass genes on: {from_a} {from_b}");
    w.mutation = 1.0;
    let changed = (0..200).filter(|_| { let (c, m) = w.child(&a, &a); assert_eq!(m, c != a); m }).count();
    assert!(changed > 150, "at full mutation most children differ from identical parents: {changed}");
}

#[test]
fn a_melody_never_has_a_clashing_step_in_any_scale() {
    for scale in 0..5 {
        let mut w = world(33 + scale as u32);
        w.scale = scale;
        w.mutation = 1.0;
        let mut g = Genome { melody: [0, 1, 2, 3], pace: 1, octave: 1, bright: 0.5, hollow: 0.5, soft: 0.5 };
        for _ in 0..500 {
            g = w.child(&g, &g).0;
            for k in 0..4 {
                let (x, y) = (g.melody[k], g.melody[(k + 1) % 4]);
                if x != REST && y != REST {
                    let d = (SCALES[scale][x as usize] as i32 - SCALES[scale][y as usize] as i32).rem_euclid(12);
                    assert!(d != 1 && d != 11, "scale {scale}: steps {x} {y} are a semitone apart in {:?}", g.melody);
                }
            }
        }
    }
}

#[test]
fn children_keep_their_parents_family_and_mutations_are_marked() {
    let mut w = world(15);
    w.mutation = 0.8;
    let (mut births, mut mutants) = (0, 0);
    for _ in 0..12_000 {
        w.step(0.05);
        let mut events = [None; EVENTS];
        let n = w.take_events(&mut events);
        for e in events.iter().take(n).flatten() {
            if let Event::Born { slot, called: false, mutant } = *e {
                let c = w.creatures[slot as usize];
                if c.parent >= 0 && w.creatures[c.parent as usize].alive {
                    assert_eq!(c.lineage, w.creatures[c.parent as usize].lineage, "a child is in its parent's family");
                    assert!(c.generation >= 1);
                    births += 1;
                }
                if mutant {
                    mutants += 1;
                    assert!(c.mutant < 1.0, "a mutant is marked for the screen");
                }
            }
        }
    }
    assert!(births > 20 && mutants > 5 && w.mutations as usize >= mutants, "{births} births, {mutants} mutants, {} counted", w.mutations);
    let mut calm = world(15);
    calm.mutation = 0.0;
    live(&mut calm, 600.0);
    assert_eq!(calm.mutations, 0, "no mutation setting, no mutants");
}

#[test]
fn the_world_is_the_same_every_time_for_a_seed() {
    let run = |seed: u32| {
        let mut b = engine(seed, Settings::default());
        let mut c = Controls::default();
        c.pads[12] = 1.0;
        c.joy_x = 0.6;
        b.set_controls(&c);
        let mut out = vec![0.0f32; 1024];
        let mut sum = 0.0f64;
        for _ in 0..1500 {
            b.render(&mut out, 2);
            sum += out.iter().map(|s| *s as f64).sum::<f64>();
        }
        let state: Vec<(bool, f32, f32, f32)> = b.world.creatures.iter().map(|c| (c.alive, c.x, c.y, c.energy)).collect();
        (sum, state)
    };
    assert_eq!(run(42), run(42), "a seed is a world");
    assert_ne!(run(42).1, run(43).1, "another seed is another world");
}

#[test]
fn a_seed_code_starts_the_same_world_anywhere() {
    let mut a = Biome::new(48_000.0, 111);
    let mut b = Biome::new(48_000.0, 999);
    assert_ne!(a.world.creatures[0].genome, b.world.creatures[0].genome);
    a.reseed(7);
    b.reseed(7);
    for i in 0..SLOTS {
        assert_eq!(a.world.creatures[i].genome, b.world.creatures[i].genome);
        assert_eq!((a.world.creatures[i].x, a.world.creatures[i].alive), (b.world.creatures[i].x, b.world.creatures[i].alive));
    }
    b.reseed(8);
    assert!((0..SLOTS).any(|i| a.world.creatures[i].genome != b.world.creatures[i].genome), "another code, another world");
}

// ---------------------------------------------------------------------------------------------------------------
// What the player does.
// ---------------------------------------------------------------------------------------------------------------

fn near(w: &World, x: f32, y: f32, r: f32) -> usize {
    w.creatures.iter().filter(|c| c.alive && c.role() == Role::Grazer && (c.x - x).powi(2) + (c.y - y).powi(2) < r * r).count()
}

fn hand_run(mode: u8, on: bool) -> f32 {
    let mut total = 0.0;
    for seed in 0..10u32 {
        let mut w = world(seed * 61 + 9);
        w.hunters = 0.0;
        w.hand_mode = mode;
        (w.hand_x, w.hand_y) = (0.2, 0.2);
        for _ in 0..40 {
            w.hand = if on { 1.0 } else { 0.0 };
            live(&mut w, 6.0);
            total += near(&w, 0.2, 0.2, 0.3) as f32;
        }
    }
    total
}

#[test]
fn the_hand_feeds_scares_and_herds() {
    let off = hand_run(FEED, false);
    assert!(hand_run(FEED, true) > off * 1.25, "FEED draws grazers in");
    assert!(hand_run(HERD, true) > off * 1.25, "HERD draws grazers in");
    assert!(hand_run(SCARE, true) < off * 0.8, "SCARE drives them off");
}

#[test]
fn shelter_keeps_a_grazer_from_a_hunter() {
    let eaten = |shelter: bool| {
        let mut total = 0;
        for seed in 0..6u32 {
            let mut w = world(seed + 1);
            w.creatures = [NOBODY; SLOTS];
            w.plants = [NO_PLANT; PLANTS];
            let prey = |x: f32, y: f32| Creature { alive: true, species: FINCH, x, y, energy: 1.0, span: 300.0, ..NOBODY };
            w.creatures[0] = prey(0.5, 0.5);
            w.creatures[2] = prey(0.97, 0.97);
            w.creatures[3] = prey(0.97, 0.9);
            w.creatures[1] = Creature { alive: true, species: HERON, x: 0.55, y: 0.5, energy: 0.4, span: 300.0, ..NOBODY };
            w.hunters = 1.0;
            w.hand_mode = SHELTER;
            (w.hand_x, w.hand_y) = (0.5, 0.5);
            w.hand = if shelter { 1.0 } else { 0.0 };
            for _ in 0..40 {
                w.step(0.05);
            }
            total += (w.creatures[0].alive as u32 == 0) as u32;
        }
        total
    };
    assert!(eaten(false) >= 3, "a hungry heron next to a finch catches it");
    assert_eq!(eaten(true), 0, "under the hand's shelter it is left alone");
}

#[test]
fn pads_call_and_plant_species_and_locked_ones_wait() {
    let mut w = world(8);
    w.creatures = [NOBODY; SLOTS];
    w.plants = [NO_PLANT; PLANTS];
    assert!(w.call(3, 0));
    assert!(w.call(2, 1));
    assert!(w.call(1, 2));
    assert_eq!((w.count(Role::Grazer), w.count(Role::Hunter), w.plants_alive()), (1, 1, 1));
    let finch = w.creatures.iter().find(|c| c.alive && c.species == FINCH).unwrap();
    assert_eq!(finch.genome.melody[0], 0, "the first pad of a row starts the song on the first note");
    assert!(finch.call, "a called creature sings at once");
    // The rare ones are shut until a discovery opens them.
    assert!(!w.call(0, 0));
    let mut events = [None; EVENTS];
    let n = w.take_events(&mut events);
    assert!(events.iter().take(n).flatten().any(|e| matches!(e, Event::Locked { .. })));
    w.unlocked = 15;
    assert!(w.call(0, 0) && w.call(0, 1) && w.call(0, 2) && w.call(0, 3));
    for sp in [SONGBIRD, ELDER, DRUMMER] {
        assert!(w.creatures.iter().any(|c| c.alive && c.species == sp), "species {sp} called");
    }
    assert!(w.plants.iter().any(|p| p.alive && p.species == FUNGUS));
}

#[test]
fn the_stick_moves_the_hand_and_the_pads_call_through_the_engine() {
    let mut b = engine(5, Settings::default());
    b.set_controls(&Controls { joy_x: 0.9, joy_y: -0.9, ..Default::default() });
    assert!(b.world.hand > 0.5 && b.world.hand_x > 0.85 && b.world.hand_y < 0.15, "the hand is where the stick points");
    b.set_controls(&Controls::default());
    assert_eq!(b.world.hand, 0.0, "stick at rest: no hand");
    let before = b.world.alive();
    let mut c = Controls::default();
    c.pads[12] = 0.8; // bottom-left: a finch
    b.set_controls(&c);
    let mut out = vec![0.0f32; 1024];
    b.render(&mut out, 2);
    assert_eq!(b.world.alive(), before + 1, "a pad press calls one creature");
    b.render(&mut out, 2);
    assert_eq!(b.world.alive(), before + 1, "a held pad calls once, not every block");
}

#[test]
fn a_frost_halves_the_world_and_l1_holds_it() {
    let mut b = engine(9, Settings { climate: 0.9, ..Settings::default() });
    for _ in 0..3 {
        b.world.call(3, 0);
        b.world.call(3, 1);
    }
    let before = b.world.alive();
    assert!(before >= 6);
    b.set_controls(&Controls { r1: true, l1: true, ..Default::default() });
    let mut out = vec![0.0f32; 512];
    b.render(&mut out, 2);
    assert!(b.world.alive() <= before - before / 2 + 1, "the weaker half is gone: {before} -> {}", b.world.alive());
    let ages: Vec<f32> = b.world.creatures.iter().map(|c| c.age).collect();
    b.set_controls(&Controls { l1: true, ..Default::default() });
    blocks(&mut b, 60.0);
    assert_eq!(ages, b.world.creatures.iter().map(|c| c.age).collect::<Vec<f32>>(), "held: nobody ages, is born or dies");
}

#[test]
fn a_discovery_opens_a_species_and_a_recovery_is_noticed() {
    let mut w = world(31);
    w.climate = 0.8;
    w.year_secs = 120.0;
    // Nearly everything is lost: one grazer stays.
    let mut kept = false;
    for c in w.creatures.iter_mut() {
        if c.alive && c.role() == Role::Grazer && !kept {
            kept = true;
        } else {
            c.alive = false;
        }
    }
    let mut found = [false; 4];
    for _ in 0..(20 * 600) {
        w.step(0.05);
        let mut events = [None; EVENTS];
        let n = w.take_events(&mut events);
        for e in events.iter().take(n).flatten() {
            if let Event::Found { which } = e {
                found[*which as usize] = true;
            }
        }
    }
    assert!(found[2] && w.unlocked & 4 != 0, "a world that came back from one grazer is a recovery: {found:?}");
    assert!(w.unlocked & 1 != 0, "and a bloom opened the songbird");
}

// ---------------------------------------------------------------------------------------------------------------
// The sound.
// ---------------------------------------------------------------------------------------------------------------

#[test]
fn every_note_is_in_the_key_and_the_scale() {
    for scale in 0..5usize {
        let mut b = engine(3 + scale as u32, Settings { scale, running: true, year: 0.0, mutation: 0.7, ..Settings::default() });
        b.record = true;
        let mut seen = 0usize;
        let mut c = Controls::default();
        for round in 0..40 {
            c.pads = [0.0; 16];
            c.pads[(round * 5) % 16] = 1.0;
            c.joy_x = ((round % 7) as f32 - 3.0) / 3.0;
            c.joy_y = ((round % 5) as f32 - 2.0) / 2.0;
            b.world.unlocked = 15;
            b.set_controls(&c);
            blocks(&mut b, 3.0);
            b.newcomer(40.0 + round as f32, 0.5);
        }
        let allowed: Vec<i32> = SCALES[scale].iter().map(|d| (*d as i32).rem_euclid(12)).collect();
        for (rel, species) in &b.played {
            assert!(rel.fract() == 0.0 && allowed.contains(&(*rel as i32).rem_euclid(12)) || *species == 255, "scale {scale}: note {rel} above the key is not in the scale");
            seen += 1;
        }
        assert!(seen > 200, "scale {scale}: {seen} notes were played");
        assert!(b.key().fract() == 0.0 && (b.key() - 45.0).abs() <= 6.0, "the key is a note and stays near the root");
    }
}

#[test]
fn the_choir_is_loud_enough_to_hear_and_never_too_loud() {
    let mut b = engine(77, Settings { running: true, ..Settings::default() });
    for _ in 0..6 {
        for col in 0..4 {
            b.world.unlocked = 15;
            b.world.call(3, col);
            b.world.call(2, col);
            b.world.call(0, col);
        }
    }
    let (peak, rms) = blocks(&mut b, 90.0);
    assert!(peak <= 1.0 && rms > 0.01 && rms < 0.4, "peak {peak} rms {rms}");
}

#[test]
fn the_seasons_change_the_song() {
    // A held world (nothing is born or dies, the season stays where it is), listened to for two minutes in each season.
    let notes: Vec<usize> = [0.125f32, 0.375, 0.625, 0.875]
        .iter()
        .map(|season| {
            let mut b = engine(12, Settings { running: true, ..Settings::default() });
            b.record = true;
            b.world.season = *season;
            for col in 0..4 {
                b.world.call(3, col);
            }
            b.set_controls(&Controls { l1: true, ..Default::default() });
            b.played.clear();
            blocks(&mut b, 120.0);
            b.played.iter().filter(|(_, s)| *s != 255).count()
        })
        .collect();
    assert!(notes[1] > notes[0] && notes[0] > notes[2] && notes[2] > notes[3], "summer is dense, spring and autumn less, winter sparse: {notes:?}");
    assert!(notes[3] * 2 < notes[1], "winter is under half of summer: {notes:?}");
}

#[test]
fn hunters_strike_and_plants_ring_bells_and_the_screen_hears_of_it() {
    let mut b = engine(18, Settings { running: true, year: 0.3, ..Settings::default() });
    let out = super::super::szyk_kit::scope(engine::TAIL);
    let mut kinds = [false; 8];
    let mut buffer = vec![0.0f32; 1024];
    for _ in 0..(300 * 48_000 / 512) {
        b.render(&mut buffer, 2);
        b.publish(&out);
        for r in 0..engine::RIPPLES {
            let o = engine::RIPPLE_AT + r * engine::RIPPLE_FIELDS;
            if out[o + 2].get() < 0.3 {
                kinds[(out[o + 3].get() as usize).min(7)] = true;
            }
        }
    }
    assert!(kinds[engine::R_NOTE as usize], "a sung note is a ripple");
    assert!(kinds[engine::R_HUNT as usize], "a hunt is a ripple");
    assert!(kinds[engine::R_BLOOM as usize], "a bloom is a ripple");
    assert!(kinds[engine::R_BIRTH as usize] || kinds[engine::R_MUTANT as usize], "a birth is a ripple");
    assert!(b.world.eaten > 0 && b.hunt_age < 300.0);
}

#[test]
fn a_storm_of_controls_stays_finite_at_any_rate() {
    let mut e = Biome::new(48_000.0, 77);
    let mut seed = 31u32;
    let mut next = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) as f32 / 16_777_216.0
    };
    let mut out = vec![0.0f32; 512];
    for i in 0..2000 {
        if i % 400 == 0 {
            e.set_rate([22_050.0, 44_100.0, 96_000.0, 192_000.0, 48_000.0][i / 400]);
        }
        let mut c = Controls::default();
        for p in c.pads.iter_mut() {
            *p = if next() > 0.5 { next() } else { 0.0 };
        }
        c.joy_x = next() * 2.0 - 1.0;
        c.joy_y = next() * 2.0 - 1.0;
        c.l1 = next() > 0.8;
        c.r1 = next() > 0.9;
        e.set(&Settings { root: next() * 127.0, year: next(), space: next(), bpm: 20.0 + next() * 400.0, running: next() > 0.2, climate: next(), mutation: next(), hunters: next(), scale: (next() * 5.0) as usize, hand_mode: (next() * 4.0) as u8 });
        e.set_controls(&c);
        if next() > 0.7 {
            e.newcomer(next() * 127.0, next());
        }
        if next() > 0.98 {
            e.reseed((next() * 99.0) as u32);
        }
        e.render(&mut out, 2);
        assert!(out.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
        assert!(e.singing() <= MAX_SINGING);
    }
}

// ---------------------------------------------------------------------------------------------------------------
// The app: silence, sound, saving, the panel.
// ---------------------------------------------------------------------------------------------------------------

#[test]
fn the_world_is_kept_between_sessions() {
    let dir = std::env::temp_dir().join(format!("biome-test-{}", std::process::id()));
    let path = dir.join("biome").join("world.txt");
    let make = |seed: u32| BiomeApp::kept_at(Arc::new(Clock::new()), Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()), seed, Some(path.clone()));
    let run = |app: &mut BiomeApp, p: &mut Box<dyn AudioProcessor>, count: usize| {
        let mut b = vec![0.0f32; 1024];
        for _ in 0..count {
            app.tick(&Input::default());
            p.process(&mut b, 2, 48_000.0);
        }
    };
    let creatures = |app: &BiomeApp| (0..SLOTS).map(|c| (0..FIELDS).map(|f| app.host.scope[c * FIELDS + f].get()).collect::<Vec<f32>>()).collect::<Vec<_>>();
    let mut first = make(11);
    first.host.params.set(P_CLIMATE, 100.0);
    let mut p = first.audio_processor().unwrap();
    first.toggle_running();
    run(&mut first, &mut p, 40_000);
    first.toggle_running();
    run(&mut first, &mut p, 96);
    let before = creatures(&first);
    let (season, born) = (first.host.scope[S_SEASON].get(), first.host.scope[S_BORN].get());
    assert!(born > 0.0 && before.iter().filter(|c| c[8] > 0.5).count() >= 3, "a world with some history");
    first.on_exit();
    assert!(path.exists(), "left: the world is in its file");
    let mut second = make(999);
    let mut p = second.audio_processor().unwrap();
    run(&mut second, &mut p, 2);
    let after = creatures(&second);
    for (a, b) in before.iter().zip(&after) {
        // Where it is, its energy, generation, timbre, parent, species, family and whether it is alive.
        assert_eq!(a[8], b[8], "alive or not");
        if a[8] > 0.5 {
            for f in [0, 1, 2, 4, 5, 6, 7, 9, 10] {
                assert!((a[f] - b[f]).abs() < 1.0e-3, "field {f}: {} then {}", a[f], b[f]);
            }
        }
    }
    assert!((second.host.scope[S_SEASON].get() - season).abs() < 1.0e-3 && second.host.scope[S_BORN].get() == born);
    // The plants come back too.
    for f in 0..PLANTS * PLANT_FIELDS {
        assert!((first.host.scope[PLANT_AT + f].get() - second.host.scope[PLANT_AT + f].get()).abs() < 1.0e-3 || f % PLANT_FIELDS == 2, "plant field {f}");
    }
    // A new processor for the same app (the audio restarting) carries on too, without the file.
    std::fs::remove_file(&path).unwrap();
    run(&mut second, &mut p, 96);
    let mut again = second.audio_processor().unwrap();
    run(&mut second, &mut again, 2);
    assert_eq!(creatures(&second).iter().filter(|c| c[8] > 0.5).count(), after.iter().filter(|c| c[8] > 0.5).count());
    // A damaged file, or one of the old format, is not a world: the app starts a new one (five grazers and a hunter).
    for text in ["", "biome world 1\n1 2 3", "biome world 2\n1 2 3\n", &write_world(&vec![f32::NAN; SAVED])] {
        std::fs::write(&path, text).unwrap();
        let mut app = make(5);
        let mut p = app.audio_processor().unwrap();
        run(&mut app, &mut p, 2);
        assert_eq!(creatures(&app).iter().filter(|c| c[8] > 0.5).count(), 6, "a fresh world of six from {text:?}");
    }
    // The engine brings odd numbers into range, and refuses an empty world.
    let mut b = Biome::new(48_000.0, 3);
    let mut odd = vec![1.0e9f32; SAVED];
    assert!(b.load(&odd));
    assert!(b.world.creatures.iter().all(|c| c.alive && c.energy <= 1.5 && c.x <= 0.98 && c.genome.pace <= 5 && c.genome.octave <= 2 && c.genome.melody.iter().all(|m| *m < 10 || *m == REST)));
    let mut out = vec![0.0f32; 512];
    for _ in 0..200 {
        b.render(&mut out, 2);
        assert!(out.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
    }
    odd.iter_mut().for_each(|v| *v = 0.0);
    assert!(!b.load(&odd) && !b.load(&[0.5; 3]));
    // The seed row does not wipe a restored world: only changing it starts a new one.
    std::fs::write(&path, write_world(&{
        let b = Biome::new(48_000.0, 9);
        let slots: Vec<AtomicF32> = (0..SAVED).map(|_| AtomicF32::new(0.0)).collect();
        b.save(&slots);
        slots.iter().map(|s| s.get()).collect::<Vec<f32>>()
    }))
    .unwrap();
    let mut app = make(1234);
    let mut p = app.audio_processor().unwrap();
    run(&mut app, &mut p, 2);
    let x0 = app.host.scope[0].get();
    app.host.params.set(P_SEED, 12.0);
    run(&mut app, &mut p, 2);
    assert_ne!(app.host.scope[0].get(), x0, "a new seed is a new world");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn it_is_silent_when_opened_a_pad_or_a_note_or_start_brings_sound_and_stop_ends_it() {
    let mut app = new_app();
    let mut p = app.audio_processor().unwrap();
    let mut b = vec![0.0f32; 1024];
    let mut peak = |app: &mut BiomeApp, input: &Input, count: usize| {
        let mut m = 0.0f32;
        for _ in 0..count {
            app.tick(input);
            p.process(&mut b, 2, 48_000.0);
            assert!(b.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
            m = m.max(b.iter().fold(0.0, |m, s| m.max(s.abs())));
        }
        m
    };
    assert_eq!(peak(&mut app, &Input::default(), 200), 0.0, "opened: nothing sounds by itself");
    let mut grid = [false; 16];
    grid[12] = true;
    assert!(peak(&mut app, &Input { grid, pad_pressure: [0.8; 16], ..Default::default() }, 30) > 0.03, "a pad calls a creature that sings");
    peak(&mut app, &Input::default(), 800);
    let mut keys = crate::app::MidiKeys::default();
    keys.0[57] = 100;
    assert!(peak(&mut app, &Input { midi_keys: keys, ..Default::default() }, 20) > 0.03, "a routed note drops in a creature that sings");
    app.toggle_running();
    assert!(peak(&mut app, &Input::default(), 400) > 0.05, "START: the world sings");
    let SlintExtra::Szyk(x) = app.slint_extra() else { panic!("the panel") };
    assert_eq!((x.kind, x.dials.len(), x.paths.len()), (10, 4, 8));
    assert_eq!(x.values.len() % 4, 0);
    assert!(x.kicker.contains("ALIVE") && x.status != "STOPPED", "{} / {}", x.kicker, x.status);
    assert!(x.labels.len() >= 5 && (x.labels[1].starts_with("ECOSYSTEM") || x.labels[1] == "DISCOVERY"), "{:?}", x.labels);
    app.toggle_running();
    peak(&mut app, &Input::default(), 1200);
    assert!(peak(&mut app, &Input::default(), 50) < 0.002, "stopped: it dies away");
}

#[test]
fn the_panel_shows_the_seasons_the_hand_and_the_ripples() {
    let mut app = new_app();
    app.host.params.set(P_YEAR, 0.0); // two minutes a year
    let mut p = app.audio_processor().unwrap();
    app.toggle_running();
    let mut b = vec![0.0f32; 1024];
    let mut washes = std::collections::BTreeSet::new();
    let (mut hand_seen, mut ripple_seen) = (false, false);
    for i in 0..6000 {
        let stick = if i % 400 > 200 { [0.8, 0.0] } else { [0.0, 0.0] };
        app.tick(&Input { stick, ..Default::default() });
        p.process(&mut b, 2, 48_000.0);
        if i % 40 == 0 {
            let SlintExtra::Szyk(x) = app.slint_extra() else { panic!("the panel") };
            for m in x.values.chunks(4) {
                let style = m[3] as u8;
                if m[2] >= 240.0 && (8..=11).contains(&style) {
                    washes.insert(style);
                }
                hand_seen |= m[2] >= 26.0 && m[0] > 300.0 && (9..=13).contains(&style);
                ripple_seen |= (6..=13).contains(&style) && m[2] > 5.0 && m[2] < 70.0;
            }
        }
    }
    assert!(washes.len() >= 3, "the palette moves with the year: {washes:?}");
    assert!(hand_seen && ripple_seen, "the hand {hand_seen} and the ripples {ripple_seen} show");
}

#[test]
fn a_preset_row_set_and_the_rows_are_few() {
    assert!(DEFS.len() <= 12, "the settings fit the menu");
    assert_eq!(super::engine::SAVED, SLOTS * super::engine::PER_CREATURE + PLANTS * super::engine::PER_PLANT + 10);
}
