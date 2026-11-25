//! Insert chains, keys, taps and modulators, driven through the real `Studio` and the real `Engine`.

use super::*;
use crate::apps::studio::engine::tests::audio_clip;
use crate::audio_bus::AudioBus;
use crate::clock::Clock;
use crate::modbus::ModBus;
use crate::note_bus::NoteBus;
use std::sync::Mutex;

const SR: f32 = 48_000.0;
const FR: usize = 256;

struct Sim {
    st: Studio,
    eng: Engine,
    bus: Arc<AudioBus>,
    modbus: Arc<ModBus>,
    /// Post-fader mono output of every track, block after block.
    tr: Vec<Vec<f32>>,
    out: Vec<f32>,
    lives: Vec<[f32; 4]>,
}

impl Sim {
    fn new() -> Sim {
        let notes = Arc::new(NoteBus::new());
        let bus = Arc::new(AudioBus::new());
        let modbus = Arc::new(ModBus::new());
        let link = Link::new();
        let clock = Arc::new(Clock::new());
        clock.set_bpm(120.0);
        let (st, outs) = Studio::new(Arc::clone(&link), clock, notes, Arc::clone(&bus), Some(Arc::clone(&modbus)));
        let eng = Engine::new(link, outs);
        let mut s = Sim { st, eng, bus, modbus, tr: vec![Vec::new(); TRACKS], out: Vec::new(), lives: Vec::new() };
        for t in 4..TRACKS {
            let _ = s.st.p.tracks[t].kind;
        }
        s.st.sync_all();
        s
    }

    fn clip(&mut self, t: usize, beats: f64, f: impl Fn(f32) -> f32) {
        self.st.link.send(Cmd::Slot(t as u8, 0, Some(audio_clip(beats, f, true))));
        self.st.link.send(Cmd::Launch { t: t as u8, s: 0, q: 0.0, at: None });
    }

    fn start(&mut self) {
        self.st.clock.start();
    }

    fn run(&mut self, blocks: usize) {
        for i in 0..blocks {
            let snap = self.st.clock.snap();
            self.eng.block(&snap, SR, FR);
            self.out.extend_from_slice(&self.eng.out_l[..FR]);
            for t in 0..TRACKS {
                self.tr[t].extend_from_slice(&self.eng.track_out(t)[..FR]);
            }
            let mut l = [0.0; 4];
            for (j, v) in l.iter_mut().enumerate() {
                *v = self.st.link.live[4][j].get();
            }
            self.lives.push(l);
            self.st.clock.end_block(FR, SR);
            if i % 2 == 1 {
                self.st.pump();
            }
        }
        self.st.pump();
    }
}

fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
}

fn kick(x: f32) -> f32 {
    if x < 0.08 { 0.9 * (1.0 - x / 0.08) * (x * 3000.0).sin() } else { 0.0 }
}

fn pad(x: f32) -> f32 {
    0.3 * (x * 220.0 * std::f32::consts::TAU).sin()
}

/// A kick loop on T5 and a pad on T6, with `fx` on the pad. Returns the two tracks' output.
fn kick_and_pad(fx: impl FnOnce(&mut Sim)) -> (Vec<f32>, Vec<f32>) {
    let mut s = Sim::new();
    s.st.set_kind(4, TrackKind::Audio);
    s.st.set_kind(5, TrackKind::Audio);
    s.clip(4, 2.0, kick);
    s.clip(5, 2.0, pad);
    fx(&mut s);
    s.start();
    s.run(380);
    (s.tr[4].clone(), s.tr[5].clone())
}

#[test]
fn a_track_key_ducks_the_pad_and_leaves_the_kick_exactly_as_it_was() {
    let (kick_plain, pad_plain) = kick_and_pad(|_| {});
    let (kick_keyed, pad_keyed) = kick_and_pad(|s| {
        let i = s.st.add_insert(5, Kind::Squeeze).unwrap();
        assert!(s.st.set_insert_key(5, i, Key::Track(4)));
        for (k, v) in [0.3, 1.0, 0.3, 0.0].into_iter().enumerate() {
            s.st.set_insert_param(5, i, k, v);
        }
    });
    assert_eq!(kick_plain, kick_keyed, "the key is only read: the kick is bit for bit the same");
    // One cycle is 1 s = 48000 samples; the kick sits in the first 8 percent of each cycle.
    let hit = 48_000 + 1000..48_000 + 3000;
    let gap = 48_000 + 30_000..48_000 + 40_000;
    assert!(rms(&pad_plain[hit.clone()]) > 0.15);
    assert!(rms(&pad_keyed[hit]) < rms(&pad_plain[gap.clone()]) * 0.5, "the pad dips under the kick");
    assert!((rms(&pad_keyed[gap.clone()]) / rms(&pad_plain[gap]) - 1.0).abs() < 0.15, "and is back between hits");
}

