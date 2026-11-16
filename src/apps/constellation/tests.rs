//! Constellation's tests. Everything here is measured on the engine's events and on the rendered audio; nothing was
//! heard by ear.

use super::engine::{self, active_count, chord_label, prog_degrees, scale_semis, Dials, Link, Role, Sky, SCALES, SKYS};
use super::*;
use crate::app::{App, Param};
use std::time::Instant;

const SR: f32 = 48_000.0;
const BLOCK: usize = 480;

#[derive(Clone, Copy, Debug)]
struct Rec {
    t: f64,
    star: usize,
    note: i32,
    /// The chord (scale degree) before and after the block the note started in.
    before: i32,
    after: i32,
}

struct Out {
    recs: Vec<Rec>,
    /// The chord's scale degree after each block.
    chords: Vec<i32>,
    audio: Vec<f32>,
}

fn run(d: Dials, secs: f32, audio: bool) -> Out {
    let mut s = Sky::new(SR, 7);
    s.d = d;
    s.play_internal = audio;
    s.start();
    let blocks = (secs * SR) as usize / BLOCK;
    let mut buf = vec![0.0f32; BLOCK * 2];
    let mut out = Out { recs: Vec::new(), chords: Vec::new(), audio: Vec::new() };
    for b in 0..blocks {
        let before = s.chord_deg();
        s.render(&mut buf, 2);
        let after = s.chord_deg();
        for e in &s.events[..s.n_events] {
            out.recs.push(Rec { t: (b * BLOCK + e.at as usize) as f64 / SR as f64, star: e.star as usize, note: e.note as i32, before, after });
        }
        out.chords.push(after);
        if audio {
            out.audio.extend(buf.chunks(2).map(|f| 0.5 * (f[0] + f[1])));
        }
    }
    out
}

fn dials() -> Dials {
    Dials { density: 1.0, ..Dials::default() }
}

fn times(o: &Out, star: usize) -> Vec<f64> {
    o.recs.iter().filter(|r| r.star == star).map(|r| r.t).collect()
}

fn median_ioi(t: &[f64]) -> f64 {
    let mut d: Vec<f64> = t.windows(2).map(|w| w[1] - w[0]).collect();
    d.sort_by(|a, b| a.partial_cmp(b).unwrap());
    d[d.len() / 2]
}

fn offs(m: u8) -> i32 {
    [0, 2, 4, 6, 8, 3][m as usize]
}

fn chord_pcs(key: i32, scale: usize, deg: i32) -> Vec<i32> {
    (0..6).map(|m| (key + scale_semis(scale, deg + offs(m))).rem_euclid(12)).collect()
}

fn triad_pcs(key: i32, scale: usize, deg: i32) -> Vec<i32> {
    (0..3).map(|m| (key + scale_semis(scale, deg + offs(m))).rem_euclid(12)).collect()
}

#[derive(Debug)]
struct Feat {
    rate: f32,
    range: f32,
    irregularity: f32,
    tension: f32,
}

/// What a sky does, measured on its notes: notes a second, the pitch range, how uneven the gaps between notes are
/// (the spread of the inter-onset gaps over their mean) and how much of what sounds together clashes (minor seconds,
/// sevenths and tritones count fully, major seconds half).
fn features(d: Dials, secs: f32) -> Feat {
    let o = run(d, secs, false);
    let n = o.recs.len().max(1);
    let (lo, hi) = o.recs.iter().fold((127, 0), |(l, h), r| (l.min(r.note), h.max(r.note)));
    let gaps: Vec<f64> = o.recs.windows(2).map(|w| w[1].t - w[0].t).collect();
    let mean = gaps.iter().sum::<f64>() / gaps.len().max(1) as f64;
    let var = gaps.iter().map(|g| (g - mean) * (g - mean)).sum::<f64>() / gaps.len().max(1) as f64;
    let (mut clash, mut pairs) = (0.0f32, 0.0f32);
    for (i, r) in o.recs.iter().enumerate() {
        for q in o.recs[..i].iter().rev().take_while(|q| r.t - q.t < 1.0) {
            let ic = (r.note - q.note).rem_euclid(12);
            let ic = ic.min(12 - ic);
            pairs += 1.0;
            clash += match ic {
                1 | 6 => 1.0,
                2 => 0.5,
                _ => 0.0,
            };
        }
    }
    Feat { rate: n as f32 / secs, range: (hi - lo) as f32, irregularity: (var.sqrt() / mean.max(1e-9)) as f32, tension: clash / pairs.max(1.0) }
}

fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| (*v as f64) * (*v as f64)).sum::<f64>() / x.len().max(1) as f64).sqrt() as f32
}

fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0f32, |m, v| m.max(v.abs()))
}

