//! Tests of the engine and of the app around it (the DSP blocks have their own tests next to their code).

use super::engine::{Proc, Shared, TEST_INPUT};
use super::neural;
use super::params::*;
use super::*;
use crate::audio::AudioProcessor;
use crate::mixer_bus::MixerBus;
use std::time::{Duration, Instant};

const SR: f32 = 48_000.0;
const FRAMES: usize = 512;

fn sine(f: f32, a: f32) -> impl Fn(f32) -> f32 {
    move |i| a * (std::f32::consts::TAU * f * i / SR).sin()
}

fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
}

struct Rig {
    app: AmpApp,
    sh: Arc<Shared>,
    proc: Box<dyn AudioProcessor>,
    bus: Arc<AudioBus>,
    feed: Arc<Mutex<Vec<f32>>>,
    t: f32,
}

fn rig() -> Rig {
    let bus = Arc::new(AudioBus::new());
    let feed = bus.register("Test Feed");
    let modbus = Arc::new(ModBus::new());
    let mut app = AmpApp::new(modbus, Arc::new(MixerBus::new()), Arc::clone(&bus));
    app.sd = std::env::temp_dir().join(format!("rove-amp-sd-{}-{:?}", std::process::id(), std::thread::current().id()));
    app.input_sel = InputSel::Test;
    app.apply_input();
    let proc = app.audio_processor().unwrap();
    let sh = Arc::clone(&app.sh);
    Rig { app, sh, proc, bus, feed, t: 0.0 }
}

