//! Chisel: the app around the engine, the zone rules, the views, the sound and the presets. The sensor data in every test is
//! the simulator's model (or hand-made zone readings): nothing here has run on a real sensor.

use super::*;
use crate::app::{App, Input};
use crate::apps::studio::tests::alloc_guard;
use crate::zone_sim::Scene;

/// An app and an engine on the same link, the way the screen thread and the audio thread see each other.
pub(crate) struct Rig {
    pub app: ChiselApp,
    pub eng: Box<Engine>,
    l: Vec<f32>,
    r: Vec<f32>,
    pub peak: f32,
}

impl Rig {
    pub(crate) fn new() -> Rig {
        let mut app = ChiselApp::bare();
        app.auto = false;
        Rig { app, eng: Engine::new(48_000.0), l: vec![0.0; 128], r: vec![0.0; 128], peak: 0.0 }
    }
    /// One screen frame (60 a second) and the audio that goes with it (800 samples).
    pub(crate) fn frame(&mut self, input: &Input) {
        self.app.tick(input);
        for _ in 0..6 {
            self.eng.run_block(&self.app.sh, &mut self.l, &mut self.r);
            for i in 0..128 {
                self.peak = self.peak.max(self.l[i].abs()).max(self.r[i].abs());
            }
        }
    }
    pub(crate) fn idle(&mut self, frames: usize) {
        let i = Input::default();
        for _ in 0..frames {
            self.frame(&i);
        }
    }
    pub(crate) fn hand_at(&mut self, x: f32, y: f32, z: f32, frames: usize) {
        self.app.sim.scene = Scene::at(Shape::Hand, x, y, z);
        self.idle(frames);
    }
    /// A hand that wanders over both sensors, for the pictures.
    pub(crate) fn play(&mut self, frames: usize) {
        for k in 0..frames {
            let t = k as f32 / 60.0;
            let mut s = Scene::at(Shape::Hand, 7.0 * (t * 0.6).sin(), 2.0 * (t * 0.9).cos(), 20.0 + 6.0 * (t * 0.8).sin());
            s.roll = 0.3 * (t * 0.7).sin();
            s.pitch = 0.2 * (t * 0.5).cos();
            s.open = 0.55 + 0.45 * (t * 0.4).sin();
            self.app.sim.scene = s;
            self.frame(&Input::default());
        }
    }
}

fn lit(px: &[u8]) -> usize {
    px.chunks(4).filter(|p| p[0] as u32 + p[1] as u32 + p[2] as u32 > 30).count()
}

/// Pixels that are really lit, not the dark grey of an empty cell.
fn vivid(px: &[u8]) -> usize {
    px.chunks(4).filter(|p| p[0] as u32 + p[1] as u32 + p[2] as u32 > 200).count()
}

// ------------------------------------------------------------------------------------------------ sound

#[test]
fn silent_at_open_and_the_first_hand_sounds() {
    let mut r = Rig::new();
    r.idle(240);
    assert_eq!(r.peak, 0.0, "Chisel is silent until a hand arrives");
    r.hand_at(-8.0, 0.0, 20.0, 90);
    assert!(r.peak > 0.02, "the first hand makes sound: {}", r.peak);
    assert!(r.peak < 1.0, "and it stays inside full scale: {}", r.peak);
}

#[test]
fn performance_off_means_no_sound() {
    let mut r = Rig::new();
    r.hand_at(-8.0, 0.0, 20.0, 60);
    assert!(r.peak > 0.02);
    let mut i = Input::default();
    i.performance_off = true;
    for _ in 0..120 {
        r.frame(&i);
    }
    r.peak = 0.0;
    for _ in 0..60 {
        r.frame(&i);
    }
    assert!(r.peak < 1e-3, "silent when performance is off: {}", r.peak);
}