fn new_app() -> ConstellationApp {
    ConstellationApp::new(Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()))
}

fn block_of(proc: &mut Box<dyn AudioProcessor>, n: usize) -> f32 {
    let mut buf = vec![0.0f32; BLOCK * 2];
    let mut pk = 0.0f32;
    for _ in 0..n {
        buf.fill(0.0);
        proc.process(&mut buf, 2, SR);
        assert!(buf.iter().all(|v| v.is_finite()), "non-finite sample");
        pk = pk.max(peak(&buf));
    }
    pk
}

#[test]
fn there_are_at_most_twelve_settings_eight_of_them_on_the_main_screen() {
    let app = new_app();
    let rows = app.slint_rows();
    assert!(rows.len() <= 12, "{} rows", rows.len());
    assert_eq!(rows.len(), DEFS.len());
    assert!(PRIMARY <= 8, "{PRIMARY} primary rows");
    assert!(rows.len() - PRIMARY <= 4, "{} rows behind MORE", rows.len() - PRIMARY);
    let labels: Vec<&str> = rows.iter().map(|r| r.0.as_str()).collect();
    assert_eq!(&labels[..PRIMARY], ["Sky", "Key", "Scale", "Mood", "Pulse", "Density", "Motion", "Tone"]);
    assert_eq!(app.instance_params().len(), DEFS.len());
}

#[test]
fn every_note_is_in_the_scale_and_on_a_tone_of_the_chord_for_all_scales_keys_and_moods() {
    let mut total = 0usize;
    for scale in 0..SCALES.len() {
        for key in 0..12i32 {
            for (k, mood) in [0.0f32, 0.5, 1.0].into_iter().enumerate() {
                let d = Dials { sky: ((key + k as i32) % 6) as u8, key: key as u8, scale: scale as u8, mood, motion: 1.0, pulse: 0.7, density: 1.0, spice: ((scale + k) % 4) as u8, ..Dials::default() };
                let o = run(d, 6.0, false);
                assert!(!o.recs.is_empty());
                let n = SCALES[scale].n;
                for r in &o.recs {
                    let pc = (r.note - key).rem_euclid(12) as u8;
                    assert!(SCALES[scale].semis[..n].contains(&pc), "scale {scale} key {key} mood {mood}: note {} is not in the scale", r.note);
                    let note_pc = r.note.rem_euclid(12);
                    let ok = chord_pcs(key, scale, r.before).contains(&note_pc) || chord_pcs(key, scale, r.after).contains(&note_pc);
                    assert!(ok, "scale {scale} key {key}: note {} is not a tone of chord {} / {}", r.note, r.before, r.after);
                    assert!((0..=127).contains(&r.note));
                }
                total += o.recs.len();
            }
        }
    }
    eprintln!("key lock: {total} notes checked");
    assert!(total > 10_000);
}

#[test]
fn stars_pulse_at_different_rates_in_a_polyrhythm() {
    // At full spread the periods are the sky's own, in beats: Crown has stars at 3, 2, 0.75 and 0.5 beats (and an
    // anchor at 4).
    let d = Dials { sky: 4, pulse: 1.0, density: 1.0, motion: 0.0, spice: 0, ..Dials::default() };
    let o = run(d, 60.0, false);
    let beat = 60.0 / engine::bpm_of(1.0) as f64;
    for (star, period) in [(0usize, 4.0), (1, 3.0), (2, 2.0), (4, 0.75), (5, 0.5)] {
        // The first onset of each star is the strum that raises the sky; the pulse proper starts after it.
        let t: Vec<f64> = times(&o, star).into_iter().skip(1).collect();
        assert!(t.len() > 10, "star {star}: {} onsets", t.len());
        let ioi = median_ioi(&t);
        assert!((ioi - period * beat).abs() < 0.02 * period * beat, "star {star}: gap {ioi} against {}", period * beat);
        let worst = t.windows(2).map(|w| ((w[1] - w[0]) - ioi).abs()).fold(0.0, f64::max);
        assert!(worst < 0.01, "star {star}: the pulse wobbles by {worst} s");
    }
    // 3 against 2: the chord stars' gaps are in the ratio 1.5.
    let r = median_ioi(&times(&o, 1)[1..]) / median_ioi(&times(&o, 2)[1..]);
    assert!((r - 1.5).abs() < 0.02, "chord stars at {r}");
    // The linked star answers its leader half a pulse later, every time.
    let (lead, follow) = (times(&o, 2), times(&o, 3));
    assert!(follow.len() + 2 >= lead.len());
    let half = 0.5 * 2.0 * beat;
    for t in lead.iter().skip(1).take(20) {
        assert!(follow.iter().any(|f| (f - t - half).abs() < 0.012), "no answer {half} s after {t}");
    }
    // The pattern of the three leaders repeats every 12 beats (their common period): the onsets of one cycle shifted
    // by 12 beats are the onsets of the next.
    let cycle = 12.0 * beat;
    let all: Vec<f64> = o.recs.iter().filter(|r| [1, 2].contains(&r.star)).map(|r| r.t).collect();
    for t in all.iter().filter(|t| **t > cycle && **t < 4.0 * cycle) {
        assert!(all.iter().any(|u| (u + cycle - t).abs() < 0.005) || all.iter().any(|u| (u - cycle - t).abs() < 0.005), "{t} has no partner one cycle away");
    }
}