#[test]
fn an_app_key_ducks_the_pad_and_the_app_is_only_read() {
    let mut s = Sim::new();
    s.st.set_kind(5, TrackKind::Audio);
    let app = s.bus.register("Kick App");
    s.clip(5, 2.0, pad);
    let i = s.st.add_insert(5, Kind::Squeeze).unwrap();
    assert!(s.st.set_insert_key(5, i, Key::App("Kick App".into())));
    for (k, v) in [0.3, 1.0, 0.3, 0.0].into_iter().enumerate() {
        s.st.set_insert_param(5, i, k, v);
    }
    s.start();
    let loud = vec![0.9f32; FR];
    let mut ducked = Vec::new();
    let mut open = Vec::new();
    for b in 0..200 {
        *app.lock().unwrap() = if (b / 40) % 2 == 0 { loud.clone() } else { vec![0.0; FR] };
        s.run(1);
        let blk = &s.tr[5][s.tr[5].len() - FR..];
        if b % 80 == 39 {
            ducked.push(rms(blk));
        }
        if b % 80 == 79 {
            open.push(rms(blk));
        }
    }
    assert!(ducked.iter().all(|d| *d < 0.05), "ducked while the app is loud: {ducked:?}");
    assert!(open.iter().all(|o| *o > 0.12), "back when it stops: {open:?}");
    assert_eq!(app.lock().unwrap().len(), FR, "the app's buffer is still there");
}

#[test]
fn the_studio_is_not_a_processor_so_reading_an_app_never_takes_it_out_of_the_mixer() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("apps");
    let apps = crate::manifest::discover(&dir);
    let studio = apps.iter().find(|a| a.id == "studio").expect("the studio manifest");
    assert!(!crate::registry::is_processor(studio), "a key read must not close the keyed app's dry path");
}

#[test]
fn bypassed_inserts_are_bit_for_bit_the_dry_signal() {
    let (_, dry) = kick_and_pad(|_| {});
    let (_, bypassed) = kick_and_pad(|s| {
        for kind in [Kind::Filter, Kind::Drive, Kind::Squeeze, Kind::Limit] {
            let i = s.st.add_insert(5, kind).unwrap();
            s.st.toggle_insert(5, i);
        }
    });
    assert_eq!(dry, bypassed);
}

#[test]
fn an_insert_changes_the_sound_and_removing_it_brings_the_sound_back() {
    let (_, dry) = kick_and_pad(|_| {});
    let (_, filtered) = kick_and_pad(|s| {
        let i = s.st.add_insert(5, Kind::Filter).unwrap();
        s.st.set_insert_param(5, i, 0, 0.1);
    });
    assert!(rms(&filtered[20_000..40_000]) < rms(&dry[20_000..40_000]) * 0.2, "a low cutoff takes the 220 Hz pad away");
    let (_, again) = kick_and_pad(|s| {
        let i = s.st.add_insert(5, Kind::Filter).unwrap();
        s.st.remove_insert(5, i);
    });
    assert_eq!(dry, again);
}

#[test]
fn a_chain_holds_four_and_undo_takes_one_back() {
    let mut s = Sim::new();
    for k in Kind::ALL.iter().take(4) {
        assert!(s.st.add_insert(2, *k).is_some());
    }
    assert!(s.st.add_insert(2, Kind::Eq).is_none(), "the fifth does not fit");
    assert_eq!(s.st.p.tracks[2].fx.len(), 4);
    assert!(s.st.undo());
    assert_eq!(s.st.p.tracks[2].fx.len(), 3);
    assert!(s.st.move_insert(2, 0, 1));
    assert_eq!(s.st.p.tracks[2].fx[1].kind, Kind::Filter);
    assert!(!s.st.move_insert(2, 2, 1), "the last cannot move down");
    assert!(s.st.set_insert_key(2, 0, Key::Track(1)) == false, "a filter has no key");
}

