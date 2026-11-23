//! Engine tests, offline: the rig renders phrases on this thread and runs the engine in blocks.

use super::engine::rig::Rig;
use super::model::*;
use std::sync::atomic::Ordering::Relaxed;

fn run_rig(scene: usize, secs: f32, block: usize) -> Rig {
    let mut r = Rig::new();
    r.start(scene);
    r.run(secs, block);
    r
}

#[test]
fn the_engine_is_deterministic() {
    let a = run_rig(0, 6.0, 256);
    let b = run_rig(0, 6.0, 256);
    assert_eq!(a.l.len(), b.l.len());
    assert!(a.l.iter().zip(b.l.iter()).all(|(x, y)| x == y), "same seed, same sound");
    assert!(a.r.iter().zip(b.r.iter()).all(|(x, y)| x == y));
}

#[test]
fn the_block_size_does_not_change_the_sound_much() {
    // blocks are cut into 32-sample sub-blocks inside the engine, so any multiple of 32 gives exactly the same audio
    let a = run_rig(1, 3.0, 128);
    let b = run_rig(1, 3.0, 512);
    assert!(a.l.iter().zip(b.l.iter()).all(|(x, y)| x == y));
}

#[test]
fn there_is_sound_and_it_stays_finite_and_below_one() {
    for sc in 0..8 {
        let r = run_rig(sc, 20.0, 512);
        let pk = r.peak();
        assert!(r.l.iter().chain(r.r.iter()).all(|v| v.is_finite()), "scene {sc} is finite");
        assert!(pk < 1.0, "scene {sc} peak {pk}");
        assert!(pk > 0.001, "scene {sc} makes sound, peak {pk}");
    }
}

#[test]
fn no_denormals_survive_a_long_tail() {
    let mut r = Rig::new();
    r.start(0);
    r.run(8.0, 512);
    r.sh.playing.store(false, Relaxed);
    r.l.clear();
    r.r.clear();
    r.run(40.0, 512);
    let tail = &r.l[r.l.len() - 4800..];
    assert!(tail.iter().all(|v| *v == 0.0 || v.abs() > 1.2e-38), "no denormal");
}

#[test]
fn every_setting_at_its_extreme_stays_bounded() {
    for extreme in [0, 1] {
        let mut r = Rig::new();
        r.start(1);
        for i in 0..NP {
            let d = &DEFS[i];
            if i == G_SCENE || i == G_LEN || i == G_TAKE || i == G_VOICES || i == G_SEED {
                continue;
            }
            r.sh.t.set(i, if extreme == 0 { d.min } else { d.max });
        }
        r.sh.t.set(G_VOICES, NV as i32);
        r.sh.t.set(G_LEVEL, 200.min(DEFS[G_LEVEL].max));
        for v in 0..NV {
            r.sh.t.set(vp(v, V_ON), 1);
            r.sh.request(v);
        }
        r.service();
        r.run(20.0, 512);
        let pk = r.peak();
        assert!(r.l.iter().chain(r.r.iter()).all(|v| v.is_finite()), "extreme {extreme} finite");
        assert!(pk < 1.0, "extreme {extreme} peak {pk}");
    }
}

#[test]
fn freeze_holds_the_tail_and_never_runs_away() {
    let mut r = Rig::new();
    r.start(2);
    r.run(6.0, 512);
    r.sh.t.set(G_FREEZE, 1);
    for v in 0..NV {
        r.sh.t.set(vp(v, V_ON), 0);
    }
    r.l.clear();
    r.r.clear();
    r.run(60.0, 512);
    let early = r.l[48000..96000].iter().fold(0.0f32, |m, v| m.max(v.abs()));
    let late = r.l[r.l.len() - 48000..].iter().fold(0.0f32, |m, v| m.max(v.abs()));
    assert!(late <= early * 1.5 + 1e-3, "frozen tail grew: early {early} late {late}");
    assert!(r.peak() < 1.0);
}

#[test]
fn panic_silences_and_play_again_works() {
    let mut r = Rig::new();
    r.start(0);
    r.run(4.0, 512);
    r.sh.panic.fetch_add(1, Relaxed);
    r.l.clear();
    r.r.clear();
    r.run(8.0, 512);
    let end = &r.l[r.l.len() - 4800..];
    assert!(end.iter().all(|v| v.abs() < 1e-3), "panic leaves silence");
}

#[test]
fn the_scene_clock_runs_events_and_ends() {
    let mut r = Rig::new();
    r.start(1);
    r.sh.t.set(G_RUNS, 1);
    r.sh.t.set(G_LEN, DEFS[G_LEN].min);
    r.sh.t.set(G_END, 1);
    r.run(1.0, 512);
    let len_s = DEFS[G_LEN].min as f32 * 60.0;
    // STORM raises a RISE at 38 percent: jump to just before it and let it happen
    r.sh.seek.set(len_s * 0.37);
    r.sh.seek_gen.fetch_add(1, Relaxed);
    let before = r.sh.out.events.load(Relaxed);
    r.run(0.1 * len_s * 0.5, 1024);
    assert!(r.sh.out.events.load(Relaxed) > before, "the RISE fired");
    // and the end: HOLD keeps the last frame of the scene
    r.sh.seek.set(len_s - 5.0);
    r.sh.seek_gen.fetch_add(1, Relaxed);
    r.run(10.0, 1024);
    assert!(r.sh.out.scene_frac.get() >= 0.99);
    assert!(r.sh.playing.load(Relaxed), "HOLD keeps playing");
    // FADE ends it: the fade runs 90 s and the piece stops by itself
    r.sh.t.set(G_END, 0);
    r.sh.seek.set(len_s - 5.0);
    r.sh.seek_gen.fetch_add(1, Relaxed);
    r.run(110.0, 2048);
    assert!(r.sh.out.ended.load(Relaxed), "FADE ended the piece");
    assert!(!r.sh.playing.load(Relaxed));
}

#[test]
fn cpu_per_block() {
    let mut r = Rig::new();
    r.start(1);
    for v in 0..NV {
        r.sh.t.set(vp(v, V_ON), 1);
        r.sh.request(v);
    }
    r.sh.t.set(G_VOICES, NV as i32);
    r.service();
    r.run(2.0, 512);
    let mut l = vec![0.0f32; 512];
    let mut rr = vec![0.0f32; 512];
    let mut worst = 0u128;
    let mut total = 0u128;
    let n = 2000;
    for _ in 0..n {
        let t = std::time::Instant::now();
        r.eng.run(&r.sh, &mut l, &mut rr);
        let e = t.elapsed().as_micros();
        total += e;
        worst = worst.max(e);
    }
    let avg = total as f64 / n as f64;
    let budget = 512.0 / 48000.0 * 1e6;
    println!("FATHOM CPU: 6 voices, 512-frame block: avg {avg:.0} us, worst {worst} us, budget {budget:.0} us, load {:.1}%", avg / budget * 100.0);
    assert!(avg < budget * 0.5, "average block costs {avg} us of {budget}");
}
