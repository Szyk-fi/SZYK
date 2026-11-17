//! The sound of the pool, measured: every species voice sounds and the tonal ones sit on the note; the output is finite,
//! bounded and loudness-safe with sixteen creatures; nothing on the audio path allocates; the link to the screen works.

use super::engine::*;
use super::model::*;
use crate::apps::studio::tests::alloc_guard;
use std::sync::atomic::Ordering::Relaxed;

const SR: f32 = 48_000.0;

fn goertzel(x: &[f32], f: f32) -> f32 {
    let w = std::f32::consts::TAU * f / SR;
    let c = 2.0 * w.cos();
    let (mut s1, mut s2) = (0.0f32, 0.0f32);
    for v in x {
        let s = v + c * s1 - s2;
        s2 = s1;
        s1 = s;
    }
    s1 * s1 + s2 * s2 - c * s1 * s2
}

fn render(e: &mut Engine, ctl: &Controls, secs: f32) -> Vec<f32> {
    let mut out = Vec::new();
    let mut l = vec![0.0f32; 480];
    let mut r = vec![0.0f32; 480];
    for _ in 0..(secs * SR / 480.0) as usize {
        e.render(ctl, 0.8, &mut l, &mut r);
        for i in 0..480 {
            out.push(l[i] + r[i]);
        }
    }
    out
}

/// Both channels, one after the other (for the level checks: each channel must stay within one).
fn render_ch(e: &mut Engine, ctl: &Controls, secs: f32) -> Vec<f32> {
    let mut out = Vec::new();
    let mut l = vec![0.0f32; 480];
    let mut r = vec![0.0f32; 480];
    for _ in 0..(secs * SR / 480.0) as usize {
        e.render(ctl, 0.8, &mut l, &mut r);
        out.extend_from_slice(&l);
        out.extend_from_slice(&r);
    }
    out
}

fn peak(v: &[f32]) -> f32 {
    v.iter().fold(0.0, |m, x| m.max(x.abs()))
}
fn rms(v: &[f32]) -> f32 {
    (v.iter().map(|x| x * x).sum::<f32>() / v.len().max(1) as f32).sqrt()
}

fn free(species: Option<Species>) -> Controls {
    Controls { bpm: 100.0, level: 6, free: true, species, ..Controls::default() }
}

#[test]
fn it_is_silent_until_a_pad_is_pressed() {
    let mut e = Engine::new(SR, 1);
    let ctl = Controls::default();
    let out = render(&mut e, &ctl, 3.0);
    assert!(out.iter().all(|x| *x == 0.0), "nothing plays by itself");
    assert!(!e.busy());
    e.wake(12, &ctl);
    let out = render(&mut e, &ctl, 0.4);
    assert!(peak(&out) > 0.02, "a pad press wakes the first creature and it sounds within 0.4 s ({})", peak(&out));
    assert_eq!(e.pool.awake(), 1);
}

#[test]
fn every_species_has_a_voice_and_the_tonal_ones_sit_on_their_note() {
    for s in SPECIES {
        let ctl = free(Some(s));
        let mut e = Engine::new(SR, 5);
        e.wake(9, &ctl);
        let note = unpack_event(e.ring[0]).note;
        assert_eq!(e.head, 1, "{s:?}: the birth note");
        let out = render(&mut e, &ctl, 0.6);
        assert!(peak(&out) > 0.01, "{s:?} is silent");
        assert!(out.iter().all(|x| x.is_finite() && x.abs() <= 1.0), "{s:?} not bounded");
        let hz = midi_hz(note);
        let tonal = matches!(s, Species::Pluck | Species::Bell | Species::Pad | Species::Bass | Species::Glass);
        if tonal {
            // the note beats the semitone above and below it by a clear margin
            let w = &out[2400..24_000];
            let (at, up, down) = (goertzel(w, hz), goertzel(w, hz * 1.0595), goertzel(w, hz / 1.0595));
            assert!(at > 4.0 * up && at > 4.0 * down, "{s:?} note {note} ({hz:.1} Hz): {at:.3} against {up:.3} and {down:.3}");
        }
        if s == Species::Kick {
            let w = &out[0..12_000];
            assert!(goertzel(w, hz) > goertzel(w, 1000.0) * 20.0, "a kick is low");
        }
        if s == Species::Hat {
            let w = &out[0..4800];
            assert!(goertzel(w, 6000.0) > goertzel(w, hz.max(60.0)) * 3.0, "a hat is high");
        }
    }
}

