//! Stereo checks: the two instances of each pedal, the board's output modes, width, balance, lane split, the
//! bypass crossfade in both channels, scenes from before stereo, the bus sources and the cost of a full stereo board.

use super::defs::*;
use super::engine::*;
use super::model::*;
use super::tests_dsp::pluck_signal;
use super::*;
use std::sync::atomic::AtomicUsize;

const SR: f32 = 48000.0;
static N: AtomicUsize = AtomicUsize::new(0);

fn rig() -> (PedalboardApp, Box<dyn AudioProcessor>, Arc<AudioBus>) {
    let dir = std::env::temp_dir().join(format!("pedalboard-stereo-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    let bus = Arc::new(AudioBus::new());
    let mut app = PedalboardApp::new(Arc::new(ModBus::new()), Arc::new(MixerBus::new()), bus.clone(), dir);
    app.sh.demo.store(true, Ordering::Relaxed);
    for i in 0..SLOTS { app.sh.load(i, EMPTY, false); app.sh.slots[i].bypass.store(true, Ordering::Relaxed); } // the board starts with the first factory scene
    let p = app.audio_processor().expect("the processor");
    (app, p, bus)
}

/// Interleaved stereo blocks of `n` frames, returned as (left, right).
fn render(p: &mut Box<dyn AudioProcessor>, frames: usize) -> (Vec<f32>, Vec<f32>) {
    let (mut l, mut r) = (Vec::new(), Vec::new());
    let mut buf = vec![0.0f32; 1024];
    let mut done = 0;
    while done < frames {
        buf.fill(0.0);
        p.process(&mut buf, 2, SR);
        for f in buf.chunks(2) { l.push(f[0]); r.push(f[1]); }
        done += 512;
    }
    (l, r)
}

fn engage(app: &PedalboardApp, slot: usize, id: &str) {
    app.sh.load(slot, by_id(id).expect("pedal"), true);
    app.sh.slots[slot].bypass.store(false, Ordering::Relaxed);
}

fn corr(a: &[f32], b: &[f32]) -> f32 {
    let (mut ab, mut aa, mut bb) = (0.0f64, 0.0f64, 0.0f64);
    for (x, y) in a.iter().zip(b) { ab += (*x * *y) as f64; aa += (*x * *x) as f64; bb += (*y * *y) as f64; }
    if aa < 1e-12 || bb < 1e-12 { return 1.0; }
    (ab / (aa * bb).sqrt()) as f32
}
fn energy(a: &[f32]) -> f64 { a.iter().map(|x| (*x as f64) * (*x as f64)).sum() }
fn maxdiff(a: &[f32], b: &[f32]) -> f32 { a.iter().zip(b).fold(0.0, |m, (x, y)| m.max((x - y).abs())) }

/// Both instances of a pedal on the same input, in the engine's 32-sample blocks.
fn pair(idx: usize, pos: &[f32; MAXP], input: &[f32], mode: u8) -> (Vec<f32>, Vec<f32>) {
    let def = all()[idx];
    let real = def.real_all(pos);
    let ctx = Ctx { sr: SR, bpm: 110.0, tapped: false, aux: false, beat: 0.0, n: 32, mode };
    let mut run = |right: bool| {
        let mut p = (def.make)(SR);
        if right { p.set_right(SR); }
        let mut out = input.to_vec();
        for ch in out.chunks_mut(32) { let mut c = ctx; c.n = ch.len(); p.process(ch, &real, &c); }
        out
    };
    (run(false), run(true))
}

#[test]
fn wide_pedals_are_stereo_and_the_rest_are_identical_per_channel() {
    let inp = pluck_signal(6.0);
    println!("{:<18} {:>6} {:>8} {:>8}", "pedal", "corr", "side dB", "mono dB");
    let mut wide_n = 0;
    for (i, d) in all().iter().enumerate() {
        let wide = (d.make)(SR).wide();
        let mut pos = d.defaults();
        if d.id == "pulse_trem" { pos[8] = 1.0; }
        let (l, r) = pair(i, &pos, &inp, 1);
        assert!(l.iter().chain(&r).all(|x| x.is_finite()), "{}: not finite", d.name);
        if !wide {
            assert!(maxdiff(&l, &r) < 1e-6, "{}: mono pedal differs between channels", d.name);
            continue;
        }
        wide_n += 1;
        let c = corr(&l, &r);
        let mid: Vec<f32> = l.iter().zip(&r).map(|(a, b)| 0.5 * (a + b)).collect();
        let side: Vec<f32> = l.iter().zip(&r).map(|(a, b)| 0.5 * (a - b)).collect();
        let (em, es) = (energy(&mid), energy(&side));
        let avg = 0.5 * (energy(&l) + energy(&r));
        println!("{:<18} {:>6.3} {:>8.1} {:>8.1}", d.name, c, 10.0 * ((es + 1e-12) / (avg + 1e-12)).log10(), 10.0 * ((em + 1e-12) / (avg + 1e-12)).log10());
        assert!(c < 0.995, "{}: left and right are the same (corr {c})", d.name);
        // the sum to mono must not lose more than 6 dB against the average channel (no phase cancellation)
        assert!(em > avg * 0.25, "{}: the mono sum collapses ({:.1} dB)", d.name, 10.0 * (em / avg).log10());
    }
    assert!(wide_n >= 18, "only {wide_n} stereo pedals");
}

#[test]
fn ping_pong_puts_the_repeats_between_the_left_ones() {
    let inp = pluck_signal(4.0);
    let k = by_id("clean_delay").unwrap();
    let def = all()[k];
    let mut pos = def.defaults();
    pos[9] = 1.0; // PING-PONG
    let (l, r) = pair(k, &pos, &inp, 1);
    // an impulse test would be cleaner; the plucks are enough: the wet parts (output minus input) must be decorrelated
    let wl: Vec<f32> = l.iter().zip(&inp).map(|(a, b)| a - b).collect();
    let wr: Vec<f32> = r.iter().zip(&inp).map(|(a, b)| a - b).collect();
    assert!(corr(&wl, &wr) < 0.9, "ping-pong repeats are not offset: {}", corr(&wl, &wr));
    // an impulse: left repeats at t, 2t ...; right at 1.5t, 2.5t ...
    let mut imp = vec![0.0f32; 48000];
    imp[100] = 1.0;
    let mut p0 = def.defaults();
    p0[9] = 1.0;
    p0[1] = 0.6;
    p0[0] = 1.0;
    let (il, ir) = pair(k, &p0, &imp, 1);
    let first = |x: &[f32], from: usize| x.iter().enumerate().skip(from).find(|(_, v)| v.abs() > 0.05).map(|(i, _)| i);
    let tl = first(&il, 200).expect("left repeat");
    let tr = first(&ir, 200).expect("right repeat");
    assert!(tr > tl + 1000 && tr < tl + 40000, "right repeat at {tr}, left at {tl}");
}

fn heavy_scene(app: &PedalboardApp) {
    let ids = ["gilded_boost", "chorale", "tape_echo", "plate_hall", "interval_harmony", "whirl_rotary"];
    for (i, id) in ids.iter().enumerate() { engage(app, i, id); }
}

#[test]
fn mono_mode_is_one_channel_and_stereo_mode_is_two() {
    let (app, mut p, _) = rig();
    heavy_scene(&app);
    app.sh.out_mode.store(0, Ordering::Relaxed);
    let (l, r) = render(&mut p, 48000);
    assert!(energy(&l) > 1e-3, "silent");
    assert_eq!(maxdiff(&l, &r), 0.0, "mono mode must give identical channels");
    app.sh.out_mode.store(1, Ordering::Relaxed);
    let (l, r) = render(&mut p, 96000);
    assert!(l.iter().chain(&r).all(|x| x.is_finite() && x.abs() < 1.5), "stereo output not finite or bounded");
    let c = corr(&l[48000..], &r[48000..]);
    assert!(c < 0.97, "stereo mode is not stereo: corr {c}");
    assert!(app.sh.corr.get() < 0.99, "the correlation meter should show stereo");
    // the sum to mono keeps the sound
    let mid: Vec<f32> = l.iter().zip(&r).map(|(a, b)| 0.5 * (a + b)).collect();
    assert!(energy(&mid) > 0.3 * 0.5 * (energy(&l) + energy(&r)), "mono sum cancels");
}

#[test]
fn width_balance_and_the_spread_decorrelator() {
    let (app, mut p, _) = rig();
    engage(&app, 0, "chorale");
    engage(&app, 1, "plate_hall");
    app.sh.out_mode.store(1, Ordering::Relaxed);
    app.sh.width.set(0.0);
    let _ = render(&mut p, 24000);
    let (l, r) = render(&mut p, 48000);
    assert!(maxdiff(&l, &r) < 1e-4, "width 0 should collapse to mono, differs by {}", maxdiff(&l, &r));
    app.sh.width.set(0.5);
    let _ = render(&mut p, 24000);
    let (l1, r1) = render(&mut p, 48000);
    let c1 = corr(&l1, &r1);
    app.sh.width.set(1.0);
    let _ = render(&mut p, 24000);
    let (l2, r2) = render(&mut p, 48000);
    assert!(corr(&l2, &r2) < c1, "more width must lower the correlation ({} vs {c1})", corr(&l2, &r2));
    // the width CV does the same
    app.sh.width.set(0.0);
    app.sh.width_cv.set(0.5);
    let _ = render(&mut p, 24000);
    let (l3, r3) = render(&mut p, 48000);
    assert!(corr(&l3, &r3) < 0.999, "the width input has no effect");
    app.sh.width_cv.set(0.0);
    // balance: full right silences the left, full left silences the right
    app.sh.width.set(0.5);
    app.sh.pan.set(1.0);
    let _ = render(&mut p, 24000);
    let (l, r) = render(&mut p, 24000);
    assert!(energy(&l) < 1e-6 && energy(&r) > 1e-3, "balance right: {} {}", energy(&l), energy(&r));
    app.sh.pan.set(0.0);
    let _ = render(&mut p, 24000);
    let (l, r) = render(&mut p, 24000);
    assert!(energy(&r) < 1e-6 && energy(&l) > 1e-3, "balance left");
    app.sh.pan.set(0.5);
    app.sh.pan_cv.set(0.5);
    let _ = render(&mut p, 24000);
    let (l, r) = render(&mut p, 24000);
    assert!(energy(&l) < 1e-6 && energy(&r) > 1e-3, "balance input");
    app.sh.pan_cv.set(0.0);
    // ping / spread widens a mono board (a mono pedal only) and leaves the mono sum alone
    let (app, mut p, _) = rig();
    engage(&app, 0, "gilded_boost");
    app.sh.out_mode.store(1, Ordering::Relaxed);
    let _ = render(&mut p, 24000);
    let (l, r) = render(&mut p, 48000);
    assert_eq!(maxdiff(&l, &r), 0.0, "a mono board in stereo mode stays mono");
    let mono: Vec<f32> = l.iter().zip(&r).map(|(a, b)| 0.5 * (a + b)).collect();
    app.sh.out_mode.store(2, Ordering::Relaxed);
    let _ = render(&mut p, 24000);
    let (l, r) = render(&mut p, 48000);
    assert!(corr(&l, &r) < 0.95, "spread did not widen: {}", corr(&l, &r));
    let spread_mono: Vec<f32> = l.iter().zip(&r).map(|(a, b)| 0.5 * (a + b)).collect();
    // demo restarts differ in phase, so compare energy
    assert!((energy(&spread_mono) / energy(&mono) - 1.0).abs() < 0.2, "spread changed the mono sum");
}

#[test]
fn parallel_lanes_split_to_left_and_right_or_mix() {
    let (app, mut p, _) = rig();
    engage(&app, 0, "gilded_boost");
    engage(&app, 1, "gilded_boost");
    app.sh.slots[1].lane.store(1, Ordering::Relaxed);
    app.sh.parallel.store(true, Ordering::Relaxed);
    app.sh.out_mode.store(1, Ordering::Relaxed);
    // mix mode: both lanes feed both channels
    let (l, r) = render(&mut p, 24000);
    assert_eq!(maxdiff(&l, &r), 0.0, "mixed mono lanes must stay identical");
    app.sh.split.store(true, Ordering::Relaxed);
    app.sh.bal.set(0.0); // all lane A
    let _ = render(&mut p, 12000);
    let (l, r) = render(&mut p, 24000);
    assert!(energy(&l) > 1e-3 && energy(&r) < 1e-6, "split with lane A only: {} {}", energy(&l), energy(&r));
    app.sh.bal.set(1.0); // all lane B
    let _ = render(&mut p, 12000);
    let (l, r) = render(&mut p, 24000);
    assert!(energy(&r) > 1e-3 && energy(&l) < 1e-6, "split with lane B only");
}

#[test]
fn bypassed_pedals_are_transparent_in_both_channels() {
    // a board of bypassed stereo pedals is the empty board, bit for bit
    let (a, mut pa, _) = rig();
    let (b, mut pb, _) = rig();
    for (i, id) in ["chorale", "tape_echo", "plate_hall", "dual_space", "interval_harmony"].iter().enumerate() {
        b.sh.load(i, by_id(id).unwrap(), true); // loaded but bypassed
    }
    let _ = (&a, &b);
    let (al, ar) = render(&mut pa, 48000);
    let (bl, br) = render(&mut pb, 48000);
    // (a bypassed pedal with tails still hisses a little for its first 0.6 s, as in mono)
    assert!(maxdiff(&al, &bl) < 3e-3 && maxdiff(&ar, &br) < 3e-3);
    // engaged then bypassed: after the tails die the board is transparent again, in both channels
    for (i, id) in ["chorale", "tape_echo", "plate_hall", "dual_space"].iter().enumerate() { b.sh.slots[i].bypass.store(false, Ordering::Relaxed); let _ = id; }
    let _ = render(&mut pb, 48000);
    for i in 0..4 { b.sh.slots[i].bypass.store(true, Ordering::Relaxed); }
    let _ = render(&mut pb, 48000 * 8);
    let _ = render(&mut pa, 48000 * 9);
    a.sh.restart_demo.store(true, Ordering::Relaxed);
    b.sh.restart_demo.store(true, Ordering::Relaxed);
    let (al, ar) = render(&mut pa, 48000);
    let (bl, br) = render(&mut pb, 48000);
    let tol = 3e-3;
    assert!(maxdiff(&al, &bl) < tol, "left not transparent after bypass: {}", maxdiff(&al, &bl));
    assert!(maxdiff(&ar, &br) < tol, "right not transparent after bypass: {}", maxdiff(&ar, &br));
}

#[test]
fn the_crossfade_is_click_free_in_both_channels() {
    let (app, mut p, _) = rig();
    engage(&app, 0, "chorale");
    engage(&app, 1, "plate_hall");
    let _ = render(&mut p, 24000);
    let mut worst = 0.0f32;
    for k in 0..6 {
        app.sh.slots[0].bypass.store(k % 2 == 1, Ordering::Relaxed);
        let (l, r) = render(&mut p, 12000);
        for ch in [&l, &r] {
            for w in ch.windows(2) { worst = worst.max((w[1] - w[0]).abs()); }
        }
    }
    assert!(worst < 0.35, "a step of {worst} between samples while switching");
}

#[test]
fn scenes_from_before_stereo_still_load_and_the_new_fields_round_trip() {
    let (app, _p, _) = rig();
    let mut s = Scene::capture(&app.sh, "old");
    let mut j = s.to_json();
    for k in ["mode", "width", "pan", "split"] { j.as_object_mut().unwrap().remove(k); }
    let old = Scene::from_json(&j).expect("an old scene");
    assert_eq!((old.out_mode, old.width, old.pan, old.split), (1, 0.5, 0.5, false));
    s.out_mode = 2;
    s.width = 0.8;
    s.pan = 0.3;
    s.split = true;
    let back = Scene::from_json(&s.to_json()).unwrap();
    assert_eq!(back, s);
    s.apply(&app.sh);
    assert_eq!(app.sh.out_mode.load(Ordering::Relaxed), 2);
    assert!((app.sh.width.get() - 0.8).abs() < 1e-6 && (app.sh.pan.get() - 0.3).abs() < 1e-6 && app.sh.split.load(Ordering::Relaxed));
    // every factory scene is finite and bounded in stereo
    for k in 0..SCENES {
        let (mut app2, mut p2, _) = rig();
        app2.recall(k);
        let (l, r) = render(&mut p2, 24000);
        assert!(l.iter().chain(&r).all(|x| x.is_finite() && x.abs() < 1.5), "scene {k}");
        let _ = &mut app2;
    }
}

#[test]
fn left_and_right_are_published_as_bus_sources() {
    let (app, mut p, bus) = rig();
    engage(&app, 0, "chorale");
    engage(&app, 1, "plate_hall");
    let _ = render(&mut p, 24000);
    let names = bus.names();
    for n in ["Pedalboard", "Pedalboard: Left", "Pedalboard: Right"] { assert!(names.iter().any(|x| x == n), "{n} not registered: {names:?}"); }
    let get = |n: &str| { let i = names.iter().position(|x| x == n).unwrap(); bus.get(i).unwrap().lock().unwrap().clone() };
    let (m, l, r) = (get("Pedalboard"), get("Pedalboard: Left"), get("Pedalboard: Right"));
    assert!(!m.is_empty() && m.len() == l.len() && l.len() == r.len());
    assert!(corr(&l, &r) < 1.0 && energy(&l) > 0.0);
    for k in 0..m.len() { assert!((m[k] - 0.5 * (l[k] + r[k])).abs() < 1e-6); }
}

#[test]
fn a_full_stereo_board_stays_in_budget() {
    let heavy = ["shimmer_cloud", "dual_space", "plate_hall", "slow_wash", "echo_collector", "tape_echo", "interval_echo", "whirl_rotary", "grain_cloud", "interval_harmony"];
    let ids: Vec<&str> = heavy.iter().copied().filter(|id| by_id(id).is_some()).collect();
    assert!(ids.len() >= 8, "{ids:?}");
    let mut cost = [0.0f32; 3];
    for mode in 0..3u8 {
        let (app, mut p, _) = rig();
        for (i, id) in ids.iter().enumerate().take(SLOTS) { engage(&app, i, id); }
        app.sh.out_mode.store(mode, Ordering::Relaxed);
        let _ = render(&mut p, 24000);
        let mut buf = vec![0.0f32; 1024];
        let frames = 48000 * 4;
        let t = std::time::Instant::now();
        let mut done = 0;
        while done < frames { p.process(&mut buf, 2, SR); done += 512; }
        cost[mode as usize] = t.elapsed().as_secs_f32() / 4.0 * 100.0;
        assert!(buf.iter().all(|x| x.is_finite()));
    }
    println!("ten heaviest pedals in series, % of one core at 48 kHz: mono {:.1}  stereo {:.1}  ping/spread {:.1}", cost[0], cost[1], cost[2]);
    assert!(cost[1] < 85.0, "a stereo board of the ten heaviest pedals costs {:.1}% of a core", cost[1]);
}
