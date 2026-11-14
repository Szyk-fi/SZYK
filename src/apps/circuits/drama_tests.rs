//! M8: DRAMA mode. Each failure has its own test; every number is a measurement of the model on a desktop, never of a
//! real unit and never by ear.
use super::drama::*;
use super::engine::*;
use super::graph::{MAX_BLOCKS, PART_SLOTS};
use super::params::*;
use super::tests::{blocks, fresh};
use super::ui::*;
use crate::app::{App, Input, PresetSource};
use crate::apps::studio::tests::alloc_guard;

const SR: f32 = 48_000.0;

fn healthy() -> Scan {
    let p = |wear: f32, value: f32| Pick { block: 1, slot: 0, wear, value, esr: 0.3, key: 0.5 };
    Scan { cap: Some(p(0.2, 1e-6)), bjt: [Some(p(0.2, 0.0)), None], supply: Some(Pick { block: MAX_BLOCKS, slot: 0, wear: 0.5, value: 2.2e-3, esr: 0.3, key: 0.0 }) }
}

/// Runs `secs` of `input` through the failures in chunks of `chunk` frames.
fn run(d: &mut Drama, scan: &Scan, serial: u32, t: f32, secs: f32, chunk: usize, mut input: impl FnMut(usize) -> f32) -> Vec<f32> {
    let n = (secs * SR) as usize;
    let mut out = Vec::with_capacity(n);
    let mut i = 0;
    while i < n {
        let m = chunk.min(n - i);
        let mut l: Vec<f32> = (i..i + m).map(&mut input).collect();
        let mut r = l.clone();
        d.process(scan, serial, t, SR, &mut l, &mut r);
        out.extend(l);
        i += m;
    }
    out
}

fn sine(hz: f32, a: f32) -> impl Fn(usize) -> f32 {
    move |n| a * (std::f32::consts::TAU * hz * n as f32 / SR).sin()
}

/// Amplitude of the component at `hz` (Hann-windowed correlation).
fn amp(x: &[f32], hz: f32) -> f32 {
    let (mut re, mut im, mut w) = (0.0f64, 0.0f64, 0.0f64);
    let n = x.len() as f64;
    for (i, v) in x.iter().enumerate() {
        let win = 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / n).cos();
        let ph = std::f64::consts::TAU * hz as f64 * i as f64 / SR as f64;
        re += win * *v as f64 * ph.cos();
        im += win * *v as f64 * ph.sin();
        w += win;
    }
    (2.0 * (re * re + im * im).sqrt() / w) as f32
}
fn db(x: f32) -> f32 {
    20.0 * x.max(1e-12).log10()
}
fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0f32, |m, v| m.max(v.abs()))
}

#[test]
fn a_lifted_capacitor_squeals_at_the_loop_frequency_and_a_new_one_does_not() {
    let mut lifted = healthy();
    lifted.cap = Some(Pick { block: 2, slot: 1, wear: 1.0, value: 1e-6, esr: 0.1, key: 0.1 });
    let f = squeal_hz(1e-6);
    assert!((f - 5033.0).abs() < 5.0, "{f}");
    let x = run(&mut Drama::new(), &lifted, 3, 25.0, 2.0, 512, sine(440.0, 0.3));
    let x = &x[SR as usize / 2..];
    let best = (0..=40).map(|k| f * (0.8 + 0.01 * k as f32)).map(|h| (h, amp(x, h))).fold((0.0, 0.0), |m, v| if v.1 > m.1 { v } else { m });
    assert!((best.0 / f - 1.0).abs() < 0.1, "peak at {} Hz, the loop model says {f}", best.0);
    assert!(db(best.1) > -30.0, "{} dBFS", db(best.1));
    // the cap replaced (wear 0): nothing there
    lifted.cap.as_mut().unwrap().wear = 0.0;
    let y = run(&mut Drama::new(), &lifted, 3, 25.0, 2.0, 512, sine(440.0, 0.3));
    assert!(db(amp(&y[SR as usize / 2..], f)) < -80.0, "{} dBFS", db(amp(&y[SR as usize / 2..], f)));
    // below wear 0.9 it is silent, and the severity ramps up to 1
    for (w, lo, hi) in [(0.89f32, 0.0f32, 1e-6f32), (0.95, 0.35, 0.65), (1.0, 0.95, 1.05)] {
        lifted.cap.as_mut().unwrap().wear = w;
        let y = run(&mut Drama::new(), &lifted, 3, 25.0, 1.5, 512, sine(440.0, 0.3));
        let ratio = amp(&y[SR as usize / 2..], f) / best.1;
        assert!(ratio >= lo && ratio <= hi, "wear {w}: {ratio} of the full squeal");
    }
    // and it follows the note: nothing playing, nothing heard
    lifted.cap.as_mut().unwrap().wear = 1.0;
    let q = run(&mut Drama::new(), &lifted, 3, 25.0, 1.0, 512, |_| 0.0);
    assert!(peak(&q) < 1e-6, "squeal with no note: {}", peak(&q));
}

