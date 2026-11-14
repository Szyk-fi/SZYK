//! M2 acceptance, second half: the blocks added after the first cut (CORE PULSE, NOISE, SVF, AD, LFO-TRI), the
//! overload policy, re-drawing a unit in place and the collections. Every number is a measurement of the blocks.
use super::blocks::*;
use super::collections;
use super::engine::*;
use super::graph::*;
use super::model::expconv::Rises;
use super::model::Env;
use super::params::DEFAULT_QUALITY;

const SR: f32 = 48_000.0;
const WARM: Rises = Rises { q1: RISE_CAL_K, q2: RISE_CAL_K, res: RISE_CAL_K };

fn env(age: f32, chaos: f32, serial: u32) -> Env {
    Env { t_amb: 25.0, age, chaos, serial }
}
fn upd<'a>(e: &'a Env, th: &'a Rises) -> Upd<'a> {
    Upd { env: e, th, rail: Rail::NOMINAL, sr: SR }
}
fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
}
/// Runs a block for `secs`; `f(sample)` gives the inputs. Returns every output sample.
fn drive(b: &mut Box<dyn BlockImpl>, secs: f32, f: impl Fn(usize) -> [f32; MAXI]) -> Vec<[f32; MAXO]> {
    let n = (secs * SR) as usize / CHUNK * CHUNK;
    let ctx = Ctx { sr: SR, rail: 1.0, quality: 2, vc: Vc::default() };
    let mut out = Vec::with_capacity(n);
    for c in 0..n / CHUNK {
        let mut i = [[0.0f32; CHUNK]; MAXI];
        for s in 0..CHUNK {
            let v = f(c * CHUNK + s);
            for j in 0..MAXI {
                i[j][s] = v[j];
            }
        }
        let mut o = [[0.0f32; CHUNK]; MAXO];
        b.process(&i, &mut o, CHUNK, &ctx);
        for s in 0..CHUNK {
            out.push([o[0][s], o[1][s], o[2][s]]);
        }
    }
    out
}
fn col(x: &[[f32; MAXO]], k: usize) -> Vec<f32> {
    x.iter().map(|v| v[k]).collect()
}

#[test]
fn the_pulse_core_has_the_width_the_knob_and_the_pwm_input_ask_for() {
    let (e, th) = (env(0.0, 0.0, 1), WARM);
    let mut b = make(Kind::CorePulse, 1, 0);
    let mut duty = |w: f32, cv: f32| {
        b.update(&upd(&e, &th), &[0.5, 0.5, 0.0, w, 1.0, 0.5]);
        b.reset();
        let o = col(&drive(&mut b, 0.4, |_| [-1.0, 0.0, cv, 0.0]), 0);
        let t = &o[o.len() / 3..];
        t.iter().filter(|v| **v > 0.0).count() as f32 / t.len() as f32
    };
    assert!((duty(0.5, 0.0) - 0.5).abs() < 0.02);
    assert!((duty(0.25, 0.0) - 0.25).abs() < 0.02, "{}", duty(0.25, 0.0));
    // 2 V of PWM at full depth moves the width by 0.2
    assert!((duty(0.25, 2.0) - 0.45).abs() < 0.03, "{}", duty(0.25, 2.0));
    // the pulse core is an oscillator with the same parts as the saw: it has a pitch error to report
    assert!(b.pitch_error_cents().is_some() && b.part_count() == 6);
}

#[test]
fn noise_is_white_and_pink_and_a_worn_junction_hisses_more() {
    let th = WARM;
    let level = |age: f32| {
        let e = env(age, 0.0, 1);
        let mut b = make(Kind::Noise, 1, 0);
        b.update(&upd(&e, &th), &[1.0, 0.5, 0.5, 0.5, 0.5, 0.5]);
        drive(&mut b, 1.0, |_| [0.0; MAXI])
    };
    let new = level(0.0);
    let white = col(&new, 0);
    let pink = col(&new, 1);
    assert!((3.0..4.0).contains(&rms(&white)), "white noise is about 3.5 V rms at full level: {}", rms(&white));
    let rough = |x: &[f32]| rms(&x.windows(2).map(|w| w[1] - w[0]).collect::<Vec<_>>()) / rms(x);
    assert!((rough(&white) - 1.414).abs() < 0.08, "white: every sample is new ({})", rough(&white));
    assert!(rough(&pink) < 0.9 * rough(&white), "pink has less top end ({} against {})", rough(&pink), rough(&white));
    let aged = col(&level(1.0), 0);
    assert!(rms(&aged) > 1.5 * rms(&white), "a worn junction hisses: {} against {}", rms(&aged), rms(&white));
}