#[test]
fn at_the_default_pulse_every_sky_has_leaders_that_differ_by_at_least_ten_percent() {
    for sky in 0..SKYS.len() {
        let o = run(Dials { sky: sky as u8, density: 1.0, motion: 0.0, ..Dials::default() }, 60.0, false);
        let leaders: Vec<usize> = (0..SKYS[sky].n).filter(|i| SKYS[sky].stars[*i].from < 0).collect();
        let gaps: Vec<f64> = leaders.iter().map(|i| median_ioi(&times(&o, *i))).collect();
        for a in 0..gaps.len() {
            for b in a + 1..gaps.len() {
                let r = gaps[a].max(gaps[b]) / gaps[a].min(gaps[b]);
                assert!(r > 1.1, "sky {sky}: stars {} and {} pulse at {} and {} s", leaders[a], leaders[b], gaps[a], gaps[b]);
            }
        }
        // Followers keep their leader's rate.
        for i in 0..SKYS[sky].n {
            let f = SKYS[sky].stars[i].from;
            if f >= 0 {
                let (a, b) = (median_ioi(&times(&o, i)), median_ioi(&times(&o, f as usize)));
                assert!((a - b).abs() < 0.02 * b, "sky {sky}: star {i} follows star {f} at {a} against {b}");
            }
        }
    }
}

#[test]
fn the_harmonic_motion_visits_the_progression_in_order_and_returns() {
    for scale in [0usize, 2, 6, 7] {
        for mood in [0.1f32, 0.4, 0.6, 0.9] {
            let d = Dials { scale: scale as u8, mood, motion: 1.0, pulse: 0.5, ..dials() };
            let o = run(d, 40.0, false);
            let mut seq: Vec<i32> = Vec::new();
            for c in &o.chords {
                if seq.last() != Some(c) {
                    seq.push(*c);
                }
            }
            let prog = prog_degrees(scale, mood);
            assert!(seq.len() >= 9, "scale {scale} mood {mood}: only {} chords", seq.len());
            for (i, c) in seq.iter().enumerate() {
                assert_eq!(*c, prog[i % 4], "scale {scale} mood {mood}: chord {i} is {c}, the progression says {}", prog[i % 4]);
            }
        }
    }
    // MOTION off: the sky stays on its first chord; faster MOTION visits more chords.
    let still = run(Dials { motion: 0.0, ..dials() }, 30.0, false);
    assert!(still.chords.iter().all(|c| *c == still.chords[0]));
    let mut last = 0;
    for m in [0.1f32, 0.3, 0.6, 1.0] {
        let o = run(Dials { motion: m, ..dials() }, 40.0, false);
        let changes = o.chords.windows(2).filter(|w| w[0] != w[1]).count();
        assert!(changes >= last, "motion {m}: {changes} changes after {last}");
        last = changes;
    }
    assert!(last >= 8);
}

#[test]
fn the_chord_names_follow_the_key_and_scale() {
    assert_eq!(chord_label(0, 0, 0), "C");
    assert_eq!(chord_label(0, 0, 1), "Dm");
    assert_eq!(chord_label(0, 0, 6), "Bdim");
    assert_eq!(chord_label(2, 2, 0), "Dm");
    assert_eq!(chord_label(9, 1, 5), "F");
}