#[test]
fn a_spent_reservoir_hums_at_twice_the_mains_with_strong_harmonics_and_a_recap_removes_it() {
    let mut s = healthy();
    s.supply = Some(Pick { block: MAX_BLOCKS, slot: 0, wear: 1.0, value: 2.2e-3, esr: 0.3, key: 0.0 });
    let mut d = Drama::new();
    let x = run(&mut d, &s, 3, 25.0, 3.0, 512, |_| 0.0);
    let x = &x[SR as usize..];
    let (pp, _, _) = hum_pp(&s.supply.unwrap(), 1.0);
    let model = pp / super::graph::OUT_VOLTS;
    let got = x.iter().cloned().fold(f32::MIN, f32::max) - x.iter().cloned().fold(f32::MAX, f32::min);
    assert!((db(got) - db(model)).abs() < 3.0, "ripple {got} against the model {model}");
    let (h1, h2) = (amp(x, 100.0), amp(x, 200.0));
    assert!(db(h1) > db(model) - 20.0 && db(h1) - db(h2) < 6.0, "h1 {} dB, h2 {} dB", db(h1), db(h2));
    // recapped: wear 0 removes it entirely (at least 20 dB)
    s.supply.as_mut().unwrap().wear = 0.0;
    let y = run(&mut Drama::new(), &s, 3, 25.0, 3.0, 512, |_| 0.0);
    assert!(db(amp(&y[SR as usize..], 100.0)) < db(h1) - 20.0);
    // the severity ramps: wear 0.95 is half the failure
    s.supply.as_mut().unwrap().wear = 0.95;
    let z = run(&mut Drama::new(), &s, 3, 25.0, 3.0, 512, |_| 0.0);
    let r = amp(&z[SR as usize..], 100.0) / h1;
    assert!(r > 0.2 && r < 0.9, "{r}");
}

#[test]
fn a_drifting_transistor_wanders_inside_a_hundred_cents_and_repeats_exactly_for_one_serial() {
    let mut s = healthy();
    s.bjt[0] = Some(Pick { block: 1, slot: 2, wear: 1.0, value: 0.0, esr: 0.0, key: 0.9 });
    let walk = |s: &Scan, serial: u32, chunk: usize| {
        let mut d = Drama::new();
        let mut at = Vec::new();
        let mut done = 0usize;
        while done < 120 * 48_000 {
            let mut l = vec![0.0f32; chunk];
            let mut r = l.clone();
            d.process(s, serial, 25.0, SR, &mut l, &mut r);
            done += chunk;
            if done % 48_000 == 0 {
                at.push(d.cents);
            }
            assert!(d.cents.is_finite() && d.cents.abs() <= DRIFT_CENTS + 1e-3, "{}", d.cents);
        }
        at
    };
    let a = walk(&s, 4, 500);
    assert_eq!(a, walk(&s, 4, 1000), "the walk does not depend on the buffer size");
    assert_eq!(a, walk(&s, 4, 500), "and repeats exactly for the same serial");
    assert_ne!(a, walk(&s, 6, 500), "another serial wanders another way");
    assert!(a.iter().any(|c| c.abs() > 10.0), "it does wander: {:?}", &a[..10]);
    // an odd serial sends that transistor into runaway instead: no drift
    assert!(walk(&s, 5, 500).iter().all(|c| *c == 0.0));
    // at wear 0.89 it does nothing, at 0.95 it is limited to half the range
    s.bjt[0].as_mut().unwrap().wear = 0.89;
    assert!(walk(&s, 4, 500).iter().all(|c| *c == 0.0));
    s.bjt[0].as_mut().unwrap().wear = 0.95;
    assert!(walk(&s, 4, 500).iter().all(|c| c.abs() <= 0.5 * DRIFT_CENTS + 1e-3));
}