#[test]
fn merged_creatures_sound_through_the_rich_voice_as_chords() {
    let ctl = free(None);
    let mut e = Engine::new(SR, 2);
    let mut ev = NoteEvent { voice: Voice::Rich, n: 3, vel: 0.7, dur_beats: 2.0, pan: 0.5, bright: 0.5, ..NoteEvent::default() };
    ev.notes = [48, 52, 55, 0];
    e.trigger_event(&ev);
    let out = render(&mut e, &ctl, 0.8);
    let w = &out[4800..30_000];
    for m in [48u8, 52, 55] {
        let hz = midi_hz(m);
        assert!(goertzel(w, hz) > 3.0 * goertzel(w, hz * 1.0595) && goertzel(w, hz) > 3.0 * goertzel(w, hz / 1.0595), "the chord has {m}");
    }
}

#[test]
fn sixteen_creatures_are_loud_enough_and_never_too_loud() {
    let ctl = free(None);
    let mut one = Engine::new(SR, 3);
    one.wake(5, &ctl);
    let a = render_ch(&mut one, &ctl, 10.0);
    let mut all = Engine::new(SR, 3);
    for pad in 0..16 {
        all.wake(pad, &ctl);
    }
    for _ in 0..4 {
        all.summon(&ctl);
    }
    let mut c = ctl;
    let mut b = Vec::new();
    for k in 0..20 {
        c.stick = [(k as f32).sin(), (k as f32 * 0.7).cos()];
        b.extend(render_ch(&mut all, &c, 1.0));
    }
    assert!(peak(&b) <= 1.0 && peak(&a) <= 1.0);
    assert!(rms(&b) > rms(&a) * 0.5, "a full pool is not quieter than one creature ({} and {})", rms(&b), rms(&a));
    assert!(rms(&b) < rms(&a) * 4.0 + 0.05, "a full pool is not much louder ({} and {})", rms(&b), rms(&a));
    assert!(rms(&b) < 0.5, "and it leaves headroom: rms {}", rms(&b));
    assert_eq!(all.nan_hits, 0);
}

#[test]
fn a_minute_of_play_is_finite_and_bounded_and_the_voice_count_is_capped() {
    let mut e = Engine::new(SR, 9);
    let mut c = Controls { bpm: 200.0, level: 6, free: true, ..Controls::default() };
    let mut l = vec![0.0f32; 512];
    let mut r = vec![0.0f32; 512];
    let mut worst = 0usize;
    let mut loud = 0.0f32;
    let mut rng = Rng::new(77);
    for blk in 0..(60.0 * SR / 512.0) as usize {
        if blk % 40 == 0 {
            c.stick = [rng.f() * 2.0 - 1.0, rng.f() * 2.0 - 1.0];
            c.mood = rng.f();
            c.key = (rng.below(12)) as u8;
            c.scale = rng.below(8) as usize;
            c.bpm = 60.0 + rng.f() * 160.0;
            c.species = if rng.below(3) == 0 { Some(SPECIES[rng.below(8) as usize]) } else { None };
            let pad = rng.below(16) as usize;
            e.wake(pad, &c);
            if rng.below(4) == 0 {
                e.summon(&c);
            }
        }
        e.render(&c, 1.0, &mut l, &mut r);
        for i in 0..512 {
            assert!(l[i].is_finite() && r[i].is_finite() && l[i].abs() <= 1.0 && r[i].abs() <= 1.0, "block {blk}");
            loud = loud.max(l[i].abs());
        }
        worst = worst.max(e.voices_on());
    }
    assert!(loud > 0.1, "it played");
    assert!(worst <= MAX_VOICES, "{worst} voices");
    assert_eq!(e.nan_hits, 0);
}