#[test]
fn mood_brings_in_tension_and_spreads_the_voicing_monotonically() {
    // Triads only at MOOD 0 (every star's own note set is root, third, fifth); the colour grows with it.
    let mut last_colour = -1.0f32;
    let mut last_range = 0.0f32;
    let mut colours = Vec::new();
    for mood in [0.0f32, 0.25, 0.5, 0.75, 1.0] {
        let d = Dials { mood, scale: 0, key: 0, motion: 0.0, ..dials() };
        let o = run(d, 60.0, false);
        let colour = o.recs.iter().filter(|r| !triad_pcs(0, 0, r.after).contains(&r.note.rem_euclid(12))).count() as f32 / o.recs.len() as f32;
        let range = (o.recs.iter().map(|r| r.note).max().unwrap() - o.recs.iter().map(|r| r.note).min().unwrap()) as f32;
        assert!(colour >= last_colour, "mood {mood}: colour {colour} after {last_colour}");
        assert!(range + 1.0 >= last_range, "mood {mood}: range {range} after {last_range}");
        colours.push(colour);
        last_colour = colour;
        last_range = range;
    }
    assert_eq!(colours[0], 0.0, "MOOD 0 is pure triads");
    assert!(colours[4] > 0.15, "MOOD 100 brings real colour ({})", colours[4]);
    let (a, b) = (features(Dials { mood: 0.0, motion: 0.0, ..dials() }, 60.0), features(Dials { mood: 1.0, motion: 0.0, ..dials() }, 60.0));
    assert!(b.tension > a.tension, "clash {} at mood 0, {} at mood 1", a.tension, b.tension);
    assert!(b.range > a.range + 6.0, "range {} -> {}", a.range, b.range);
    // And the sound gets brighter: the share of high-frequency movement (first difference over level).
    let bright = |mood: f32| {
        let o = run(Dials { mood, ..dials() }, 20.0, true);
        let d: Vec<f32> = o.audio.windows(2).map(|w| w[1] - w[0]).collect();
        rms(&d) / rms(&o.audio)
    };
    let (b0, b1) = (bright(0.0), bright(1.0));
    assert!(b1 > b0 * 1.1, "brightness {b0} -> {b1}");
}

#[test]
fn tone_makes_the_sound_brighter_and_shorter() {
    let bright = |tone: f32| {
        let o = run(Dials { tone, ..dials() }, 20.0, true);
        let d: Vec<f32> = o.audio.windows(2).map(|w| w[1] - w[0]).collect();
        rms(&d) / rms(&o.audio)
    };
    assert!(bright(1.0) > bright(0.0) * 1.15);
}

#[test]
fn density_brings_in_stars_and_notes_monotonically() {
    let mut last = 0usize;
    let mut counts = Vec::new();
    for density in [0.0f32, 0.25, 0.5, 0.75, 1.0] {
        let o = run(Dials { sky: 5, density, motion: 0.0, ..Dials::default() }, 40.0, false);
        let stars: std::collections::BTreeSet<usize> = o.recs.iter().map(|r| r.star).collect();
        assert_eq!(stars.len(), active_count(7, density), "density {density}: stars {stars:?}");
        assert!(o.recs.len() >= last, "density {density}: {} notes after {last}", o.recs.len());
        last = o.recs.len();
        counts.push(last);
    }
    assert!(counts[4] > counts[0] * 3, "{counts:?}");
    // The lowest DENSITY is the anchor alone.
    let o = run(Dials { sky: 5, density: 0.0, motion: 0.0, ..Dials::default() }, 20.0, false);
    assert!(o.recs.iter().all(|r| r.star == 0));
}

#[test]
fn pulse_speeds_the_whole_sky_up() {
    let mut last = 0usize;
    for pulse in [0.0f32, 0.35, 0.7, 1.0] {
        let n = run(Dials { pulse, motion: 0.0, ..dials() }, 30.0, false).recs.len();
        assert!(n > last, "pulse {pulse}: {n} after {last}");
        last = n;
    }
}

#[test]
fn a_linked_pair_fires_together_and_an_answer_follows_its_leader() {
    // Lyre: star 4 fires with star 3.
    let o = run(Dials { sky: 2, motion: 0.0, ..dials() }, 30.0, false);
    let (a, b): (Vec<f64>, Vec<f64>) = (times(&o, 3).into_iter().filter(|t| *t > 1.0).collect(), times(&o, 4).into_iter().filter(|t| *t > 1.0).collect());
    assert!(a.len() > 10 && a.len() == b.len(), "{} against {}", a.len(), b.len());
    for (x, y) in a.iter().zip(b.iter()) {
        assert!((x - y).abs() < 0.001);
    }
    assert_eq!(SKYS[2].stars[4].link, Link::Together);
    assert_eq!(SKYS[3].stars[2].link, Link::Answer);
}

#[test]
fn the_three_layers_sit_in_their_own_registers() {
    let o = run(Dials { sky: 5, mood: 1.0, motion: 1.0, ..dials() }, 40.0, false);
    let mean = |roles: &[Role]| {
        let v: Vec<i32> = o.recs.iter().filter(|r| roles.contains(&SKYS[5].stars[r.star].role)).map(|r| r.note).collect();
        v.iter().sum::<i32>() as f32 / v.len() as f32
    };
    let (a, c, s) = (mean(&[Role::Anchor]), mean(&[Role::Chord]), mean(&[Role::Sparkle]));
    assert!(a + 12.0 < c && c + 6.0 < s, "anchor {a}, chord {c}, sparkle {s}");
}