#[test]
fn thermal_runaway_starts_when_serial_and_temperature_say_collapses_to_the_ceiling_and_a_reset_restores_the_sound() {
    let mut s = healthy();
    s.bjt[0] = Some(Pick { block: 1, slot: 2, wear: 1.0, value: 0.0, esr: 0.0, key: 0.9 });
    let onset = |serial: u32, t: f32| {
        let mut d = Drama::new();
        for k in 0..4000 {
            let mut l = vec![0.0f32; 480];
            let mut r = l.clone();
            d.process(&s, serial, t, SR, &mut l, &mut r);
            if d.rel_current >= 2.0 {
                return k as f32 * 0.01;
            }
        }
        f32::INFINITY
    };
    let (a, b) = (onset(5, 25.0), onset(5, 25.0));
    assert!(a.is_finite() && a == b, "the same serial and room start at the same moment: {a} {b}");
    assert!(onset(5, 40.0) < a, "a hot room starts it sooner: {} against {a}", onset(5, 40.0));
    let early = |serial: u32| {
        let mut d = Drama::new();
        for _ in 0..60 {
            let mut l = vec![0.0f32; 480];
            let mut r = l.clone();
            d.process(&s, serial, 25.0, SR, &mut l, &mut r);
        }
        d.rel_current
    };
    assert!(early(7) != early(5) || early(9) != early(5), "another unit heats at another rate");
    // forty seconds of a held note
    let mut d = Drama::new();
    let x = run(&mut d, &s, 5, 25.0, 40.0, 512, sine(220.0, 0.2));
    assert!(x.iter().all(|v| v.is_finite()) && peak(&x) <= CEILING + 1e-4, "{}", peak(&x));
    let sec = |k: usize| peak(&x[k * 48_000..(k + 1) * 48_000]);
    let first = peak(&x[..4800]);
    assert!(first < 0.25 && sec(35) > 0.9 * CEILING, "swells from {} to {}", first, sec(35));
    assert!(sec(39) <= sec(34) * 1.0001 + 1e-4, "holds at the ceiling without growing: {} then {}", sec(34), sec(39));
    // SAFE RESET: the output fades in 50 ms, the failure is cleared (the screen has put the part at wear 0)
    d.begin_reset();
    let healthy_scan = healthy();
    let mut l: Vec<f32> = (0..SR as usize).map(sine(220.0, 0.2)).collect();
    let src = l.clone();
    let mut r = l.clone();
    let st = d.process(&healthy_scan, 5, 25.0, SR, &mut l, &mut r);
    assert!(st.cleared);
    let first_zero = (0..l.len()).find(|i| src[*i].abs() > 0.05 && l[*i].abs() < 1e-3 * src[*i].abs().max(1.0)).expect("the output reaches silence");
    let ms = first_zero as f32 / SR * 1000.0;
    assert!((45.0..=55.0).contains(&ms), "faded out in {ms} ms");
    let tail = (SR as usize / 2)..l.len();
    let err = tail.map(|i| (l[i] - src[i]).abs()).fold(0.0f32, f32::max);
    assert!(err < 1e-3, "half a second after the reset the sound is the plain one again: {err}");
}

#[test]
fn the_limiter_holds_every_failure_at_minus_three_dbfs_and_never_gives_nan() {
    let mut s = healthy();
    s.cap = Some(Pick { block: 2, slot: 1, wear: 1.0, value: 1e-7, esr: 0.1, key: 0.1 });
    s.bjt = [Some(Pick { block: 1, slot: 2, wear: 1.0, value: 0.0, esr: 0.0, key: 0.9 }), Some(Pick { block: 3, slot: 1, wear: 1.0, value: 0.0, esr: 0.0, key: 0.4 })];
    s.supply = Some(Pick { block: MAX_BLOCKS, slot: 0, wear: 1.0, value: 1e-4, esr: 3.0, key: 0.0 });
    let mut seed = 0x1234_5678u32;
    let noise = move |n: usize| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        match n % 977 {
            0 => f32::NAN,
            1 => f32::INFINITY,
            _ => (seed >> 8) as f32 / (1u32 << 24) as f32 * 4.0 - 2.0,
        }
    };
    let mut d = Drama::new();
    let x = run(&mut d, &s, 6, 45.0, 20.0, 512, noise);
    assert!(x.iter().all(|v| v.is_finite()), "NaN or infinity got through");
    assert!(peak(&x) <= CEILING + 1e-5, "{} against the ceiling {CEILING}", peak(&x));
    assert!((db(CEILING) + 3.0).abs() < 0.01);
    assert!((limit(0.3) - 0.3).abs() < 1e-9 && limit(-0.3) == -0.3, "untouched under the knee");
    assert!(limit(100.0) <= CEILING && limit(-100.0) >= -CEILING);
}