#[test]
fn eight_tracks_with_four_inserts_each_stay_inside_the_block_budget() {
    let mut s = Sim::new();
    for t in 0..TRACKS {
        s.st.set_kind(t, TrackKind::Audio);
        s.clip(t, 2.0, move |x| pad(x) * 0.5 + kick(x) * 0.3);
        for (n, kind) in [Kind::Eq, Kind::Squeeze, Kind::Chorus, Kind::Gate].into_iter().enumerate() {
            let i = s.st.add_insert(t, kind).unwrap();
            if n == 1 {
                s.st.set_insert_key(t, i, Key::Track(((t + 1) % TRACKS) as u8));
            }
        }
    }
    s.st.set_mod_cfg(|_| {});
    s.start();
    s.run(50);
    let n = 2000;
    let t0 = std::time::Instant::now();
    let mut worst = 0.0f64;
    for _ in 0..n {
        let snap = s.st.clock.snap();
        let b0 = std::time::Instant::now();
        s.eng.block(&snap, SR, FR);
        worst = worst.max(b0.elapsed().as_secs_f64());
        s.st.clock.end_block(FR, SR);
    }
    let mean = t0.elapsed().as_secs_f64() / n as f64;
    let budget = FR as f64 / SR as f64;
    println!("8 tracks x 4 inserts: mean {:.1} us, worst {:.1} us of {:.0} us per block ({:.1} % of the block)", mean * 1e6, worst * 1e6, budget * 1e6, mean / budget * 100.0);
    if !cfg!(debug_assertions) {
        assert!(mean < budget * 0.25, "mean {mean} is more than a quarter of the block");
    }
    assert!(s.eng.out_l[..FR].iter().all(|v| v.is_finite()));
}

#[test]
fn an_lfo_route_moves_a_fader_and_taking_it_away_puts_it_back() {
    let mut s = Sim::new();
    s.st.set_kind(4, TrackKind::Audio);
    s.clip(4, 2.0, pad);
    s.st.set_vol(4, 0.5);
    s.st.set_mod_cfg(|c| c.lfo[0] = Lfo { shape: 0, hz: 4.0, beats: 0.0 });
    let r = s.st.add_route(ModSrc::Lfo1, ModDst::Vol(4), 0.4).unwrap();
    s.start();
    s.run(300);
    let v: Vec<f32> = s.lives[100..].iter().map(|l| l[0]).collect();
    let (lo, hi) = v.iter().fold((9.0f32, -9.0f32), |a, x| (a.0.min(*x), a.1.max(*x)));
    assert!(hi - lo > 0.6, "swings about +-0.4 around 0.5: {lo}..{hi}");
    assert!(lo >= 0.0 && hi <= 1.5);
    assert_eq!(s.st.p.tracks[4].vol, 0.5, "the fader's own setting is untouched");
    assert!(s.st.remove_route(r));
    s.lives.clear();
    s.run(20);
    assert!(s.lives.iter().all(|l| (l[0] - 0.5).abs() < 1e-6), "back to the setting");
}

#[test]
fn a_route_to_an_insert_parameter_sweeps_it() {
    let sweep = |route: bool| {
        let mut s = Sim::new();
        s.st.set_kind(5, TrackKind::Audio);
        s.clip(5, 2.0, |x| 0.4 * (x * 3000.0 * std::f32::consts::TAU).sin());
        let i = s.st.add_insert(5, Kind::Filter).unwrap();
        s.st.set_insert_param(5, i, 0, 0.55);
        s.st.set_mod_cfg(|c| c.lfo[0] = Lfo { shape: 0, hz: 2.0, beats: 0.0 });
        if route {
            s.st.add_route(ModSrc::Lfo1, ModDst::Fx { t: 5, slot: i as u8, param: 0 }, 0.3).unwrap();
        }
        s.start();
        s.run(400);
        let blocks: Vec<f32> = s.tr[5][FR * 20..].chunks(FR).map(rms).collect();
        let (lo, hi) = blocks.iter().fold((9.0f32, 0.0f32), |a, x| (a.0.min(*x), a.1.max(*x)));
        (lo, hi)
    };
    let (lo0, hi0) = sweep(false);
    let (lo1, hi1) = sweep(true);
    assert!(hi0 - lo0 < 0.02, "steady without a route: {lo0}..{hi0}");
    assert!(hi1 - lo1 > 0.1, "swept with one: {lo1}..{hi1}");
}