#[test]
fn the_state_variable_filter_has_a_low_pass_a_band_pass_and_a_high_pass_at_its_cutoff() {
    let (e, th) = (env(0.0, 0.0, 1), WARM);
    // cutoff knob for 1 kHz on the 20 Hz to 18 kHz scale
    let k = (1000.0f32 / 20.0).ln() / (18_000.0f32 / 20.0).ln();
    let gain = |out: usize, hz: f32| {
        let mut b = make(Kind::Svf, 1, 0);
        b.update(&upd(&e, &th), &[k, 0.0, 0.5, 0.5, 0.5, 0.5]);
        let o = col(&drive(&mut b, 0.3, |s| [(std::f32::consts::TAU * hz * s as f32 / SR).sin(), 0.0, 0.0, 0.0]), out);
        rms(&o[o.len() / 2..]) * std::f32::consts::SQRT_2
    };
    assert!(gain(0, 100.0) > 0.9 && gain(0, 10_000.0) < 0.05, "LP {} {}", gain(0, 100.0), gain(0, 10_000.0));
    assert!(gain(2, 100.0) < 0.05 && gain(2, 10_000.0) > 0.9, "HP {} {}", gain(2, 100.0), gain(2, 10_000.0));
    let mid = gain(1, 1000.0);
    assert!(mid > 3.0 * gain(1, 100.0) && mid > 3.0 * gain(1, 10_000.0), "BP peaks at the cutoff: {mid}");
}

#[test]
fn the_ad_envelope_rises_and_falls_whether_or_not_the_gate_is_held() {
    let (e, th) = (env(0.0, 0.0, 1), WARM);
    for held in [false, true] {
        let mut b = make(Kind::Ad, 1, 0);
        b.update(&upd(&e, &th), &[0.1, 0.5, 0.5, 0.5, 0.5, 0.5]);
        let o = col(&drive(&mut b, 4.0, |s| [if held || s < 2400 { 10.0 } else { 0.0 }, 0.0, 0.0, 0.0]), 0);
        let (top, at) = o.iter().enumerate().fold((0.0f32, 0), |m, (i, v)| if *v > m.0 { (*v, i) } else { m });
        assert!(top > 9.0, "held={held}: the top is {top}");
        assert!(at < (0.2 * SR) as usize, "held={held}: the peak comes at {at}");
        assert!(o[o.len() - 1] < 0.1, "held={held}: no sustain, it ends at {}", o[o.len() - 1]);
    }
    assert_eq!(make(Kind::Ad, 1, 0).part_count(), 3);
}

#[test]
fn the_lfo_rate_follows_the_supply_and_its_parts() {
    let th = WARM;
    let cycles = |rail: f32, age: f32| {
        let e = env(age, 0.0, 1);
        let mut b = make(Kind::LfoTri, 1, 0);
        b.update(&Upd { env: &e, th: &th, rail: Rail { ratio: rail }, sr: SR }, &[0.7, 1.0, 0.5, 0.5, 0.5, 0.5]);
        let o = col(&drive(&mut b, 6.0, |_| [0.0; MAXI]), 1);
        o.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count() as f32
    };
    let (full, sag) = (cycles(1.0, 0.0), cycles(0.8, 0.0));
    assert!(full > 15.0, "{full} cycles in 6 s");
    assert!((sag / full - 0.8f32.sqrt()).abs() < 0.06, "a sagging rail slows the LFO by its square root: {} against {}", sag / full, 0.8f32.sqrt());
    let b = make(Kind::LfoTri, 1, 0);
    let e = env(0.0, 0.0, 1);
    assert!(b.metric(&Upd { env: &e, th: &th, rail: Rail { ratio: 0.8 }, sr: SR }, &[0.5; MAXK]) < -9.0);
}

#[test]
fn a_unit_is_drawn_again_in_place_and_equals_one_built_for_that_serial() {
    let e = env(0.3, 1.0, 77);
    let e1 = env(0.3, 1.0, 1);
    let err = |g: &mut Box<Graph>, e: &Env| {
        g.note_on(60, 1.0);
        let (mut l, mut r) = (vec![0.0; 2048], vec![0.0; 2048]);
        let p = Render { env: e, th: &WARM, sr: SR, level: 1.0, voct: 0.0, rail: 1.0, ctrl_hz: 400.0, quality: 2 };
        g.render(&p, &mut l, &mut r);
        g.unit(0, 1).unwrap().pitch_error_cents().unwrap()
    };
    let patch = collections::build(1);
    let mut a = compile(&patch, 1, VOICE_BUDGET).unwrap();
    let _ = err(&mut a, &e1);
    a.reseed(77);
    let mut b = compile(&patch, 77, VOICE_BUDGET).unwrap();
    let (ea, eb) = (err(&mut a, &e), err(&mut b, &e));
    assert!((ea - eb).abs() < 1e-3, "{ea} against {eb}");
    let mut c = compile(&patch, 1, VOICE_BUDGET).unwrap();
    assert!((err(&mut c, &e) - eb).abs() > 0.05, "another serial is another unit");
}

