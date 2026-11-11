//! M2 acceptance: the block library and the graph, measured. Every number is a measurement of the blocks, not an ear test.
use super::blocks::*;
use super::graph::*;
use super::model::expconv::{ExpConv, Rises};
use super::model::thermal::ThermalNode;
use super::model::{Env, Grade};
use crate::apps::studio::tests::alloc_guard;

const SR: f32 = 48_000.0;
const WARM: Rises = Rises { q1: RISE_CAL_K, q2: RISE_CAL_K, res: RISE_CAL_K };

fn env(age: f32, temp: f32, chaos: f32, serial: u32) -> Env {
    Env { t_amb: temp, age, chaos, serial }
}
fn rp<'a>(e: &'a Env, th: &'a Rises) -> Render<'a> {
    Render { env: e, th, sr: SR, level: 1.0, voct: 0.0, rail: 1.0, ctrl_hz: 400.0, quality: 2 }
}
fn run(g: &mut Graph, p: &Render, secs: f32) -> Vec<f32> {
    let n = (secs * SR) as usize;
    let (mut l, mut r) = (vec![0.0; n], vec![0.0; n]);
    for (cl, cr) in l.chunks_mut(512).zip(r.chunks_mut(512)) {
        g.render(p, cl, cr);
    }
    l
}
fn measure_hz(x: &[f32]) -> f32 {
    let mut first = None;
    let (mut last, mut n) = (0.0f32, 0u32);
    for i in 1..x.len() {
        if x[i - 1] < 0.0 && x[i] >= 0.0 {
            let t = (i - 1) as f32 + (-x[i - 1]) / (x[i] - x[i - 1]);
            if first.is_none() {
                first = Some(t);
            } else {
                n += 1;
                last = t;
            }
        }
    }
    n as f32 * SR / (last - first.unwrap())
}
fn cents(hz: f32, want: f32) -> f32 {
    1200.0 * (hz / want).log2()
}
fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
}
fn upd<'a>(e: &'a Env, th: &'a Rises) -> Upd<'a> {
    Upd { env: e, th, rail: Rail::NOMINAL, sr: SR }
}

fn saw_patch() -> Patch {
    let mut p = Patch::default();
    p.add(Kind::Keys);
    let o = p.add(Kind::CoreSaw);
    let out = p.add(Kind::Out);
    p.wire(o, 0, out, 0);
    p
}

#[test]
fn a_new_ideal_saw_core_is_in_tune_to_half_a_cent_over_six_octaves() {
    let e = env(0.0, 25.0, 0.0, 1);
    let mut worst = 0.0f32;
    for note in [36u8, 48, 60, 72, 84, 96, 108] {
        let mut g = compile(&saw_patch(), 1, VOICE_BUDGET).unwrap();
        g.note_on(note, 1.0);
        let x = run(&mut g, &rp(&e, &WARM), 0.6);
        let want = 440.0 * 2f32.powf((note as f32 - 69.0) / 12.0);
        let c = cents(measure_hz(&x[x.len() / 4..]), want);
        worst = worst.max(c.abs());
        let model = g.unit(0, 1).unwrap().pitch_error_cents().unwrap();
        assert!((c - model).abs() < 0.3, "note {note}: measured {c}, the block says {model}");
    }
    assert!(worst < 0.5, "worst pitch error {worst} cents");
}

fn onset_k(sweep: impl Iterator<Item = f32>) -> Option<f32> {
    let e = env(0.0, 25.0, 0.0, 1);
    let th = WARM;
    for res in sweep {
        let mut b = make(Kind::Ladder4, 1, 0);
        let knob = [0.4733, res, 0.5, 0.5, 0.5, 0.5]; // about 500 Hz
        b.update(&upd(&e, &th), &knob);
        let ctx = Ctx { sr: SR, rail: 1.0, quality: 2, vc: Vc::default() };
        let mut late = 0.0f32;
        let mut mid = 0.0f32;
        for blk in 0..(0.7 * SR / CHUNK as f32) as usize {
            let mut i = [[0.0; CHUNK]; MAXI];
            if blk == 0 {
                i[0][0] = 0.05;
            }
            let mut o = [[0.0; CHUNK]; MAXO];
            b.process(&i, &mut o, CHUNK, &ctx);
            let t = blk as f32 * CHUNK as f32 / SR;
            let m = o[0].iter().fold(0.0f32, |a, v| a.max(v.abs()));
            if (0.05..0.15).contains(&t) {
                mid = mid.max(m);
            }
            if t > 0.6 {
                late = late.max(m);
            }
        }
        if late > 0.3 * mid && late > 1e-4 {
            return Some(res * 4.2);
        }
    }
    None
}