#[test]
fn a_flood_of_notes_steals_the_oldest_voices_and_never_passes_the_cap() {
    let ctl = free(None);
    let mut e = Engine::new(SR, 4);
    for v in [Voice::Pluck, Voice::Bell, Voice::Pad, Voice::Kick, Voice::Hat, Voice::Bass, Voice::Glass, Voice::Chirp, Voice::Rich] {
        for k in 0..60u8 {
            let mut ev = NoteEvent { voice: v, n: 3, vel: 0.8, dur_beats: 1.0, pan: 0.5, bright: 0.5, ..NoteEvent::default() };
            ev.notes = [40 + k % 30, 47 + k % 20, 52, 0];
            e.trigger_event(&ev);
        }
    }
    assert!(e.voices_on() <= MAX_VOICES);
    let out = render_ch(&mut e, &ctl, 1.0);
    assert!(out.iter().all(|x| x.is_finite() && x.abs() <= 1.0));
}

#[test]
fn a_sample_that_is_not_finite_is_silenced_and_the_voices_are_reset() {
    let ctl = free(None);
    let mut e = Engine::new(SR, 4);
    e.wake(3, &ctl);
    e.poison();
    let out = render_ch(&mut e, &ctl, 0.3);
    assert!(out.iter().all(|x| x.is_finite() && x.abs() <= 1.0), "no bad sample gets out");
    assert!(e.nan_hits >= 1, "the guard fired");
    e.wake(2, &ctl);
    assert!(peak(&render(&mut e, &ctl, 0.3)) > 0.01, "and it plays on");
}

#[test]
fn what_dies_away_ends_in_exact_silence_without_denormals() {
    let ctl = free(None);
    let mut e = Engine::new(SR, 4);
    e.wake(6, &ctl);
    e.pool.sleep_all();
    let out = render(&mut e, &ctl, 12.0);
    assert!(out.iter().all(|x| *x == 0.0 || x.abs() > 1e-20), "no denormal floats in the tail");
    let tail = &out[out.len() - 48_000..];
    assert!(peak(tail) < 1e-4, "it rings out ({}) voices {:?} busy {} species {:?} awake {}", peak(tail), e.on_counts(), e.busy(), e.pool.c[6].species, e.pool.awake());
}

#[test]
fn the_same_seed_and_the_same_play_give_the_same_sound() {
    let play = |seed: u32| {
        let mut e = Engine::new(SR, seed);
        let mut c = free(None);
        let mut v = Vec::new();
        for k in 0..6 {
            e.wake(k * 2, &c);
            c.stick = [(k as f32).sin(), 0.3];
            v.extend(render(&mut e, &c, 0.5));
        }
        v.iter().map(|x| x.to_bits()).collect::<Vec<_>>()
    };
    assert_eq!(play(5), play(5));
    assert_ne!(play(5), play(6));
}

#[test]
fn the_audio_path_makes_no_allocator_call_with_sixteen_creatures_playing() {
    let ctl = free(None);
    let mut e = Engine::new(SR, 12);
    let sh = Shared::new();
    sh.on.store(true, Relaxed);
    sh.free.store(true, Relaxed);
    let mut l = vec![0.0f32; 512];
    let mut r = vec![0.0f32; 512];
    e.run_block(&sh, &mut l, &mut r);
    for pad in 0..16 {
        e.wake(pad, &ctl);
    }
    for _ in 0..4 {
        e.summon(&ctl);
    }
    for _ in 0..8 {
        e.run_block(&sh, &mut l, &mut r);
    }
    let ((), n) = alloc_guard::count(|| {
        for k in 0..400 {
            if k % 50 == 0 {
                sh.wake.fetch_or(1 << (k % 16), Relaxed);
                sh.summon.fetch_add(1, Relaxed);
            }
            Shared::set_f(&sh.stick[0], (k as f32 * 0.1).sin());
            e.run_block(&sh, &mut l, &mut r);
        }
    });
    assert_eq!(n, 0, "run_block made {n} allocator calls");
    let ((), n) = alloc_guard::count(|| {
        for pad in 0..16 {
            e.wake(pad, &ctl);
        }
        e.calm();
    });
    assert_eq!(n, 0, "wake and calm made {n} allocator calls");
}