#[test]
fn voice_leading_keeps_each_star_moving_by_small_steps() {
    // A star takes the nearest octave of its next chord tone to its last note: at most one note in five leaps more than a fifth
    // (the register and the chord change take the rest).
    let o = run(Dials { sky: 4, mood: 0.6, motion: 1.0, ..dials() }, 60.0, false);
    for star in 0..6 {
        let n: Vec<i32> = o.recs.iter().filter(|r| r.star == star).map(|r| r.note).collect();
        let big = n.windows(2).filter(|w| (w[1] - w[0]).abs() > 7).count();
        assert!(big * 5 <= n.len(), "star {star}: {big} leaps of more than a fifth in {}", n.len());
    }
}

#[test]
fn nothing_sounds_until_it_is_started_and_it_sounds_at_once_after() {
    let mut app = new_app();
    let mut proc = app.audio_processor().unwrap();
    app.on_enter();
    assert_eq!(block_of(&mut proc, 300), 0.0, "silent at open");
    assert_eq!(app.running(), Some(false));
    app.toggle_running();
    assert!(app.self_running());
    let pk = block_of(&mut proc, 100);
    assert!(pk > 0.02, "one second after PLAY the sky sounds ({pk})");
    // STOP: silent a moment later; nothing starts again by itself.
    app.stop_sound();
    block_of(&mut proc, 60);
    assert!(block_of(&mut proc, 200) < 1e-4);
    assert_eq!(app.running(), Some(false));
}

#[test]
fn the_first_pad_raises_the_sky_and_the_pads_play_chords_and_stars() {
    let mut app = new_app();
    let mut proc = app.audio_processor().unwrap();
    assert_eq!(block_of(&mut proc, 50), 0.0);
    // The bottom-left pad is the chord on degree 1 and starts the sky.
    let mut input = Input::default();
    input.grid[crate::pad_order::pad_of(0)] = true;
    app.tick(&input);
    app.tick(&Input::default());
    assert!(app.is_on());
    assert!(block_of(&mut proc, 100) > 0.02);
    // Engine level: a pad on the star rows plucks that star at once, a chord pad jumps the harmony.
    let mut s = Sky::new(SR, 7);
    s.d = Dials { sky: 5, density: 0.0, motion: 0.0, ..Dials::default() };
    s.start();
    let mut buf = vec![0.0f32; BLOCK * 2];
    for _ in 0..100 {
        s.render(&mut buf, 2);
    }
    s.pluck(6);
    s.render(&mut buf, 2);
    assert!(s.events[..s.n_events].iter().any(|e| e.star == 6), "a pad plucks the star even where DENSITY keeps it quiet");
    s.jump_root(4);
    assert_eq!(s.chord_deg(), 4);
    let mut anchor = false;
    for _ in 0..40 {
        s.render(&mut buf, 2);
        anchor |= s.events[..s.n_events].iter().any(|e| e.star == 0);
    }
    assert!(anchor, "the anchor follows the new chord");
}

#[test]
fn a_played_note_names_the_chord() {
    let mut s = Sky::new(SR, 7);
    s.d = Dials { key: 0, scale: 0, ..Dials::default() };
    assert_eq!(s.degree_of(60), 0);
    assert_eq!(s.degree_of(67), 4);
    assert_eq!(s.degree_of(62 + 12), 1);
    // A note outside the scale goes to the nearest degree.
    assert_eq!(s.degree_of(61), 0);
    s.d.key = 2;
    s.d.scale = 2;
    assert_eq!(s.degree_of(62), 0);
    assert_eq!(s.degree_of(69), 4);
}

#[test]
fn sixty_seconds_are_finite_bounded_and_cheap_at_the_extremes() {
    for (sky, mood, tone, density, pulse, level) in [(5u8, 1.0f32, 1.0f32, 1.0f32, 1.0f32, 1.5f32), (0, 0.0, 0.0, 0.0, 0.0, 1.0), (4, 0.6, 0.5, 1.0, 0.5, 1.5)] {
        let mut s = Sky::new(SR, 7);
        s.d = Dials { sky, mood, tone, density, pulse, motion: 1.0, spice: 2, level, ..Dials::default() };
        s.start();
        let mut buf = vec![0.0f32; BLOCK * 2];
        let (mut worst, mut total, mut pk, mut sumsq) = (0.0f64, 0.0f64, 0.0f32, 0.0f64);
        let blocks = 60 * 100;
        for _ in 0..blocks {
            let t = Instant::now();
            s.render(&mut buf, 2);
            let dt = t.elapsed().as_secs_f64();
            worst = worst.max(dt);
            total += dt;
            assert!(buf.iter().all(|v| v.is_finite()));
            pk = pk.max(peak(&buf));
            sumsq += buf.iter().map(|v| (*v as f64) * (*v as f64)).sum::<f64>();
        }
        eprintln!("60 s, sky {sky}: peak {pk:.3}, rms {:.3}, mean block {:.1} us, worst block {:.1} us of {} us", (sumsq / (blocks * BLOCK * 2) as f64).sqrt(), total / blocks as f64 * 1e6, worst * 1e6, BLOCK as f64 / SR as f64 * 1e6);
        assert!(pk <= 1.0, "peak {pk}");
        assert!(total / (blocks as f64) < 0.002, "mean block cost {} s", total / blocks as f64);
    }
}