#[test]
fn the_ladder_self_oscillates_between_k_3_9_and_4_1_at_nominal_parts() {
    let k = onset_k((0..60).map(|i| 0.88 + i as f32 * 0.002)).expect("it never oscillated");
    assert!((3.9..=4.1).contains(&k), "self-oscillation starts at k = {k}");
}

fn goertzel(x: &[f32], cycles: f32) -> f32 {
    let w = std::f32::consts::TAU * cycles / x.len() as f32;
    let (mut re, mut im) = (0.0, 0.0);
    for (n, v) in x.iter().enumerate() {
        re += v * (w * n as f32).cos();
        im += v * (w * n as f32).sin();
    }
    2.0 * (re * re + im * im).sqrt() / x.len() as f32
}

#[test]
fn the_ota_vca_is_clean_at_minus_ten_dbfs_and_leaky_when_worn() {
    let e = env(0.0, 25.0, 0.0, 1);
    let mut b = make(Kind::VcaOta, 1, 0);
    b.update(&upd(&e, &WARM), &[1.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
    let ctx = Ctx { sr: SR, rail: 1.0, quality: 2, vc: Vc::default() };
    let amp = 5.0 * 0.316; // -10 dBFS of a 5 V full scale
    let mut out = Vec::new();
    for blk in 0..(48 * 48 * 2 / CHUNK) {
        let mut i = [[0.0; CHUNK]; MAXI];
        for s in 0..CHUNK {
            let n = blk * CHUNK + s;
            i[0][s] = amp * (std::f32::consts::TAU * n as f32 / 48.0).sin();
            i[1][s] = 10.0;
        }
        let mut o = [[0.0; CHUNK]; MAXO];
        b.process(&i, &mut o, CHUNK, &ctx);
        out.extend_from_slice(&o[0]);
    }
    let out = &out[2304..];
    let h1 = goertzel(out, 48.0);
    let harm: f32 = (2..=6).map(|k| goertzel(out, 48.0 * k as f32 / 1.0 / 1.0).powi(2)).sum::<f32>();
    // cycles per window: the window holds 48 cycles of the fundamental, harmonic k is 48k cycles
    let thd_db = 20.0 * (harm.sqrt() / h1).log10();
    assert!(thd_db < -60.0, "THD {thd_db} dB");

    // bleed at zero CV: the worst of 40 aged units is -60 dB or worse, the new ones are far cleaner
    let bleed_db = |age: f32, serial: u32| {
        let e = env(age, 25.0, 1.0, serial);
        let mut b = make(Kind::VcaOta, serial, 0);
        b.update(&upd(&e, &WARM), &[1.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
        let mut i = [[0.0; CHUNK]; MAXI];
        for s in 0..CHUNK {
            i[0][s] = (std::f32::consts::TAU * s as f32 / 32.0).sin();
        }
        let mut o = [[0.0; CHUNK]; MAXO];
        b.process(&i, &mut o, CHUNK, &ctx);
        20.0 * (rms(&o[0]) / rms(&i[0])).log10()
    };
    let worst_old = (1..40).map(|s| bleed_db(1.0, s)).fold(f32::MIN, f32::max);
    let worst_new = (1..40).map(|s| bleed_db(0.0, s)).fold(f32::MIN, f32::max);
    assert!(worst_old >= -60.5, "the worst aged VCA leaks only {worst_old} dB");
    assert!(worst_new < -65.0, "a new VCA leaks {worst_new} dB");
    assert!(worst_old > worst_new + 5.0, "wear makes it leak more");
}

#[test]
fn an_aged_unit_has_a_measurable_pitch_scale_error_and_crackling_pots() {
    // pitch scale: the difference between the error at 6 octaves up and down
    let scale = |serial: u32, age: f32| {
        let e = env(age, 25.0, 1.0, serial);
        let at = |note: u8| {
            let mut g = compile(&saw_patch(), serial, VOICE_BUDGET).unwrap();
            g.note_on(note, 1.0);
            let _ = run(&mut g, &rp(&e, &WARM), 0.05);
            g.unit(0, 1).unwrap().pitch_error_cents().unwrap()
        };
        at(108) - at(36)
    };
    let worst = (1..60).map(|s| (scale(s, 1.0) - scale(s, 0.0)).abs()).fold(0.0f32, f32::max);
    assert!(worst < 1.0, "wear changes the offset, not the scale: {worst} cents");
    // the error at C8 (six octaves above C2) that AGE adds is what a player hears
    let top = |serial: u32, age: f32| {
        let e = env(age, 25.0, 1.0, serial);
        let mut g = compile(&saw_patch(), serial, VOICE_BUDGET).unwrap();
        g.note_on(108, 1.0);
        let _ = run(&mut g, &rp(&e, &WARM), 0.05);
        g.unit(0, 1).unwrap().pitch_error_cents().unwrap()
    };
    let worst = (1..60).map(|s| (top(s, 1.0) - top(s, 0.0)).abs()).fold(0.0f32, f32::max);
    assert!(worst >= 3.0, "AGE moves C8 of the worst of 59 units by only {worst} cents");

    // wiper crackle: moving a worn pot makes events, a new one hardly any
    let events = |age: f32| {
        let e = env(age, 25.0, 1.0, 3);
        let mut b = MixOpamp::new(3, 0);
        for k in 0..200 {
            let kn = 0.3 + 0.002 * (k % 50) as f32 * if k % 2 == 0 { 1.0 } else { -1.0 } + k as f32 * 1e-3;
            b.update(&upd(&e, &WARM), &[kn, 0.5, 0.0, 0.0, 0.0, 0.0]);
        }
        b.crackles
    };
    assert!(events(1.0) > 20 && events(0.0) < 5, "worn {} new {}", events(1.0), events(0.0));
}

#[test]
fn a_leaky_timing_capacitor_keeps_the_envelope_below_its_top() {
    let top = |age: f32| {
        let e = env(age, 25.0, 0.0, 1);
        let mut b = make(Kind::Adsr, 1, 0);
        let knob = [1.0, 0.4, 1.0, 0.3, 0.0, 0.0]; // the slowest attack, full sustain
        b.update(&upd(&e, &WARM), &knob);
        let ctx = Ctx { sr: SR, rail: 1.0, quality: 2, vc: Vc::default() };
        let mut peak = 0.0f32;
        for _ in 0..(40.0 * SR / CHUNK as f32) as usize {
            let mut i = [[0.0; CHUNK]; MAXI];
            i[0] = [10.0; CHUNK];
            let mut o = [[0.0; CHUNK]; MAXO];
            b.process(&i, &mut o, CHUNK, &ctx);
            peak = peak.max(o[0][CHUNK - 1]);
        }
        peak
    };
    let (new, old) = (top(0.0), top(1.0));
    assert!(new > 9.99, "a new envelope reaches its top: {new}");
    assert!(old < 0.98 * 10.0, "an old one on a slow attack stops at {old} V");
}

#[test]
fn twenty_kelvin_shrinks_an_uncompensated_octave_by_6_3_percent_and_the_tempco_resistor_cancels_it() {
    let hot = env(0.0, 45.0, 0.0, 1);
    let r0 = Rises { q1: 0.0, q2: 0.0, res: 0.0 };
    let bare = ExpConv::new(1, 1, Grade::Premium, false).octaves(1.0, &hot, &r0);
    assert!(((1.0 - bare) * 100.0 - 6.3).abs() < 0.3, "the octave shrinks by {}", (1.0 - bare) * 100.0);
    let cents3 = (3.0 - ExpConv::new(1, 1, Grade::Premium, false).octaves(3.0, &hot, &r0)) * 1200.0;
    assert!((cents3 - 226.0).abs() < 8.0, "{cents3} cents at 3 octaves");
    let comp = (3.0 - ExpConv::new(1, 1, Grade::Premium, true).octaves(3.0, &hot, &r0)).abs() * 1200.0;
    assert!(comp < 0.1 * cents3, "compensated residual {comp} cents");
}

#[test]
fn warm_up_walks_the_pitch_by_a_few_cents_and_settles() {
    // a sine core at C7 from a cold start for twenty minutes of simulated time
    let e = env(0.0, 25.0, 1.0, 7);
    let mut b = make(Kind::Sine, 7, 0);
    let (mut a, mut bb, mut r) = (ThermalNode::new(240.0, RISE_CAL_K), ThermalNode::new(242.4, RISE_CAL_K), ThermalNode::new(252.0, RISE_CAL_K));
    a.cold();
    bb.cold();
    r.cold();
    let ctx = Ctx { sr: SR, rail: 1.0, quality: 2, vc: Vc { semis: 96.0, gate: true, vel: 1.0 } };
    let mut track = Vec::new();
    for _ in 0..1200 {
        a.step(1.0);
        bb.step(1.0);
        r.step(1.0);
        let th = Rises { q1: a.rise(), q2: bb.rise(), res: r.rise() };
        b.update(&upd(&e, &th), &[0.5, 0.5, 0.0, 0.0, 0.0, 0.0]);
        let mut o = [[0.0; CHUNK]; MAXO];
        let mut i = [[0.0; CHUNK]; MAXI];
        i[0] = [3.0; CHUNK];
        b.process(&i, &mut o, CHUNK, &ctx);
        track.push(b.pitch_error_cents().unwrap());
    }
    let (lo, hi) = track.iter().fold((f32::MAX, f32::MIN), |(l, h), v| (l.min(*v), h.max(*v)));
    assert!(hi - lo < 25.0, "warm-up moved the pitch {} cents", hi - lo);
    let late = (track[1199] - track[1139]).abs();
    assert!(late < 1.0, "still drifting {late} cents per minute after twenty minutes");
}

#[test]
fn the_parts_list_blames_the_worn_part() {
    let e = env(1.0, 25.0, 0.0, 3);
    let mut b = make(Kind::Sine, 3, 0);
    for i in 0..b.part_count() {
        b.part_mut(i).wear = super::model::Wear::Local(0.0);
    }
    b.part_mut(0).wear = super::model::Wear::Local(1.0);
    let knob = [0.5; MAXK];
    let u = upd(&e, &WARM);
    let list = contributions(b.as_ref(), &u, &knob);
    assert!(list[0].abs() > 25.0, "Q1 is worn out: {}", list[0]);
    for (i, c) in list.iter().enumerate().skip(1) {
        assert!(c.abs() < 0.5, "part {i} is new but is blamed for {c}");
    }
}

#[test]
fn a_loop_gets_a_delay_and_bad_patches_are_refused_not_crashed() {
    let mut p = Patch::default();
    p.add(Kind::Keys);
    let a = p.add(Kind::MixOpamp);
    let b = p.add(Kind::MixOpamp);
    let out = p.add(Kind::Out);
    p.wire(a, 0, b, 0);
    p.wire(b, 0, a, 1);
    p.wire(b, 0, out, 0);
    let mut g = compile(&p, 1, VOICE_BUDGET).expect("a feedback loop compiles with a delay");
    g.note_on(60, 1.0);
    let e = env(0.0, 25.0, 1.0, 1);
    let x = run(&mut g, &rp(&e, &WARM), 0.2);
    assert!(x.iter().all(|v| v.is_finite()));

    let mut big = Patch::default();
    for _ in 0..30 {
        big.add(Kind::Keys);
    }
    assert!(compile(&big, 1, VOICE_BUDGET).is_err());
    let mut bad = saw_patch();
    bad.wire(1, 5, 2, 0);
    assert!(compile(&bad, 1, VOICE_BUDGET).is_err());
    let mut many = saw_patch();
    for _ in 0..70 {
        many.wire(1, 0, 2, 0);
    }
    assert!(compile(&many, 1, VOICE_BUDGET).is_err());
}

#[test]
fn polyphony_follows_the_cost_and_silent_voices_stop_costing() {
    let lead = starters::lead();
    assert!(lead.voice_cost() <= 25.0, "a default voice costs {}", lead.voice_cost());
    assert_eq!(lead.voices_within(VOICE_BUDGET), MAX_VOICES);
    assert_eq!(lead.voices_within(2.0 * lead.voice_cost()), 2);
    let mut mono = lead.clone();
    mono.mono = true;
    assert_eq!(mono.voices_within(VOICE_BUDGET), 1);
    let e = env(0.0, 25.0, 1.0, 1);
    let mut g = compile(&starters::reference(), 1, VOICE_BUDGET).unwrap();
    g.note_on(60, 1.0);
    g.note_on(64, 1.0);
    let held = run(&mut g, &rp(&e, &WARM), 0.5);
    assert!(rms(&held[held.len() / 2..]) > 0.02, "two notes sound");
    assert_eq!(g.active_voices(), 2);
    g.note_off(60);
    g.note_off(64);
    let _ = run(&mut g, &rp(&e, &WARM), 3.0);
    assert_eq!(g.active_voices(), 0, "released voices below the floor are skipped");
    let silent = run(&mut g, &rp(&e, &WARM), 5.0);
    // what is left is the output stage's own DC offset, a fraction of a millivolt
    assert!(silent.iter().all(|v| v.abs() < 2e-4), "five seconds of silence are silent");
}

#[test]
fn a_new_graph_crossfades_in_without_a_click_and_the_old_one_goes_back_to_the_ui_thread() {
    let e = env(0.0, 25.0, 1.0, 1);
    let ho = Handover::new();
    let mut run_er = Runner::new(compile(&starters::reference(), 1, VOICE_BUDGET).unwrap(), ho.clone());
    run_er.graph_mut().note_on(57, 1.0);
    let p = rp(&e, &WARM);
    let block = |r: &mut Runner| {
        let (mut l, mut rr) = (vec![0.0; 512], vec![0.0; 512]);
        r.render(&p, &mut l, &mut rr);
        l
    };
    let mut all = Vec::new();
    for _ in 0..60 {
        all.extend(block(&mut run_er));
    }
    ho.submit(compile(&starters::reference(), 2, VOICE_BUDGET).unwrap());
    let swap_at = all.len();
    for _ in 0..30 {
        all.extend(block(&mut run_er));
    }
    assert!(run_er.graph().active_voices() >= 1, "the held note carried over");
    let max_step = all[swap_at - 50..].windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
    let before = all[..swap_at].windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
    assert!(max_step < before * 1.5 + 0.02, "a click at the swap: step {max_step} vs {before}");
    assert!(rms(&all[all.len() - 4800..]) > 0.02);
    assert!(ho.drain_retired().is_some(), "the old graph is freed by the UI thread");
}

#[test]
fn nothing_allocates_or_locks_while_notes_play_knobs_move_and_a_graph_is_swapped() {
    let e = env(0.5, 25.0, 1.0, 1);
    let ho = Handover::new();
    let mut r = Runner::new(compile(&starters::lead(), 1, VOICE_BUDGET).unwrap(), ho.clone());
    let p = rp(&e, &WARM);
    let (mut l, mut rr) = (vec![0.0; 512], vec![0.0; 512]);
    let (_, n) = alloc_guard::count(|| std::hint::black_box(Vec::<u8>::with_capacity(64)));
    assert!(n >= 1, "the counting allocator is live");
    let mut total = 0;
    for blk in 0..600 {
        if blk == 200 {
            ho.submit(compile(&starters::lead(), 9, VOICE_BUDGET).unwrap());
        }
        let ((), c) = alloc_guard::count(|| {
            if blk % 25 == 0 {
                r.graph_mut().note_on(36 + (blk / 25) as u8, 0.8);
                r.graph_mut().note_off(36 + (blk / 25) as u8 - 3);
            }
            r.graph_mut().set_knob(2, 0, (blk % 50) as f32 / 50.0);
            r.render(&p, &mut l, &mut rr);
        });
        total += c;
    }
    assert_eq!(total, 0, "{total} allocator calls on the audio path");
    assert!(ho.drain_retired().is_some());
}

/// `cargo test --release --bin portamax-sim circuits::blocks_tests::block_costs -- --ignored --nocapture`
#[test]
#[ignore]
fn block_costs() {
    let e = env(0.5, 25.0, 1.0, 1);
    for kind in KINDS {
        let mut b = make(kind, 1, 0);
        let knob = [0.6; MAXK];
        b.update(&upd(&e, &WARM), &knob);
        let ctx = Ctx { sr: SR, rail: 1.0, quality: 2, vc: Vc { semis: 60.0, gate: true, vel: 1.0 } };
        let mut i = [[0.3; CHUNK]; MAXI];
        i[1] = [5.0; CHUNK];
        let mut o = [[0.0; CHUNK]; MAXO];
        let t = std::time::Instant::now();
        let reps = 20_000;
        for _ in 0..reps {
            b.process(&i, &mut o, CHUNK, &ctx);
        }
        let ns = t.elapsed().as_nanos() as f32 / (reps * CHUNK) as f32;
        println!("{:10} {:6.1} ns per sample ({:.1} oscillator units)", spec(kind).name, ns, ns / 6.0);
    }
}