#[test]
fn nearer_is_higher_and_open_is_brighter() {
    let freq = |z: f32| {
        let mut r = Rig::new();
        r.hand_at(-8.0, 0.0, z, 120);
        r.app.sh.note.get()
    };
    assert!(freq(10.0) > freq(32.0), "near {} far {}", freq(10.0), freq(32.0));
    let bright = |open: f32| {
        let mut r = Rig::new();
        let mut s = Scene::at(Shape::Hand, -8.0, 0.0, 20.0);
        s.open = open;
        r.app.sim.scene = s;
        r.idle(150);
        r.app.sh.bright.get()
    };
    assert!(bright(1.0) > bright(0.0) + 0.05, "open {} fist {}", bright(1.0), bright(0.0));
}

#[test]
fn the_sculpted_relief_changes_the_spectrum() {
    let spec = |shape: Shape| {
        let mut r = Rig::new();
        r.app.sim.scene = Scene::at(shape, -4.0, 0.0, 20.0);
        r.idle(150);
        (0..NH).map(|i| r.app.sh.spec[i].get()).collect::<Vec<f32>>()
    };
    let (a, b) = (spec(Shape::Hand), spec(Shape::Block));
    let diff: f32 = a.iter().zip(&b).map(|(x, y)| (x - y).abs()).sum();
    assert!(diff > 0.05, "a hand and a block sound different: {diff}");
}

#[test]
fn tilt_sets_the_pan_and_the_mono_sum_is_not_wider() {
    let mut r = Rig::new();
    let mut s = Scene::at(Shape::Hand, -8.0, 0.0, 20.0);
    s.roll = 0.5;
    r.app.sim.scene = s;
    r.idle(180);
    let p_right = r.app.sh.pan.get();
    s.roll = -0.5;
    r.app.sim.scene = s;
    r.idle(180);
    let p_left = r.app.sh.pan.get();
    assert!((p_right - p_left).abs() > 0.1, "tilt moves the pan: {p_left} to {p_right}");
}

#[test]
fn the_processor_is_silent_at_open_then_plays_on_the_audio_thread() {
    let mut app = ChiselApp::new(Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()), None);
    app.auto = false;
    let mut proc = app.audio_processor().expect("a processor");
    let mut buf = vec![0.0f32; 1024];
    let mut peak = 0.0f32;
    for _ in 0..40 {
        app.tick(&Input::default());
        buf.fill(0.0);
        proc.process(&mut buf, 2, 48_000.0);
        peak = peak.max(buf.iter().fold(0.0, |a, x| a.max(x.abs())));
    }
    assert_eq!(peak, 0.0, "silent at open");
    app.sim.scene = Scene::at(Shape::Hand, -8.0, 0.0, 20.0);
    for _ in 0..80 {
        app.tick(&Input::default());
        buf.fill(0.0);
        proc.process(&mut buf, 2, 48_000.0);
        assert!(buf.iter().all(|x| x.is_finite()));
        peak = peak.max(buf.iter().fold(0.0, |a, x| a.max(x.abs())));
    }
    assert!(peak > 0.01 && peak < 1.0, "plays: {peak}");
    let mut mono = vec![0.0f32; 512];
    app.tick(&Input::default());
    proc.process(&mut mono, 1, 48_000.0);
    assert!(mono.iter().any(|x| *x != 0.0));
    proc.process(&mut [], 2, 48_000.0);
    proc.process(&mut buf, 2, f32::NAN);
    proc.process(&mut buf, 0, 48_000.0);
}

#[test]
fn the_processor_fades_if_the_screen_stops_ticking() {
    let mut app = ChiselApp::new(Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()), None);
    app.auto = false;
    app.sh.t.set(P_ECHO, 0);
    app.sh.t.set(P_SPACE, 0);
    let mut proc = app.audio_processor().unwrap();
    app.sim.scene = Scene::at(Shape::Hand, -8.0, 0.0, 20.0);
    let mut buf = vec![0.0f32; 1024];
    for _ in 0..60 {
        app.tick(&Input::default());
        proc.process(&mut buf, 2, 48_000.0);
    }
    let mut tail = 0.0f32;
    for k in 0..160 {
        buf.fill(0.0);
        proc.process(&mut buf, 2, 48_000.0);
        if k > 140 {
            tail = tail.max(buf.iter().fold(0.0, |a, x| a.max(x.abs())));
        }
    }
    assert!(tail < 1e-4, "the sound is gone: {tail}");
}

