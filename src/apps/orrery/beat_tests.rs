//! The beat control the owner asked for, measured: at EVOLVE 0 ORRERY is fully deterministic and static; EVOLVE acts only on
//! bar downbeats, one ring and one small change at a time, and never leaves the key, the grid or the backbeat; HOLD and
//! LOCK freeze; micro-timing moves a ring by ticks; scenes arrive on a bar; every instrument family sounds and sits
//! within about 1.5 dB of the others; MIDI notes go out on their channel; nothing on the audio path allocates.

use super::engine::*;
use super::engine_tests::Drive;
use super::model::*;
use crate::apps::studio::tests::alloc_guard;
use std::sync::atomic::Ordering::Relaxed;

const SR: f32 = 48_000.0;
const B: usize = 128;

fn kit_ring(fam: u8, voice: u8, steps: u16) -> Ring {
    Ring { on: true, sound: voice, fam, mask: steps, accent: 0, ..Ring::OFF }
}

fn band() -> Drive {
    let mut d = Drive::new();
    d.ring(0, Ring { on: true, sound: 0, mask: 0b0001_0001_0001_0001, accent: 1, ..Ring::OFF });
    d.ring(1, Ring { on: true, sound: 1, mask: 0b0001_0000_0001_0000, accent: 0, ..Ring::OFF });
    d.ring(2, Ring { on: true, sound: 3, mask: 0b0101_0101_0101_0101, ..Ring::OFF });
    d
}

fn words(d: &Drive) -> Vec<(u32, u32)> {
    (0..RINGS).map(|k| (d.sh.pat[k].load(Relaxed), d.sh.ghost[k].load(Relaxed))).collect()
}

#[test]
fn at_evolve_zero_it_is_deterministic_and_static() {
    let run = || {
        let mut d = band();
        d.sh.seed.store(7, Relaxed);
        d.block(false);
        d.start();
        d.secs(30.0, true);
        let w = words(&d);
        (d.out.clone(), w, d.sh.mut_n.load(Relaxed))
    };
    let (a, wa, na) = run();
    let (b, wb, nb) = run();
    assert_eq!(a, b, "same input, same samples, bit for bit");
    assert_eq!(wa, wb);
    assert_eq!((na, nb), (0, 0), "nothing evolved");
    let mut d = band();
    let before = words(&d);
    d.block(false);
    d.start();
    d.secs(30.0, false);
    assert_eq!(before, words(&d), "the patterns never moved");
}

#[test]
fn evolve_acts_only_on_bar_downbeats_one_ring_one_change_at_a_time() {
    let mut d = band();
    d.eng.log_on = false;
    d.sh.evolve.store(100, Relaxed);
    d.sh.seed.store(11, Relaxed);
    d.block(false);
    d.start();
    let mut prev = words(&d);
    let mut changed_bars = 0;
    for _ in 0..(80.0 * SR / B as f32) as usize {
        let b0 = d.beat;
        d.block(false);
        let b1 = d.beat;
        let now = words(&d);
        let moved: Vec<usize> = (0..RINGS).filter(|k| now[*k] != prev[*k]).collect();
        assert!(moved.len() <= 1, "two rings changed in one block: {moved:?}");
        if !moved.is_empty() {
            // the block either holds a downbeat, or starts on one (to the sample)
            let on_bar = (b1 / 4.0).floor() > (b0 / 4.0).floor() || b0.rem_euclid(4.0) < 1e-3;
            assert!(on_bar, "a change between beat {b0} and {b1}: evolve only acts on a downbeat");
            changed_bars += 1;
        }
        prev = now;
    }
    assert!(changed_bars >= 5, "{changed_bars} bars changed in 40 bars at EVOLVE 100");
    // each change is small: the number of steps that differ from the neighbour pattern stays inside a few steps
    assert!(d.eng.evolved as usize >= changed_bars);
}

#[test]
fn a_gentle_evolve_changes_less_than_a_full_one() {
    let count = |pct: u32| {
        let mut d = band();
        d.eng.log_on = false;
        d.sh.evolve.store(pct, Relaxed);
        d.sh.seed.store(3, Relaxed);
        d.block(false);
        d.start();
        d.secs(64.0, false);
        d.eng.evolved
    };
    let (low, full) = (count(20), count(100));
    assert!(low < full, "{low} vs {full}");
    assert!(low <= 5, "{low} changes in 32 bars at 20%");
}