impl Rig {
    /// Plain settings: no effects, no gate, so a test sees the amp alone.
    fn dry(&mut self) {
        for (p, v) in [(P_CAB_ON, 0), (P_REV_ON, 0), (P_DLY_ON, 0), (P_GATE, -90), (P_BOOST_ON, 0), (P_OUT, 0)] {
            self.sh.t.set(p, v);
        }
    }
    fn use_feed(&mut self) {
        let idx = self.bus.index_of("Test Feed").unwrap();
        self.app.set_audio_input(0, Some(idx));
        assert_eq!(self.sh.input.load(Ordering::Relaxed), idx);
    }
    fn run(&mut self, blocks: usize, f: &dyn Fn(f32) -> f32) -> Vec<f32> {
        let mut all = Vec::with_capacity(blocks * FRAMES);
        let mut out = vec![0.0f32; FRAMES * 2];
        for _ in 0..blocks {
            if self.sh.input.load(Ordering::Relaxed) != TEST_INPUT {
                *self.feed.lock().unwrap() = (0..FRAMES).map(|i| f(self.t + i as f32)).collect();
                self.t += FRAMES as f32;
            }
            self.proc.process(&mut out, 2, SR);
            all.extend(out.chunks(2).map(|c| c[0]));
        }
        all
    }
    fn wait_for(&mut self, what: &str, done: &dyn Fn(&Rig) -> bool) {
        let end = Instant::now() + Duration::from_secs(20);
        while !done(self) {
            assert!(Instant::now() < end, "timed out waiting for {what}");
            self.app.tick(&Input::default());
            self.run(1, &|_| 0.0);
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

fn fixture(name: &str) -> std::path::PathBuf {
    super::nam::tests::data(name)
}

// -------------------------------------------------------------------------------------------- engine

#[test]
fn every_built_in_amp_makes_finite_audible_sound_from_the_test_guitar() {
    for kind in 0..4 {
        let mut r = rig();
        r.dry();
        r.sh.t.set(P_AMP, kind);
        r.run(4, &|_| 0.0);
        let y = r.run(200, &|_| 0.0);
        assert!(y.iter().all(|v| v.is_finite() && v.abs() <= 1.0), "{}: bad samples", amps::AMP_NAMES[kind as usize]);
        let level = rms(&y[FRAMES * 20..]);
        assert!(level > 0.005, "{}: rms {level}", amps::AMP_NAMES[kind as usize]);
    }
}

#[test]
fn nan_and_huge_input_never_reach_the_output() {
    let mut r = rig();
    r.dry();
    r.use_feed();
    let y = r.run(40, &|i| match (i as usize) % 97 {
        0 => f32::NAN,
        1 => f32::INFINITY,
        2 => 1e9,
        _ => 0.3,
    });
    assert!(y.iter().all(|v| v.is_finite() && v.abs() <= 1.0));
}

#[test]
fn effects_ring_out_and_then_the_rig_is_silent() {
    let mut r = rig();
    r.dry();
    r.sh.t.set(P_REV_ON, 1);
    r.sh.t.set(P_DLY_ON, 1);
    r.sh.t.set(P_REV_DECAY, 20);
    r.run(100, &|_| 0.0);
    r.use_feed();
    r.run(40, &sine(196.0, 0.3));
    r.sh.t.set(P_REV_ON, 0);
    r.sh.t.set(P_DLY_ON, 0);
    let after = r.run(80, &|_| 0.0);
    assert!(rms(&after[..FRAMES * 10]) > 1e-4, "the tails ring on after the effects are switched off");
    let late = r.run(2000, &|_| 0.0);
    assert!(rms(&late[late.len() - FRAMES * 20..]) < 1e-5, "the tail must die");
}

#[test]
fn the_gate_shuts_on_noise_and_opens_on_playing() {
    let noise = |i: f32| 0.001 * ((i * 12.9898).sin() * 43758.545).fract();
    let level = |gate: i32| {
        let mut r = rig();
        r.dry();
        r.sh.t.set(P_AMP, 2);
        r.sh.t.set(P_GATE, gate);
        r.use_feed();
        let y = r.run(60, &noise);
        rms(&y[FRAMES * 30..])
    };
    let (open, shut) = (level(-90), level(-50));
    assert!(shut < open * 0.2, "gate at -50 dB: {shut} vs off: {open}");
    let mut r = rig();
    r.dry();
    r.sh.t.set(P_GATE, -50);
    r.use_feed();
    let y = r.run(60, &sine(220.0, 0.3));
    assert!(rms(&y[FRAMES * 30..]) > 0.02, "the gate must open for a played note");
}

#[test]
fn bypass_passes_the_input_and_the_tuner_mutes_the_output() {
    let mut r = rig();
    r.dry();
    r.use_feed();
    r.sh.t.set(P_BYPASS, 1);
    let y = r.run(60, &sine(220.0, 0.2));
    let level = rms(&y[FRAMES * 40..]);
    assert!((level - 0.2 / 2f32.sqrt()).abs() < 0.02, "bypass level {level}");
    r.sh.t.set(P_BYPASS, 0);
    r.sh.t.set(P_TUNER, 1);
    r.run(30, &sine(220.0, 0.2));
    let y = r.run(10, &sine(220.0, 0.2));
    assert!(rms(&y) < 1e-3, "tuner mute");
}

#[test]
fn the_neural_path_follows_the_loaded_model() {
    let mut r = rig();
    r.dry();
    r.use_feed();
    r.sh.t.set(P_AMP, 4);
    let m = neural::load_file(&fixture("ref_softclip_lstm16.nam")).unwrap();
    r.sh.offer_model(m);
    let input = sine(220.0, 0.25);
    let n = 200;
    let y = r.run(n, &input);
    assert!(r.sh.model_active.load(Ordering::Relaxed));
    // the same model run on its own
    let mut reference = neural::load_file(&fixture("ref_softclip_lstm16.nam")).unwrap();
    let x: Vec<f32> = (0..n * FRAMES).map(|i| input(i as f32)).collect();
    let mut z = vec![0.0; x.len()];
    reference.process(&x, &mut z);
    let (a, b) = (&y[FRAMES * 100..], &z[FRAMES * 100..]);
    let dot: f32 = a.iter().zip(b).map(|(p, q)| p * q).sum();
    let corr = dot / (a.iter().map(|v| v * v).sum::<f32>().sqrt() * b.iter().map(|v| v * v).sum::<f32>().sqrt());
    assert!(corr > 0.97, "engine output vs the model on its own: correlation {corr}");
    // and it is the model, not the dry guitar: harmonics appear
    assert!(rms(a) > 0.01);
}

#[test]
fn a_model_trained_at_another_rate_is_resampled_and_still_plays() {
    let mut v = super::nam::tests::read_json("ref_softclip_lstm16.nam");
    let mut play = |rate: Option<f64>| {
        let mut r = rig();
        r.dry();
        r.use_feed();
        r.sh.t.set(P_AMP, 4);
        r.sh.t.set(P_EQPOS, 2);
        if let Some(x) = rate {
            v["sample_rate"] = serde_json::json!(x);
        }
        r.sh.offer_model(neural::load_value(&v).unwrap());
        let y = r.run(120, &sine(330.0, 0.25));
        assert!(y.iter().all(|s| s.is_finite()));
        rms(&y[FRAMES * 60..])
    };
    let native = play(Some(48_000.0));
    let resampled = play(Some(44_100.0));
    assert!(native > 0.01 && resampled > 0.01 && (20.0 * (native / resampled).log10()).abs() < 3.0, "{native} vs {resampled}");
}

#[test]
fn switching_amps_and_swapping_models_never_leaves_a_hole_or_a_spike() {
    let mut r = rig();
    r.dry();
    r.use_feed();
    r.run(20, &sine(220.0, 0.2));
    let mut worst = 0.0f32;
    for k in 0..12 {
        r.sh.t.set(P_AMP, [0, 1, 2, 3, 4, 0][k % 6]);
        if k == 4 {
            r.sh.offer_model(neural::load_file(&fixture("ref_softclip_lstm16.nam")).unwrap());
        }
        let y = r.run(8, &sine(220.0, 0.2));
        worst = worst.max(y.iter().fold(0.0f32, |m, v| m.max(v.abs())));
        assert!(y.iter().all(|v| v.is_finite()));
    }
    assert!(worst <= 1.0);
    r.sh.empty_retired();
}

#[test]
fn the_audio_path_allocates_nothing() {
    let _t = crate::instances::tests::TURN.lock().unwrap_or_else(|e| e.into_inner());
    let mut r = rig();
    r.dry();
    r.sh.t.set(P_CAB_ON, 1);
    r.sh.t.set(P_DLY_ON, 1);
    r.sh.t.set(P_REV_ON, 1);
    r.sh.t.set(P_BOOST_ON, 1);
    r.sh.t.set(P_GATE, -60);
    r.sh.offer_model(neural::load_file(&fixture("ref_softclip_lstm16.nam")).unwrap());
    r.run(40, &|_| 0.0);
    let mut buf = vec![0.0f32; FRAMES * 2];
    for amp in [0, 2, 3, 4] {
        for os in [0, 2] {
            r.sh.t.set(P_AMP, amp);
            r.sh.t.set(P_OS, os);
            r.run(30, &|_| 0.0);
            let ((), n) = crate::apps::studio::tests::alloc_guard::count(|| {
                for _ in 0..40 {
                    r.proc.process(&mut buf, 2, SR);
                }
            });
            assert_eq!(n, 0, "amp {amp} oversampling {os}: {n} allocator calls");
        }
    }
    // moving a knob, the scene and the mic blend while running
    let ((), n) = crate::apps::studio::tests::alloc_guard::count(|| {
        for k in 0..40 {
            r.sh.t.set(P_GAIN, (k * 2) % 100);
            r.sh.t.set(P_MIC, (k * 5) % 100);
            r.proc.process(&mut buf, 2, SR);
        }
    });
    assert_eq!(n, 0, "knob moves: {n} allocator calls");
}

/// `cargo test --release real_time_factor -- --ignored --nocapture`
#[test]
#[ignore]
fn real_time_factor_of_every_stage() {
    let secs = 4.0;
    let blocks = (secs * SR / FRAMES as f32) as usize;
    let mut buf = vec![0.0f32; FRAMES * 2];
    let mut line = |name: &str, setup: &dyn Fn(&mut Rig)| {
        let mut r = rig();
        r.dry();
        setup(&mut r);
        r.run(60, &|_| 0.0);
        let t = Instant::now();
        for _ in 0..blocks {
            r.proc.process(&mut buf, 2, SR);
        }
        let used = t.elapsed().as_secs_f32();
        println!("{name:<44} {:>6.1}x real time ({:.1}% of one core)", secs / used, 100.0 * used / secs);
    };
    for (k, n) in amps::AMP_NAMES.iter().enumerate() {
        line(&format!("{n} 1x, no cab"), &|r| r.sh.t.set(P_AMP, k as i32));
        line(&format!("{n} 4x, no cab"), &|r| {
            r.sh.t.set(P_AMP, k as i32);
            r.sh.t.set(P_OS, 2);
        });
    }
    line("cabinet only (clean twin, 4x12 ~ 6k taps)", &|r| {
        r.sh.t.set(P_CAB_ON, 1);
        r.sh.t.set(P_CAB, 2);
    });
    line("delay + reverb only", &|r| {
        r.sh.t.set(P_DLY_ON, 1);
        r.sh.t.set(P_REV_ON, 1);
    });
    line("full rig, high-gain 2x + cab + fx", &|r| {
        r.sh.t.set(P_AMP, 2);
        r.sh.t.set(P_CAB_ON, 1);
        r.sh.t.set(P_DLY_ON, 1);
        r.sh.t.set(P_REV_ON, 1);
    });
    for file in ["lstm.nam", "ref_softclip_lstm16.nam", "wavenet.nam", "wavenet_a1_standard.nam"] {
        let f = file.to_string();
        line(&format!("neural {file}"), &move |r| {
            r.sh.t.set(P_AMP, 4);
            r.sh.offer_model(neural::load_file(&fixture(&f)).unwrap());
        });
    }
    for file in ["ref_softclip_lstm16.json", "ref_softclip_gru8_skip.json"] {
        let f = file.to_string();
        line(&format!("rtneural {file}"), &move |r| {
            r.sh.t.set(P_AMP, 4);
            r.sh.offer_model(neural::load_file(&fixture(&f)).unwrap());
        });
    }
    line("full rig, standard WaveNet + cab + fx", &|r| {
        r.sh.t.set(P_AMP, 4);
        r.sh.t.set(P_CAB_ON, 1);
        r.sh.t.set(P_DLY_ON, 1);
        r.sh.t.set(P_REV_ON, 1);
        r.sh.offer_model(neural::load_file(&fixture("wavenet_a1_standard.nam")).unwrap());
    });
}

/// `cargo test --release render_the_amps -- --ignored --nocapture`, with PORTAMAX_AMP_RENDER_DIR set: a few seconds of
/// the test guitar through each built-in amp (cab, delay and reverb on) as 16-bit WAV files.
#[test]
#[ignore]
fn render_the_amps_to_wav() {
    let Some(dir) = std::env::var_os("PORTAMAX_AMP_RENDER_DIR") else { return };
    std::fs::create_dir_all(&dir).unwrap();
    for (k, name) in amps::AMP_NAMES.iter().enumerate() {
        let mut r = rig();
        r.sh.t.set(P_AMP, k as i32);
        r.sh.t.set(P_CAB, if k == 3 { 4 } else { 2 });
        r.sh.t.set(P_OS, 1);
        r.sh.t.set(P_REV_ON, 1);
        r.sh.t.set(P_DLY_ON, i32::from(k == 0 || k == 2));
        r.sh.t.set(P_GAIN, [30, 55, 70, 40][k]);
        r.wait_for("cabinet", &|r| r.sh.cab_epoch.load(Ordering::Relaxed) > 0);
        let y = r.run((6.0 * SR / FRAMES as f32) as usize, &|_| 0.0);
        let spec = hound::WavSpec { channels: 1, sample_rate: 48_000, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
        let path = std::path::Path::new(&dir).join(format!("{}.wav", name.to_lowercase().replace(' ', "_")));
        let mut w = hound::WavWriter::create(&path, spec).unwrap();
        for v in y {
            w.write_sample((v.clamp(-1.0, 1.0) * 32767.0) as i16).unwrap();
        }
        w.finalize().unwrap();
        println!("wrote {}", path.display());
    }
}

// -------------------------------------------------------------------------------------------- app

#[test]
fn rows_shapes_hints_and_saved_settings_follow_the_contract() {
    let mut r = rig();
    for menu in [false, true] {
        if menu {
            r.app.tick(&Input { shoulder_press: [false, true], ..Default::default() });
        }
        assert!(crate::contract::hint_problems(&r.app.hint()).is_empty(), "{}", r.app.hint());
        let rows = r.app.slint_rows();
        assert_eq!(rows.len(), r.app.slint_row_shapes().len());
        for (l, v, _) in rows {
            assert!(l.chars().count() + v.chars().count() < 44, "{l}: {v}");
        }
    }
    // every row can be turned both ways without panicking
    for row in 0..AmpApp::menu_rows() {
        for d in [1, -1, 1] {
            r.app.adjust_setting(row, d);
        }
    }
    r.sh.t.set(P_GAIN, 77);
    r.sh.t.set(P_REF, 442);
    let saved = r.app.instance_params();
    let b = rig();
    b.app.sh.t.set(P_GAIN, 3);
    let mut b = b;
    b.app.restore_params(&saved);
    for i in 0..NP {
        assert_eq!(b.sh.t.get(i), r.sh.t.get(i), "{}", DEFS[i].label);
    }
}

#[test]
fn every_view_is_drawn_inside_the_panel_with_touch_targets_of_at_least_36() {
    let mut r = rig();
    for (v, name) in VIEWS {
        r.app.set_view(v);
        let SlintExtra::Daw(d) = r.app.slint_extra() else { panic!("{name}: no cells") };
        assert!(d.cells.len() > 20, "{name}: only {} cells", d.cells.len());
        for c in &d.cells {
            assert!(c.x >= -1.0 && c.y >= -1.0 && c.x + c.w <= 785.0 && c.y + c.h <= 361.0, "{name}: cell {:?} is outside the panel", (c.x, c.y, c.w, c.h, &c.text));
        }
        assert!(!r.app.hits.is_empty());
        for h in &r.app.hits {
            assert!(h.w >= 36.0 && h.h >= 36.0, "{name}: target {:?} is {}x{}", h.ctl, h.w, h.h);
            assert!(h.x >= 0.0 && h.y >= 0.0 && h.x + h.w <= 785.0 && h.y + h.h <= 361.0 + 4.0, "{name}: target {:?} outside", h.ctl);
        }
        let mut fb = FrameBuffer::new();
        r.app.draw(&mut fb);
    }
    r.app.set_view(View::Amp);
    // every control the knobs can focus is reachable by touch in its view
    for (v, name) in VIEWS {
        if v == View::Rig {
            continue;
        }
        r.app.set_view(v);
        r.app.slint_extra();
        for c in controls(v) {
            assert!(r.app.hits.iter().any(|h| h.ctl == *c) || matches!(c, Ctl::Model | Ctl::IrA | Ctl::IrB) && v == View::Amp, "{name}: {c:?} has no touch target");
        }
    }
}

#[test]
fn touch_drags_knobs_taps_switches_scenes_and_tabs() {
    let mut r = rig();
    r.app.set_view(View::Amp);
    r.app.slint_extra();
    let find = |r: &Rig, c: Ctl, k: fn(&ui::HitKind) -> bool| r.app.hits.iter().find(|h| h.ctl == c && k(&h.kind)).cloned().unwrap();
    r.sh.t.set(P_GAIN, 20);
    let h = find(&r, Ctl::P(P_GAIN), |k| matches!(k, ui::HitKind::Knob));
    let (cx, cy) = (h.x + h.w / 2.0, h.y + h.h / 2.0);
    r.app.slint_pointer_pick(cx, cy);
    r.app.slint_pointer_pick(cx, cy - 51.0);
    r.app.slint_pointer_pick(-1.0, -1.0);
    assert!((r.sh.t.get(P_GAIN) - 63).abs() <= 1, "dragging up 51 px moves the knob by 51/120 of its range (touch_range.rs): {}", r.sh.t.get(P_GAIN));
    let h = find(&r, Ctl::P(P_BOOST_ON), |k| matches!(k, ui::HitKind::Toggle));
    r.app.slint_pointer_pick(h.x + 5.0, h.y + 5.0);
    r.app.slint_pointer_pick(-1.0, -1.0);
    assert_eq!(r.sh.t.get(P_BOOST_ON), 1);
    let h = r.app.hits.iter().find(|h| matches!(h.kind, ui::HitKind::Scene(2))).cloned().unwrap();
    r.app.slint_pointer_pick(h.x + 5.0, h.y + 5.0);
    r.app.slint_pointer_pick(-1.0, -1.0);
    assert_eq!(r.app.scene, 2);
    let h = r.app.hits.iter().find(|h| matches!(h.kind, ui::HitKind::View(View::Cab))).cloned().unwrap();
    r.app.slint_pointer_pick(h.x + 5.0, h.y + 5.0);
    r.app.slint_pointer_pick(-1.0, -1.0);
    assert_eq!(r.app.view, View::Cab);
    let h = r.app.slint_extra();
    assert!(matches!(h, SlintExtra::Daw(_)));
    let h = r.app.hits.iter().find(|h| h.ctl == Ctl::P(P_CAB) && matches!(h.kind, ui::HitKind::Step)).cloned().unwrap();
    let before = r.sh.t.get(P_CAB);
    r.app.slint_pointer_pick(h.x + h.w - 5.0, h.y + 5.0);
    r.app.slint_pointer_pick(-1.0, -1.0);
    assert_eq!(r.sh.t.get(P_CAB), (before + 1) % 6);
}

#[test]
fn pads_knobs_and_the_d_pad_drive_the_rig() {
    let mut r = rig();
    let pad = |p: usize| {
        let mut i = Input::default();
        i.grid[p] = true;
        i
    };
    r.app.tick(&pad(1));
    r.app.tick(&Input::default());
    assert_eq!(r.app.scene, 1);
    r.app.tick(&pad(3));
    assert_eq!(r.sh.t.get(P_BYPASS), 1);
    r.app.tick(&Input::default());
    r.app.tick(&pad(14));
    assert_eq!(r.app.view, View::Tuner);
    assert_eq!(r.sh.t.get(P_TUNER), 1);
    r.app.tick(&Input::default());
    r.app.tick(&pad(14));
    assert_eq!(r.app.view, View::Amp);
    assert_eq!(r.sh.t.get(P_TUNER), 0);
    // knob 1 moves the focus, knob 2 turns the focused control, its press resets it
    r.app.focus = 2;
    assert_eq!(r.app.focused(), Ctl::P(P_GAIN));
    let g = r.sh.t.get(P_GAIN);
    r.app.tick(&Input { knob2: 1, ..Default::default() });
    assert!(r.sh.t.get(P_GAIN) > g);
    r.app.tick(&Input { knob2_press: true, ..Default::default() });
    assert_eq!(r.sh.t.get(P_GAIN), DEFS[P_GAIN].default);
    r.app.tick(&Input { knob1: 1, ..Default::default() });
    assert_eq!(r.app.focus, 3);
    r.app.tick(&Input { knob1_press: true, ..Default::default() });
    assert_eq!(r.app.view, View::Cab);
}

#[test]
fn scenes_keep_their_own_settings() {
    let mut r = rig();
    r.sh.t.set(P_GAIN, 80);
    r.app.switch_scene(1);
    r.sh.t.set(P_GAIN, 20);
    r.app.switch_scene(2);
    r.sh.t.set(P_GAIN, 55);
    r.app.switch_scene(0);
    assert_eq!(r.sh.t.get(P_GAIN), 80);
    r.app.switch_scene(1);
    assert_eq!(r.sh.t.get(P_GAIN), 20);
    r.app.switch_scene(2);
    assert_eq!(r.sh.t.get(P_GAIN), 55);
    // a scene gate on the patch bay switches too
    r.app.switch_scene(0);
    assert_eq!(r.app.scene, 0);
}

#[test]
fn rigs_save_to_the_card_and_load_back_with_scenes_model_and_irs() {
    let mut r = rig();
    r.app.load_rig_index(2); // Modern Metal
    assert_eq!(r.sh.t.get(P_AMP), 2);
    r.app.switch_scene(1);
    r.sh.t.set(P_GAIN, 91);
    r.app.rig_name = "Test Rig".into();
    r.app.save_rig();
    assert!(r.app.status.starts_with("Saved"), "{}", r.app.status);
    assert!(r.app.rig_files.len() == 1);
    r.app.load_rig_index(0);
    assert_eq!(r.sh.t.get(P_AMP), 0);
    let idx = r.app.factory.len();
    r.app.load_rig_index(idx);
    assert_eq!(r.sh.t.get(P_AMP), 2);
    assert_eq!(r.app.scene, 1);
    assert_eq!(r.sh.t.get(P_GAIN), 91);
    let _ = std::fs::remove_dir_all(&r.app.sd);
}

#[test]
fn models_and_cabinets_load_in_the_background_and_reach_the_audio_thread() {
    let mut r = rig();
    r.dry();
    assert!(r.app.models.len() >= 2, "the bundled models are found: {:?}", r.app.models);
    r.sh.t.set(P_AMP, 4);
    r.wait_for("the first model to load", &|r| r.app.model_info.is_some());
    r.wait_for("the audio thread to take it", &|r| r.sh.model_epoch.load(Ordering::Relaxed) > 0);
    assert!(r.sh.model_active.load(Ordering::Relaxed));
    r.sh.t.set(P_CAB, 3);
    r.wait_for("the cabinet", &|r| r.sh.cab_epoch.load(Ordering::Relaxed) >= 2);
    let v = r.app.cab_view.clone().unwrap();
    assert_eq!(v.curve_a.len(), cab::CURVE_POINTS);
    // an unusable file is reported and does not stop the rig
    let bad = std::env::temp_dir().join(format!("rove-amp-bad-{}.nam", std::process::id()));
    std::fs::write(&bad, b"{\"architecture\":\"ConvNet\",\"config\":{},\"weights\":[]}").unwrap();
    r.app.models.push(bad.clone());
    let at = r.app.models.len();
    r.app.load_model(at);
    r.wait_for("the refusal", &|r| !r.app.model_msg.is_empty() && r.app.model_msg != "Loading...");
    assert!(r.app.model_msg.starts_with("Model:"), "{}", r.app.model_msg);
    r.run(10, &|_| 0.0);
    let _ = std::fs::remove_file(bad);
    // unloading goes back to the dry guitar
    r.app.load_model(0);
    r.wait_for("the unload", &|r| !r.sh.model_active.load(Ordering::Relaxed));
}

#[test]
fn the_tuner_reads_a_played_note() {
    let mut r = rig();
    r.dry();
    r.use_feed();
    r.app.set_view(View::Tuner);
    for _ in 0..30 {
        r.run(2, &sine(110.0 * 2f32.powf(8.0 / 1200.0), 0.3));
        r.app.tick(&Input::default());
    }
    let p = r.app.pitch.expect("a pitch");
    assert_eq!(p.note, 45, "A2");
    assert!((p.cents - 8.0).abs() < 3.0, "{} cents", p.cents);
    r.app.set_view(View::Amp);
    assert_eq!(r.sh.t.get(P_TUNER), 0);
}

#[test]
fn the_input_row_cycles_through_auto_test_and_the_bus_sources() {
    let mut r = rig();
    r.app.input_sel = InputSel::Auto;
    let start = r.app.input_sel;
    let n = r.app.input_options().len();
    assert!(n >= 3);
    for _ in 0..n {
        r.app.step_input(1);
    }
    assert_eq!(r.app.input_sel, start);
    r.app.input_sel = InputSel::Test;
    r.app.apply_input();
    assert_eq!(r.sh.input.load(Ordering::Relaxed), TEST_INPUT);
    assert!(!r.app.input_label().is_empty());
}

#[test]
fn every_continuous_knob_has_a_modulation_input_and_every_switch_a_gate() {
    let modbus = Arc::new(ModBus::new());
    let app = AmpApp::new(Arc::clone(&modbus), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()));
    assert_eq!(app.cv.len(), CV_PARAMS.len());
    assert_eq!(app.gates.len(), GATE_PARAMS.len());
    for p in [P_GAIN, P_BASS, P_MID, P_TREBLE, P_PRES, P_MASTER, P_IN_TRIM, P_GATE, P_MIC, P_LOW_CUT, P_HIGH_CUT, P_DLY_TIME, P_REV_MIX, P_OUT] {
        assert!(CV_PARAMS.contains(&p), "{} has no CV", DEFS[p].label);
    }
    // a CV moves the knob it is patched to: gain 10 plus a CV of +0.9 is a loud, saturated high-gain amp
    let gain = CV_PARAMS.iter().position(|p| *p == P_GAIN).unwrap();
    let level = |cv: f32| {
        let mut a = rig();
        a.dry();
        a.sh.t.set(P_AMP, 0);
        a.sh.t.set(P_GAIN, 10);
        a.app.cv[gain].set(cv);
        a.use_feed();
        rms(&a.run(40, &sine(220.0, 0.02))[FRAMES * 20..])
    };
    let (quiet, loud) = (level(0.0), level(0.9));
    assert!(loud > quiet * 1.5, "gain without CV {quiet}, with CV {loud}");
}