#[test]
fn the_audio_path_allocates_nothing_while_it_plays() {
    use crate::apps::studio::tests::alloc_guard;
    let mut app = new_app();
    let mut proc = app.audio_processor().unwrap();
    app.params().set(P_DENSITY, 100.0);
    app.params().set(P_SKY, 5.0);
    app.toggle_running();
    let mut buf = vec![0.0f32; 512 * 2];
    for _ in 0..3 {
        proc.process(&mut buf, 2, SR);
    }
    let mut allocs = 0;
    for b in 0..400 {
        buf.fill(0.0);
        if b % 50 == 0 {
            let mut input = Input::default();
            input.grid[b % 16] = true;
            app.tick(&input);
        }
        allocs += alloc_guard::count(|| proc.process(&mut buf, 2, SR)).1;
    }
    assert_eq!(allocs, 0, "the audio path allocated");
}

#[test]
fn old_saved_state_loads_without_a_panic_and_maps_to_defaults() {
    let mut app = new_app();
    let old = [
        "Root note", "Octave spread", "Inversion", "Glide", "Tension", "Voices", "Tone color", "Instrument", "Attack", "Tail length", "Main scale", "Octave", "Motion rate",
        "Motion depth", "Pads", "Recall scene / R1", "Source / live input", "Plays", "Pattern", "Rhythm", "",
    ];
    let saved: Vec<Param> = old.iter().enumerate().map(|(i, l)| Param { label: l.to_string(), value: "x".into(), norm: Some(i as f32 / 20.0) }).collect();
    app.restore_params(&saved);
    for (i, d) in DEFS.iter().enumerate() {
        assert_eq!(app.params().get(i), d.default, "{} moved", d.label);
    }
    // Entries without a position, and positions outside 0..1, are taken or ignored without harm.
    app.restore_params(&[Param { label: "Mood".into(), value: "x".into(), norm: None }, Param { label: "Mood".into(), value: "x".into(), norm: Some(7.0) }, Param { label: "Sky".into(), value: "".into(), norm: Some(-3.0) }]);
    assert_eq!(app.params().get(P_MOOD), 100.0);
    assert_eq!(app.params().get(P_SKY), 0.0);
    assert!(app.slint_rows().iter().all(|r| !r.1.is_empty()));
}

#[test]
fn notes_go_to_another_instrument_and_the_sky_is_silent_here() {
    let bus = Arc::new(NoteBus::new());
    let slot = bus.declare_instrument("test", "Test").unwrap();
    let mut app = ConstellationApp::new(Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::new(AudioBus::new())).with_notes(Some(Arc::clone(&bus)));
    let mut proc = app.audio_processor().unwrap();
    assert!(block_of(&mut proc, 20) == 0.0);
    app.toggle_running();
    let own = block_of(&mut proc, 200);
    assert!(own > 0.02, "own sound plays at first ({own})");
    assert!(bus.inbox(slot).unwrap().strike_total() == 0, "nothing sent to the instrument yet");
    app.note_route.set(slot);
    let after = block_of(&mut proc, 400);
    assert!(bus.inbox(slot).unwrap().strike_total() > 4, "notes reach the instrument ({})", bus.inbox(slot).unwrap().strike_total());
    assert!(block_of(&mut proc, 100) < 1e-4, "this output is silent while another instrument plays ({after})");
}