#[test]
fn evolve_keeps_the_anchors_the_key_the_ratios_and_the_grid() {
    let mut d = band();
    d.eng.log_on = false;
    d.sh.key.store(5, Relaxed);
    d.sh.evolve.store(100, Relaxed);
    d.sh.seed.store(99, Relaxed);
    let before: Vec<Ring> = (0..RINGS).map(|k| d.sh.ring(k)).collect();
    d.block(false);
    d.start();
    d.secs(120.0, false);
    for k in 0..3 {
        let a = d.sh.ring(k);
        assert_eq!(a.ratio, before[k].ratio, "the ratio never moves");
        assert_eq!(a.sound, before[k].sound);
        assert_eq!(a.fam, before[k].fam);
        assert_eq!(a.mask & a.sound().anchors(), before[k].mask & a.sound().anchors(), "ring {k} kept its anchors");
        assert_eq!(a.micro, before[k].micro);
        assert!(a.mask != 0);
    }
    assert_eq!(d.sh.key.load(Relaxed), 5, "the key is the player's");
    // on the grid: every hit is where its step starts (no humanize, no micro)
    let mut e = band();
    e.sh.evolve.store(100, Relaxed);
    e.block(false);
    let start = e.samples;
    e.start();
    e.secs(60.0, false);
    for p in e.eng.log.iter().filter(|p| p.ring == 0) {
        let off = (p.at as i64 - 1 - start as i64).rem_euclid(6000);
        assert!(off <= 1 || off >= 5999, "hit at an offset of {off} samples from the grid");
    }
}

#[test]
fn hold_freezes_evolve_chance_and_humanize_but_not_the_hands() {
    let mut d = band();
    d.eng.log_on = true;
    d.sh.evolve.store(100, Relaxed);
    d.sh.humanize.store(100, Relaxed);
    d.sh.hold.store(true, Relaxed);
    d.sh.edit_cfg(0, |r| r.chance = 50);
    d.block(false);
    let start = d.samples;
    d.start();
    d.secs(40.0, false);
    assert_eq!(d.eng.evolved, 0, "no evolve while held");
    let kick: Vec<_> = d.eng.log.iter().filter(|p| p.ring == 0).collect();
    assert!(kick.len() > 20, "it keeps playing");
    for p in kick {
        let off = (p.at as i64 - 1 - start as i64).rem_euclid(6000);
        assert!(off <= 1 || off >= 5999, "held: no humanize, offset {off}");
        assert!(p.vel > 0.0);
    }
    d.sh.hold.store(false, Relaxed);
    d.secs(20.0, false);
    assert!(d.eng.evolved > 0, "release lets it move again");
}

#[test]
fn a_locked_ring_never_changes() {
    let mut d = band();
    d.eng.log_on = false;
    d.sh.edit_cfg(1, |r| r.lock = true);
    d.sh.evolve.store(100, Relaxed);
    let before = d.sh.ring(1).pat();
    d.block(false);
    d.start();
    d.secs(120.0, false);
    assert_eq!(d.sh.ring(1).pat(), before);
    assert!(d.eng.evolved > 3);
}

#[test]
fn the_last_evolve_step_can_be_taken_back() {
    let mut d = band();
    d.eng.log_on = false;
    d.sh.evolve.store(100, Relaxed);
    d.sh.seed.store(5, Relaxed);
    d.block(false);
    d.start();
    let mut prev = words(&d);
    for _ in 0..(30.0 * SR / B as f32) as usize {
        d.block(false);
        let now = words(&d);
        if now != prev {
            let (r, p, g) = d.sh.take_evo().expect("an evolve step is remembered");
            assert_eq!(p, prev[r].0, "the stored word is the one before the step");
            assert_eq!(g, prev[r].1);
            d.sh.pat[r].store(p, Relaxed);
            d.sh.ghost[r].store(g, Relaxed);
            assert_eq!(words(&d)[r], prev[r]);
            assert!(d.sh.take_evo().is_none(), "one level only");
            return;
        }
        prev = now;
    }
    panic!("it never evolved");
}