#[test]
fn the_failures_cost_under_five_percent_of_a_core() {
    let mut s = healthy();
    s.cap = Some(Pick { block: 2, slot: 1, wear: 1.0, value: 1e-6, esr: 0.1, key: 0.1 });
    s.bjt = [Some(Pick { block: 1, slot: 2, wear: 1.0, value: 0.0, esr: 0.0, key: 0.9 }), Some(Pick { block: 3, slot: 1, wear: 1.0, value: 0.0, esr: 0.0, key: 0.4 })];
    s.supply = Some(Pick { block: MAX_BLOCKS, slot: 0, wear: 1.0, value: 2.2e-3, esr: 0.3, key: 0.0 });
    let mut d = Drama::new();
    let mut l = vec![0.2f32; 512];
    let mut r = l.clone();
    let t = std::time::Instant::now();
    for _ in 0..(10.0 * SR / 512.0) as usize {
        d.process(&s, 6, 30.0, SR, &mut l, &mut r);
        l.fill(0.2);
        r.fill(0.2);
    }
    let spent = t.elapsed().as_secs_f32() / 10.0;
    eprintln!("DRAMA costs {:.2} % of one core on this machine", spent * 100.0);
    assert!(spent < 0.05, "{} of real time", spent);
}

// ---- the app: the toggle, the reset, what a preset does, and that OFF is silent ----

fn fail_everything(a: &super::CircuitsApp) {
    let n = a.ui.patch.nodes.len();
    for b in 0..n {
        for p in 0..PART_SLOTS {
            a.sh.set_part_wear(b, p, Some(1.0));
        }
    }
    a.sh.set_part_wear(MAX_BLOCKS, 0, Some(1.0));
}

fn play(a: &mut super::CircuitsApp, secs: f32) -> Vec<f32> {
    let mut p = a.audio_processor().unwrap();
    let mut input = Input::default();
    input.midi_keys.0[69] = 100;
    a.tick(&input);
    blocks(p.as_mut(), (secs * SR / 512.0) as usize)
}

#[test]
fn drama_is_off_in_a_fresh_app_and_after_every_preset_load_and_silent_while_it_is_off() {
    let mut a = fresh();
    assert!(!a.sh.drama_on(), "off in a fresh app");
    a.set_patch_dir(std::env::temp_dir().join(format!("circuits-drama-{}", std::process::id())));
    // turn it on, load any preset of any kind: off
    for idx in [0usize, 5, 40, 60, 100] {
        a.sh.set_drama(true);
        assert!(a.presets().unwrap().load(idx));
        assert!(!a.sh.drama_on(), "preset {idx} left DRAMA on");
    }
    a.sh.set_drama(true);
    a.presets().unwrap().init();
    assert!(!a.sh.drama_on(), "INIT leaves it off");
    // RANDOM and MUTATE do not touch it either way
    a.sh.set_drama(true);
    a.presets().unwrap().randomize(9);
    a.presets().unwrap().mutate(11);
    assert!(a.sh.drama_on());
    a.sh.set_drama(false);
    a.presets().unwrap().randomize(9);
    assert!(!a.sh.drama_on());
    // the saved state of a copy of the app never carries it
    assert!(a.instance_params().iter().all(|p| !p.label.to_lowercase().contains("drama")));
    // OFF: a unit with every part at wear 1 has no hum and no squeal, and is not limited
    let mut off = fresh();
    off.presets().unwrap().load(0);
    fail_everything(&off);
    let x = play(&mut off, 3.0);
    let (h1, sq) = (amp(&x[48_000..], 100.0), amp(&x[48_000..], 5033.0));
    assert!(db(h1) < -60.0 && db(sq) < -60.0, "DRAMA off: hum {} dBFS, squeal {} dBFS", db(h1), db(sq));
    // ON with the same parts: the reservoir hums at the model's level (within the supply's wear)
    let mut on = fresh();
    on.presets().unwrap().load(0);
    on.sh.set_drama(true);
    fail_everything(&on);
    let y = play(&mut on, 3.0);
    assert!(db(amp(&y[48_000..], 100.0)) > -45.0, "DRAMA on: hum {} dBFS", db(amp(&y[48_000..], 100.0)));
    assert!(peak(&y) <= CEILING + 1e-4 && y.iter().all(|v| v.is_finite()));
}

#[test]
fn a_healthy_unit_sounds_the_same_with_drama_on_and_off() {
    let mut a = fresh();
    let mut b = fresh();
    b.sh.set_drama(true);
    let (x, y) = (play(&mut a, 2.0), play(&mut b, 2.0));
    assert!(peak(&x) > 0.05 && peak(&x) < 0.5, "a plain unit stays under the knee: {}", peak(&x));
    assert_eq!(x, y, "no part is worn, so nothing fails and the limiter is not reached");
}