#[test]
fn overload_steps_the_quality_down_after_three_bad_blocks_then_sheds_voices_and_climbs_back() {
    let mut o = Overload::new(2);
    assert!(!o.step(2, 1.5, 0.01) && !o.step(2, 1.5, 0.01));
    assert_eq!(o.q, 2, "two slow blocks are not yet an overload");
    assert!(!o.step(2, 0.5, 0.01), "a good block in between starts the count again");
    for _ in 0..2 {
        o.step(2, 1.5, 0.01);
    }
    assert_eq!(o.q, 2);
    assert!(!o.step(2, 1.5, 0.01));
    assert_eq!(o.q, 1, "three in a row: one level down");
    for _ in 0..3 {
        o.step(2, 1.5, 0.01);
    }
    assert_eq!(o.q, 0);
    let shed = (0..3).map(|_| o.step(2, 1.5, 0.01)).collect::<Vec<_>>();
    assert_eq!(shed, [false, false, true], "at ECO the next step sheds a voice");
    // between 70 % and 100 % of the budget nothing changes
    for _ in 0..500 {
        assert!(!o.step(2, 0.85, 0.01));
    }
    assert_eq!(o.q, 0);
    // two seconds under 70 % climb one level
    for _ in 0..170 {
        o.step(2, 0.5, 0.011);
    }
    assert_eq!(o.q, 0, "not yet");
    for _ in 0..20 {
        o.step(2, 0.5, 0.011);
    }
    assert_eq!(o.q, 1);
    for _ in 0..400 {
        o.step(2, 0.5, 0.011);
    }
    assert_eq!(o.q, 2, "back at the player's setting");
    for _ in 0..400 {
        o.step(1, 0.5, 0.011);
    }
    assert_eq!(o.q, 1, "never above the player's setting");
}

#[test]
fn the_engine_drops_quality_under_load_and_shows_it() {
    let sh = Shared::new();
    let mut e = Engine::new(SR);
    let mut buf = vec![0.0f32; 1024];
    sh.note_on(60, 100);
    e.fake_load = Some(2.0);
    for _ in 0..9 {
        e.process(&sh, &mut buf, 2, SR);
    }
    assert_eq!(sh.q_eff.load(std::sync::atomic::Ordering::Relaxed), 0, "ECO after nine slow blocks");
    assert!(sh.load.get() > 1.9, "the CPU lamp reads the load");
    e.fake_load = Some(0.1);
    for _ in 0..(2.3 * SR / 512.0) as usize {
        e.process(&sh, &mut buf, 2, SR);
    }
    assert_eq!(sh.q_eff.load(std::sync::atomic::Ordering::Relaxed), 1);
    for _ in 0..(2.3 * SR / 512.0) as usize {
        e.process(&sh, &mut buf, 2, SR);
    }
    assert_eq!(sh.q_eff.load(std::sync::atomic::Ordering::Relaxed), DEFAULT_QUALITY as u32, "and climbs back to HIGH");
    assert!(buf.iter().all(|v| v.is_finite()));
}

#[test]
fn every_collection_is_a_patch_that_compiles_and_names_what_its_role_controls_move() {
    assert_eq!(collections::count(), 39);
    assert_eq!(collections::NAMES.len(), collections::LESSONS.len());
    for i in 0..collections::count() {
        let p = collections::build(i);
        let n = p.nodes.len();
        assert!((4..=12).contains(&n), "{}: {n} blocks", collections::NAMES[i]);
        assert!(p.nodes.iter().any(|b| b.kind == Kind::Keys) && p.nodes.iter().any(|b| b.kind == Kind::Out), "{}", collections::NAMES[i]);
        let g = compile(&p, 1, VOICE_BUDGET).unwrap_or_else(|e| panic!("{}: {e}", collections::NAMES[i]));
        assert!(g.nv >= 1);
        let pinned = p.pins.iter().flatten().count();
        assert!(pinned >= 3, "{}: only {pinned} role controls are wired", collections::NAMES[i]);
        for (b, k) in p.pins.iter().flatten() {
            assert!(*b < n && *k < spec(p.nodes[*b].kind).knobs.len(), "{}: a role control points at a knob that does not exist", collections::NAMES[i]);
        }
        // sound for a worn and a new unit, no NaN
        for age in [0.0, 1.0] {
            let mut g = compile(&p, 3, VOICE_BUDGET).unwrap();
            g.note_on(57, 0.9);
            let e = env(age, 1.0, 3);
            let (mut l, mut r) = (vec![0.0; 4800], vec![0.0; 4800]);
            let pr = Render { env: &e, th: &WARM, sr: SR, level: 0.7, voct: 0.0, rail: 1.0, ctrl_hz: 400.0, quality: 2 };
            for _ in 0..4 {
                g.render(&pr, &mut l, &mut r);
            }
            assert!(l.iter().chain(r.iter()).all(|v| v.is_finite()), "{} at age {age}", collections::NAMES[i]);
        }
    }
}