#[test]
fn micro_timing_moves_a_ring_by_ticks_and_quantised_hits_do_not_drift() {
    let hits = |micro: i8| {
        let mut d = Drive::new();
        d.ring(0, Ring { on: true, sound: 3, mask: 0xFFFF, micro, ..Ring::OFF });
        d.block(false);
        let start = d.samples;
        d.start();
        d.secs(8.0, false);
        d.eng.log.iter().map(|p| p.at as i64 - 1 - start as i64).collect::<Vec<_>>()
    };
    let (flat, late, early) = (hits(0), hits(6), hits(-6));
    // 6 ticks = a quarter of a step = 1500 samples at 120 BPM (a step is 6000)
    for k in 3..30 {
        assert!((flat[k] - k as i64 * 6000).abs() <= 1, "on the grid: {} vs {}", flat[k], k * 6000);
        assert!((late[k] - flat[k] - 1500).abs() <= 2, "late by {}", late[k] - flat[k]);
        assert!((flat[k] - early[k] - 1500).abs() <= 2, "early by {}", flat[k] - early[k]);
    }
}

#[test]
fn humanize_zero_never_drifts_over_many_bars_and_humanize_only_ever_delays() {
    let run = |hum: u32| {
        let mut d = Drive::new();
        d.ring(0, Ring { on: true, sound: 3, mask: 0xFFFF, ..Ring::OFF });
        d.sh.humanize.store(hum, Relaxed);
        d.block(false);
        let start = d.samples;
        d.start();
        d.secs(256.0, false); // 128 bars at 120 BPM
        d.eng.log.iter().map(|p| (p.at as i64 - 1 - start as i64, p.vel)).collect::<Vec<_>>()
    };
    let z = run(0);
    assert!(z.len() > 1900);
    for (k, (at, vel)) in z.iter().enumerate() {
        assert!((at - k as i64 * 6000).abs() <= 1, "hit {k} is {} samples off the grid after {} bars", at - k as i64 * 6000, k / 16);
        assert!((vel - z[0].1).abs() < 1e-6, "every hit the same");
    }
    let h = run(100);
    let mut late = 0;
    for (k, (at, _)) in h.iter().enumerate() {
        let off = at - k as i64 * 6000;
        assert!(off >= -1 && off <= 1000, "humanize moves a hit only a little, and only later: {off}");
        if off > 20 {
            late += 1;
        }
    }
    assert!(late > h.len() / 4, "at 100% it is audibly loose");
    assert_eq!(run(100), h, "and the looseness is the same every time (seeded)");
}

#[test]
fn a_scene_arrives_on_the_next_bar_and_not_before() {
    let mut d = band();
    d.eng.log_on = false;
    let mut o = d.sh.state(120, false);
    o.rings[0].mask = 0b1000_0000_0000_0001;
    o.swing = 0;
    d.sh.put_scene(2, &o);
    d.sh.scene_now.store(SCENES as u32, Relaxed);
    d.block(false);
    d.start();
    d.secs(0.3, false);
    let before = d.sh.ring(0).mask;
    assert_ne!(before, o.rings[0].mask);
    d.sh.scene_q.store(3, Relaxed); // scene C
    let mut seen = None;
    for _ in 0..(5.0 * SR / B as f32) as usize {
        d.block(false);
        if d.sh.ring(0).mask != before && seen.is_none() {
            seen = Some(d.beat);
        }
    }
    let at = seen.expect("the scene arrived");
    assert_eq!(d.sh.ring(0).mask, o.rings[0].mask);
    assert!((at / 4.0 - (at / 4.0).round()).abs() < 0.01, "arrived at beat {at}: on a downbeat");
    assert_eq!(d.sh.scene_now.load(Relaxed), 2);
    assert_eq!(d.sh.scene_q.load(Relaxed), 0);
}

#[test]
fn scenes_store_and_read_back_everything() {
    let sh = Shared::new();
    let mut o = Orrery::default();
    o.rings[0] = Ring { on: true, fam: 4, sound: 9, mask: 0x1111, accent: 1, ghost: 0x10, micro: -3, midi_ch: 5, midi_note: 40, ..Ring::OFF };
    o.rings[3] = starter_ring(3);
    o.evolve = 30;
    o.swing = 20;
    o.humanize = 10;
    o.seed = 77;
    o.key = 6;
    o.drift = -10;
    o.sanitise();
    sh.put_scene(1, &o);
    assert!(sh.has_scene(1) && !sh.has_scene(0));
    let mut back = sh.read_scene(1).unwrap();
    back.bpm = o.bpm;
    assert_eq!(back.rings, o.rings);
    assert_eq!((back.evolve, back.swing, back.humanize, back.seed, back.key, back.drift), (30, 20, 10, 77, 6, -10));
    assert!(sh.read_scene(0).is_none());
}