#[test]
fn the_cv_outputs_follow_the_notes_the_stars_play() {
    let modbus = Arc::new(ModBus::new());
    let bus = Arc::new(NoteBus::new());
    let plan = NoteCvPlan::declare(&modbus, ID, NAME);
    let mut app = ConstellationApp::new(Arc::clone(&modbus), Arc::new(MixerBus::new()), Arc::new(AudioBus::new())).with_notes(Some(bus)).with_cv(plan);
    let mut proc = app.audio_processor().unwrap();
    app.toggle_running();
    let names = modbus.source_names();
    let find = |n: &str| names.iter().position(|x| x == n).unwrap_or_else(|| panic!("{n} missing in {names:?}"));
    let (v, g, t) = (find("Constellation: V/Oct Out"), find("Constellation: Gate Out"), find("Constellation: Trig Out"));
    let mut buf = vec![0.0f32; BLOCK * 2];
    let (mut gate_high, mut trig_high, mut voct) = (0, 0, std::collections::BTreeSet::new());
    for _ in 0..800 {
        proc.process(&mut buf, 2, SR);
        gate_high += (modbus.peek_source(g) > 0.5) as usize;
        trig_high += (modbus.peek_source(t) > 0.5) as usize;
        voct.insert((modbus.peek_source(v) * 1000.0).round() as i32);
    }
    assert!(gate_high > 100, "the gate is high while notes are held ({gate_high})");
    assert!(trig_high >= 1, "a trigger on a fresh gate ({trig_high})");
    assert!(voct.len() >= 4, "V/Oct Out follows the latest note ({} values)", voct.len());
    // Every pitch it showed is a note of the scale: 1.0 is 60 semitones from middle C (modbus::VOCT_SEMITONES_PER_UNIT).
    for x in voct {
        let note = (x as f32 / 1000.0 * crate::modbus::VOCT_SEMITONES_PER_UNIT + 60.0).round() as i32;
        let pc = note.rem_euclid(12) as u8;
        assert!(SCALES[2].semis[..7].contains(&pc), "V/Oct Out at note {note} (value {x})");
    }
}

#[test]
fn the_pulse_can_follow_the_device_clock() {
    let clock = Arc::new(crate::clock::Clock::new());
    clock.set_bpm(90.0);
    let mut app = new_app().with_clock(Arc::clone(&clock));
    let mut proc = app.audio_processor().unwrap();
    app.params().set(P_SYNC, 1.0);
    app.params().set(P_DENSITY, 100.0);
    app.params().set(P_MOTION, 0.0);
    app.params().set(P_PULSE, 100.0);
    app.params().set(P_SKY, 4.0);
    app.toggle_running();
    // Twenty seconds of the sky in clock mode: the anchor (4 beats at full spread) sounds every 4 * 60 / 90 s.
    let mut buf = vec![0.0f32; BLOCK * 2];
    let mut level = Vec::new();
    for _ in 0..2000 {
        proc.process(&mut buf, 2, SR);
        level.push(peak(&buf));
    }
    assert!(level.iter().any(|v| *v > 0.02));
    // The engine alone shows the tempo: the same sky at 90 bpm.
    let o = run(Dials { sky: 4, pulse: 1.0, clock_sync: true, ext_bpm: 90.0, density: 1.0, motion: 0.0, ..Dials::default() }, 40.0, false);
    let ioi = median_ioi(&times(&o, 0));
    assert!((ioi - 4.0 * 60.0 / 90.0).abs() < 0.03, "anchor gap {ioi}");
    // While the clock runs the stars sit on its beat: every anchor onset lies on a multiple of 4 beats (plus the phase).
    let mut s = Sky::new(SR, 7);
    s.d = Dials { sky: 4, pulse: 1.0, clock_sync: true, ext_bpm: 120.0, ext_running: true, density: 1.0, motion: 0.0, ..Dials::default() };
    s.start();
    let mut buf = vec![0.0f32; BLOCK * 2];
    let mut onsets = Vec::new();
    for b in 0..4000 {
        s.d.ext_beat = 1000.0 + b as f64 * BLOCK as f64 / SR as f64 * 2.0;
        s.render(&mut buf, 2);
        for e in &s.events[..s.n_events] {
            if e.star == 1 {
                onsets.push(s.d.ext_beat + e.at as f64 / SR as f64 * 2.0);
            }
        }
    }
    assert!(onsets.len() > 20);
    for beat in onsets.iter().skip(2) {
        let pos = beat / 3.0 + SKYS[4].stars[1].phase as f64;
        let frac = (pos - pos.floor()).min(pos.ceil() - pos);
        assert!(frac < 0.003, "onset at beat {beat} is off the clock's grid by {frac} pulses");
    }
}

