//! Stress of the Patch map through the real Slint shell frame (`map_frame`): real pointer
//! events, hardware input (`MapNav`) and every `MapEvent` the panels can raise, in random
//! order, with hostile numbers, window resizes and patch edits under the pointer. Run:
//! `cargo run --example slint_home_live -- --render-map-stress OUT_DIR` (scratch saves only).
use super::*;
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Platform, PlatformError, WindowAdapter};
use slint::{LogicalPosition, PhysicalSize, Rgb8Pixel, SharedPixelBuffer};
use slint::platform::{PointerEventButton, WindowEvent};

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: usize) -> usize { (self.next() % (n.max(1) as u64)) as usize }
    fn f(&mut self) -> f32 { (self.next() >> 40) as f32 / (1u64 << 24) as f32 }
    fn chance(&mut self, p: f32) -> bool { self.f() < p }
    fn nasty(&mut self) -> f32 {
        const W: [f32; 12] = [0.0, -0.0, 1.0, -1.0, 1e9, -1e9, f32::MAX, f32::NAN, f32::INFINITY, f32::NEG_INFINITY, f32::MIN_POSITIVE, 1e-30];
        if self.chance(0.5) { W[self.below(W.len())] } else { (self.f() - 0.2) * 1200.0 }
    }
    /// An index: usually small, sometimes enormous.
    fn idx(&mut self) -> usize { if self.chance(0.1) { [usize::MAX, usize::MAX / 2, 1 << 40, 99_999][self.below(4)] } else { self.below(24) } }
}

fn rss_kb() -> usize {
    let out = std::process::Command::new("ps").args(["-o", "rss=", "-p", &std::process::id().to_string()]).output().unwrap();
    String::from_utf8_lossy(&out.stdout).trim().parse().unwrap_or(0)
}

pub fn render(directory: &str) {
    let scratch = std::env::temp_dir().join(format!("portamax-map-stress-{}", std::process::id()));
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
    let seeds: u64 = std::env::var("MAP_STRESS_SEEDS").ok().and_then(|s| s.parse().ok()).unwrap_or(4);
    let steps: usize = std::env::var("MAP_STRESS_STEPS").ok().and_then(|s| s.parse().ok()).unwrap_or(6000);
    for seed in 0..seeds {
        stress(&ui, &window, seed, steps);
    }
    let _ = std::fs::remove_dir_all(&scratch);
    println!("map stress passed ({seeds} seeds x {steps} steps)");
}