#[test]
fn the_link_carries_settings_in_and_the_picture_out() {
    let sh = Shared::new();
    let mut e = Engine::new(SR, 3);
    let mut l = vec![0.0f32; 480];
    let mut r = vec![0.0f32; 480];
    // off: a press is ignored until the app turns the pool on
    sh.wake.fetch_or(1 << 5, Relaxed);
    e.run_block(&sh, &mut l, &mut r);
    assert_eq!(e.pool.awake(), 0);
    sh.on.store(true, Relaxed);
    sh.wake.fetch_or(1 << 5, Relaxed);
    sh.key.store(7, Relaxed);
    sh.scale.store(2, Relaxed);
    sh.bpm.store(140, Relaxed);
    for _ in 0..40 {
        e.run_block(&sh, &mut l, &mut r);
    }
    let v = sh.view();
    assert!(v.c[5].alive && v.awake == 1);
    assert_eq!(v.key, 7);
    assert_eq!(v.scale, 2);
    let mut tail = 0u32;
    let mut seen = Vec::new();
    sh.new_events(&mut tail, |u| seen.push(u));
    assert!(!seen.is_empty() && seen[0].birth && seen[0].slot == 5);
    assert!(in_key(seen[0].note, 7, 2));
    // a stick push moves it on the picture
    let x0 = v.c[5].x;
    Shared::set_f(&sh.stick[0], 1.0);
    for _ in 0..100 {
        e.run_block(&sh, &mut l, &mut r);
    }
    assert!(sh.view().c[5].x > x0 + 0.05);
    // level choice: follows what is unlocked, never above it; free play has all
    assert_eq!(sh.controls(2).level, 2);
    sh.level_row.store(5, Relaxed);
    assert_eq!(sh.controls(2).level, 2, "never above what is unlocked");
    sh.level_row.store(1, Relaxed);
    assert_eq!(sh.controls(4).level, 1, "a lower level can be picked");
    sh.free.store(true, Relaxed);
    assert_eq!(sh.controls(1).level, MAX_LEVEL);
    // STOP: asleep and silent
    sh.on.store(false, Relaxed);
    sh.calm.fetch_add(1, Relaxed);
    for _ in 0..4 {
        e.run_block(&sh, &mut l, &mut r);
    }
    assert!(!sh.view().c[5].alive);
    assert!(l.iter().all(|x| *x == 0.0));
    // progress goes in and comes back
    let mut p = Progress::new();
    p.unlocked = 4;
    p.merges = 5;
    sh.store_progress(&p);
    assert_eq!(sh.progress(), p);
    let mut e2 = Engine::new(SR, 3);
    e2.run_block(&sh, &mut l, &mut r);
    assert_eq!(e2.pool.progress.unlocked, 4, "the saved level is what the pool starts at");
    assert_eq!(sh.view().progress.unlocked, 4);
}

#[test]
fn worst_block_cost_with_sixteen_creatures_on_this_machine() {
    let ctl = free(None);
    let mut e = Engine::new(SR, 12);
    for pad in 0..16 {
        e.wake(pad, &ctl);
    }
    for _ in 0..4 {
        e.summon(&ctl);
    }
    let mut l = vec![0.0f32; 480];
    let mut r = vec![0.0f32; 480];
    let mut worst = 0.0f64;
    let mut times = Vec::new();
    for _ in 0..3000 {
        let t = std::time::Instant::now();
        e.render(&ctl, 0.8, &mut l, &mut r);
        let dt = t.elapsed().as_secs_f64() * 1000.0;
        times.push(dt);
        worst = worst.max(dt);
    }
    times.sort_by(|a, b| a.partial_cmp(b).unwrap());
    eprintln!("TIDEPOOL block cost on this Mac, 16 creatures, 480 frames: median {:.3} ms, worst {:.3} ms (budget {:.1} ms)", times[times.len() / 2], worst, 480.0 / 48.0);
    let p99 = times[times.len() * 99 / 100];
    eprintln!("TIDEPOOL p99 {:.3} ms", p99);
    // the worst block of a loaded machine can be a scheduler pause, so the hard limits are on the median and the 99th
    assert!(times[times.len() / 2] < 2.0, "median block {:.2} ms", times[times.len() / 2]);
    assert!(p99 < 5.0, "99th percentile block {p99:.2} ms");
}
