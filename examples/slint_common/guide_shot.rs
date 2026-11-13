//! One real screenshot of the Patch map with the Patch Guide on: a patch with deliberate faults,
//! drawn through the real shell frame (`map_frame`). Run:
//! `cargo run --release --example slint_home_live -- --render-patch-guide OUT_DIR` -> OUT_DIR/patch_guide.png
//! (scratch saves only; nothing in your own patches is touched).
use super::*;
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Platform, PlatformError, WindowAdapter};
use slint::{PhysicalSize, Rgb8Pixel, SharedPixelBuffer};

pub fn render(directory: &str) {
    let scratch = std::env::temp_dir().join(format!("portamax-patch-guide-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&scratch);
    std::env::set_var("PORTAMAX_SAVES_DIR", &scratch);
    struct Preview(Rc<MinimalSoftwareWindow>);
    impl Platform for Preview {
        fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> { Ok(self.0.clone()) }
    }
    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(Preview(window.clone()))).unwrap();
    let ui = LiveHomeScreen::new().unwrap();
    ui.set_splash_active(false);
    ui.set_preview_render(true);
    ui.show().unwrap();
    std::fs::create_dir_all(directory).unwrap();
    window.set_size(PhysicalSize::new(800, 480));
    ui.set_splash_active(false); ui.set_on_home(true); ui.set_home_tiles(true); ui.set_play_view(5);
    let manifests = manifest::discover(std::path::Path::new(APPS_DIR));
    let modbus = Arc::new(ModBus::new());
    let audio = Arc::new(AudioBus::new());
    let mixer = Arc::new(MixerBus::new());
    let notes = Arc::new(note_bus::NoteBus::new());
    let registry = Registry::new(registry::standard_context(
        Arc::new(AtomicF32::new(1000.0)), Arc::new(audio_devices::AudioDeviceState::new("Offline preview".into())),
        Arc::new(AtomicF32::new(0.1)), Arc::new(AtomicF32::new(3.0)), Arc::clone(&modbus), Arc::clone(&audio),
        Arc::new(AtomicF32::new(1.0)), Arc::clone(&mixer), Arc::new(apps::prism::PrismCcTargets::new()),
        Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(midi_map::MidiMap::new()),
        Arc::new(theme::ThemeColor::new(theme::ACCENT_DEFAULT_HUE, theme::ACCENT_DEFAULT_SAT, theme::ACCENT_DEFAULT_VAL)),
        Arc::new(theme::ThemeColor::new(theme::BG_DEFAULT_HUE, theme::BG_DEFAULT_SAT, theme::BG_DEFAULT_VAL)),
        Arc::clone(&notes),
    ));
    let wanted = ["marbles", "plaits", "clouds", "cv_tools", "stages", "braids", "rings", "tides", "peaks", "warps", "pads", "mixer"];
    let subset: Vec<_> = manifests.iter().filter(|x| wanted.contains(&x.id.as_str())).cloned().collect();
    let apps = RefCell::new(registry.build(&subset));
    let _roles = rig::Roles::new(manifests.clone());
    let map_roles = RefCell::new(rig::Roles::new(manifests.clone()));
    let wiring = rig::Wiring { notes: Arc::clone(&notes), audio: Arc::clone(&audio), mixer: Arc::clone(&mixer), modbus: Arc::clone(&modbus) };
    let _ = std::fs::remove_dir_all(patch::saves_dir());
    let m = Rc::new(RefCell::new(MapUi::new()));
    wire_map(&ui, &m);
    ui.set_play_view(5);
    let idle = MapNav { dx: 0, dy: 0, press: false, cancel: false, l1: false, r1: false, fit: false };
    let frame = || {
        slint::platform::update_timers_and_animations();
        let (mut open_app, mut leave) = (None, false);
        let mut mm = m.borrow_mut(); let mut a = apps.borrow_mut();
        map_frame(&ui, &mut mm, &mut map_roles.borrow_mut(), &mut a, None, &wiring, &mut open_app, &mut leave, idle);
    };
    frame(); frame();
    {
        let mut mm = m.borrow_mut();
        let p = &mut mm.book.patches[0];
        // A healthy chain (Plaits -> Clouds -> Mixer), then faults a beginner makes.
        p.add_at("Plaits", 0., 0.); p.add_at("Clouds", 190., 0.); p.add_at("Braids", 0., 170.);
        p.add_at("Rings", 190., 170.); p.add_at("Warps", 380., 0.); p.add_at("Not Installed", 380., 170.);
        p.links.push(patch::Link::Audio { from: "Plaits".into(), to: "Clouds".into(), port: 0, out: 0 });
        // Braids is cut from the Mixer and has no cable: it makes sound nobody hears.
        p.mixer_cut.push("Braids".into());
        // Warps has two audio inputs and nothing plugged in; Rings is patched into itself.
        p.links.push(patch::Link::Audio { from: "Rings".into(), to: "Rings".into(), port: 0, out: 0 });
    }
    // Let the guide's half-second timer lapse so the first frame after the edit re-checks.
    m.borrow_mut().guide_at = None;
    frame(); frame();
    window.request_redraw();
    let (w, h) = (window.size().width, window.size().height);
    let mut px = SharedPixelBuffer::<Rgb8Pixel>::new(w, h);
    window.draw_if_needed(|r| { r.render(px.make_mut_slice(), w as usize); });
    let path = std::path::Path::new(directory).join("patch_guide.png");
    let mut enc = png::Encoder::new(std::io::BufWriter::new(std::fs::File::create(&path).unwrap()), w, h);
    enc.set_color(png::ColorType::Rgb); enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(px.as_bytes()).unwrap();
    let g = m.borrow();
    for f in &g.guide { println!("{:?} {:?} {:?}: {}", f.severity, f.rule, f.boxes, f.message); }
    let _ = std::fs::remove_dir_all(&scratch);
    println!("wrote {}", path.display());
}