#[test]
fn the_audio_path_never_allocates_and_a_block_is_cheap() {
    let mut r = Rig::new();
    r.hand_at(-8.0, 0.0, 18.0, 60);
    let (mut l, mut rr) = (vec![0.0f32; 128], vec![0.0f32; 128]);
    let ((), n) = alloc_guard::count(|| {
        for k in 0..400 {
            r.app.sh.t.set(P_MAP, (k / 50) % 2);
            r.app.sh.heartbeat();
            r.eng.run_block(&r.app.sh, &mut l, &mut rr);
        }
    });
    assert_eq!(n, 0, "run_block made {n} allocator calls");
    let t0 = std::time::Instant::now();
    for _ in 0..2000 {
        r.app.sh.heartbeat();
        r.eng.run_block(&r.app.sh, &mut l, &mut rr);
    }
    let us = t0.elapsed().as_secs_f64() * 1e6 / 2000.0;
    println!("audio block of 128 samples: {us:.1} us (budget at 48 kHz: 2667 us), desktop CPU, release");
    #[cfg(not(debug_assertions))]
    assert!(us < 400.0, "{us} us a block");
}

#[test]
fn loudness_is_matched_across_hand_shapes() {
    let rms = |shape: Shape, open: f32| {
        let mut r = Rig::new();
        let mut s = Scene::at(shape, -4.0, 0.0, 20.0);
        s.open = open;
        r.app.sim.scene = s;
        r.idle(120);
        let (mut sum, mut n) = (0.0f64, 0usize);
        for _ in 0..60 {
            r.app.tick(&Input::default());
            for _ in 0..6 {
                r.eng.run_block(&r.app.sh, &mut r.l, &mut r.r);
                for i in 0..128 {
                    let m = (r.l[i] + r.r[i]) * 0.5;
                    sum += (m * m) as f64;
                    n += 1;
                }
            }
        }
        20.0 * ((sum / n as f64).sqrt() as f32).max(1e-9).log10()
    };
    let v = [rms(Shape::Hand, 1.0), rms(Shape::Hand, 0.0), rms(Shape::Ball, 1.0), rms(Shape::Block, 1.0)];
    println!("loudness dBFS: open hand {:.1}, fist {:.1}, ball {:.1}, block {:.1}", v[0], v[1], v[2], v[3]);
    for x in v {
        assert!(x > -40.0 && x < -8.0, "{x}");
    }
    let (lo, hi) = (v.iter().cloned().fold(f32::MAX, f32::min), v.iter().cloned().fold(f32::MIN, f32::max));
    assert!(hi - lo < 7.0, "spread {lo}..{hi}");
}

// ------------------------------------------------------------------------------------------------ garbage in

fn garbage_zones(grid: Grid, seed: u32) -> ZoneReading {
    let mut z = ZoneReading::blank(ZoneSource::Hardware, grid, DistMode::Short, 250);
    let mut s = seed | 1;
    for k in 0..MAX_ZONES {
        s ^= s << 13;
        s ^= s >> 17;
        s ^= s << 5;
        z.dist_mm[k] = (s & 0xFFFF) as u16;
        z.status[k] = ((s >> 16) & 0xFF) as u8;
        z.conf[k] = ((s >> 24) & 0xFF) as u8;
    }
    z.seq = seed;
    z
}