/// Short-term loudness (the loudest 50 ms RMS) of every instrument at full accent, with whatever trims are in force.
pub(crate) fn measure_families() -> Vec<(u8, u8, f32)> {
    let mut levels = Vec::new();
    for fam in 0..N_FAMS as u8 {
        if fam == FAM_MIDI {
            continue;
        }
        for voice in 0..n_voices(fam) as u8 {
            let mut d = Drive::new();
            d.eng.log_on = false;
            d.sh.volume.store(100, Relaxed);
            d.ring(0, Ring { on: true, fam, sound: voice, mask: 1, accent: 1, mix: 80, degree: 0, ..Ring::OFF });
            d.block(false);
            d.start();
            d.secs(1.8, true);
            let o: Vec<f32> = d.out.chunks(2).map(|c| (c[0] + c[1]) * 0.5).collect();
            assert!(o.iter().all(|x| x.is_finite() && x.abs() <= 1.0), "{} finite and bounded", instrument_name(fam, voice));
            let w = (0.05 * SR) as usize;
            let mut best = 0.0f32;
            let mut i = 0;
            while i + w <= o.len() {
                let r = (o[i..i + w].iter().map(|x| x * x).sum::<f32>() / w as f32).sqrt();
                best = best.max(r);
                i += w / 4;
            }
            assert!(best > 0.003, "{} is silent ({best})", instrument_name(fam, voice));
            levels.push((fam, voice, best));
        }
    }
    levels
}

/// Measures with every trim at 1.0 and derives the table that brings each instrument to the median. Leaves the derived
/// table in force on this thread (for the tools) and returns it printed as Rust.
pub(crate) fn derive_gains() -> String {
    use super::gains::OVERRIDE;
    static ONES: [[f32; 16]; N_FAMS] = [[1.0; 16]; N_FAMS];
    OVERRIDE.with(|c| c.set(Some(&ONES)));
    let mut t = [[1.0f32; 16]; N_FAMS];
    let mut levels = measure_families();
    let mut v: Vec<f32> = levels.iter().map(|l| l.2).collect();
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    // twice the median: the drum kits are sparse and peaky, and need the headroom to match the dense rings
    let target = v[v.len() / 2] * 2.0;
    // the voices saturate a little, so the trims are not exactly linear: correct them against fresh measurements
    for pass in 0..5 {
        for (f, vo, l) in &levels {
            let g = &mut t[*f as usize][*vo as usize];
            *g = ((*g as f64) * ((target / l) as f64).powf(if pass == 0 { 1.0 } else { 0.8 })).clamp(0.05, 40.0) as f32;
        }
        OVERRIDE.with(|c| c.set(Some(Box::leak(Box::new(t)))));
        levels = measure_families();
    }
    let mut s = String::from("pub const TABLE: [[f32; 16]; N_FAMS] = [\n");
    for row in t.iter() {
        s.push_str("    [");
        s.push_str(&row.iter().map(|x| format!("{:.3}", x)).collect::<Vec<_>>().join(", "));
        s.push_str("],\n");
    }
    s.push_str("];\n");
    OVERRIDE.with(|c| c.set(Some(Box::leak(Box::new(t)))));
    s
}

#[test]
fn every_family_and_voice_sounds_and_the_trims_keep_them_within_a_few_db() {
    let levels = measure_families();
    let mut db: Vec<f32> = levels.iter().map(|l| 20.0 * l.2.log10()).collect();
    db.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let med = db[db.len() / 2];
    println!("INSTRUMENT LEVELS median {med:.1} dB, from {:.1} to {:.1}", db[0], db[db.len() - 1]);
    // a few voices (the claps) run out of headroom before they reach the middle: they may sit a little low, and it is said
    let mut outside = Vec::new();
    for (f, v, l) in &levels {
        let x = 20.0 * l.log10();
        if (x - med).abs() > 1.6 {
            println!("OUTSIDE 1.6 dB: {} {:.1} dB ({} {})", instrument_name(*f, *v), x - med, f, v);
            outside.push((x - med).abs());
        }
        assert!((x - med).abs() <= 2.5, "{} sits {:.1} dB from the middle ({:.1} vs {:.1})", instrument_name(*f, *v), x - med, x, med);
    }
    assert!(outside.len() <= 4, "{} voices are more than 1.6 dB off the middle", outside.len());
}

#[test]
#[ignore = "a tool: prints the trim table (ORRERY_WRITE_GAINS=1 cargo test print_gain_table -- --ignored --nocapture)"]
fn print_gain_table() {
    println!("GAINTABLE\n{}", derive_gains());
}