fn stress(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow, seed: u64, steps: usize) {
    window.set_size(PhysicalSize::new(800, 480));
    ui.set_splash_active(false); ui.set_on_home(true); ui.set_home_tiles(true); ui.set_play_view(5);
    ui.set_map_zoom_title("".into()); ui.set_map_choices_title("".into()); ui.set_map_choices(Rc::new(slint::VecModel::<slint::SharedString>::default()).into());
    ui.set_map_palette_open(false); ui.set_map_bus_open(false);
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
    let roles = rig::Roles::new(manifests.clone());
    let map_roles = RefCell::new(rig::Roles::new(manifests.clone()));
    let wiring = rig::Wiring { notes: Arc::clone(&notes), audio: Arc::clone(&audio), mixer: Arc::clone(&mixer), modbus: Arc::clone(&modbus) };
    let _ = std::fs::remove_dir_all(patch::saves_dir());
    let m = Rc::new(RefCell::new(MapUi::new()));
    wire_map(ui, &m);
    { let mm = Rc::clone(&m); ui.on_f_clicked(move |i| match i { 0 => mm.borrow_mut().pending.push(MapEvent::Back), 1 => mm.borrow_mut().pending.push(MapEvent::F(0)), 2 => mm.borrow_mut().pending.push(MapEvent::F(1)), _ => {} }); }
    ui.set_play_view(0);
    slint::platform::update_timers_and_animations(); window.request_redraw(); window.draw_if_needed(|r| { let mut px = SharedPixelBuffer::<Rgb8Pixel>::new(800, 480); r.render(px.make_mut_slice(), 800); });
    ui.set_play_view(5);
    let idle = MapNav { dx: 0, dy: 0, press: false, cancel: false, l1: false, r1: false, fit: false };
    let mut times: Vec<f32> = Vec::new();
    let mut frame_nav = |nav: MapNav, render: bool| {
        slint::platform::update_timers_and_animations();
        let (mut open_app, mut leave) = (None, false);
        let t = std::time::Instant::now();
        { let mut mm = m.borrow_mut(); let mut a = apps.borrow_mut(); map_frame(ui, &mut mm, &mut map_roles.borrow_mut(), &mut a, None, &wiring, &mut open_app, &mut leave, nav); }
        if render {
            window.request_redraw();
            let (w, h) = (window.size().width.clamp(1, 4000), window.size().height.clamp(1, 4000));
            window.draw_if_needed(|r| { let mut px = SharedPixelBuffer::<Rgb8Pixel>::new(w, h); r.render(px.make_mut_slice(), w as usize); });
        }
        times.push(t.elapsed().as_secs_f32() * 1000.0);
        // Leaving or opening an app ends the map's frame loop in the shell; here it only resets.
        if leave { m.borrow_mut().pending.clear(); ui.set_play_view(5); }
    };
    frame_nav(idle, true); frame_nav(idle, true);
    // A patch with every chosen app on it and some cables, so there is something under every pointer.
    {
        let mut mm = m.borrow_mut();
        let mut a = apps.borrow_mut();
        let names: Vec<String> = a.iter().map(|(n, _)| n.clone()).collect();
        let p = &mut mm.book.patches[0];
        for (i, n) in names.iter().enumerate() { p.add_at(n, (i % 4) as f32 * 190., (i / 4) as f32 * 160.); }
        let mut rng = Rng(seed + 1000);
        for _ in 0..40 {
            let (x, y) = (&names[rng.below(names.len())], &names[rng.below(names.len())]);
            for kind in 0..3 {
                if let Ok(patch_map::Plan::Link(l)) = patch_map::plan(&mm.ports, kind, x, y) {
                    let _ = mm.book.patches[0].link(l, &mut a[..], &roles, &wiring);
                }
            }
        }
    }
    frame_nav(idle, true);
    let rss0 = rss_kb();
    let mut rng = Rng(0xBEEF + seed);
    let mut ring: Vec<String> = Vec::new();
    let ev = |e: WindowEvent| ui.window().dispatch_event(e);
    let hint_ok = |what: &str| { let h = ui.get_hint_text().to_string(); assert!(contract::hint_problems(&h).is_empty(), "{what}: hint {h:?} breaks the control contract: {:?}", contract::hint_problems(&h)); };
    let mut down_now = false;
    let mut counts = [0usize; 8];
    let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        for step in 0..steps {
            // Window coordinates: mostly in the window, sometimes far outside.
            let (w, h) = (window.size().width as f32, window.size().height as f32);
            let (px, py) = if rng.chance(0.1) { ((rng.f() - 0.5) * 1e7, (rng.f() - 0.5) * 1e7) } else { (rng.f() * w, rng.f() * h) };
            let pos = LogicalPosition::new(px, py);
            let k = rng.below(100);
            let tag: String;
            match k {
                // Real pointer.
                0..=24 => {
                    counts[0] += 1;
                    tag = format!("pointer {} at {px:.0},{py:.0}", if down_now { "move" } else { "move" });
                    ev(WindowEvent::PointerMoved { position: pos });
                }
                25..=34 => { counts[0] += 1; tag = format!("press {px:.0},{py:.0}"); ev(WindowEvent::PointerPressed { position: pos, button: PointerEventButton::Left }); down_now = true; }
                35..=44 => { counts[0] += 1; tag = format!("release {px:.0},{py:.0}"); ev(WindowEvent::PointerReleased { position: pos, button: PointerEventButton::Left }); down_now = false; }
                45..=48 => { tag = format!("right/middle click {px:.0},{py:.0}"); let b = if rng.chance(0.5) { PointerEventButton::Right } else { PointerEventButton::Middle }; ev(WindowEvent::PointerPressed { position: pos, button: b }); ev(WindowEvent::PointerReleased { position: pos, button: b }); }
                49..=52 => { counts[1] += 1; let d = if rng.chance(0.3) { 1e6 * (rng.f() - 0.5) } else { (rng.f() - 0.5) * 200. }; tag = format!("scroll {d} at {px:.0},{py:.0}"); ev(WindowEvent::PointerScrolled { position: pos, delta_x: 0., delta_y: d }); }
                53 => { tag = "pointer exited".into(); ev(WindowEvent::PointerExited); down_now = false; }
                // Hostile numbers straight at the map's callbacks (what the panel would raise).
                54..=60 => { counts[2] += 1; let (kk, x, y) = (rng.below(5) as i32 - 1, rng.nasty(), rng.nasty()); tag = format!("Ptr({kk},{x},{y})"); m.borrow_mut().pending.push(MapEvent::Ptr(kk, x, y)); }
                61..=63 => { let (x, y, d) = (rng.nasty(), rng.nasty(), rng.nasty()); tag = format!("Wheel({x},{y},{d})"); m.borrow_mut().pending.push(MapEvent::Wheel(x, y, d)); }
                64..=66 => { let (x, y, s) = (rng.nasty(), rng.nasty(), rng.nasty()); tag = format!("Pinch({x},{y},{s})"); let mut mm = m.borrow_mut(); mm.pending.push(MapEvent::PinchStart); mm.pending.push(MapEvent::Pinch(x, y, s)); }
                67 => { tag = "ZoomStep spam".into(); let mut mm = m.borrow_mut(); for i in 0..50 { mm.pending.push(MapEvent::ZoomStep(if i % 3 == 0 { -1 } else { 1 })); } }
                68 => { tag = "Fit".into(); m.borrow_mut().pending.push(MapEvent::Fit); }
                // Every other panel event, with indices that may not exist.
                69..=84 => {
                    counts[3] += 1;
                    let (a, b, c) = (rng.idx(), rng.idx(), rng.idx());
                    let (x, y) = (rng.nasty(), rng.nasty());
                    let e = match rng.below(34) {
                        0 => MapEvent::LinkMove(a, b, rng.chance(0.5), x, y),
                        1 => MapEvent::LinkDrop(a, b % 3, rng.chance(0.5), x, y, rng.chance(0.5)),
                        2 => MapEvent::CableTap(a),
                        3 => MapEvent::Tab(a),
                        4 => MapEvent::Rename,
                        5 => MapEvent::Kb(a),
                        6 => MapEvent::WireRow(a),
                        7 => MapEvent::WireDelete(a),
                        8 => MapEvent::WireClose,
                        9 => MapEvent::F(a % 3),
                        10 => MapEvent::Deselect,
                        11 => MapEvent::Select(a),
                        12 => MapEvent::PalCat(a),
                        13 => MapEvent::PalPick(a),
                        14 => MapEvent::BusSrc(a),
                        15 => MapEvent::BusTgt(a),
                        16 => MapEvent::BusWire(a),
                        17 => MapEvent::BusDepth(a, [-1, 0, 1, i32::MAX, i32::MIN][b % 5]),
                        18 => MapEvent::BusInvert(a),
                        19 => MapEvent::BusRemove(a),
                        20 => MapEvent::Close,
                        21 => MapEvent::MoveBox(a, x, y),
                        22 => MapEvent::Tap(a),
                        23 => MapEvent::Hold(a),
                        24 => MapEvent::Back,
                        25 => MapEvent::Row(a),
                        26 => MapEvent::RowHold(a),
                        27 => MapEvent::Choice(a),
                        28 => MapEvent::Cancel,
                        29 => MapEvent::DRow(a),
                        30 => MapEvent::DHold(a),
                        31 => MapEvent::OpenApp,
                        32 => MapEvent::ZoomTo(a),
                        _ => MapEvent::DeletePatch,
                    };
                    let _ = c;
                    // Deleting the whole patch every time would empty the run; keep it rare.
                    if matches!(e, MapEvent::DeletePatch) && !rng.chance(0.15) { tag = "skip DeletePatch".into(); } else { tag = format!("{e:?}"); m.borrow_mut().pending.push(e); }
                }
                // The window changes size under the gesture.
                85..=87 => {
                    let (nw, nh) = if rng.chance(0.2) { (1 + rng.below(40) as u32, 1 + rng.below(40) as u32) } else { (200 + rng.below(1400) as u32, 120 + rng.below(800) as u32) };
                    tag = format!("resize {nw}x{nh}");
                    window.set_size(PhysicalSize::new(nw, nh));
                    if rng.chance(0.3) { let (cw, ch) = (rng.nasty(), rng.nasty()); m.borrow_mut().canvas = (cw, ch); }
                }
                // A box deleted under the pointer: remove the app from the patch while it is held.
                88..=90 => {
                    counts[4] += 1;
                    let mut mm = m.borrow_mut();
                    let mut a = apps.borrow_mut();
                    let t = mm.tab.min(mm.book.patches.len() - 1);
                    let n = mm.book.patches[t].boxes.len();
                    if n > 0 {
                        let name = mm.book.patches[t].boxes[rng.below(n)].app.clone();
                        let gone = mm.book.patches[t].remove(&name);
                        for l in &gone { patch::release_link(l, &mm.book.patches[t].links, &mut a[..], &wiring); }
                        tag = format!("remove {name} from the patch under the pointer");
                    } else {
                        tag = "nothing to remove".into();
                        mm.book.patches[t].add_at("Spring", 10., 10.);
                    }
                }
                // Put apps back so there is always something to hit.
                91..=93 => {
                    let mut mm = m.borrow_mut();
                    let t = mm.tab.min(mm.book.patches.len() - 1);
                    let name = subset[rng.below(subset.len())].name.clone();
                    mm.book.patches[t].add_at(&name, rng.nasty().clamp(-300., 900.), rng.nasty().clamp(-300., 700.));
                    tag = format!("add {name}");
                }
                // Hardware: D-pad, centre, BACK, L1/R1, fit.
                _ => {
                    counts[5] += 1;
                    let nav = MapNav { dx: rng.below(3) as i32 - 1, dy: rng.below(3) as i32 - 1, press: rng.chance(0.3), cancel: rng.chance(0.15), l1: rng.chance(0.1), r1: rng.chance(0.1), fit: rng.chance(0.05) };
                    tag = format!("nav dx{} dy{} press{} cancel{} l1{} r1{} fit{}", nav.dx, nav.dy, nav.press, nav.cancel, nav.l1, nav.r1, nav.fit);
                    ring.push(tag.clone());
                    if ring.len() > 14 { ring.remove(0); }
                    frame_nav(nav, step % 16 == 0);
                    continue;
                }
            }
            ring.push(tag);
            if ring.len() > 14 { ring.remove(0); }
            if rng.chance(0.5) { frame_nav(idle, step % 16 == 0); }
            if step % 50 == 0 {
                let mm = m.borrow();
                assert!(!mm.book.patches.is_empty(), "there is always a patch");
                assert!(mm.tab < mm.book.patches.len(), "the tab {} exists ({} patches)", mm.tab, mm.book.patches.len());
                let v = mm.gesture.view;
                assert!(v.x.is_finite() && v.y.is_finite() && v.z.is_finite() && (patch_map::ZOOM_MIN..=patch_map::ZOOM_MAX).contains(&v.z), "view {v:?}");
                for p in &mm.book.patches {
                    let mut seen = std::collections::HashSet::new();
                    for b in &p.boxes { assert!(seen.insert(b.app.clone()), "{} is on the map twice", b.app); assert!(b.x.is_finite() && b.y.is_finite(), "box {b:?}"); }
                    for l in &p.links { assert!(seen.contains(&l.from_app()) && seen.contains(&l.to_app()), "dangling cable {l:?}"); }
                    let mut per: std::collections::HashMap<&str, usize> = Default::default();
                    for l in &p.links { if let patch::Link::Mod { target, .. } = l { *per.entry(target).or_default() += 1; } }
                    assert!(per.values().all(|n| *n <= modbus::MAX_STACK), "more than {} sources on a dial", modbus::MAX_STACK);
                }
                drop(mm);
                hint_ok("during the storm");
            }
        }
    }));
    if let Err(e) = run {
        eprintln!("MAP STRESS seed {seed} FAILED; the last events:");
        for l in &ring { eprintln!("  {l}"); }
        std::panic::resume_unwind(e);
    }
    // Let go of everything and make sure the map still works the normal way afterwards.
    ev(WindowEvent::PointerReleased { position: LogicalPosition::new(10., 10.), button: PointerEventButton::Left });
    window.set_size(PhysicalSize::new(800, 480));
    for _ in 0..4 { frame_nav(idle, true); }
    m.borrow_mut().pending.clear();
    m.borrow_mut().pending.push(MapEvent::Back);
    m.borrow_mut().pending.push(MapEvent::Cancel);
    m.borrow_mut().pending.push(MapEvent::Close);
    for _ in 0..4 { frame_nav(idle, true); }
    let rss1 = rss_kb();
    times.sort_by(|a, b| a.total_cmp(b));
    let p = |q: f32| times[((times.len() as f32 * q) as usize).min(times.len() - 1)];
    let mm = m.borrow();
    println!("map stress seed {seed}: {steps} steps ({} pointer, {} scroll, {} raw pointer, {} panel events, {} deletes under the pointer, {} hardware frames), {} frames: median {:.2} ms p99 {:.2} ms worst {:.2} ms; RSS {} -> {} KB; end state {} patches, {} boxes, {} cables",
        counts[0], counts[1], counts[2], counts[3], counts[4], counts[5], times.len(), p(0.5), p(0.99), times[times.len() - 1], rss0, rss1,
        mm.book.patches.len(), mm.book.patches.iter().map(|p| p.boxes.len()).sum::<usize>(), mm.book.patches.iter().map(|p| p.links.len()).sum::<usize>());
}