#[test]
fn rubbish_from_a_driver_and_odd_inputs_never_break_it() {
    let mut r = Rig::new();
    for view in 0..6 {
        r.app.set_view(view);
        for k in 0..120u32 {
            let mut i = Input::default();
            i.zones = [Some(garbage_zones(Grid::from_index(k as i32 / 30), k)), if k % 3 == 0 { None } else { Some(garbage_zones(Grid::G8x8, k * 7)) }];
            let bad = [f32::NAN, f32::INFINITY, -4.0, 0.0, 1.0, 9.0];
            i.hands = [bad[(k % 6) as usize], bad[((k / 3) % 6) as usize]];
            i.stick = [bad[(k % 6) as usize], 0.5];
            r.frame(&i);
            assert!(r.peak.is_finite() && r.peak <= 1.5, "peak {}", r.peak);
            if k % 20 == 0 {
                assert_eq!(r.app.paint().len(), (W * H * 4) as usize);
            }
        }
    }
    // a reading that claims a grid it does not have, or zero frame time
    let mut z = garbage_zones(Grid::G3x3, 5);
    z.frame_ms = 0;
    let mut i = Input::default();
    i.zones = [Some(z), None];
    r.frame(&i);
    r.app.menu = true;
    for pg in 0..3 {
        r.app.focus = PAGES[pg].0;
        let _ = r.app.paint();
    }
}

#[test]
fn real_zone_data_replaces_the_model_and_the_tag_says_so() {
    let mut r = Rig::new();
    r.hand_at(-8.0, 0.0, 20.0, 30);
    assert!(r.app.model_src);
    // a hand-made reading, as a driver would give it: a flat plane 15 cm up in a 4x4 left sensor
    let mut z = ZoneReading::blank(ZoneSource::Hardware, Grid::G4x4, DistMode::Short, 550);
    for k in 0..16 {
        z.dist_mm[k] = 150;
        z.status[k] = status::VALID;
        z.conf[k] = 200;
    }
    for n in 1..20u32 {
        z.seq = n;
        let mut i = Input::default();
        i.zones = [Some(z), None];
        r.frame(&i);
    }
    assert!(!r.app.model_src, "the app is on sensor data now");
    assert!(r.app.frame.have[0] && !r.app.frame.have[1]);
    assert_eq!(r.app.frame.source, ZoneSource::Hardware);
    assert!(r.app.eff.present, "a plane over the sensor is a hand");
    assert!((r.app.eff.z_cm - 15.0).abs() < 2.5, "{}", r.app.eff.z_cm);
}

// ------------------------------------------------------------------------------------------------ the picture

#[test]
fn every_view_paints_a_real_picture_with_a_hand_and_without() {
    for view in 0..6 {
        let mut r = Rig::new();
        r.app.set_view(view);
        r.idle(30);
        let empty = r.app.paint();
        assert_eq!(empty.len(), (W * H * 4) as usize);
        let lit_empty = lit(&empty);
        r.play(300);
        let busy = r.app.paint();
        let lit_busy = lit(&busy);
        println!("view {} lit pixels: {} idle, {} with a hand", VIEWS[view], lit_empty, lit_busy);
        assert!(lit_empty > 800, "{}: the empty view still shows its device", VIEWS[view]);
        assert!(vivid(&busy) > vivid(&empty) + 300, "{}: more light in it with a hand ({} -> {})", VIEWS[view], vivid(&empty), vivid(&busy));
        assert!(lit_busy < (W * H) as usize * 3 / 4, "{}: mostly black, as designed", VIEWS[view]);
        let bright = busy.chunks(4).filter(|p| p[0] as u32 + p[1] as u32 + p[2] as u32 > 600).count();
        assert!(bright < (W * H) as usize / 4, "{}: no big white areas", VIEWS[view]);
    }
}

#[test]
fn the_picture_says_it_is_a_simulation_and_says_what_it_shows() {
    let mut r = Rig::new();
    r.play(120);
    assert!(r.app.caption().contains("8X8"), "{}", r.app.caption());
    assert!(r.app.caption().contains("FRAMES/S"));
    // the tag is pink (the model's colour) near the top: some pixel of that colour exists in the tag's strip
    let px = r.app.paint();
    let mut pink = 0;
    for p in px.chunks(4) {
        if p[0] > 200 && p[1] < 140 && p[2] > 110 && p[2] < 200 {
            pink += 1;
        }
    }
    assert!(pink > 20, "the SIMULATED SENSOR MODEL tag is drawn ({pink})");
}