#[test]
fn a_route_to_an_app_input_writes_its_share_and_lets_go() {
    let mut s = Sim::new();
    let target = s.modbus.register("Test: Input");
    s.st.set_kind(5, TrackKind::Audio);
    s.clip(5, 2.0, pad);
    s.st.set_mod_cfg(|c| c.lfo[1] = Lfo { shape: 2, hz: 2.0, beats: 0.0 });
    let r = s.st.add_route(ModSrc::Lfo2, ModDst::Input("Test: Input".into()), 1.0).unwrap();
    s.start();
    let (mut lo, mut hi) = (9.0f32, -9.0f32);
    for _ in 0..150 {
        s.run(2);
        let v = target.get();
        lo = lo.min(v);
        hi = hi.max(v);
    }
    assert!(hi - lo > 1.2, "an LFO from -1 to 1 moves the input: {lo}..{hi}");
    let bus = &s.modbus;
    assert!(bus.source_index("Studio: LFO 2").is_some(), "the modulators are ModBus sources");
    s.st.remove_route(r);
    s.run(4);
    assert!(target.get().abs() < 1e-5, "its share is gone: {}", target.get());
}

#[test]
fn an_outside_source_can_drive_a_route() {
    let mut s = Sim::new();
    let src = s.modbus.declare_source("pams", "Pam's Workout: Ch 3").unwrap();
    s.st.set_kind(5, TrackKind::Audio);
    s.clip(5, 2.0, pad);
    s.st.add_route(ModSrc::App("Pam's Workout: Ch 3".into()), ModDst::Vol(5), 0.5).unwrap();
    s.start();
    s.modbus.set_source(src, 0.0);
    s.run(10);
    let before = s.st.link.live[5][0].get();
    s.modbus.set_source(src, 1.0);
    s.run(10);
    let after = s.st.link.live[5][0].get();
    assert!((after - before - 0.5).abs() < 0.01, "full source adds the depth: {before} -> {after}");
}

#[test]
fn env_follows_the_hits_of_its_track_and_follow_its_level() {
    let mut s = Sim::new();
    s.st.set_kind(4, TrackKind::Audio);
    s.clip(4, 2.0, kick);
    s.st.set_mod_cfg(|c| {
        c.env = Env { src: 4, attack_ms: 2.0, decay_ms: 150.0 };
        c.fol = Follow { src: 4, smooth_ms: 40.0 };
    });
    s.start();
    let (mut env_hi, mut fol_hi, mut env_quiet) = (0.0f32, 0.0f32, 1.0f32);
    for b in 0..380 {
        s.run(1);
        let (e, f) = (s.st.link.mod_out[3].get(), s.st.link.mod_out[4].get());
        if (b % 188) < 20 {
            env_hi = env_hi.max(e);
            fol_hi = fol_hi.max(f);
        }
        if (b % 188) > 150 {
            env_quiet = env_quiet.min(e);
        }
    }
    assert!(env_hi > 0.8, "fires on the hit: {env_hi}");
    assert!(fol_hi > 0.3, "follows its level: {fol_hi}");
    assert!(env_quiet < 0.01, "and is down between hits: {env_quiet}");
}

#[test]
fn learn_takes_the_next_control_that_moves() {
    let mut s = Sim::new();
    s.st.learn_start(ModSrc::Env, None);
    assert!(s.st.learning());
    s.st.set_vol(3, 0.6);
    assert!(!s.st.learning());
    assert_eq!(s.st.p.modm.routes.len(), 1);
    assert_eq!(s.st.p.modm.routes[0].dst, ModDst::Vol(3));
    assert_eq!(s.st.p.modm.routes[0].src, ModSrc::Env);
    // An insert knob.
    let i = s.st.add_insert(1, Kind::Drive).unwrap();
    s.st.learn_start(ModSrc::Lfo1, None);
    s.st.set_insert_param(1, i, 1, 0.9);
    assert_eq!(s.st.p.modm.routes[1].dst, ModDst::Fx { t: 1, slot: i as u8, param: 1 });
    // An app input something moves on the ModBus.
    let t = s.modbus.register("Test: Cutoff");
    s.st.learn_start(ModSrc::Random, Some(0));
    s.st.pump();
    t.set(0.4);
    s.st.pump();
    assert_eq!(s.st.p.modm.routes[0].dst, ModDst::Input("Test: Cutoff".into()));
    assert_eq!(s.st.p.modm.routes[0].src, ModSrc::Env, "retargeting keeps the source");
    s.st.learn_start(ModSrc::Lfo2, None);
    s.st.learn_cancel();
    assert!(!s.st.learning());
}