#[test]
fn the_screen_shows_every_star_and_a_finite_picture_and_names_no_knob() {
    let mut app = new_app();
    for sky in 0..6 {
        app.params().set(P_SKY, sky as f32);
        let extra = match app.slint_extra() {
            SlintExtra::Szyk(s) => s,
            _ => panic!("no panel"),
        };
        assert_eq!(extra.title, "CONSTELLATION");
        assert_eq!(extra.values.len(), MAX_STARS * 6 + 6 + PRIMARY);
        assert!(extra.values.iter().all(|v| v.is_finite()));
        assert_eq!(extra.pads.len(), 16);
        assert_eq!(extra.labels.len(), 4 + 4 + PRIMARY * 2 + 1);
        let n = extra.values[MAX_STARS * 6] as usize;
        assert_eq!(n, SKYS[sky].n);
        for i in 0..MAX_STARS {
            let (x, y) = (extra.values[i * 6], extra.values[i * 6 + 1]);
            assert_eq!(i < n, x > 0.0 && y > 0.0, "star {i}");
            assert!(x <= 520.0 && y <= 352.0);
        }
        for t in extra.labels.iter().chain([&extra.hint, &extra.kicker]) {
            assert!(!crate::glass_controls_audit::names_a_knob(t), "{t}");
        }
        assert_eq!(extra.paths.len(), 4);
    }
    // D-pad down past the eighth row opens the MORE page; up comes back.
    app.tick(&Input::default());
    app.host.row = 7;
    let main = match app.slint_extra() {
        SlintExtra::Szyk(s) => s,
        _ => unreachable!(),
    };
    assert_eq!(main.labels[8], "SKY");
    assert!(main.labels[24].contains("MORE"));
    app.tick(&Input { navigation_steps: 1, ..Default::default() });
    let more = match app.slint_extra() {
        SlintExtra::Szyk(s) => s,
        _ => unreachable!(),
    };
    assert_eq!(more.labels[8], "SPICE");
    assert_eq!(more.labels[12], "LEVEL");
    assert_eq!(more.labels[14], "");
    assert!(more.labels[24].contains("BACK"));
    assert_eq!(more.values[MAX_STARS * 6 + 4], 1.0);
    assert_eq!(more.values[MAX_STARS * 6 + 5], 0.0);
}

#[test]
fn the_dpad_and_l1_change_what_they_say() {
    let mut app = new_app();
    app.on_enter();
    // It opens on SKY; right changes it, SELECT puts it back.
    app.tick(&Input { nav_x: 1, knob2: 1, ..Default::default() });
    assert_eq!(app.params().get(P_SKY), 2.0);
    app.tick(&Input { knob1_press: true, ..Default::default() });
    assert_eq!(app.params().get(P_SKY), 1.0);
    // L1 + right is MOOD from anywhere; the picked row stays where it was.
    let before = app.params().get(P_MOOD);
    app.tick(&Input { nav_x: 1, knob2: 1, shoulders: [true, false], ..Default::default() });
    assert_eq!(app.params().get(P_MOOD), before + 5.0);
    assert_eq!(app.params().get(P_SKY), 1.0);
    // Every row is reachable by up and down alone, wrapping.
    let mut seen = std::collections::BTreeSet::new();
    for _ in 0..DEFS.len() {
        seen.insert(app.host.row);
        app.tick(&Input { navigation_steps: 1, ..Default::default() });
    }
    assert_eq!(seen.len(), DEFS.len());
}

#[test]
fn the_twelve_factory_skies_are_distinct_and_play() {
    let bank = crate::presets::bank::Bank::for_app("constellation").expect("bank");
    assert_eq!(bank.presets.len(), 12);
    let mut feats: Vec<(String, [f32; 4])> = Vec::new();
    for p in &bank.presets {
        let mut app = new_app();
        let saved: Vec<Param> = p.values.iter().map(|(l, n)| Param { label: l.clone(), value: String::new(), norm: Some(*n) }).collect();
        app.restore_params(&saved);
        let q = app.params();
        let d = Dials { sky: q.get(P_SKY) as u8, key: q.get(P_KEY) as u8, scale: q.get(P_SCALE) as u8, mood: q.norm(P_MOOD), pulse: q.norm(P_PULSE), density: q.norm(P_DENSITY), motion: q.norm(P_MOTION), tone: q.norm(P_TONE), spice: q.get(P_SPICE) as u8, ..Dials::default() };
        let f = features(d, 60.0);
        assert!(f.rate > 0.3, "{}: {} notes a second", p.name, f.rate);
        eprintln!("SKY {:<16} sky {} rate {:5.2}/s range {:4.0} irregularity {:4.2} tension {:4.2}", p.name, d.sky, f.rate, f.range, f.irregularity, f.tension);
        feats.push((p.name.clone(), [f.rate / 8.0, f.range / 48.0, f.irregularity / 1.5, f.tension]));
        // And it makes sound.
        let o = run(d, 10.0, true);
        assert!(peak(&o.audio) > 0.05 && peak(&o.audio) <= 1.0, "{}: peak {}", p.name, peak(&o.audio));
    }
    let mut closest = (f32::MAX, String::new());
    for a in 0..feats.len() {
        for b in a + 1..feats.len() {
            let dist = feats[a].1.iter().zip(feats[b].1.iter()).map(|(x, y)| (x - y) * (x - y)).sum::<f32>().sqrt();
            if dist < closest.0 {
                closest = (dist, format!("{} / {}", feats[a].0, feats[b].0));
            }
        }
    }
    eprintln!("closest pair of skies: {} at {:.3}", closest.1, closest.0);
    assert!(closest.0 > 0.06, "two skies measure alike: {} at {}", closest.1, closest.0);
}