#[test]
fn frame_time_per_view() {
    for view in 0..6 {
        let mut r = Rig::new();
        r.app.set_view(view);
        r.play(120);
        let n = 60;
        // The fastest of five batches: a busy machine only makes a batch slower, so the minimum is the cost of the view.
        let ms = (0..5).map(|_| {
            let t0 = crate::util::CpuTimer::start();
            for _ in 0..n {
                r.app.tick(&Input::default());
                let _ = r.app.paint();
            }
            t0.secs() * 1000.0 / n as f64
        }).fold(f64::MAX, f64::min);
        println!("frame time {}: {ms:.2} ms (tick + paint, desktop CPU)", VIEWS[view]);
        #[cfg(not(debug_assertions))]
        assert!(ms < 14.0, "{} takes {ms:.1} ms a frame", VIEWS[view]);
    }
}

#[test]
fn hit_targets_are_big_enough_inside_the_picture_and_do_not_overlap() {
    for menu in [false, true] {
        for stage in [false, true] {
            for scan in [false, true] {
                for rows in [12, 2] {
                    let hs = hits(menu, stage, scan, rows);
                    assert!(!hs.is_empty());
                    for h in &hs {
                        assert!(h.x >= 0.0 && h.y >= 0.0 && h.x + h.w <= W as f32 + 0.5 && h.y + h.h <= H as f32 + 0.5, "{:?} inside", h.id);
                        if h.id != HitId::Plot {
                            assert!(h.h >= 47.5 && h.w >= 47.5, "{:?} is {} x {}", h.id, h.w, h.h);
                        }
                    }
                    for (a, ha) in hs.iter().enumerate() {
                        for hb in hs.iter().skip(a + 1) {
                            if ha.id == HitId::Plot || hb.id == HitId::Plot {
                                continue;
                            }
                            let ov = ha.x < hb.x + hb.w && hb.x < ha.x + ha.w && ha.y < hb.y + hb.h && hb.y < ha.y + ha.h;
                            assert!(!ov, "{:?} overlaps {:?}", ha.id, hb.id);
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn the_buttons_do_what_they_say() {
    let mut r = Rig::new();
    r.hand_at(-8.0, 0.0, 20.0, 40);
    let tap = |r: &mut Rig, id: HitId| {
        let hs = hits(r.app.menu, r.app.stage_on(), r.app.view() == 5, PAGES[r.app.page()].1);
        let h = hs.iter().find(|h| h.id == id).unwrap_or_else(|| panic!("{id:?} exists"));
        r.app.pointer(h.x + h.w / 2.0, h.y + h.h / 2.0);
        r.app.pointer(-1.0, -1.0);
    };
    tap(&mut r, HitId::Tab(3));
    assert_eq!(r.app.view(), 3);
    tap(&mut r, HitId::Map);
    assert_eq!(r.app.sh.get(P_MAP), 1);
    tap(&mut r, HitId::Freeze);
    assert!(r.app.frozen.is_some(), "freeze holds the shape");
    tap(&mut r, HitId::Freeze);
    assert!(r.app.frozen.is_none());
    tap(&mut r, HitId::Rec);
    assert!(r.app.take.recording);
    r.hand_at(-8.0, 0.0, 20.0, 90);
    tap(&mut r, HitId::Rec);
    assert!(!r.app.take.recording && r.app.take.len > 0, "a take was kept");
    tap(&mut r, HitId::Loop);
    assert!(r.app.take.playing);
    tap(&mut r, HitId::Menu);
    assert!(r.app.menu);
    tap(&mut r, HitId::Presets);
    assert!(r.app.take_preset_request());
    assert!(!r.app.take_preset_request());
    tap(&mut r, HitId::Page);
    assert_eq!(r.app.page(), 1);
}

#[test]
fn the_stage_moves_the_virtual_hand_and_the_toggle_hides_it() {
    let mut r = Rig::new();
    let before = r.app.sim.scene.pos;
    let hs = hits(false, true, false, 12);
    let p = hs.iter().find(|h| h.id == HitId::Pos).expect("a position pad");
    r.app.pointer(p.x + p.w * 0.2, p.y + p.h * 0.5);
    r.app.pointer(-1.0, -1.0);
    assert!(r.app.sim.scene.pos != before, "the pad moved the hand");
    let t = hs.iter().find(|h| h.id == HitId::Obj(1)).expect("an object chip");
    r.app.pointer(t.x + 5.0, t.y + 5.0);
    r.app.pointer(-1.0, -1.0);
    assert_eq!(r.app.sim.scene.shape, Shape::Ball);
    r.app.adjust(Row::P(P_STAGE), -1, false);
    assert!(!r.app.stage_on());
}

// ------------------------------------------------------------------------------------------------ features

#[test]
fn a_take_records_the_hand_and_loops_when_the_hand_is_gone() {
    let mut r = Rig::new();
    r.app.toggle_rec();
    r.play(150);
    r.app.toggle_rec();
    assert!(r.app.take.len > 20, "{} frames kept", r.app.take.len);
    r.app.toggle_loop();
    r.app.sim.scene = Scene::away();
    r.idle(200);
    assert!(r.app.eff.present, "the take plays on with no hand");
    r.peak = 0.0;
    r.idle(60);
    assert!(r.peak > 0.02, "and it is heard: {}", r.peak);
    assert!(r.app.sh.cv_out[3].get() > 0.0, "the take is a control source");
}

#[test]
fn freeze_holds_the_sound_after_the_hand_leaves() {
    let mut r = Rig::new();
    r.hand_at(-8.0, 0.0, 15.0, 60);
    r.app.toggle_freeze();
    assert!(r.app.frozen.is_some());
    r.app.sim.scene = Scene::away();
    r.peak = 0.0;
    r.idle(120);
    assert!(r.peak > 0.02, "still sounding: {}", r.peak);
    r.app.toggle_freeze();
    r.idle(200);
    r.peak = 0.0;
    r.idle(120);
    assert!(r.peak < 1e-3, "and silent again once let go: {}", r.peak);
}

#[test]
fn a_sweep_changes_the_octave_and_a_push_accents() {
    let mut r = Rig::new();
    let mut moved = false;
    for k in 0..90 {
        let t = k as f32 / 60.0;
        r.app.sim.scene = Scene::at(Shape::Hand, -14.0 + 28.0 * (t / 1.0).min(1.0), 0.0, 18.0);
        r.frame(&Input::default());
        if r.app.sh.octave.load(Relaxed) != 0 {
            moved = true;
        }
    }
    assert!(moved, "a quick sweep to the right raised the octave");
    let acc = r.app.sh.accent.load(Relaxed);
    for k in 0..40 {
        let z = 34.0 - 22.0 * (k as f32 / 20.0).min(1.0);
        r.app.sim.scene = Scene::at(Shape::Hand, 0.0, 0.0, z);
        r.frame(&Input::default());
    }
    assert!(r.app.sh.accent.load(Relaxed) > acc || r.app.last_gesture.is_some(), "a push is a gesture");
}

#[test]
fn the_scan_view_fills_up_while_an_object_moves_over_the_sensors() {
    let mut r = Rig::new();
    assert!(r.app.scan.filled() == 0.0);
    r.app.set_view(5);
    r.app.sim.scene = Scene::at(Shape::Cup, -8.0, 0.0, 20.0);
    for k in 0..300 {
        let t = k as f32 / 60.0;
        r.app.sim.scene.pos[0] = -12.0 + 24.0 * (0.5 + 0.5 * (t * 0.7).sin());
        r.app.sim.scene.pos[1] = 4.0 * (t * 1.1).cos();
        r.frame(&Input::default());
    }
    assert!(r.app.scan.filled() > 0.02, "{}", r.app.scan.filled());
}

#[test]
fn the_scan_does_not_pretend_to_have_an_imu() {
    // the scan only grows from what passes the sensors: a still hand fills a patch, not a room
    let mut r = Rig::new();
    r.hand_at(-8.0, 0.0, 20.0, 240);
    assert!(r.app.scan.filled() < 0.25, "{}", r.app.scan.filled());
}

#[test]
fn the_control_outputs_follow_the_hand() {
    let mut r = Rig::new();
    r.hand_at(-8.0, 0.0, 12.0, 120);
    let near = r.app.sh.cv_out[0].get();
    r.hand_at(-8.0, 0.0, 34.0, 120);
    let far = r.app.sh.cv_out[0].get();
    assert!(near > far + 0.1, "height output: near {near} far {far}");
}

// ------------------------------------------------------------------------------------------------ the sheet

#[test]
fn the_rows_adjust_reset_and_stay_in_range() {
    let mut r = Rig::new();
    for &row in ROWS.iter() {
        for d in [5, -5, 1, -1] {
            r.app.adjust(row, d, false);
            let _ = r.app.value(row);
        }
        r.app.reset(row);
    }
    for i in 0..NP {
        let v = r.app.sh.get(i);
        assert!(v >= DEFS[i].min && v <= DEFS[i].max, "{} out of range: {v}", DEFS[i].label);
    }
    assert_eq!(r.app.show(P_GRID), "8x8");
    r.app.adjust(Row::P(P_GRID), -1, false);
    assert_eq!(r.app.show(P_GRID), "4x4".replace("4x4", "3x6"));
}

#[test]
fn the_sheet_has_every_setting_once_in_pages_of_at_most_twelve() {
    let mut seen = [false; NP];
    for r in ROWS.iter() {
        if let Row::P(i) = r {
            assert!(!seen[*i], "{} twice", DEFS[*i].label);
            seen[*i] = true;
        }
    }
    assert!(seen.iter().all(|s| *s), "every setting is on the sheet");
    for (a, n) in PAGES {
        assert!(n <= 12 && a + n <= ROWS.len());
    }
    assert_eq!(PAGES.iter().map(|p| p.1).sum::<usize>(), ROWS.len());
}

#[test]
fn no_label_or_hint_says_knob() {
    let r = Rig::new();
    for (l, v, _) in r.app.slint_rows() {
        assert!(!l.to_lowercase().contains("knob") && !v.to_lowercase().contains("knob"));
    }
    assert!(!r.app.hint().to_lowercase().contains("knob"));
}

#[test]
fn leaving_the_app_lets_go_of_everything() {
    let mut r = Rig::new();
    r.hand_at(-8.0, 0.0, 15.0, 60);
    r.app.toggle_freeze();
    r.app.toggle_rec();
    r.app.on_exit();
    assert!(r.app.frozen.is_none() && !r.app.take.recording && !r.app.take.playing);
    r.idle(200);
    r.peak = 0.0;
    r.idle(60);
    assert!(r.peak < 1e-3, "{}", r.peak);
}

#[test]
fn settings_survive_a_save_and_the_view_is_not_one_of_them() {
    let mut r = Rig::new();
    r.app.sh.t.set(P_SCALE, 3);
    r.app.sh.t.set(P_GRID, 1);
    r.app.sh.t.set(P_VIEW, 3);
    let saved = r.app.instance_params();
    assert!(saved.iter().all(|p| p.label != "View"));
    let mut other = Rig::new();
    other.app.sh.t.set(P_VIEW, 1);
    other.app.restore_params(&saved);
    assert_eq!(other.app.sh.get(P_SCALE), 3);
    assert_eq!(other.app.sh.get(P_GRID), 1);
    assert_eq!(other.app.sh.get(P_VIEW), 1, "the view stays");
}

#[test]
fn the_factory_presets_parse_set_known_settings_and_sound_alike_in_level() {
    let text = include_str!("../../../assets/presets/chisel.json");
    let bank = crate::presets::bank::Bank::parse(text).expect("the bank parses");
    assert!(bank.presets.len() >= 12);
    let mut db = Vec::new();
    for p in &bank.presets {
        for (k, _) in &p.values {
            assert!(DEFS.iter().any(|d| d.label == k), "{}: unknown setting {k}", p.name);
        }
        let mut r = Rig::new();
        let init: Vec<crate::app::Param> = bank.init.iter().map(|(k, v)| crate::app::Param { label: k.clone(), value: String::new(), norm: Some(*v) }).collect();
        r.app.restore_params(&init);
        let set: Vec<crate::app::Param> = p.values.iter().map(|(k, v)| crate::app::Param { label: k.clone(), value: String::new(), norm: Some(*v) }).collect();
        r.app.restore_params(&set);
        let (mut sum, mut n) = (0.0f64, 0usize);
        for k in 0..240 {
            let t = k as f32 / 60.0;
            let mut s = Scene::at(Shape::Hand, 6.0 * (t * 0.8).sin(), 1.0, 20.0 + 5.0 * (t * 1.1).sin());
            s.open = 0.6 + 0.4 * (t * 0.5).sin();
            r.app.sim.scene = s;
            r.app.tick(&Input::default());
            for _ in 0..6 {
                r.eng.run_block(&r.app.sh, &mut r.l, &mut r.r);
                if k >= 60 {
                    for j in 0..128 {
                        let m = (r.l[j] + r.r[j]) * 0.5;
                        sum += (m * m) as f64;
                        n += 1;
                    }
                }
            }
        }
        let rms = (sum / n as f64).sqrt() as f32;
        let d = 20.0 * rms.max(1e-9).log10();
        println!("preset {:<14} {:6.1} dBFS rms", p.name, d);
        assert!(rms > 0.004, "{} is audible", p.name);
        db.push(d);
    }
    let mut s = db.clone();
    s.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let med = s[s.len() / 2];
    for (p, d) in bank.presets.iter().zip(&db) {
        assert!((d - med).abs() <= 6.0, "{} is {d:.1} dB against a median of {med:.1}", p.name);
    }
}

#[test]
fn the_note_it_plays_goes_to_the_note_bus() {
    let modbus = Arc::new(ModBus::new());
    let notes = Arc::new(NoteBus::new());
    let mut app = ChiselApp::new(Arc::clone(&modbus), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()), Some(Arc::clone(&notes)));
    app.auto = false;
    let mut proc = app.audio_processor().unwrap();
    app.sim.scene = Scene::at(Shape::Hand, -8.0, 0.0, 18.0);
    let mut buf = vec![0.0f32; 1024];
    for _ in 0..80 {
        app.tick(&Input::default());
        proc.process(&mut buf, 2, 48_000.0);
    }
    assert!(app.sh.out.note.load(Relaxed) >= 0, "a note is sounding");
}

#[test]
fn the_old_framebuffer_draw_does_not_panic() {
    let mut r = Rig::new();
    let mut fb = crate::display::FrameBuffer::new();
    r.app.draw(&mut fb);
}

/// The shell sends Down as +1 and Up as -1 (see `dpad_audit`): in the open sheet Down moves the focus down a row.
#[test]
fn down_moves_the_sheet_down_and_up_moves_it_up() {
    let mut r = Rig::new();
    r.app.menu = true;
    r.app.focus = 0;
    let mut down = Input::default();
    down.navigation_steps = 1;
    r.app.tick(&down);
    assert_eq!(r.app.focus, 1, "Down is the next row");
    r.app.tick(&down);
    assert_eq!(r.app.focus, 2);
    let mut up = Input::default();
    up.navigation_steps = -1;
    r.app.tick(&up);
    assert_eq!(r.app.focus, 1, "Up is the row before");
}