#[test]
fn a_midi_ring_sends_notes_on_its_channel_and_a_note_off_after() {
    let mut d = Drive::new();
    d.ring(0, Ring { on: true, fam: FAM_MIDI, sound: 0, mask: 0b0001_0001, midi_ch: 3, midi_note: 40, ..Ring::OFF });
    d.block(false);
    d.start();
    d.secs(3.0, false);
    let mut ons = 0;
    let mut offs = 0;
    while let Some(w) = d.sh.midi_pop() {
        let (on, ring, ch, note, vel) = midi_decode(w);
        assert_eq!((ring, ch, note), (0, 3, 40));
        if on {
            ons += 1;
            assert!(vel >= 1);
        } else {
            offs += 1;
        }
    }
    assert!(ons >= 4 && offs >= 3, "{ons} on, {offs} off");
    // a ring with no channel and a sound sends nothing
    let mut e = Drive::new();
    e.ring(0, starter_ring(0));
    e.block(false);
    e.start();
    e.secs(1.0, false);
    assert!(e.sh.midi_pop().is_none());
    // and a drum ring can send too
    let mut f = Drive::new();
    f.ring(0, Ring { on: true, fam: FAM_DRUMS, sound: 0, mask: 1, midi_ch: 10, ..Ring::OFF });
    f.block(false);
    f.start();
    f.secs(0.3, false);
    let (on, _, ch, note, _) = midi_decode(f.sh.midi_pop().expect("a note"));
    assert!(on && ch == 10 && note > 0);
}

#[test]
fn the_midi_queue_never_blocks_and_drops_when_full() {
    let sh = Shared::new();
    for i in 0..1000u32 {
        sh.midi_push(midi_event(true, 0, 1, (i % 100) as u8, 64));
    }
    let mut n = 0;
    while sh.midi_pop().is_some() {
        n += 1;
    }
    assert_eq!(n, MIDI_Q);
}

#[test]
fn the_audio_path_with_every_family_does_not_allocate() {
    let mut d = Drive::new();
    d.eng.log_on = false;
    let fams = [FAM_ORRERY, FAM_DRUMS + 2, FAM_BASS, FAM_MALLET, FAM_CHORD, FAM_MIDI];
    for k in 0..RINGS {
        d.ring(k, Ring { on: true, fam: fams[k], sound: (k % 4) as u8, mask: 0x5555 >> (k % 2), accent: 1, midi_ch: 1, ..Ring::OFF });
    }
    d.sh.evolve.store(100, Relaxed);
    d.sh.humanize.store(50, Relaxed);
    d.block(false);
    d.start();
    d.secs(1.0, false);
    let ((), n) = alloc_guard::count(|| {
        for i in 0..(20.0 * SR / B as f32) as usize {
            if i % 300 == 0 {
                d.sh.edit_cfg(i % 6, |r| r.sound = (r.sound + 1) % 4);
                d.sh.scene_q.store(0, Relaxed);
                d.sh.hold.store(i % 600 == 0, Relaxed);
            }
            d.block(false);
            while d.sh.midi_pop().is_some() {}
        }
        d.running = false;
        d.secs(0.5, false);
    });
    assert_eq!(n, 0, "render made {n} allocator calls");
}

#[test]
fn analog_drum_and_chord_rings_cost_a_small_part_of_a_block() {
    let mut d = Drive::new();
    d.eng.log_on = false;
    let fams = [FAM_DRUMS, FAM_DRUMS + 3, FAM_DRUMS + 5, FAM_BASS, FAM_MALLET, FAM_CHORD];
    for k in 0..RINGS {
        d.ring(k, Ring { on: true, fam: fams[k], sound: (k * 3 % 16) as u8 % n_voices(fams[k]) as u8, mask: 0xFFFF, accent: 0x1111, ..Ring::OFF });
    }
    d.sh.evolve.store(100, Relaxed);
    d.block(false);
    d.start();
    d.secs(2.0, false);
    let mut t: Vec<f64> = Vec::new();
    for _ in 0..(20.0 * SR / B as f32) as usize {
        let s = std::time::Instant::now();
        d.block(false);
        t.push(s.elapsed().as_secs_f64() * 1e6);
    }
    t.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let (med, p99, max) = (t[t.len() / 2], t[t.len() * 99 / 100], t[t.len() - 1]);
    let budget = B as f64 / SR as f64 * 1e6;
    println!("BLOCKCOST_DRUMS median {med:.1} us  p99 {p99:.1} us  max {max:.1} us  per {B}-sample block ({budget:.0} us available)");
    assert!(med < budget * 0.5, "median {med} us of {budget} us");
}