#[test]
fn safe_reset_puts_the_failed_parts_at_wear_zero_and_leaves_age_temp_serial_and_the_patch_alone() {
    let mut a = fresh();
    a.sh.set(P_AGE, 1.0);
    a.sh.set(P_TEMP, 0.8);
    a.sh.set(P_SERIAL, 0.3);
    a.sh.set_drama(true);
    let patch_len = a.ui.patch.nodes.len();
    let mut p = a.audio_processor().unwrap();
    let mut input = Input::default();
    input.midi_keys.0[69] = 100;
    a.tick(&input);
    let x = blocks(p.as_mut(), (2.0 * SR / 512.0) as usize);
    // at AGE 1 the supply's electrolytic is at wear 1: the hum is there
    assert!(db(amp(&x[24_000..], 100.0)) > -45.0, "{}", db(amp(&x[24_000..], 100.0)));
    assert!(a.sh.failed.iter().any(|f| f.load(std::sync::atomic::Ordering::Relaxed) != NO_PIN), "the screen can see what failed");
    let (age, temp, serial) = (a.sh.n(P_AGE), a.sh.n(P_TEMP), a.sh.n(P_SERIAL));
    Ui::safe_reset(&a.sh);
    assert_eq!(a.sh.part_wear(MAX_BLOCKS, 0), Some(0.0), "recapped");
    assert_eq!((a.sh.n(P_AGE), a.sh.n(P_TEMP), a.sh.n(P_SERIAL)), (age, temp, serial));
    assert_eq!(a.ui.patch.nodes.len(), patch_len);
    assert!(a.sh.drama_on(), "SAFE RESET is not an off switch");
    // the audio side fades, clears and restarts: a second later the hum is gone
    let _ = blocks(p.as_mut(), (0.5 * SR / 512.0) as usize);
    let y = blocks(p.as_mut(), (1.0 * SR / 512.0) as usize);
    assert!(db(amp(&y, 100.0)) < -60.0, "after the recap: {} dBFS", db(amp(&y, 100.0)));
}

#[test]
fn the_env_page_has_a_drama_toggle_and_a_safe_reset_at_least_48_px_and_the_keys_reach_them() {
    use super::ui::Hit;
    let zs = build(Page::Env);
    let find = |h: Hit| zs.iter().find(|(k, _)| *k == h).map(|(_, r)| *r).unwrap_or_else(|| panic!("{h:?} is not on the ENV page"));
    for h in [Hit::Drama, Hit::SafeReset] {
        let r = find(h);
        assert!(r.w >= 48 && r.h >= 48, "{h:?} is {}x{}", r.w, r.h);
    }
    let mut a = fresh();
    a.ui.page = Page::Env;
    let tap = |a: &mut super::CircuitsApp, h: Hit| {
        let r = find(h);
        a.ui.down(&a.sh, (r.x + r.w / 2) as f32, (r.y + r.h / 2) as f32);
        a.ui.up(&a.sh);
    };
    tap(&mut a, Hit::Drama);
    assert!(a.sh.drama_on(), "one tap turns it on");
    tap(&mut a, Hit::Drama);
    assert!(!a.sh.drama_on(), "and the next turns it off");
    a.sh.set_drama(true);
    tap(&mut a, Hit::SafeReset);
    assert!(a.sh.drama_on());
    assert_eq!(a.sh.drama_reset.load(std::sync::atomic::Ordering::Relaxed), 1, "the reset is asked for");
    // L1 + R1 + a K2 click on any page
    a.sh.drama_reset.store(0, std::sync::atomic::Ordering::Relaxed);
    let mut i = Input::default();
    i.shoulders = [true, true];
    i.knob2_press = true;
    a.tick(&i);
    assert_eq!(a.sh.drama_reset.load(std::sync::atomic::Ordering::Relaxed), 1, "the keys ask for it too");
}

#[test]
fn the_audio_path_never_allocates_with_drama_on_and_every_failure_forced() {
    let mut a = fresh();
    let sh = a.shared();
    sh.set_drama(true);
    fail_everything(&a);
    let mut p = a.audio_processor().unwrap();
    let mut buf = vec![0.0f32; 1024];
    let mut total = 0;
    for blk in 0..300 {
        if blk % 20 == 0 {
            sh.note_on(36 + (blk / 20) as u8 * 3, 90);
        }
        if blk == 150 {
            Ui::safe_reset(&sh);
        }
        buf.fill(0.0);
        let ((), c) = alloc_guard::count(|| p.process(&mut buf, 2, SR));
        total += c;
        assert!(buf.iter().all(|v| v.is_finite()));
    }
    assert_eq!(total, 0, "{total} allocator calls on the audio path with DRAMA on");
}