#[test]
fn removing_an_insert_takes_its_routes_and_renumbers_the_rest() {
    let mut s = Sim::new();
    s.st.add_insert(0, Kind::Filter).unwrap();
    s.st.add_insert(0, Kind::Drive).unwrap();
    s.st.add_route(ModSrc::Lfo1, ModDst::Fx { t: 0, slot: 0, param: 0 }, 0.3).unwrap();
    s.st.add_route(ModSrc::Lfo2, ModDst::Fx { t: 0, slot: 1, param: 2 }, 0.3).unwrap();
    s.st.remove_insert(0, 0);
    assert_eq!(s.st.p.modm.routes.len(), 1);
    assert_eq!(s.st.p.modm.routes[0].dst, ModDst::Fx { t: 0, slot: 0, param: 2 });
    assert!(s.st.add_route(ModSrc::Lfo1, ModDst::Fx { t: 0, slot: 3, param: 0 }, 0.3).is_none(), "no insert there");
}

#[test]
fn chains_keys_taps_and_routes_survive_save_and_load_and_old_projects_still_load() {
    let mut s = Sim::new();
    let i = s.st.add_insert(2, Kind::Squeeze).unwrap();
    s.st.set_insert_key(2, i, Key::App("Analog Drums".into()));
    s.st.set_track_tap(0, Some("Plaits".into()));
    s.st.add_route(ModSrc::Lfo1, ModDst::Vol(2), 0.25).unwrap();
    s.st.set_mod_cfg(|c| c.rnd.slew = 0.7);
    let dir = std::env::temp_dir().join(format!("studio_v2_{}.studio", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    super::super::persist::save(&s.st.p, &dir).unwrap();
    let (back, _) = super::super::persist::load(&dir).unwrap();
    assert_eq!(back.tracks[2].fx, s.st.p.tracks[2].fx);
    assert_eq!(back.tracks[0].tap.as_deref(), Some("Plaits"));
    assert_eq!(back.modm, s.st.p.modm);
    assert_eq!(back.format, FORMAT, "still FORMAT 1");
    let _ = std::fs::remove_dir_all(&dir);

    // A project written before any of this: no fx, tap or modm anywhere.
    let mut v: serde_json::Value = serde_json::from_str(&Project::default().to_json()).unwrap();
    v.as_object_mut().unwrap().remove("modm");
    for t in v["tracks"].as_array_mut().unwrap() {
        let o = t.as_object_mut().unwrap();
        o.remove("fx");
        o.remove("tap");
    }
    let old = Project::from_json(&v.to_string()).unwrap();
    assert!(old.tracks.iter().all(|t| t.fx.is_empty() && t.tap.is_none()));
    assert_eq!(old.modm, ModSetup::default());
    assert_eq!(old.format, 1);
}

#[test]
fn a_damaged_project_cannot_overfill_a_chain_or_the_route_table() {
    let mut p = Project::default();
    for _ in 0..9 {
        p.tracks[0].fx.push(Insert::new(Kind::Eq));
    }
    p.tracks[0].fx[0].p = [0.2, 7.0, -3.0, 0.5];
    p.tracks[0].fx[1].kind = Kind::Eq;
    p.tracks[0].fx[1].key = Key::Track(99);
    for _ in 0..80 {
        p.modm.routes.push(Route { src: ModSrc::Lfo1, dst: ModDst::Vol(0), depth: 0.1 });
    }
    let back = Project::from_json(&p.to_json()).unwrap();
    assert_eq!(back.tracks[0].fx.len(), SLOTS);
    assert!(back.tracks[0].fx[0].p.iter().all(|v| (0.0..=1.0).contains(v)));
    assert_eq!(back.tracks[0].fx[1].key, Key::Own);
    assert_eq!(back.modm.routes.len(), MAX_ROUTES);
    let mut nan = Insert::new(Kind::Filter);
    nan.p = [f32::NAN, f32::INFINITY, -1.0, 2.0];
    nan.sanitize();
    assert!(nan.p.iter().all(|v| (0.0..=1.0).contains(v)));
}

#[allow(dead_code)]
fn _unused(_: Mutex<()>) {}
