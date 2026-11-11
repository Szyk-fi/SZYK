//! The four camera apps end to end: a real picture goes through the hub (capture thread, vision thread, nets),
//! into the calibration bank and out of the audio processor onto the ModBus.

use super::camapp::{CamApp, CamKind};
use super::hub::{Hub, SourceSpec};
use crate::app::App;
use crate::apps::{color_motion::ColorMotionKind, crowd::CrowdKind, face::FaceKind, gesture::GestureKind};
use crate::modbus::ModBus;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn sample(name: &str) -> SourceSpec {
    SourceSpec::Path(root().join("assets/camera/samples").join(name))
}

fn make(kind: Box<dyn CamKind>, save: Option<PathBuf>) -> (CamApp, Arc<Hub>, Arc<ModBus>) {
    let hub = Hub::new();
    let bus = Arc::new(ModBus::new());
    let app = CamApp::new(kind, Arc::clone(&hub), Arc::clone(&bus), root(), save);
    (app, hub, bus)
}

/// Runs the audio processor in 256-frame blocks until `done` is true or the time is up.
fn pump(app: &mut CamApp, secs: u64, mut done: impl FnMut() -> bool) -> bool {
    let mut p = app.audio_processor().expect("camera apps have an audio processor");
    let mut buf = vec![0.0f32; 512];
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(secs) {
        p.process(&mut buf, 2, 48000.0);
        if done() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    false
}

fn level(bus: &ModBus, port: &str) -> f32 {
    bus.peek_source(bus.source_index(port).unwrap_or_else(|| panic!("{port} is a declared source")))
}

#[test]
fn nothing_reaches_the_bus_and_no_camera_opens_until_permission_is_given() {
    let (mut app, hub, bus) = make(Box::new(GestureKind::new(None)), None);
    assert!(!hub.settings.permitted.load(std::sync::atomic::Ordering::SeqCst), "the camera switch starts off");
    app.on_enter();
    // The default source is the webcam: without the switch nothing may open or be analysed.
    std::thread::sleep(Duration::from_millis(600));
    assert!(!hub.stats.camera_on.load(std::sync::atomic::Ordering::SeqCst), "the webcam is closed");
    assert!(!hub.latest().active);
    assert_eq!(level(&bus, "Gesture: Hands"), 0.0);
}

#[test]
fn a_fist_in_a_real_photo_raises_the_fist_gate_and_a_pointing_hand_the_point_gate() {
    for (pic, port) in [("fist.jpg", "Fist"), ("pointing_up.jpg", "Point")] {
        let (mut app, hub, bus) = make(Box::new(GestureKind::new(None)), None);
        app.on_enter();
        hub.set_source(sample(pic));
        let ports: Vec<String> = ["L", "R"].iter().map(|s| format!("Gesture: {s} {port}")).collect();
        let ok = pump(&mut app, 40, || ports.iter().any(|p| level(&bus, p) > 0.5));
        assert!(ok, "{pic}: gate {port} never rose; hands = {}", level(&bus, "Gesture: Hands"));
        assert!(level(&bus, "Gesture: Hands") > 0.0);
        // The measured speed of the whole chain is recorded for the work log.
        eprintln!("{pic}: analysis {:.1} fps, latency {:.0} ms, {}x{}", hub.stats.analysis_fps.get(), hub.stats.latency_ms.get(), hub.stats.frame_w.load(std::sync::atomic::Ordering::SeqCst), hub.stats.frame_h.load(std::sync::atomic::Ordering::SeqCst));
    }
}

#[test]
fn the_face_app_reads_a_smiling_portrait_and_a_frontal_head() {
    let (mut app, hub, bus) = make(Box::new(FaceKind), None);
    app.on_enter();
    hub.set_source(sample("portrait.jpg"));
    assert!(pump(&mut app, 40, || level(&bus, "Face: Smile") > 0.2), "smile stays low on a smiling face: {}", level(&bus, "Face: Smile"));
    let yaw = level(&bus, "Face: Yaw");
    assert!(yaw.abs() < 0.5, "a near-frontal head is near the middle of the yaw range: {yaw}");
}

#[test]
fn the_crowd_app_counts_the_crew_in_a_group_photo() {
    let (mut app, hub, bus) = make(Box::new(CrowdKind), None);
    app.on_enter();
    hub.set_source(sample("crew_artemis2_4.jpg"));
    let bank = Arc::clone(app.bank());
    let want = bank.index_of("Headcount").expect("a Headcount channel");
    assert!(pump(&mut app, 60, || bank.chans[want].raw.get() >= 3.5), "headcount raw = {}", bank.chans[want].raw.get());
    assert_eq!(bank.chans[want].raw.get().round(), 4.0, "four astronauts in the picture");
    let _ = level(&bus, "Crowd: Headcount");
}

#[test]
fn the_colour_app_sees_the_dominant_colour_of_a_real_photo() {
    let (mut app, hub, bus) = make(Box::new(ColorMotionKind), None);
    app.on_enter();
    hub.set_source(sample("portrait.jpg"));
    let bank = Arc::clone(app.bank());
    let bi = bank.index_of("Brightness").unwrap();
    assert!(pump(&mut app, 40, || bank.chans[bi].raw.get() > 0.0), "no colour reading arrived");
    // The mean luminance of portrait.jpg measured independently with PIL is 0.302.
    let raw = bank.chans[bi].raw.get();
    assert!((raw - 0.30).abs() < 0.04, "brightness reading {raw}, expected about 0.30");
    // The output follows through the smoother towards the same number.
    assert!(pump(&mut app, 30, || (level(&bus, "Color Motion: Brightness") - raw).abs() < 0.05), "smoothed output never reached {raw}: {}", level(&bus, "Color Motion: Brightness"));
    // A still picture has no motion.
    assert!(level(&bus, "Color Motion: Motion") < 0.1);
}

#[test]
fn every_touch_target_is_at_least_36_px_and_inside_the_screen() {
    let (app, _hub, _bus) = make(Box::new(CrowdKind), None);
    for b in app.touch_targets() {
        assert!(b.w >= 36 && b.h >= 36, "{:?} is {}x{}", b.act, b.w, b.h);
        assert!(b.x >= 0 && b.y >= 0 && b.x + b.w <= 800 && b.y + b.h <= 480, "{:?} sits outside the 800x480 screen", b.act);
    }
}

#[test]
fn a_saved_mapping_round_trips_range_invert_and_smoothing() {
    let dir = std::env::temp_dir().join(format!("camai_save_{}", std::process::id()));
    let path = dir.join("face.json");
    let (mut a, _h, _b) = make(Box::new(FaceKind), Some(path.clone()));
    a.bank().chans[1].lo.set(0.11);
    a.bank().chans[1].hi.set(0.44);
    a.bank().chans[1].invert.store(true, std::sync::atomic::Ordering::Relaxed);
    a.bank().smooth.set(0.8);
    a.save_now().unwrap();
    drop(a);
    let (b, _h, _bus) = make(Box::new(FaceKind), Some(path));
    let c = &b.bank().chans[1];
    assert!((c.lo.get() - 0.11).abs() < 0.01 && (c.hi.get() - 0.44).abs() < 0.01, "range {}..{}", c.lo.get(), c.hi.get());
    assert!(c.invert.load(std::sync::atomic::Ordering::Relaxed));
    assert!((b.bank().smooth.get() - 0.8).abs() < 0.02);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_camera_switch_is_not_part_of_what_is_saved() {
    let dir = std::env::temp_dir().join(format!("camai_priv_{}", std::process::id()));
    let path = dir.join("g.json");
    let (mut a, hub, _b) = make(Box::new(GestureKind::new(None)), Some(path.clone()));
    hub.set_permitted(true);
    a.save_now().unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    drop(a);
    let (_b2, hub2, _) = make(Box::new(GestureKind::new(None)), Some(path));
    assert!(!hub2.settings.permitted.load(std::sync::atomic::Ordering::SeqCst), "a fresh start has the camera off even though it was on when saved: {text}");
    let _ = std::fs::remove_dir_all(dir);
}

/// Writes what each app shows with a real picture on the camera to `target/camera-stills/<app>.png`
/// (the app's own 640x360 screen, scaled 1.25x to the 800x480 panel by the shell). Only when
/// `PORTAMAX_CAMERA_STILLS=1`; it also checks the preview is not blank.
#[test]
fn render_the_four_screens_with_real_pictures() {
    if std::env::var("PORTAMAX_CAMERA_STILLS").is_err() {
        return;
    }
    let out = root().join("target/camera-stills");
    std::fs::create_dir_all(&out).unwrap();
    let cases: Vec<(&str, Box<dyn CamKind>, &str)> = vec![
        ("gesture", Box::new(GestureKind::new(None)), "left_hands.jpg"),
        ("face", Box::new(FaceKind), "portrait.jpg"),
        ("crowd", Box::new(CrowdKind), "crew_challenger_7.jpg"),
        ("color_motion", Box::new(ColorMotionKind), "crew_artemis2_4.jpg"),
    ];
    for (name, kind, pic) in cases {
        let (mut app, hub, bus) = make(kind, None);
        app.on_enter();
        hub.set_source(sample(pic));
        let bank = Arc::clone(app.bank());
        assert!(pump(&mut app, 60, || bank.chans.iter().any(|c| c.raw.get() != 0.0)), "{name}: nothing was read from {pic}");
        // Let the smoothers settle and a few preview frames arrive.
        pump(&mut app, 3, || false);
        let _ = &bus;
        let mut fb = crate::display::FrameBuffer::new();
        app.draw(&mut fb);
        let px = fb.buffer();
        let mut img = image::RgbImage::new(crate::display::WIDTH as u32, crate::display::HEIGHT as u32);
        for (i, p) in px.iter().enumerate() {
            img.put_pixel((i % crate::display::WIDTH) as u32, (i / crate::display::WIDTH) as u32, image::Rgb([(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
        }
        let big = image::imageops::resize(&img, 800, 450, image::imageops::FilterType::Nearest);
        big.save(out.join(format!("{name}.png"))).unwrap();
        let distinct: std::collections::HashSet<u32> = px.iter().copied().collect();
        assert!(distinct.len() > 200, "{name}: the screen has only {} colours", distinct.len());
    }
}

#[test]
fn the_dominant_colour_of_orange_flight_suits_is_orange_not_the_dark_backdrop() {
    let (mut app, hub, _bus) = make(Box::new(ColorMotionKind), None);
    app.on_enter();
    hub.set_source(sample("crew_artemis2_4.jpg"));
    let bank = Arc::clone(app.bank());
    assert!(pump(&mut app, 40, || bank.chans[1].raw.get() > 0.0), "no colour reading arrived");
    let (h, s, v) = (bank.chans[0].raw.get(), bank.chans[1].raw.get(), bank.chans[2].raw.get());
    assert!((0.03..0.12).contains(&h), "hue {:.0} degrees is not orange", h * 360.0);
    assert!(s > 0.5 && v > 0.4, "saturation {s} value {v}");
}
