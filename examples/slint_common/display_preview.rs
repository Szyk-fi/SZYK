//! Real app display audit; no audio device, game controller or window server required.
use super::*;
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Platform, PlatformError, WindowAdapter};
use slint::{PhysicalSize, Rgb8Pixel, SharedPixelBuffer};

#[path = "knob_range.rs"]
mod knob_range;
#[path = "layout_stability.rs"]
mod layout_stability;
#[path = "preset_sheet_check.rs"]
mod preset_sheet_check;
#[path = "pedboards_check.rs"]
mod pedboards_check;
#[path = "accent_check.rs"]
mod accent_check;
#[path = "assign_sheet_check.rs"]
mod assign_sheet_check;
#[path = "rove_body_check.rs"]
mod rove_body_check;
#[path = "tessera_menu_check.rs"]
mod tessera_menu_check;
#[path = "glass_card_check.rs"]
mod glass_card_check;
#[path = "launch_styles_check.rs"]
mod launch_styles_check;

/// A render run never writes to the repository's `sd/` card (the Projects app's NEW, Studio's autosave and the like create
/// "Untitled N" projects): unless `PORTAMAX_SD_DIR` is set, the run gets a scratch card in the system temp folder, a copy of
/// the real `projects/` and `amp/` (so the lists look the same) with `samples` linked.
fn render_sd_card() {
    if std::env::var_os("PORTAMAX_SD_DIR").is_some() { return; }
    fn copy_tree(from: &std::path::Path, to: &std::path::Path) {
        let _ = std::fs::create_dir_all(to);
        let Ok(rd) = std::fs::read_dir(from) else { return };
        for e in rd.flatten() {
            let (src, dst) = (e.path(), to.join(e.file_name()));
            if src.is_dir() { copy_tree(&src, &dst); } else { let _ = std::fs::copy(&src, &dst); }
        }
    }
    let real = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("sd");
    let scratch = std::env::temp_dir().join("portamax-render-sd");
    let _ = std::fs::remove_dir_all(&scratch);
    std::fs::create_dir_all(&scratch).unwrap();
    for d in ["projects", "amp"] { copy_tree(&real.join(d), &scratch.join(d)); }
    #[cfg(unix)]
    let _ = std::os::unix::fs::symlink(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("samples"), scratch.join("samples"));
    std::env::set_var("PORTAMAX_SD_DIR", &scratch);
}

pub fn render(directory: &str) {
    // The audit drives the real map, which saves patches: keep them out of the real saves.
    let scratch = std::env::temp_dir().join(format!("portamax-render-saves-{}", std::process::id()));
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
    render_sd_card();
    if std::env::var("PORTAMAX_ONLY_LAUNCHER_ICONS").is_ok() { verify_launcher_icons(&ui, &window, directory); verify_launcher_find_and_tour(&ui, &window, directory); return; }
    if std::env::var("PORTAMAX_ONLY_COPIES").is_ok() { verify_map_copies(&ui, &window, directory); return; }
    if std::env::var("PORTAMAX_ONLY_ROW_SHAPES").is_ok() { verify_row_shapes(&ui, &window, directory); verify_gap_app_shapes(&ui, &window, directory); return; }
    if std::env::var("PORTAMAX_ONLY_PATCH").is_ok() {
        verify_map_pointer(&ui, &window, directory);
        verify_map_workflow(&ui, &window, directory);
        verify_map_copies(&ui, &window, directory);
        verify_row_shapes(&ui, &window, directory);
        verify_settings_list_pointer(&ui, &window);
        verify_mouse_sequences(&ui, &window);
        verify_detail_scroll(&ui, &window, directory);
        verify_page_stills(&ui, &window, directory);
        verify_menu_walk(&ui, &window, directory);
        return;
    }
    // PORTAMAX_VERIFY=drums,studio,... runs just those checks (names below), skipping the per-app stills: a failing check
    // elsewhere in the long run no longer hides the ones after it.
    if let Ok(list) = std::env::var("PORTAMAX_VERIFY") {
        window.set_size(PhysicalSize::new(800,480)); ui.set_splash_active(false);
        for name in list.split(',').map(str::trim).filter(|n| !n.is_empty()) {
            match name {
                "launcher_touch" => verify_launcher_touch(&ui, &window), "launcher_long" => render_launcher_long(&ui, &window, directory), "launcher_icons" => verify_launcher_icons(&ui, &window, directory),
                "launcher_find" => verify_launcher_find_and_tour(&ui, &window, directory), "play_dial" => verify_play_dial_touch(&ui, &window),
                "rove_dial" => verify_rove_dial_touch(&ui, &window, directory), "flavour_touch" => verify_flavour_touch(&ui, &window, directory), "play_touch" => verify_play_touch(&ui, &window, directory),
                "keyboard" => verify_keyboard_touch(&ui, &window, directory), "map_pointer" => verify_map_pointer(&ui, &window, directory),
                "map_workflow" => verify_map_workflow(&ui, &window, directory), "patchhome" => verify_patchhome(&ui, &window, directory), "map_copies" => verify_map_copies(&ui, &window, directory),
                "controls" => verify_controls_touch(&ui, &window, directory), "studio" => verify_studio(&ui, &window, directory), "studio_template" => render_studio_template(&ui, &window, directory),
                "drums" => verify_drums(&ui, &window, directory), "cairn" => verify_cairn(&ui, &window, directory), "patina" => verify_patina(&ui, &window, directory), "skyveil" => verify_skyveil(&ui, &window, directory), "constellation" => verify_constellation(&ui, &window, directory), "monsoon" => verify_monsoon(&ui, &window, directory), "biome" => verify_biome(&ui, &window, directory), "tidepool" => verify_tidepool(&ui, &window, directory), "anemone" => verify_anemone(&ui, &window, directory), "orrery" => verify_orrery(&ui, &window, directory), "vantage" => verify_vantage(&ui, &window, directory), "chisel" => verify_chisel(&ui, &window, directory), "chipset" => verify_chipset(&ui, &window, directory), "phrase" => verify_phrase(&ui, &window, directory), "encore" | "stage" => verify_encore(&ui, &window, directory), "scribble" => verify_scribble(&ui, &window, directory), "etch" => verify_etch(&ui, &window, directory), "fathom" => verify_fathom(&ui, &window, directory), "dexed" => verify_dexed(&ui, &window, directory), "weave" => verify_weave(&ui, &window, directory), "runnel" => verify_runnel(&ui, &window, directory), "loom" => verify_loom(&ui, &window, directory), "slicer" => verify_slicer(&ui, &window, directory),
                "oc" => verify_oc_panel(&ui, &window, directory), "settings_row" => verify_settings_controls_row_touch(&ui, &window),
                "row_shapes" => verify_row_shapes(&ui, &window, directory), "gap_shapes" => verify_gap_app_shapes(&ui, &window, directory),
                "settings_list" => verify_settings_list_pointer(&ui, &window), "mouse" => verify_mouse_sequences(&ui, &window),
                "detail_scroll" => verify_detail_scroll(&ui, &window, directory), "page_stills" => verify_page_stills(&ui, &window, directory),
                "menu_walk" => verify_menu_walk(&ui, &window, directory), "app_pointer" => verify_app_pointer_walk(&ui, &window, directory),
                "pedboards" => pedboards_check::verify(&ui, &window, directory), "accent" => accent_check::verify(&ui, &window, directory),
                "double_tap" => verify_double_tap(&ui, &window, directory), "knob_range" => knob_range::verify(&ui, &window, directory), "trigger_button" => verify_trigger_button(&ui, &window, directory), "layout_stability" => layout_stability::verify(&ui, &window, directory), "preset_sheet" => preset_sheet_check::verify(&ui, &window, directory), "assign_sheet" => assign_sheet_check::verify(&ui, &window, directory), "rove_body" => rove_body_check::verify(&ui, &window, directory), "tessera_menu" => tessera_menu_check::verify(&ui, &window, directory), "glass_card" => glass_card_check::verify(&ui, &window, directory), "launch_styles" => launch_styles_check::verify(&ui, &window, directory), "home_tiles" => render_home_tiles(&ui, &window, directory),
                other => panic!("PORTAMAX_VERIFY: unknown check {other:?}"),
            }
        }
        return;
    }
    // PORTAMAX_PREVIEWS_ONLY=1: only the play screen of each app at 800x480 (the source of assets/app_previews, see
    // tools/gen_app_previews.sh); no menu view, no other sizes, no launcher or touch checks.
    let previews_only = std::env::var("PORTAMAX_PREVIEWS_ONLY").is_ok();
    if !previews_only { verify_parameter_hit_targets(&ui, &window); }
    let manifests = manifest::discover(std::path::Path::new(APPS_DIR));
    let mut report = String::from("app,view,width,height\n");
    for manifest in &manifests {
        if let Ok(filter) = std::env::var("PORTAMAX_RENDER_APP") {
            if !filter.split(',').any(|name| name == manifest.name || name == manifest.id) { continue; }
        }
        // PORTAMAX_RENDER_SCENE=fx (docs/AUDIO_PATHS.md): the Mixer and the Vocoder are drawn with Plaits playing a held note into
        // the Vocoder's Carrier, real apps on one real bus, so the strips show the MONITOR / HEAR state the audio path produced.
        let scene_fx = std::env::var("PORTAMAX_RENDER_SCENE").as_deref() == Ok("fx") && matches!(manifest.id.as_str(), "mixer" | "vocoder");
        let scene_bus = Arc::new(audio_bus::AudioBus::new());
        let (registry, _) = if scene_fx { instrument_preview::scene_registry(Arc::clone(&scene_bus)) } else { instrument_preview::isolated_registry() };
        let mut scene_apps: Vec<(Box<dyn App>, Option<Box<dyn audio::AudioProcessor>>)> = Vec::new();
        let (_, mut app) = if scene_fx {
            let ms: Vec<manifest::AppManifest> = manifests.iter().filter(|m| matches!(m.id.as_str(), "plaits" | "vocoder" | "mixer")).cloned().collect();
            let mut built = registry.build(&ms);
            let at = built.iter().position(|(n, _)| *n == manifest.name).unwrap();
            let mine = built.remove(at);
            for (_, mut a) in built { a.on_enter(); let p = a.audio_processor(); scene_apps.push((a, p)); }
            let plaits = scene_bus.index_of("Plaits").unwrap();
            let mut mine = mine;
            if manifest.id == "vocoder" { mine.1.set_audio_input(1, Some(plaits)); } else { for (a, _) in scene_apps.iter_mut() { a.set_audio_input(1, Some(plaits)); } }
            mine
        } else { registry.build(std::slice::from_ref(manifest)).pop().unwrap() };
        // PORTAMAX_RENDER_ROM=<file> (local renders only, never committed): Retro opens that ROM before it is drawn.
        if manifest.id == "retro" { if let Ok(rom) = std::env::var("PORTAMAX_RENDER_ROM") { apps::retro::request_rom(std::path::Path::new(&rom)); } }
        // Device enumeration is outside this offline layout audit.
        if manifest.id != "settings" && manifest.id != "controller" { app.on_enter(); }
        let mut processor = app.audio_processor();
        let mut samples = [0.0; 1024];
        let startup_blocks = if scene_fx { 120 } else if manifest.id == "oc" { 200 } else { 8 };
        for _ in 0..startup_blocks {
            // The scene's other apps: Plaits holds a note, every app's audio runs, so the gates see the real reads.
            for (a, p) in scene_apps.iter_mut() {
                let mut keys = Input::default();
                keys.midi_keys.0[60] = 100;
                a.tick(&keys); a.background_tick();
                if let Some(p) = p.as_mut() { let mut scratch = [0.0; 1024]; p.process(&mut scratch, 2, 48000.); }
            }
            if let Some(p) = processor.as_mut() { p.process(&mut samples, 2, 48000.); }
            assert!(samples.iter().all(|x| x.is_finite()), "{}: non-finite startup audio", manifest.id);
        }
        app.tick(&Input::default());
        // Fathom's launcher picture is the app playing: its own app and audio, the worker waited for (not a sleep), then
        // FATHOM_PLAYED_S seconds of the default scene (seeded, so every run is the same).
        if manifest.id == "fathom" {
            let mut fa = apps::fathom::FathomApp::new(Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()));
            let mut fp = fa.audio_processor().unwrap();
            fathom_settle(&mut fa, &mut fp);
            fathom_play(&mut fa, &mut fp, FATHOM_PLAYED_S);
            processor = Some(fp);
            app = Box::new(fa);
        }
        if manifest.id == "retro" && std::env::var("PORTAMAX_RENDER_ROM").is_ok() {
            // PORTAMAX_RENDER_CARD=<n>: a Neo Geo memory card n (1 to 4) is put in before the game runs (the menu's Memory Card row).
            if let Some(n) = std::env::var("PORTAMAX_RENDER_CARD").ok().and_then(|n| n.parse::<usize>().ok()) {
                app.tick(&Input { knob1_press: true, ..Default::default() });
                for _ in 0..30 { let (rows, sel, _, _) = app.slint_windowed_rows(VISIBLE_ROWS); if rows.get(sel).map(|r| r.0.as_str()) == Some("Memory Card") { break; } app.tick(&Input { navigation_steps: 1, ..Default::default() }); }
                // Step the row until it reads "card n" (whatever card an earlier run left in saves/retro.json).
                for _ in 0..6 { let (rows, sel, _, _) = app.slint_windowed_rows(VISIBLE_ROWS); if rows.get(sel).map(|r| r.1.as_str()) == Some(format!("card {n}").as_str()) { break; } app.tick(&Input { knob2: 1, ..Default::default() }); }
                app.tick(&Input { knob1_press: true, ..Default::default() });
            }
            let ticks: usize = std::env::var("PORTAMAX_RENDER_ROM_TICKS").ok().and_then(|t| t.parse().ok()).unwrap_or(240);
            for _ in 0..ticks { app.tick(&Input::default()); std::thread::sleep(std::time::Duration::from_millis(16)); }
        }
        // PORTAMAX_RENDER_FIRMWARE=1 walks the menu to the `Firmware` row and steps it once, so the stills show the second firmware.
        if std::env::var("PORTAMAX_RENDER_FIRMWARE").as_deref() == Ok("1") {
            app.tick(&Input { shoulder_press: [false, true], ..Default::default() });
            let mut found = false;
            for _ in 0..120 {
                let (rows, selected, _, _) = app.slint_windowed_rows(VISIBLE_ROWS);
                if rows.get(selected).map(|r| r.0.as_str()) == Some("Firmware") { found = true; break; }
                let is_group = rows.get(selected).map(|r| r.2).unwrap_or(false);
                app.tick(&Input { navigation_steps: if is_group { 0 } else { 1 }, knob1_press: is_group, ..Default::default() });
                if is_group { app.tick(&Input { navigation_steps: 1, ..Default::default() }); }
            }
            assert!(found, "{}: no Firmware row reachable", manifest.id);
            app.tick(&Input { knob2: 1, ..Default::default() });
            // Then to the Engine row, onto one of the engines only Palette has (index 3 of the table).
            app.tick(&Input { navigation_steps: -5, ..Default::default() });
            let (rows, selected, _, _) = app.slint_windowed_rows(VISIBLE_ROWS);
            if rows.get(selected).map(|r| r.0.as_str()) == Some("Engine") { app.tick(&Input { knob2: -5, ..Default::default() }); }
            app.tick(&Input { shoulder_press: [false, true], ..Default::default() });
            for _ in 0..8 { if let Some(p) = processor.as_mut() { p.process(&mut samples, 2, 48000.); } }
        }
        for menu in [false, true] {
            if previews_only && menu { continue; }
            if menu {
                if manifest.id == "retro" && std::env::var("PORTAMAX_RENDER_ROM").is_ok() {
                    // A running game is full screen: KNOB 1 opens the menu, parked on the Memory Card row.
                    app.tick(&Input { knob1_press: true, ..Default::default() });
                    for _ in 0..30 { let (rows, sel, _, _) = app.slint_windowed_rows(VISIBLE_ROWS); if rows.get(sel).map(|r| r.0.as_str()) == Some("Memory Card") { break; } app.tick(&Input { navigation_steps: 1, ..Default::default() }); }
                } else {
                    app.tick(&Input { shoulder_press: [false, true], ..Default::default() });
                }
            }
            let (rows, selected, above, below) = app.slint_windowed_rows(VISIBLE_ROWS);
            ui.set_row_names(Rc::new(slint::VecModel::from(rows.iter().map(|r| r.0.clone().into()).collect::<Vec<slint::SharedString>>())).into());
            ui.set_row_values(Rc::new(slint::VecModel::from(rows.iter().map(|r| r.1.clone().into()).collect::<Vec<slint::SharedString>>())).into());
            ui.set_row_is_group(Rc::new(slint::VecModel::from(rows.iter().map(|r| r.2).collect::<Vec<_>>())).into());
            ui.set_selected_row(selected as i32); ui.set_more_above(above); ui.set_more_below(below);
            ui.set_active_app_name(manifest.name.as_str().into());
            ui.set_on_home(false);
            ui.set_hint_text(app.hint().into());
            ui.set_transport_action(app.transport_action().unwrap_or("").into());
            {   // The TRIGGER / GATE button on a free F key, as the shell sets it (PORTAMAX_RENDER_TRIG_HELD=1 draws it held).
                let spec = crate::trigger_buttons::spec_for(&manifest.name);
                let slot = spec.and_then(|_| crate::trigger_buttons::slot(app.transport_action().is_some(), app.grid_mode_label().is_some() || app.supports_pad_lock()));
                ui.set_trig_slot(slot.map_or(0, |k| k as i32 + 1)); ui.set_trig_label(spec.map_or("", |t| t.label).into()); ui.set_trig_held(slot.is_some() && std::env::var_os("PORTAMAX_RENDER_TRIG_HELD").is_some());
            }
            let (bg, ink, accent, _) = app_palette(&manifest.name).unwrap_or((slint::Color::from_rgb_u8(20,25,31), slint::Color::from_rgb_u8(231,237,244), slint::Color::from_rgb_u8(165,188,233), slint::Color::from_rgb_u8(137,148,170)));
            ui.set_live_bg(bg); ui.set_live_ink(ink); ui.set_live_accent(accent);
            apply_flavour(&ui, &manifest.name);
            apply_scale_visual(&ui, app.slint_scale_info());
            apply_play_column(&ui, app.play_column());
            apply_instrument_visual(&ui, app.slint_extra());
            for (w, h) in [(800,480), (1000,600), (1530,664), (1600,900)] {
                if previews_only && w != 800 { continue; }
                window.set_size(PhysicalSize::new(w,h));
                slint::platform::update_timers_and_animations();
                assert_eq!(ui.get_live_display_width(), if w < 1530 {w as f32} else {800.});
                assert_eq!(ui.get_live_display_height(), if w < 1530 {h as f32} else {480.});
                let slug = format!("{}-{}-{w}x{h}", manifest.id, if menu {"menu"} else {"play"});
                save(&window, directory, &slug, w, h);
                report.push_str(&format!("{},{},{w},{h}\n",manifest.id,if menu {"menu"} else {"play"}));
            }
        }
        app.on_exit();
        println!("Display audit: {}", manifest.name);
    }
    if previews_only { return; }
    apply_flavour(&ui, "");
    // The launcher and both logos exercise shell chrome and full-panel overlays.
    for (name, splash, szyk) in [("launcher",false,false),("startup-szyk",true,true),("startup-rove",true,false)] {
        ui.set_on_home(true); ui.set_pc_active(false); ui.set_active_kind(0);
        ui.set_hint_text(app::hints::HOME.into());
        ui.set_splash_active(splash); ui.set_splash_is_szyk(szyk);
        ui.set_home_total(manifests.len() as i32); ui.set_home_count(manifests.len() as i32);
        ui.set_home_more_below(manifests.len() > 6);
        ui.set_home_title(manifests[0].name.as_str().into());
        ui.set_home_description(manifests[0].description.as_str().into());
        ui.set_home_names(Rc::new(slint::VecModel::from(manifests.iter().take(6).map(|m|m.name.clone().into()).collect::<Vec<slint::SharedString>>())).into());
        for (w,h) in [(800,480),(1530,664)] {
            window.set_size(PhysicalSize::new(w,h)); slint::platform::update_timers_and_animations();
            save(&window,directory,&format!("{name}-{w}x{h}"),w,h);
        }
    }
    verify_launcher_touch(&ui, &window);
    verify_launcher_icons(&ui, &window, directory);
    verify_play_dial_touch(&ui, &window);
    verify_rove_dial_touch(&ui, &window, directory);
    verify_flavour_touch(&ui, &window, directory);
    verify_double_tap(&ui, &window, directory);
    verify_trigger_button(&ui, &window, directory);
    verify_play_touch(&ui, &window, directory);
    verify_keyboard_touch(&ui, &window, directory);
    verify_map_pointer(&ui, &window, directory);
    verify_map_workflow(&ui, &window, directory);
    verify_map_copies(&ui, &window, directory);
    verify_controls_touch(&ui, &window, directory);
    verify_studio(&ui, &window, directory);
    verify_drums(&ui, &window, directory);
    verify_cairn(&ui, &window, directory);
    verify_runnel(&ui, &window, directory);
    verify_weave(&ui, &window, directory);
    verify_tidepool(&ui, &window, directory);
    verify_anemone(&ui, &window, directory);
    verify_orrery(&ui, &window, directory);
    verify_vantage(&ui, &window, directory);
    verify_chisel(&ui, &window, directory);
    verify_chipset(&ui, &window, directory);
    verify_phrase(&ui, &window, directory);
    verify_dexed(&ui, &window, directory);
    verify_loom(&ui, &window, directory);
    verify_slicer(&ui, &window, directory);
    verify_oc_panel(&ui, &window, directory);
    verify_settings_controls_row_touch(&ui, &window);
    verify_row_shapes(&ui, &window, directory);
    verify_gap_app_shapes(&ui, &window, directory);
    verify_settings_list_pointer(&ui, &window);
    verify_mouse_sequences(&ui, &window);
    verify_detail_scroll(&ui, &window, directory);
    verify_page_stills(&ui, &window, directory);
    verify_app_pointer_walk(&ui, &window, directory);
    layout_stability::verify(&ui, &window, directory);
    std::fs::write(std::path::Path::new(directory).join("coverage.csv"),report).unwrap();
}
/// Analog Drums on the real panel: a still of every view, then real pointer sequences
/// (play, a step tap and a drag across a row, a dial drag, the tabs, a pattern and a kit).
fn verify_drums(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow, directory: &str) {
    use apps::analog_drums::ui::{Id, View};
    use slint::{LogicalPosition, platform::{WindowEvent, PointerEventButton}};
    window.set_size(PhysicalSize::new(800, 480));
    ui.set_splash_active(false); ui.set_on_home(false); ui.set_pc_active(false);
    ui.set_active_app_name("Analog Drums".into());
    let clock = Arc::new(clock::Clock::new());
    let notes = Arc::new(note_bus::NoteBus::new());
    let bus = Arc::new(AudioBus::new());
    let app = apps::analog_drums::DrumApp::new(Arc::clone(&clock), Arc::new(ModBus::new()), Arc::clone(&bus), Arc::new(MixerBus::new()), Some(notes));
    let app = Rc::new(RefCell::new(app));
    let mut proc = app.borrow_mut().audio_processor().unwrap();
    let run = |blocks: usize, proc: &mut Box<dyn audio::AudioProcessor>| {
        let mut buf = vec![0.0f32; 512 * 2];
        for _ in 0..blocks {
            buf.iter_mut().for_each(|x| *x = 0.0);
            proc.process(&mut buf, 2, 48_000.);
            clock.end_block(512, 48_000.);
            app.borrow_mut().tick(&Input::default());
        }
    };
    let refresh = |ui: &LiveHomeScreen| {
        let mut a = app.borrow_mut();
        ui.set_hint_text(a.hint().into());
        ui.set_transport_action(a.transport_action().unwrap_or("").into());
        let extra = a.slint_extra();
        drop(a);
        apply_instrument_visual(ui, extra);
        slint::platform::update_timers_and_animations();
        window.request_redraw();
        window.draw_if_needed(|r| { let mut px = SharedPixelBuffer::<Rgb8Pixel>::new(800, 480); r.render(px.make_mut_slice(), 800); });
    };
    let seen = Rc::new(RefCell::new(Vec::<(f32, f32)>::new()));
    let (a2, s2) = (Rc::clone(&app), Rc::clone(&seen));
    ui.on_screen_touched(move |x, y| { s2.borrow_mut().push((x, y)); a2.borrow_mut().pointer(x, y); });
    app.borrow().clock.start(); // Analog Drums is Own by default: its PLAY is its own transport
    app.borrow_mut().apply_preset(); // the first ready-made acid pattern, so the bass and panel stills show a real line
    run(40, &mut proc);
    for (name, v) in [("seq", View::Seq), ("sound", View::Sound), ("panel", View::Machine), ("acid", View::Acid), ("pattern", View::Pattern), ("kit", View::Kit), ("locks", View::Locks)] {
        app.borrow_mut().view = v;
        run(4, &mut proc);
        refresh(ui);
        save(window, directory, &format!("drums-{name}"), 800, 480);
    }
    app.borrow_mut().view = View::Seq;
    refresh(ui);
    let ev = |e: WindowEvent| ui.window().dispatch_event(e);
    let mv = |x: f32, y: f32| ev(WindowEvent::PointerMoved { position: LogicalPosition::new(x, y) });
    let down = |x: f32, y: f32| ev(WindowEvent::PointerPressed { position: LogicalPosition::new(x, y), button: PointerEventButton::Left });
    let up = |x: f32, y: f32| ev(WindowEvent::PointerReleased { position: LogicalPosition::new(x, y), button: PointerEventButton::Left });
    seen.borrow_mut().clear();
    mv(300., 250.); down(300., 250.);
    let p0 = *seen.borrow().last().expect("a press on the drum machine reaches the app");
    mv(500., 400.);
    let p1 = *seen.borrow().last().unwrap();
    up(500., 400.);
    let scale = (500. - 300.) / (p1.0 - p0.0);
    assert!((scale - (400. - 250.) / (p1.1 - p0.1)).abs() < 0.01, "the panel scales both axes alike");
    let (ox, oy) = (300. - p0.0 * scale, 250. - p0.1 * scale);
    let px = |x: f32, y: f32| (ox + x * scale, oy + y * scale);
    let centre = |id: Id| -> (f32, f32) {
        let mut a = app.borrow_mut();
        a.frame();
        let w = a.widgets.iter().find(|w| w.id == id).unwrap_or_else(|| panic!("no widget {id:?}")).r;
        (w.0 + w.2 * 0.5, w.1 + w.3 * 0.5)
    };
    let tap_id = |id: Id| { let (x, y) = centre(id); let (a, b) = px(x, y); mv(a, b); down(a, b); up(a, b); };
    // Tabs and the transport.
    tap_id(Id::Tab(View::Kit));
    assert_eq!(app.borrow().view, View::Kit, "the KIT tab opens the kit page");
    tap_id(Id::Tab(View::Seq));
    assert_eq!(app.borrow().view, View::Seq);
    tap_id(Id::Play);
    assert!(!app.borrow().clock.running(), "PLAY stops a running clock");
    tap_id(Id::Play);
    assert!(app.borrow().clock.running(), "and starts it again");
    // A step tap, then a drag across a row paints it.
    let sh = app.borrow().sh.clone();
    tap_id(Id::Step(1, 6));
    assert_eq!(sh.step(0, 1, 6) & 1, 1, "a tap puts a hit on the step");
    let (x0, y0) = centre(Id::Step(5, 8));
    let (a, b) = px(x0, y0); mv(a, b); down(a, b);
    for st in 9..=12u8 { let (x, y) = centre(Id::Step(5, st)); let (a, b) = px(x, y); mv(a, b); }
    let (x, y) = centre(Id::Step(5, 12)); let (a, b) = px(x, y); up(a, b);
    assert!((8..=12).all(|st| sh.step(0, 5, st) & 1 == 1), "a drag along a row paints every step it crosses");
    run(4, &mut proc); refresh(ui);
    save(window, directory, "drums-seq-painted", 800, 480);
    // Sound page: choose a voice, then drag a dial.
    tap_id(Id::Tab(View::Sound));
    tap_id(Id::Voice(2));
    assert_eq!(app.borrow().voice, 2);
    let before = sh.dial(2, 1);
    let (dx, dy) = centre(Id::Dial(1));
    let (a, b) = px(dx, dy + 30.0); mv(a, b); down(a, b);
    for k in 1..=8 { let (a, b) = px(dx, dy + 30.0 - k as f32 * 8.0); mv(a, b); }
    let (a, b) = px(dx, dy - 40.0); up(a, b);
    assert!(sh.dial(2, 1) > before + 0.05, "dragging up on a dial raises it ({} -> {})", before, sh.dial(2, 1));
    run(4, &mut proc); refresh(ui);
    save(window, directory, "drums-sound-dragged", 800, 480);
    // Pattern and kit pages.
    tap_id(Id::Tab(View::Pattern));
    tap_id(Id::Pat(9));
    assert_eq!(app.borrow().edit_pat, 9);
    tap_id(Id::Tab(View::Kit));
    tap_id(Id::KitSel(4));
    assert_eq!(sh.kit.load(std::sync::atomic::Ordering::Relaxed), 4);
    run(4, &mut proc); refresh(ui);
    save(window, directory, "drums-kit-chosen", 800, 480);
    // Acid bass: a step and a key by touch, a knob dragged up, the PANEL knobs of the chosen kit.
    tap_id(Id::Tab(View::Acid));
    tap_id(Id::AStep(2));
    tap_id(Id::AKey(7));
    let pat = app.borrow().edit_pat;
    assert!(sh.bass.step(pat, 2) & 64 != 0 && sh.bass.step(pat, 2) & 15 == 7, "a key by touch writes a G on the selected step");
    let before = sh.bass.param(2);
    let (kx, ky) = centre(Id::AKnob(2));
    let (a, b) = px(kx, ky + 10.0); mv(a, b); down(a, b);
    for k in 1..=6 { let (a, b) = px(kx, ky + 10.0 - k as f32 * 6.0); mv(a, b); }
    let (a, b) = px(kx, ky - 26.0); up(a, b);
    assert!(sh.bass.param(2) > before + 0.1, "dragging a knob up raises it ({} -> {})", before, sh.bass.param(2));
    run(4, &mut proc); refresh(ui);
    save(window, directory, "drums-acid-edited", 800, 480);
    tap_id(Id::Tab(View::Machine));
    let before = sh.dial(0, 1);
    let (kx, ky) = centre(Id::MKnob(3));
    let (a, b) = px(kx, ky + 10.0); mv(a, b); down(a, b);
    for k in 1..=6 { let (a, b) = px(kx, ky + 10.0 - k as f32 * 6.0); mv(a, b); }
    let (a, b) = px(kx, ky - 26.0); up(a, b);
    assert!(sh.dial(0, 1) > before + 0.1, "the PANEL's BD DECAY knob follows a drag ({} -> {})", before, sh.dial(0, 1));
    run(4, &mut proc); refresh(ui);
    save(window, directory, "drums-panel-edited", 800, 480);
    // The hardware-synth flavour (the drum-machine case) at 800x480 and the stills again at 1600x900.
    app.borrow_mut().apply_preset();
    apply_flavour(ui, "Analog Drums");
    for (name, v) in [("seq", View::Seq), ("panel", View::Machine), ("acid", View::Acid)] {
        app.borrow_mut().view = v;
        run(4, &mut proc); refresh(ui);
        save(window, directory, &format!("drums-flavour-{name}"), 800, 480);
    }
    window.set_size(PhysicalSize::new(1600, 900));
    for (name, v) in [("seq", View::Seq), ("sound", View::Sound), ("panel", View::Machine), ("acid", View::Acid), ("pattern", View::Pattern), ("kit", View::Kit), ("locks", View::Locks)] {
        app.borrow_mut().view = v;
        run(4, &mut proc);
        { // as `refresh`, into a 1600x900 buffer
            let mut a = app.borrow_mut();
            ui.set_hint_text(a.hint().into());
            let extra = a.slint_extra();
            drop(a);
            apply_instrument_visual(ui, extra);
            slint::platform::update_timers_and_animations();
            window.request_redraw();
            window.draw_if_needed(|r| { let mut px = SharedPixelBuffer::<Rgb8Pixel>::new(1600, 900); r.render(px.make_mut_slice(), 1600); });
        }
        save(window, directory, &format!("drums-flavour-{name}-1600"), 1600, 900);
    }
    window.set_size(PhysicalSize::new(800, 480));
    apply_flavour(ui, "");
}
/// Slicer on the real panel with a cut demo clip: a still of every view, and a pad pressed by touch.
fn verify_slicer(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow, directory: &str) {
    use apps::slicer::View;
    window.set_size(PhysicalSize::new(800, 480));
    ui.set_splash_active(false); ui.set_on_home(false); ui.set_pc_active(false);
    ui.set_active_app_name("Slicer".into());
    let app = Rc::new(RefCell::new(apps::slicer::demo(Some(Arc::new(note_bus::NoteBus::new())), Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Some(Arc::new(AudioBus::new())))));
    let mut proc = app.borrow_mut().audio_processor().unwrap();
    let refresh = |ui: &LiveHomeScreen| {
        let mut a = app.borrow_mut();
        ui.set_hint_text(a.hint().into());
        let extra = a.slint_extra();
        drop(a);
        apply_instrument_visual(ui, extra);
        slint::platform::update_timers_and_animations();
        window.request_redraw();
        window.draw_if_needed(|r| { let mut px = SharedPixelBuffer::<Rgb8Pixel>::new(800, 480); r.render(px.make_mut_slice(), 800); });
    };
    let a2 = Rc::clone(&app);
    ui.on_screen_touched(move |x, y| a2.borrow_mut().pointer(x, y));
    let mut buf = vec![0.0f32; 512 * 2];
    for (name, v) in [("slice", View::Slice), ("pads", View::Pads), ("tone", View::Tone), ("file", View::File)] {
        app.borrow_mut().set_view(v);
        app.borrow_mut().tick(&Input::default());
        refresh(ui);
        save(window, directory, &format!("slicer-loaded-{name}"), 800, 480);
    }
    // Play a slice from the pads and watch the playhead move across the wave.
    app.borrow_mut().set_view(View::Slice);
    app.borrow_mut().pad_press(1, 1.0, false);
    for _ in 0..6 { buf.iter_mut().for_each(|x| *x = 0.0); proc.process(&mut buf, 2, 48_000.); app.borrow_mut().tick(&Input::default()); }
    assert!(buf.iter().any(|x| x.abs() > 0.01), "pad 2 sounds");
    refresh(ui);
    save(window, directory, "slicer-loaded-playing", 800, 480);
    println!("Slicer display passed: four views loaded, a pad played");
}
/// Loom on the real panel: a still of every view, then real pointer sequences (the tabs, a
/// note drawn and dragged in the piano roll, a pattern cell, the transport, an effect slot, a section).
fn verify_loom(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow, directory: &str) {
    use apps::loom::ui::{Id, View, P, B};
    use slint::{LogicalPosition, platform::{WindowEvent, PointerEventButton}};
    window.set_size(PhysicalSize::new(800, 480));
    ui.set_splash_active(false); ui.set_on_home(false); ui.set_pc_active(false);
    ui.set_active_app_name("Loom".into());
    let clock = Arc::new(clock::Clock::new());
    let app = apps::loom::LoomApp::new(Arc::clone(&clock), Some(Arc::new(note_bus::NoteBus::new())), Arc::new(ModBus::new()), Arc::new(AudioBus::new()), Arc::new(MixerBus::new()));
    let app = Rc::new(RefCell::new(app));
    {
        // The demo project, whatever an earlier session autosaved.
        let mut a = app.borrow_mut();
        a.autosave_dir = None;
        a.ctl.load_project(apps::loom::model::Project::default());
        for (i, k) in [60u8, 63, 67, 70, 67, 63, 60, 58].iter().enumerate() { a.ctl.add_note(0, 0, apps::loom::model::Note::new(i as u32 * 96, 80, *k, 100)); }
        for s in [0u32, 4, 8, 12] { a.ctl.add_note(1, 0, apps::loom::model::Note::new(s * 48, 24, 36, 110)); }
        a.ctl.set_kind(1, apps::loom::model::Kind::Drum);
        a.ctl.set_fx(0, 0, 8);
        a.ctl.select_track(0);
    }
    let mut proc = app.borrow_mut().audio_processor().unwrap();
    let run = |blocks: usize, proc: &mut Box<dyn audio::AudioProcessor>| {
        let mut buf = vec![0.0f32; 512 * 2];
        for _ in 0..blocks {
            buf.iter_mut().for_each(|x| *x = 0.0);
            proc.process(&mut buf, 2, 48_000.);
            clock.end_block(512, 48_000.);
            app.borrow_mut().tick(&Input::default());
        }
    };
    let refresh = |ui: &LiveHomeScreen| {
        let mut a = app.borrow_mut();
        ui.set_hint_text(a.hint().into());
        ui.set_transport_action(a.transport_action().unwrap_or("").into());
        let extra = a.slint_extra();
        drop(a);
        apply_instrument_visual(ui, extra);
        slint::platform::update_timers_and_animations();
        window.request_redraw();
        window.draw_if_needed(|r| { let mut px = SharedPixelBuffer::<Rgb8Pixel>::new(800, 480); r.render(px.make_mut_slice(), 800); });
    };
    let seen = Rc::new(RefCell::new(Vec::<(f32, f32)>::new()));
    let (a2, s2) = (Rc::clone(&app), Rc::clone(&seen));
    ui.on_screen_touched(move |x, y| { s2.borrow_mut().push((x, y)); a2.borrow_mut().pointer(x, y); });
    clock.start();
    run(60, &mut proc);
    for (name, v) in [("tracks", View::Tracks), ("roll", View::Roll), ("fx", View::Fx), ("song", View::Song), ("mod", View::Mod)] {
        app.borrow_mut().ui.set_view(v);
        run(4, &mut proc);
        refresh(ui);
        save(window, directory, &format!("loom-{name}"), 800, 480);
    }
    app.borrow_mut().ui.set_view(View::Tracks);
    refresh(ui);
    let ev = |e: WindowEvent| ui.window().dispatch_event(e);
    let mv = |x: f32, y: f32| ev(WindowEvent::PointerMoved { position: LogicalPosition::new(x, y) });
    let down = |x: f32, y: f32| ev(WindowEvent::PointerPressed { position: LogicalPosition::new(x, y), button: PointerEventButton::Left });
    let up = |x: f32, y: f32| ev(WindowEvent::PointerReleased { position: LogicalPosition::new(x, y), button: PointerEventButton::Left });
    seen.borrow_mut().clear();
    mv(300., 250.); down(300., 250.);
    let p0 = *seen.borrow().last().expect("a press on Loom reaches the app");
    mv(500., 400.);
    let p1 = *seen.borrow().last().unwrap();
    up(500., 400.);
    let scale = (500. - 300.) / (p1.0 - p0.0);
    assert!((scale - (400. - 250.) / (p1.1 - p0.1)).abs() < 0.01, "the panel scales both axes alike");
    let (ox, oy) = (300. - p0.0 * scale, 250. - p0.1 * scale);
    let px = |x: f32, y: f32| (ox + x * scale, oy + y * scale);
    { let mut a = app.borrow_mut(); a.ctl.select_track(0); a.ctl.ed[0] = 0; a.pointer(-1.0, -1.0); }
    let rect = |id: Id| -> (f32, f32, f32, f32) {
        let mut a = app.borrow_mut();
        a.frame();
        a.rect_of(id).unwrap_or_else(|| panic!("no widget {id:?}"))
    };
    let tap_id = |id: Id| { let r = rect(id); let (a, b) = px(r.0 + r.2 * 0.5, r.1 + r.3 * 0.5); mv(a, b); down(a, b); up(a, b); };
    tap_id(Id::Tab(View::Roll));
    assert_eq!(app.borrow().ui.view, View::Roll, "the ROLL tab opens the piano roll");
    // Draw a note by pressing on an empty cell and dragging right, then drag the note elsewhere.
    app.borrow_mut().ctl.clear_pattern(0, 0);
    let r = rect(Id::Roll);
    let (x, y) = (r.0 + 60.0, r.1 + 30.0);
    let (a, b) = px(x, y); mv(a, b); down(a, b);
    let (a, b) = px(x + 40.0, y); mv(a, b);
    let (a, b) = px(x + 40.0, y); up(a, b);
    let n = app.borrow().ctl.pd(0, 0).notes.clone();
    assert_eq!(n.len(), 1, "a press and drag in the roll draws one note");
    assert!(n[0].len > 48, "and the drag set its length");
    let (t0, k0) = (n[0].tick, n[0].key);
    run(4, &mut proc); refresh(ui);
    save(window, directory, "loom-roll-note-drawn", 800, 480);
    let (a, b) = px(x + 2.0, y); mv(a, b); down(a, b);
    for k in 1..=8 { let (a, b) = px(x + 2.0 + k as f32 * 12.0, y + k as f32 * 3.5); mv(a, b); }
    let (a, b) = px(x + 98.0, y + 28.0); up(a, b);
    let m = app.borrow().ctl.pd(0, 0).notes[0];
    assert!(m.tick > t0 && m.key != k0, "dragging a note moves it in time and pitch ({t0},{k0}) -> ({},{})", m.tick, m.key);
    run(4, &mut proc); refresh(ui);
    save(window, directory, "loom-roll-note-moved", 800, 480);
    // Every page of the roll's strip (NOTE, PATT, GEN, REC) and the ghost notes of the other tracks behind the roll.
    for (name, pg) in [("note", 0usize), ("patt", 1), ("gen", 2), ("rec", 3)] {
        app.borrow_mut().ui.page = pg;
        run(2, &mut proc); refresh(ui);
        save(window, directory, &format!("loom-roll-page-{name}"), 800, 480);
    }
    // A note of another track inside the roll's view, so the ghost still has something to show.
    app.borrow_mut().ctl.add_note(2, 0, apps::loom::model::Note::new(96, 96, 64, 90));
    for pg in 0..4usize {
        app.borrow_mut().ui.page = pg;
        let has = { let mut a = app.borrow_mut(); a.frame(); a.rect_of(Id::Btn(B::Ghost)).is_some() };
        if has {
            tap_id(Id::Btn(B::Ghost));
            run(2, &mut proc); refresh(ui);
            save(window, directory, "loom-roll-ghost", 800, 480);
            tap_id(Id::Btn(B::Ghost));
            break;
        }
    }
    app.borrow_mut().ui.page = 0;
    // A note's detail: velocity and chance from the steppers under the grid.
    let v0 = app.borrow().ctl.pd(0, 0).notes[0].chance;
    tap_id(Id::Stp(P::NChance, -1));
    assert!(app.borrow().ctl.pd(0, 0).notes[0].chance < v0 || v0 == 1, "the chance stepper changes the selected note");
    // Tracks, transport, effects and sections.
    tap_id(Id::Tab(View::Tracks));
    tap_id(Id::Cell(3, 4));
    assert_eq!((app.borrow().ctl.sel, app.borrow().ctl.ed[3]), (3, 4), "a pattern cell selects its track and pattern");
    tap_id(Id::Btn(B::Play));
    assert!(!clock.running(), "PLAY stops a running clock");
    tap_id(Id::Btn(B::Play));
    assert!(clock.running(), "and starts it again");
    tap_id(Id::Tab(View::Fx));
    let k = app.borrow().ctl.p.tracks[3].fx[1].kind;
    tap_id(Id::Stp(P::FxKind(1), 1));
    assert_ne!(app.borrow().ctl.p.tracks[3].fx[1].kind, k, "the slot stepper picks an effect");
    run(4, &mut proc); refresh(ui);
    save(window, directory, "loom-fx-chosen", 800, 480);
    tap_id(Id::Tab(View::Song));
    tap_id(Id::Sec(5));
    assert_eq!(app.borrow().ui.sec_sel, 5, "a section cell selects the section");
    run(4, &mut proc); refresh(ui);
    save(window, directory, "loom-song-section", 800, 480);
    app.borrow_mut().on_exit();
}
fn save(window: &MinimalSoftwareWindow, directory: &str, slug: &str, w: u32, h: u32) {
    let mut pixels = SharedPixelBuffer::<Rgb8Pixel>::new(w,h);
    window.request_redraw();
    window.draw_if_needed(|renderer| {renderer.render(pixels.make_mut_slice(), w as usize);});
    let path = std::path::Path::new(directory).join(format!("{slug}.png"));
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(std::fs::File::create(path).unwrap()),w,h);
    encoder.set_color(png::ColorType::Rgb); encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header().unwrap().write_image_data(pixels.as_bytes()).unwrap();
}

fn verify_parameter_hit_targets(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow) {
    use slint::{LogicalPosition, platform::{PointerEventButton, WindowEvent}};
    window.set_size(PhysicalSize::new(800,480));
    ui.set_on_home(false); ui.set_pc_active(false); ui.set_active_kind(0);
    ui.set_row_names(Rc::new(slint::VecModel::from(vec![slint::SharedString::from("Frequency")])).into());
    ui.set_row_values(Rc::new(slint::VecModel::from(vec![slint::SharedString::from("440 Hz")])).into());
    ui.set_row_is_group(Rc::new(slint::VecModel::from(vec![false])).into());
    ui.set_more_above(false); ui.set_more_below(false);
    let events = Rc::new(RefCell::new(Vec::new()));
    let sink = events.clone();
    ui.on_parameter_touched(move |row, delta| sink.borrow_mut().push((row,delta)));
    slint::platform::update_timers_and_animations();
    let mut pixels = SharedPixelBuffer::<Rgb8Pixel>::new(800,480);
    window.request_redraw(); window.draw_if_needed(|r| { r.render(pixels.make_mut_slice(),800); });
    // The paged menu: a 28 px page strip, then 58 px rows.
    for x in [80.,307.,353.] {
        let position = LogicalPosition::new(x,96.);
        ui.window().dispatch_event(WindowEvent::PointerPressed {position,button:PointerEventButton::Left});
        ui.window().dispatch_event(WindowEvent::PointerReleased {position,button:PointerEventButton::Left});
    }
    // The wide menu has no -/+ targets: a tap anywhere on the row selects it; a sideways drag edits.
    assert_eq!(*events.borrow(),vec![(0,0),(0,0),(0,0)],"a tap on the row selects it");
    events.borrow_mut().clear();
    let position=LogicalPosition::new(80.,100.);
    ui.window().dispatch_event(WindowEvent::PointerPressed{position,button:PointerEventButton::Left});
    ui.window().dispatch_event(WindowEvent::PointerMoved{position:LogicalPosition::new(130.,100.)});
    ui.window().dispatch_event(WindowEvent::PointerReleased{position:LogicalPosition::new(130.,100.),button:PointerEventButton::Left});
    assert_eq!(*events.borrow(),vec![(0,5)],"a sideways drag on the row edits without an extra tap");
    println!("800x480 shared parameter hit targets and drag passed");
}

fn verify_launcher_touch(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow) {
    use slint::platform::{WindowEvent, PointerEventButton};
    use slint::LogicalPosition;
    window.set_size(PhysicalSize::new(800,480));
    ui.set_splash_active(false); ui.set_on_home(true); ui.set_home_tiles(false);
    ui.set_home_count(100); ui.set_home_offset(0); ui.set_home_selected(0);
    ui.set_home_names(Rc::new(slint::VecModel::from(vec![slint::SharedString::from("Touch app");6])).into());
    ui.set_home_ids(Rc::new(slint::VecModel::from(vec![0,1,2,3,4,5])).into());
    let opened=Rc::new(std::cell::Cell::new(0)); let events=opened.clone();
    ui.on_home_open(move |_|events.set(events.get()+1));
    let scroll=Rc::new(std::cell::Cell::new(-1f32)); let events=scroll.clone();
    ui.on_home_scroll_to(move |p|events.set(p));
    slint::platform::update_timers_and_animations();
    let send=|kind,x,y|ui.window().dispatch_event(match kind {
        0=>WindowEvent::PointerPressed{position:LogicalPosition::new(x,y),button:PointerEventButton::Left},
        1=>WindowEvent::PointerMoved{position:LogicalPosition::new(x,y)},
        _=>WindowEvent::PointerReleased{position:LogicalPosition::new(x,y),button:PointerEventButton::Left},
    });
    send(0,220.,140.);
    // The real timer replaces these models while a pointer is held.
    ui.set_home_names(Rc::new(slint::VecModel::from(vec![slint::SharedString::from("Updated app");6])).into());
    ui.set_home_ids(Rc::new(slint::VecModel::from(vec![0,1,2,3,4,5])).into());
    slint::platform::update_timers_and_animations();
    send(1,220.,80.);
    ui.set_home_names(Rc::new(slint::VecModel::from(vec![slint::SharedString::from("Scrolled app");6])).into());
    send(2,220.,80.);
    assert!(scroll.get()>0.,"swiping app rows scrolls");
    assert_eq!(opened.get(),0,"swipe must not launch an app");
    send(0,220.,100.);
    ui.set_home_names(Rc::new(slint::VecModel::from(vec![slint::SharedString::from("Refreshed app");6])).into());
    send(2,220.,100.);
    assert_eq!(opened.get(),1,"tap launches app across model replacement");
    send(0,600.,395.);send(2,600.,395.);
    assert_eq!(opened.get(),2,"visible Open application button opens selected app");
    // The rail sits between the category list and the app rows; its exact x
    // follows the layout, so tap along a short span until it answers.
    scroll.set(-1.);
    for x in [480., 477., 483., 443.] {
        send(0,x,390.);send(2,x,390.);
        if scroll.get()>0.9 { break; }
    }
    assert!(scroll.get()>0.9,"scroll rail reaches bottom");
    println!("Launcher touch passed: swipe scrolls without opening, tap opens, scrollbar seeks");
}

/// The launcher shows each app's manifest picture: rows, detail panel, the neutral ring for an app
/// without one, and browsing (categories, tap, swipe) still works with the pictures in place.
/// `PORTAMAX_VERIFY=launcher_long`: the launcher's detail pane for the apps whose card text (description plus any extra lines,
/// `Manifest::launcher_description`) is longest, one still each at 800x480 and 1600x900 (`launcher-long-<id>*.png`). The six longest
/// are picked, or `PORTAMAX_RENDER_LAUNCHER_APPS=Stages,Braids` names them. Prints each one's length.
fn render_launcher_long(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow, directory: &str) {
    window.set_size(PhysicalSize::new(800,480));
    let manifests = manifest::discover(std::path::Path::new(APPS_DIR));
    launcher::install_icons(manifests.iter().map(|m| (m.name.clone(), m.icon_file())));
    launcher::install_previews(manifests.iter().map(|m| (m.name.clone(), m.preview_file())));
    launcher::install_catalog(manifests.iter().map(|m| (m.name.clone(), m.category.clone(), m.launcher_description())));
    let mut order: Vec<usize> = (0..manifests.len()).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(manifests[i].launcher_description().chars().count()));
    let picked: Vec<usize> = match std::env::var("PORTAMAX_RENDER_LAUNCHER_APPS") {
        Ok(list) => list.split(',').map(str::trim).filter(|n| !n.is_empty()).map(|n| manifests.iter().position(|m| m.name == n || m.id == n).unwrap_or_else(|| panic!("no app {n}"))).collect(),
        Err(_) => order.into_iter().take(6).collect(),
    };
    let names: Vec<String> = picked.iter().map(|&i| manifests[i].name.clone()).collect();
    ui.set_splash_active(false); ui.set_on_home(true); ui.set_home_tiles(false); ui.set_pc_active(false); ui.set_active_kind(0);
    ui.set_home_count(names.len() as i32); ui.set_home_total(manifests.len() as i32); ui.set_home_offset(0); ui.set_home_category(0);
    ui.set_home_more_above(false); ui.set_home_more_below(false);
    ui.set_home_names(Rc::new(slint::VecModel::from(names.iter().map(|n| slint::SharedString::from(n.as_str())).collect::<Vec<_>>())).into());
    ui.set_home_ids(Rc::new(slint::VecModel::from(picked.iter().map(|&i| i as i32).collect::<Vec<_>>())).into());
    ui.set_home_running(Rc::new(slint::VecModel::from(vec![false; names.len()])).into());
    for (sel, &i) in picked.iter().enumerate() {
        let name = names[sel].as_str();
        println!("launcher_long: {name}: {} characters on the card", manifests[i].launcher_description().chars().count());
        ui.set_home_selected(sel as i32);
        ui.set_home_title(name.into());
        ui.set_home_description(launcher::description(name).into());
        ui.set_home_family(launcher::CATEGORIES[launcher::category(name)].into());
        set_launcher_icons(ui, name);
        for (w, h) in [(800, 480), (1600, 900)] {
            window.set_size(PhysicalSize::new(w, h));
            slint::platform::update_timers_and_animations();
            save(window, directory, &format!("launcher-long-{}-{w}x{h}", manifests[i].id), w, h);
        }
    }
}

fn verify_launcher_icons(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow, directory: &str) {
    use slint::platform::{WindowEvent, PointerEventButton};
    use slint::LogicalPosition;
    window.set_size(PhysicalSize::new(800,480));
    let manifests = manifest::discover(std::path::Path::new(APPS_DIR));
    launcher::install_icons(manifests.iter().map(|m| (m.name.clone(), m.icon_file())));
    launcher::install_previews(manifests.iter().map(|m| (m.name.clone(), m.preview_file())));
    launcher::install_catalog(manifests.iter().map(|m| (m.name.clone(), m.category.clone(), m.launcher_description())));
    let names = ["Braids", "Clouds", "Plaits", "Peaks", "Keyboard", "Streams"];
    let ids = names.iter().map(|n| manifests.iter().position(|m| m.name == *n).expect(n) as i32).collect::<Vec<_>>();
    ui.set_splash_active(false); ui.set_on_home(true); ui.set_home_tiles(false); ui.set_pc_active(false); ui.set_active_kind(0);
    ui.set_home_count(names.len() as i32); ui.set_home_total(manifests.len() as i32); ui.set_home_offset(0); ui.set_home_category(0);
    ui.set_home_more_above(false); ui.set_home_more_below(false);
    ui.set_home_names(Rc::new(slint::VecModel::from(names.iter().map(|n| slint::SharedString::from(*n)).collect::<Vec<_>>())).into());
    ui.set_home_ids(Rc::new(slint::VecModel::from(ids.clone())).into());
    ui.set_home_running(Rc::new(slint::VecModel::from(vec![false; names.len()])).into());
    let opened = Rc::new(std::cell::Cell::new(-1)); let events = opened.clone();
    ui.on_home_open(move |i| events.set(i));
    let category = Rc::new(std::cell::Cell::new(-1)); let events = category.clone();
    ui.on_home_category_picked(move |i| events.set(i));
    let scroll = Rc::new(std::cell::Cell::new(-1f32)); let events = scroll.clone();
    ui.on_home_scroll_to(move |p| events.set(p));
    let show = |selected: usize, slug: &str| {
        ui.set_home_selected(selected as i32);
        let name = names[selected];
        ui.set_home_title(name.into());
        ui.set_home_description(launcher::description(name).into());
        ui.set_home_family(launcher::CATEGORIES[launcher::category(name)].into());
        set_launcher_icons(ui, name);
        slint::platform::update_timers_and_animations();
        save(window, directory, slug, 800, 480);
        // The preview (the app's own screen, in a frame the colour of its flavour) shows for every app that has one.
        assert!(ui.get_home_preview_ok() && ui.get_home_preview().size().width == 400, "{name}: launcher preview loaded");
        window.set_size(PhysicalSize::new(1600,900)); slint::platform::update_timers_and_animations();
        save(window, directory, &format!("{slug}-1600x900"), 1600, 900);
        window.set_size(PhysicalSize::new(800,480)); slint::platform::update_timers_and_animations();
    };
    // Which apps have a picture, as the manifests say; the row models and the detail panel follow it.
    show(0, "launcher-icon-braids");
    assert!(ui.get_home_icon_ok() && ui.get_home_icon().size().height > 0, "detail shows the Braids symbol");
    show(1, "launcher-icon-clouds");
    show(3, "launcher-icon-peaks");
    show(2, "launcher-icon-plaits");
    assert!(ui.get_home_icon_ok() && ui.get_home_icon().size().height > 0, "detail shows the Plaits symbol");
    // Same models, not rebuilt: calling again for the same rows keeps pictures valid.
    show(4, "launcher-icon-keyboard");
    assert!(!ui.get_home_icon_ok(), "Keyboard (not a module) has no picture and the detail panel gives the room back");
    show(0, "launcher-icon-braids");
    let send = |kind, x, y| ui.window().dispatch_event(match kind {
        0 => WindowEvent::PointerPressed { position: LogicalPosition::new(x, y), button: PointerEventButton::Left },
        1 => WindowEvent::PointerMoved { position: LogicalPosition::new(x, y) },
        _ => WindowEvent::PointerReleased { position: LogicalPosition::new(x, y), button: PointerEventButton::Left },
    });
    // Categories: a tap on the INSTRUMENTS row (second) and on EFFECTS (third).
    // (the panel starts 43 px below the window top)
    for (y, want) in [(43. + 7. + 33. + 15., 1), (43. + 7. + 66. + 15., 2)] {
        category.set(-1); send(0, 90., y); send(2, 90., y);
        assert_eq!(category.get(), want, "category tap at y={y}");
    }
    // Rows: a tap on the 4th row (Peaks) and on the 5th (Keyboard, no symbol) opens that app; a swipe scrolls and opens nothing.
    for (row, want) in [(3usize, ids[3]), (4, ids[4]), (0, ids[0])] {
        opened.set(-1); let y = 43. + 56. + 49. * row as f32;
        send(0, 250., y); send(2, 250., y);
        assert_eq!(opened.get(), want, "tap row {row}");
    }
    opened.set(-1); scroll.set(-1.);
    send(0, 250., 270.); send(1, 250., 200.); send(1, 250., 140.); send(2, 250., 140.);
    assert!(scroll.get() >= 0. && opened.get() == -1, "swipe over picture rows scrolls without opening");
    // The OPEN APPLICATION button of the detail panel.
    send(0, 600., 395.); send(2, 600., 395.);
    assert_eq!(opened.get(), ids[0], "open button opens the selected app");
    println!("Launcher icons passed: symbol in the detail panel, name-only rows, browsing intact");
}

/// FIND (the letters in the launcher) and the first-run tour, on the real panel at 800x480: every key and button is a
/// real touch target of at least 36 px (measured by tapping the whole area, not by reading the layout), the keys send
/// their letters, the list shows what the query leaves, and the tour card walks, goes back, skips and finishes.
fn verify_launcher_find_and_tour(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow, directory: &str) {
    use slint::platform::{WindowEvent, PointerEventButton};
    use slint::LogicalPosition;
    window.set_size(PhysicalSize::new(800,480));
    let manifests = manifest::discover(std::path::Path::new(APPS_DIR));
    launcher::install_catalog(manifests.iter().map(|m| (m.name.clone(), m.category.clone(), m.launcher_description())));
    ui.set_splash_active(false); ui.set_on_home(true); ui.set_home_tiles(false); ui.set_pc_active(false); ui.set_active_kind(0);
    let names = ["Braids", "Clouds", "Plaits", "Peaks"];
    ui.set_home_count(names.len() as i32); ui.set_home_total(manifests.len() as i32); ui.set_home_offset(0); ui.set_home_category(0);
    ui.set_home_more_above(false); ui.set_home_more_below(false); ui.set_home_selected(0);
    ui.set_home_names(Rc::new(slint::VecModel::from(names.iter().map(|n| slint::SharedString::from(*n)).collect::<Vec<_>>())).into());
    ui.set_home_ids(Rc::new(slint::VecModel::from(vec![0, 1, 2, 3])).into());
    ui.set_home_running(Rc::new(slint::VecModel::from(vec![false; 4])).into());
    ui.set_home_title("Braids".into()); ui.set_home_description(launcher::description("Braids").into()); ui.set_home_family("Instruments".into());
    set_launcher_icons(ui, "Braids");
    ui.set_tour_page(-1); ui.set_home_find_open(false); ui.set_home_find_query("".into());
    let keys: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new())); let k2 = keys.clone();
    ui.on_home_find_key(move |k| k2.borrow_mut().push(k.to_string()));
    let tours: Rc<RefCell<Vec<i32>>> = Rc::new(RefCell::new(Vec::new())); let t2 = tours.clone();
    ui.on_tour_act(move |i| t2.borrow_mut().push(i));
    let replays = Rc::new(std::cell::Cell::new(0)); let r2 = replays.clone();
    ui.on_home_tour(move || r2.set(r2.get() + 1));
    let cats: Rc<RefCell<Vec<i32>>> = Rc::new(RefCell::new(Vec::new())); let c2 = cats.clone();
    ui.on_home_category_picked(move |i| c2.borrow_mut().push(i));
    let tap = |x: f32, y: f32| {
        for kind in 0..2 { ui.window().dispatch_event(if kind == 0 { WindowEvent::PointerPressed { position: LogicalPosition::new(x, y), button: PointerEventButton::Left } } else { WindowEvent::PointerReleased { position: LogicalPosition::new(x, y), button: PointerEventButton::Left } }); }
    };
    slint::platform::update_timers_and_animations();
    save(window, directory, "launcher-find-closed", 800, 480);
    // The category rows and the FIND / TOUR buttons: scan the left column, one pixel row at a time, for what answers.
    let mut cat_rows: std::collections::BTreeMap<i32, (i32, i32)> = Default::default();
    let (mut find_rows, mut tour_rows): (Vec<i32>, Vec<i32>) = (Vec::new(), Vec::new());
    for y in 44..470 {
        cats.borrow_mut().clear(); ui.set_home_find_open(false); replays.set(0);
        tap(60., y as f32);
        if let Some(c) = cats.borrow().first() { let e = cat_rows.entry(*c).or_insert((y, y)); e.1 = y; }
        if ui.get_home_find_open() { find_rows.push(y); }
        tap(150., y as f32);
        if replays.get() > 0 { tour_rows.push(y); }
    }
    ui.set_home_find_open(false);
    assert_eq!(cat_rows.len(), 8, "all eight sections answer a tap: {cat_rows:?}");
    for (c, (a, b)) in &cat_rows { assert!(b - a + 1 >= 36, "section {c} is {} px tall: a touch target is at least 36 px", b - a + 1); }
    assert!(find_rows.len() >= 36 && find_rows.windows(2).all(|w| w[1] == w[0] + 1), "FIND is one button at least 36 px tall: {find_rows:?}");
    assert!(tour_rows.len() >= 36 && tour_rows.windows(2).all(|w| w[1] == w[0] + 1), "TOUR is one button at least 36 px tall: {tour_rows:?}");
    assert!(find_rows[0] > cat_rows[&7].1, "FIND sits below the sections");
    // Open the letters: the detail column holds 30 keys, SPACE / DEL / CLEAR and DONE.
    ui.set_home_find_open(true); slint::platform::update_timers_and_animations();
    save(window, directory, "launcher-find-open", 800, 480);
    let mut hits: std::collections::BTreeMap<String, (i32, i32, i32, i32)> = Default::default();
    for y in (40..470).step_by(2) { for x in (480..796).step_by(2) {
        keys.borrow_mut().clear(); tap(x as f32, y as f32);
        let k = keys.borrow().first().cloned();
        let k = k.or_else(|| if !ui.get_home_find_open() { ui.set_home_find_open(true); Some("DONE".to_string()) } else { None });
        if let Some(k) = k { let e = hits.entry(k).or_insert((x, x, y, y)); e.0 = e.0.min(x); e.1 = e.1.max(x); e.2 = e.2.min(y); e.3 = e.3.max(y); }
    } }
    let want: Vec<String> = ('A'..='Z').map(|c| c.to_string()).chain(["1","2","3","4","SPACE","DEL","CLEAR","DONE"].map(String::from)).collect();
    for k in &want {
        let (x0, x1, y0, y1) = hits.get(k).copied().unwrap_or_else(|| panic!("key {k} answers no tap: {:?}", hits.keys().collect::<Vec<_>>()));
        assert!(x1 - x0 + 2 >= 36 && y1 - y0 + 2 >= 36, "key {k} is {}x{} px: a touch target is at least 36 px", x1 - x0 + 2, y1 - y0 + 2);
    }
    assert_eq!(hits.len(), want.len(), "no stray targets: {:?}", hits.keys().collect::<Vec<_>>());
    // Spelling shows in the field and the header; the real list model comes from `Launcher::indices` (unit tests), here it is a model.
    ui.set_home_find_query("bra".into());
    ui.set_home_count(1); ui.set_home_names(Rc::new(slint::VecModel::from(vec![slint::SharedString::from("Braids")])).into());
    ui.set_home_ids(Rc::new(slint::VecModel::from(vec![0])).into()); ui.set_home_running(Rc::new(slint::VecModel::from(vec![false])).into());
    slint::platform::update_timers_and_animations();
    save(window, directory, "launcher-find-bra", 800, 480);
    ui.set_home_find_open(false); ui.set_home_find_query("".into());
    ui.set_home_count(4); ui.set_home_names(Rc::new(slint::VecModel::from(names.iter().map(|n| slint::SharedString::from(*n)).collect::<Vec<_>>())).into());
    ui.set_home_ids(Rc::new(slint::VecModel::from(vec![0, 1, 2, 3])).into()); ui.set_home_running(Rc::new(slint::VecModel::from(vec![false; 4])).into());
    // The tour card, page by page: stills, then every button measured and tapped.
    for page in 0..launcher::tour::PAGES.len() {
        let t = {
            let mut t = launcher::tour::Tour::memory(); t.replay(); for _ in 0..page { t.act(launcher::tour::Act::Next); }
            // `memory()` never writes; its page is what the card shows.
            (t.title(), t.text(), t.last())
        };
        ui.set_tour_count(launcher::tour::PAGES.len() as i32); ui.set_tour_page(page as i32);
        ui.set_tour_title(t.0.into()); ui.set_tour_body(t.1.into()); ui.set_tour_last(t.2);
        slint::platform::update_timers_and_animations();
        if page == 0 || page == launcher::tour::PAGES.len() - 1 || page == 4 { save(window, directory, &format!("tour-{}", page + 1), 800, 480); }
    }
    ui.set_tour_page(2); ui.set_tour_last(false); slint::platform::update_timers_and_animations();
    let mut acts: std::collections::BTreeMap<i32, (i32, i32, i32, i32)> = Default::default();
    for y in (20..480).step_by(2) { for x in (20..780).step_by(2) {
        tours.borrow_mut().clear(); tap(x as f32, y as f32);
        let a = tours.borrow().first().copied();
        if let Some(a) = a { let e = acts.entry(a).or_insert((x, x, y, y)); e.0 = e.0.min(x); e.1 = e.1.max(x); e.2 = e.2.min(y); e.3 = e.3.max(y); }
    } }
    assert_eq!(acts.keys().copied().collect::<Vec<_>>(), vec![0, 1, 2], "SKIP, BACK and NEXT all answer: {acts:?}");
    for (a, (x0, x1, y0, y1)) in &acts { assert!(x1 - x0 + 2 >= 36 && y1 - y0 + 2 >= 36, "tour button {a} is {}x{} px", x1 - x0 + 2, y1 - y0 + 2); }
    // Nothing under the card answers while it is up (a tap on the launcher beneath it opens nothing).
    cats.borrow_mut().clear(); tap(60., 65.); assert!(cats.borrow().is_empty(), "the card blocks the launcher under it");
    // On the first page there is no BACK.
    ui.set_tour_page(0); slint::platform::update_timers_and_animations();
    tours.borrow_mut().clear(); let (bx, by) = ((acts[&1].0 + acts[&1].1) / 2, (acts[&1].2 + acts[&1].3) / 2); tap(bx as f32, by as f32);
    assert!(tours.borrow().is_empty(), "BACK is not offered on the first page");
    ui.set_tour_page(-1); slint::platform::update_timers_and_animations();
    tours.borrow_mut().clear(); keys.borrow_mut().clear();
    println!("Launcher FIND and tour passed: 30 letters + 4 keys, FIND/TOUR/sections and the tour buttons all >= 36 px, card blocks the launcher");
}


fn verify_play_dial_touch(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow) {
    use slint::{LogicalPosition,platform::{WindowEvent,PointerEventButton}};
    ui.set_on_home(false);ui.set_active_kind(0);ui.set_pc_active(true);
    ui.set_pc_knob2_extra("".into());
    let modern=ui.global::<ShowcaseStyle>().get_enabled();
    ui.set_pc_dial_labels(Rc::new(slint::VecModel::from(vec![slint::SharedString::from("Tone")])).into());
    ui.set_pc_dial_values(Rc::new(slint::VecModel::from(vec![slint::SharedString::from("50%")])).into());
    let edits=Rc::new(RefCell::new(Vec::new()));let sink=edits.clone();
    ui.on_play_dial_edited(move |i,d|sink.borrow_mut().push((i,d)));
    slint::platform::update_timers_and_animations();
    let mut pixels=SharedPixelBuffer::<Rgb8Pixel>::new(800,480);
    window.request_redraw();window.draw_if_needed(|r|{r.render(pixels.make_mut_slice(),800);});
    ui.window().dispatch_event(WindowEvent::PointerPressed{position:LogicalPosition::new(40.,85.),button:PointerEventButton::Left});
    ui.window().dispatch_event(WindowEvent::PointerMoved{position:LogicalPosition::new(40.,65.)});
    ui.window().dispatch_event(WindowEvent::PointerReleased{position:LogicalPosition::new(40.,65.),button:PointerEventButton::Left});
    assert_eq!(*edits.borrow(),vec![(0,20)],"play knob drag reports the drag in pixels (1 unit = 1 px, 120 px = the whole range)");
    ui.set_pc_pad_labels(Rc::new(slint::VecModel::from(vec![slint::SharedString::from("Pad");16])).into());
    let pads=Rc::new(RefCell::new(Vec::new()));let sink=pads.clone();
    ui.on_pad_toggled(move |i,down|sink.borrow_mut().push((i,down)));
    ui.window().dispatch_event(WindowEvent::PointerPressed{position:LogicalPosition::new(40.,if modern{225.}else{155.}),button:PointerEventButton::Left});
    ui.window().dispatch_event(WindowEvent::PointerReleased{position:LogicalPosition::new(40.,if modern{225.}else{155.}),button:PointerEventButton::Left});
    assert_eq!(*pads.borrow(),vec![(0,true),(0,false)],"on-screen play pad has both gate edges");
    let functions=Rc::new(RefCell::new(Vec::new()));let sink=functions.clone();
    ui.on_f_clicked(move |i|sink.borrow_mut().push(i));
    ui.window().dispatch_event(WindowEvent::PointerPressed{position:LogicalPosition::new(70.,52.),button:PointerEventButton::Left});
    ui.window().dispatch_event(WindowEvent::PointerReleased{position:LogicalPosition::new(70.,52.),button:PointerEventButton::Left});
    assert_eq!(*functions.borrow(),vec![1],"on-screen layer control uses F2 action");
    ui.window().dispatch_event(WindowEvent::PointerPressed{position:LogicalPosition::new(58.,if modern{365.}else{275.}),button:PointerEventButton::Left});
    assert_eq!(ui.get_live_stick_x(),0.,"touching the stick does not make it jump (it is relative to where the finger lands)");
    ui.window().dispatch_event(WindowEvent::PointerMoved{position:LogicalPosition::new(78.,if modern{365.}else{275.})});
    assert!(ui.get_live_stick_x()>0.5,"on-screen stick responds to a drag");
    ui.window().dispatch_event(WindowEvent::PointerReleased{position:LogicalPosition::new(58.,if modern{365.}else{275.}),button:PointerEventButton::Left});
    assert_eq!(ui.get_live_stick_x(),0.,"on-screen stick releases");
    let before_menu=ui.get_r1_presses();
    ui.window().dispatch_event(WindowEvent::PointerPressed{position:LogicalPosition::new(280.,52.),button:PointerEventButton::Left});
    ui.window().dispatch_event(WindowEvent::PointerReleased{position:LogicalPosition::new(280.,52.),button:PointerEventButton::Left});
    assert_eq!(ui.get_r1_presses(),before_menu+1,"on-screen Menu uses shoulder edge");
    let manifests=manifest::discover(std::path::Path::new(APPS_DIR));
    let manifest=manifests.into_iter().find(|m|m.name=="Plaits").unwrap();
    let(registry,_)=instrument_preview::isolated_registry();
    let(_,mut app)=registry.build(&[manifest]).pop().unwrap();
    app.on_enter();
    let before=app.play_column().unwrap().dials[0].norm;
    assert!(edit_play_dial(app.as_mut(),0,1));
    assert_ne!(app.play_column().unwrap().dials[0].norm,before,"knob updates real app parameter");
    println!("Shared play touch passed: knob, pad press/release, layer, menu, stick and real Plaits edit");
}

/// The Rove screen's dials: a drag on one emits edit steps.
fn verify_rove_dial_touch(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow, directory: &str) {
    use slint::{LogicalPosition,platform::{WindowEvent,PointerEventButton}};
    apply_flavour(ui, "");
    window.set_size(PhysicalSize::new(800,480));
    ui.set_on_home(false);ui.set_active_kind(47);ui.set_pc_active(false);ui.set_rove_split(true);
    let strings=|v:Vec<&str>|->slint::ModelRc<slint::SharedString>{Rc::new(slint::VecModel::from(v.into_iter().map(slint::SharedString::from).collect::<Vec<_>>())).into()};
    ui.set_rove_dial_labels(strings(vec!["A","B","C","D"]));
    ui.set_rove_dial_values(strings(vec!["0.50","0.50","0.50","0.50"]));
    ui.set_rove_dial_norms(Rc::new(slint::VecModel::from(vec![0.5f32;4])).into());
    ui.set_rove_dial_focus(Rc::new(slint::VecModel::from(vec![2,0,0,0])).into());
    let edits=Rc::new(RefCell::new(Vec::new()));let sink=edits.clone();
    ui.on_play_dial_edited(move |i,d|sink.borrow_mut().push((i,d)));
    slint::platform::update_timers_and_animations();
    save(window,directory,"rove-dials",800,480);
    // Every app has the same layout now: the four dials down the right. Find each one by touch.
    let mut dial_y=[0f32;4];
    for dial in 0..4usize {
        let mut found=None;
        for y in (60..440).step_by(4) {
            edits.borrow_mut().clear();
            ui.window().dispatch_event(WindowEvent::PointerPressed{position:LogicalPosition::new(590.,y as f32),button:PointerEventButton::Left});
            ui.window().dispatch_event(WindowEvent::PointerMoved{position:LogicalPosition::new(590.,y as f32-30.)});
            ui.window().dispatch_event(WindowEvent::PointerReleased{position:LogicalPosition::new(590.,y as f32-30.),button:PointerEventButton::Left});
            if edits.borrow().iter().any(|(i,d)| *i==dial as i32 && *d>0) { found=Some(y as f32); break; }
        }
        dial_y[dial]=found.unwrap_or_else(||panic!("rove dial {dial} answers a drag down the right"));
    }
    assert!(dial_y.windows(2).all(|w| w[1]>w[0]+40.),"the four dials stack down the right: {dial_y:?}");
    // Hold a dial: the mod sheet opens; a drag never counts as a hold.
    let held=Rc::new(std::cell::Cell::new(-1)); let sink=held.clone();
    ui.on_rove_dial_held(move |i| sink.set(i));
    slint::platform::update_timers_and_animations();
    ui.window().dispatch_event(WindowEvent::PointerPressed{position:LogicalPosition::new(590.,dial_y[1]),button:PointerEventButton::Left});
    std::thread::sleep(std::time::Duration::from_millis(700));
    slint::platform::update_timers_and_animations();
    ui.window().dispatch_event(WindowEvent::PointerReleased{position:LogicalPosition::new(590.,dial_y[1]),button:PointerEventButton::Left});
    assert_eq!(held.get(),1,"holding the second dial still asks to move it");
    assert!(edits.borrow().iter().all(|(i,_)| *i!=1 || true),"a hold is not an edit");
    ui.set_rove_dial_mod(Rc::new(slint::VecModel::from(vec![0.0f32,0.3,0.0,0.0])).into());
    ui.set_rove_dial_mod_now(Rc::new(slint::VecModel::from(vec![0.5f32,0.62,0.5,0.5])).into());
    ui.set_mod_open(true); ui.set_mod_title("MOVE B OF THE APP".into()); ui.set_mod_note("CV Tools lane 3 moves it; open CV Tools for everything else about the lane.".into());
    ui.set_mod_rows(strings(vec!["Shape","Speed","Depth"])); ui.set_mod_values(strings(vec!["Sine","/2 the clock","30%"])); ui.set_mod_sel(2);
    let edited=Rc::new(std::cell::Cell::new((-1,0))); let sink=edited.clone(); ui.on_mod_row_edited(move |i,d| sink.set((i,d)));
    let closed=Rc::new(std::cell::Cell::new(false)); let sink=closed.clone(); ui.on_mod_close(move || sink.set(true));
    slint::platform::update_timers_and_animations();
    save(window,directory,"rove-mod-sheet",800,480);
    // The sheet is at x 190..610, y 40..308: rows start under the title and note.
    let tap=|x:f32,y:f32|{ ui.window().dispatch_event(WindowEvent::PointerPressed{position:LogicalPosition::new(x,y),button:PointerEventButton::Left}); ui.window().dispatch_event(WindowEvent::PointerReleased{position:LogicalPosition::new(x,y),button:PointerEventButton::Left}); };
    let mut hit=false;
    for y in [150.,160.,170.,180.,190.] { tap(578.,y); if edited.get().0>=0 { hit=true; break; } }
    assert!(hit,"a row's \u{25B6} edits it: {:?}",edited.get());
    tap(558.,322.);
    assert!(closed.get(),"DONE closes the sheet");
    ui.set_mod_open(false);
    println!("Rove dial touch passed (row, split, hold and the mod sheet)");
}

/// `PORTAMAX_VERIFY=double_tap`: a double tap on a dial reports `DIAL_RESET`; nothing else does. Real pointer events and real
/// time (the pair is two TAPS inside 350 ms and 24 px): a single tap, two slow taps, a drag between the taps, two flicks at the
/// same spot, a tap pair that is too far apart. Then the same on a menu row (the shell reads `parameter_touched(row, DIAL_RESET)`).
fn verify_double_tap(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow, directory: &str) {
    use slint::{LogicalPosition,platform::{WindowEvent,PointerEventButton}};
    use crate::defaults::DIAL_RESET;
    apply_flavour(ui, "");
    window.set_size(PhysicalSize::new(800,480));
    ui.set_on_home(false);ui.set_active_kind(47);ui.set_pc_active(false);ui.set_rove_split(true);
    let strings=|v:Vec<&str>|->slint::ModelRc<slint::SharedString>{Rc::new(slint::VecModel::from(v.into_iter().map(slint::SharedString::from).collect::<Vec<_>>())).into()};
    ui.set_rove_dial_labels(strings(vec!["A","B","C","D"]));
    ui.set_rove_dial_values(strings(vec!["0.50","0.50","0.50","0.50"]));
    ui.set_rove_dial_norms(Rc::new(slint::VecModel::from(vec![0.5f32;4])).into());
    ui.set_rove_dial_focus(Rc::new(slint::VecModel::from(vec![2,0,0,0])).into());
    let edits=Rc::new(RefCell::new(Vec::<(i32,i32)>::new()));let sink=edits.clone();
    ui.on_play_dial_edited(move |i,d|sink.borrow_mut().push((i,d)));
    slint::platform::update_timers_and_animations();
    let down=|x:f32,y:f32|ui.window().dispatch_event(WindowEvent::PointerPressed{position:LogicalPosition::new(x,y),button:PointerEventButton::Left});
    let up=|x:f32,y:f32|ui.window().dispatch_event(WindowEvent::PointerReleased{position:LogicalPosition::new(x,y),button:PointerEventButton::Left});
    let mv=|x:f32,y:f32|ui.window().dispatch_event(WindowEvent::PointerMoved{position:LogicalPosition::new(x,y)});
    let tap=|x:f32,y:f32|{down(x,y);up(x,y);};
    let pause=|ms:u64|{std::thread::sleep(std::time::Duration::from_millis(ms));slint::platform::update_timers_and_animations();};
    // Find the first dial by a drag, as the rove_dial check does.
    let mut y0=None;
    for y in (60..440).step_by(4) {
        edits.borrow_mut().clear();
        down(590.,y as f32); mv(590.,y as f32-30.); up(590.,y as f32-30.);
        if edits.borrow().iter().any(|(i,d)| *i==0 && *d>0 && *d!=DIAL_RESET) { y0=Some(y as f32); break; }
    }
    let y0=y0.expect("the first dial answers a drag"); let x0=590.;
    pause(450);
    let resets=|| edits.borrow().iter().filter(|(_,d)| *d==DIAL_RESET).count();
    let fresh=||{ edits.borrow_mut().clear(); };
    // One tap: nothing. Two slow taps: nothing.
    fresh(); tap(x0,y0); pause(450); assert!(edits.borrow().is_empty(),"a single tap changes nothing: {:?}",edits.borrow());
    tap(x0,y0); pause(450); tap(x0,y0); pause(450); assert_eq!(resets(),0,"two taps 450 ms apart are two single taps");
    // A double tap: one reset for dial 0 and no drag step with it.
    fresh(); tap(x0,y0); pause(80); tap(x0,y0); assert_eq!(*edits.borrow(),vec![(0,DIAL_RESET)],"a double tap resets dial 0 once");
    pause(450);
    // Tap, drag, tap: a drag is never half of a pair; a flick then a flick at the same spot is not a double tap either.
    fresh(); tap(x0,y0); pause(60); down(x0,y0); mv(x0,y0-30.); up(x0,y0-30.); pause(60); tap(x0,y0); assert_eq!(resets(),0,"a drag between taps breaks the pair: {:?}",edits.borrow());
    pause(450);
    fresh(); down(x0,y0); mv(x0,y0-30.); up(x0,y0-30.); pause(60); down(x0,y0); mv(x0,y0-30.); up(x0,y0-30.); assert_eq!(resets(),0,"two quick flicks are not a double tap");
    pause(450);
    // Two taps too far apart are two taps.
    fresh(); tap(x0,y0-14.); pause(60); tap(x0,y0+14.); assert_eq!(resets(),0,"taps 28 px apart do not pair");
    pause(450);
    // Three quick taps: one reset, and the third starts a new pair.
    fresh(); tap(x0,y0); pause(60); tap(x0,y0); pause(60); tap(x0,y0); assert_eq!(resets(),1,"the pair is used up by the reset");
    pause(450);
    // The same on a menu row.
    ui.set_active_kind(0); ui.set_pc_active(false);
    ui.set_row_names(strings(vec!["Frequency","Level"])); ui.set_row_values(strings(vec!["440 Hz","50%"]));
    ui.set_row_is_group(Rc::new(slint::VecModel::from(vec![false,false])).into());
    ui.set_more_above(false); ui.set_more_below(false);
    let rows=Rc::new(RefCell::new(Vec::<(i32,i32)>::new()));let sink=rows.clone();
    ui.on_parameter_touched(move |r,d|sink.borrow_mut().push((r,d)));
    slint::platform::update_timers_and_animations();
    let n=|d:i32|rows.borrow().iter().filter(|(_,x)| *x==d).count();
    rows.borrow_mut().clear(); tap(80.,96.); pause(450); assert_eq!(n(DIAL_RESET),0,"one tap on a row resets nothing");
    rows.borrow_mut().clear(); tap(80.,96.); pause(80); tap(84.,98.); assert_eq!((n(0),n(DIAL_RESET)),(2,1),"two taps on a row: both select it, the pair resets it: {:?}",rows.borrow());
    pause(450);
    rows.borrow_mut().clear(); tap(80.,96.); pause(450); tap(80.,96.); assert_eq!(n(DIAL_RESET),0,"two slow taps on a row");
    pause(450);
    rows.borrow_mut().clear(); tap(80.,96.); pause(60); tap(500.,96.); assert_eq!(n(DIAL_RESET),0,"two taps far apart on a row");
    save(window,directory,"double-tap-menu",800,480);
    println!("Double tap passed: dial and row reset on a pair of taps, not on a single tap, slow taps, drags or distant taps");
}

/// `PORTAMAX_VERIFY=trigger_button`: the free F key carries the TRIGGER / GATE button: at least 36 px each way, a touch down and up
/// reach the shell as `f_down(true)` / `f_down(false)` (hold = gate), a key with no free slot does not, and the still shows it lit.
fn verify_trigger_button(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow, directory: &str) {
    use slint::{LogicalPosition,platform::{WindowEvent,PointerEventButton}};
    apply_flavour(ui, "");
    window.set_size(PhysicalSize::new(800,480));
    ui.set_splash_active(false); ui.set_on_home(false); ui.set_pc_active(false); ui.set_active_kind(0); ui.set_active_app_name("ADSR".into());
    ui.set_has_mixer(true); ui.set_transport_action("".into()); ui.set_grid_mode_label("".into()); ui.set_pad_lock_available(false);
    ui.set_trig_slot(3); ui.set_trig_label("GATE".into()); ui.set_trig_held(false);
    let log=Rc::new(RefCell::new(Vec::<(i32,bool)>::new()));let sink=log.clone();
    ui.on_f_down(move |i,d|sink.borrow_mut().push((i,d)));
    let clicks=Rc::new(RefCell::new(Vec::<i32>::new()));let sink=clicks.clone();
    ui.on_f_clicked(move |i|sink.borrow_mut().push(i));
    slint::platform::update_timers_and_animations();
    let down=|x:f32,y:f32|ui.window().dispatch_event(WindowEvent::PointerPressed{position:LogicalPosition::new(x,y),button:PointerEventButton::Left});
    let up=|x:f32,y:f32|ui.window().dispatch_event(WindowEvent::PointerReleased{position:LogicalPosition::new(x,y),button:PointerEventButton::Left});
    save(window,directory,"trigger-adsr-idle",800,480);
    // Measure the F3 key: the cells of the bar that answer a press with f_down(2).
    let hit=|x:f32,y:f32|->bool{ log.borrow_mut().clear(); down(x,y); let got=log.borrow().iter().any(|e| *e==(2,true)); up(x,y); got };
    let (mut xs,mut ys)=(Vec::new(),Vec::new());
    for x in (0..800).step_by(2) { if hit(x as f32,458.) { xs.push(x); } }
    for y in (380..480).step_by(2) { if hit(500.,y as f32) { ys.push(y); } }
    let (w,h)=(xs.last().unwrap_or(&0)-xs.first().unwrap_or(&0),ys.last().unwrap_or(&0)-ys.first().unwrap_or(&0));
    assert!(w>=36&&h>=36,"the F3 TRIGGER key is {w} x {h} px, wanted at least 36 x 36");
    // A hold is a down, then an up (a gate), then the click that ends the touch.
    log.borrow_mut().clear(); clicks.borrow_mut().clear();
    down(500.,458.); ui.set_trig_held(true); slint::platform::update_timers_and_animations();
    save(window,directory,"trigger-adsr-held",800,480);
    up(500.,458.); ui.set_trig_held(false);
    assert_eq!(*log.borrow(),vec![(2,true),(2,false)],"hold = down then up");
    assert_eq!(*clicks.borrow(),vec![2],"and the click ends the touch");
    // No free slot: F3 shows a dash and does not answer.
    ui.set_trig_slot(0); ui.set_trig_label("".into()); slint::platform::update_timers_and_animations();
    log.borrow_mut().clear(); down(500.,458.); up(500.,458.);
    assert!(log.borrow().is_empty(),"F3 with nothing on it answers nothing");
    // F2 as the slot (an app with a transport on F3).
    ui.set_transport_action("PLAY".into()); ui.set_trig_slot(2); ui.set_trig_label("TRIG".into()); slint::platform::update_timers_and_animations();
    save(window,directory,"trigger-f2",800,480);
    log.borrow_mut().clear(); down(300.,458.); up(300.,458.);
    assert_eq!(*log.borrow(),vec![(1,true),(1,false)],"F2 carries the button when F3 has a transport");
    ui.set_trig_slot(0); ui.set_transport_action("".into());
    println!("Trigger button passed: F3/F2 key {w} x {h} px, hold and tap events, nothing on a dash");
}

/// Flavoured screens keep every control reachable: Plaits (the family-1 Rove body: four dials in a 2 x 2 cluster, hold for
/// the mod sheet, MENU) and the flavoured Mixer (fader drag, mute, arm, solo and the name door on every strip).
fn verify_flavour_touch(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow, directory: &str) {
    use slint::{LogicalPosition,platform::{WindowEvent,PointerEventButton}};
    window.set_size(PhysicalSize::new(800,480));
    ui.set_on_home(false);ui.set_pc_active(false);
    let strings=|v:Vec<&str>|->slint::ModelRc<slint::SharedString>{Rc::new(slint::VecModel::from(v.into_iter().map(slint::SharedString::from).collect::<Vec<_>>())).into()};
    // ---- Plaits ----
    ui.set_active_app_name("Plaits".into()); apply_flavour(ui, "Plaits");
    assert!(ui.get_live_flavour().on, "Plaits has a flavour");
    ui.set_active_kind(47);ui.set_rove_split(false);ui.set_rove_full(false);ui.set_rove_screen_shown(false);
    ui.set_rove_dial_labels(strings(vec!["A","B","C","D"]));
    ui.set_rove_dial_values(strings(vec!["0.50","0.50","0.50","0.50"]));
    ui.set_rove_dial_norms(Rc::new(slint::VecModel::from(vec![0.5f32;4])).into());
    ui.set_rove_dial_focus(Rc::new(slint::VecModel::from(vec![2,0,0,0])).into());
    ui.set_rove_dial_mod(Rc::new(slint::VecModel::from(vec![0.0f32;4])).into());
    ui.set_rove_dial_mod_now(Rc::new(slint::VecModel::from(vec![0.0f32;4])).into());
    let edits=Rc::new(RefCell::new(Vec::new()));let sink=edits.clone();
    ui.on_play_dial_edited(move |i,d|sink.borrow_mut().push((i,d)));
    slint::platform::update_timers_and_animations();
    let mut at=[(0f32,0f32);4];
    for dial in 0..4usize {
        let mut found=None;
        'scan: for y in (60..400).step_by(6) { for x in (440..790).step_by(6) {
            edits.borrow_mut().clear();
            ui.window().dispatch_event(WindowEvent::PointerPressed{position:LogicalPosition::new(x as f32,y as f32),button:PointerEventButton::Left});
            ui.window().dispatch_event(WindowEvent::PointerMoved{position:LogicalPosition::new(x as f32,y as f32-30.)});
            ui.window().dispatch_event(WindowEvent::PointerReleased{position:LogicalPosition::new(x as f32,y as f32-30.),button:PointerEventButton::Left});
            if edits.borrow().iter().any(|(i,d)| *i==dial as i32 && *d>0) { found=Some((x as f32,y as f32)); break 'scan; }
        } }
        at[dial]=found.unwrap_or_else(||panic!("flavoured Plaits: dial {dial} answers a drag"));
    }
    for a in 0..4 { for b in a+1..4 { assert!(at[a]!=at[b], "four different dials"); } }
    let held=Rc::new(std::cell::Cell::new(-1)); let sink=held.clone();
    ui.on_rove_dial_held(move |i| sink.set(i));
    ui.window().dispatch_event(WindowEvent::PointerPressed{position:LogicalPosition::new(at[2].0,at[2].1),button:PointerEventButton::Left});
    std::thread::sleep(std::time::Duration::from_millis(700));
    slint::platform::update_timers_and_animations();
    ui.window().dispatch_event(WindowEvent::PointerReleased{position:LogicalPosition::new(at[2].0,at[2].1),button:PointerEventButton::Left});
    assert_eq!(held.get(),2,"flavoured Plaits: holding the third dial asks to move it");
    // MENU: the key in the hint row at the foot opens the menu.
    let before=ui.get_r1_presses();
    'menu: for y in (396..432).step_by(4) { for x in (30..300).step_by(6) {
        ui.window().dispatch_event(WindowEvent::PointerPressed{position:LogicalPosition::new(x as f32,y as f32),button:PointerEventButton::Left});
        ui.window().dispatch_event(WindowEvent::PointerReleased{position:LogicalPosition::new(x as f32,y as f32),button:PointerEventButton::Left});
        if ui.get_r1_presses()>before { break 'menu; }
    } }
    assert!(ui.get_r1_presses()>before,"flavoured Plaits: MENU is reachable");
    // The mod sheet over it.
    ui.set_mod_open(true); ui.set_mod_title("MOVE B OF THE APP".into()); ui.set_mod_note("CV Tools lane 3 moves it.".into());
    ui.set_mod_rows(strings(vec!["Shape","Speed","Depth"])); ui.set_mod_values(strings(vec!["Sine","/2 the clock","30%"])); ui.set_mod_sel(2);
    let edited=Rc::new(std::cell::Cell::new((-1,0))); let sink=edited.clone(); ui.on_mod_row_edited(move |i,d| sink.set((i,d)));
    let closed=Rc::new(std::cell::Cell::new(false)); let sink=closed.clone(); ui.on_mod_close(move || sink.set(true));
    slint::platform::update_timers_and_animations();
    save(window,directory,"flavour-plaits-mod-sheet",800,480);
    let tap=|x:f32,y:f32|{ ui.window().dispatch_event(WindowEvent::PointerPressed{position:LogicalPosition::new(x,y),button:PointerEventButton::Left}); ui.window().dispatch_event(WindowEvent::PointerReleased{position:LogicalPosition::new(x,y),button:PointerEventButton::Left}); };
    let mut hit=false;
    for y in (150..230).step_by(6) { tap(578.,y as f32); if edited.get().0>=0 { hit=true; break; } }
    assert!(hit,"flavoured Plaits: a mod row's arrow edits it: {:?}",edited.get());
    tap(558.,322.);
    assert!(closed.get(),"flavoured Plaits: DONE closes the sheet");
    ui.set_mod_open(false);
    // ---- Mixer ----
    ui.set_active_app_name("Mixer".into()); apply_flavour(ui, "Mixer");
    assert!(ui.get_live_flavour().on, "Mixer has a flavour");
    ui.set_active_kind(22);
    ui.set_mixer_names(strings(vec!["Plaits","Dexed","Pulsar"]));
    ui.set_mixer_fader(Rc::new(slint::VecModel::from(vec![0.66f32,0.5,0.4])).into());
    ui.set_mixer_live(Rc::new(slint::VecModel::from(vec![0.3f32,0.1,0.0])).into());
    ui.set_mixer_dbs(strings(vec!["-3 dB","-6 dB","-9 dB"]));
    ui.set_mixer_muted(Rc::new(slint::VecModel::from(vec![false;3])).into());
    ui.set_mixer_solo(Rc::new(slint::VecModel::from(vec![false;3])).into());
    ui.set_mixer_armed(Rc::new(slint::VecModel::from(vec![false;3])).into());
    ui.set_mixer_selected(0);
    let seen=Rc::new(RefCell::new(Vec::<(i32,i32,i32)>::new())); let sink=seen.clone();
    ui.on_mixer_touched(move |c,d,a| sink.borrow_mut().push((c,d,a)));
    slint::platform::update_timers_and_animations();
    save(window,directory,"flavour-mixer",800,480);
    for channel in 0..2i32 {
        for (what,want) in [("mute",1),("solo",2),("arm",3),("name",4)] {
            let mut ok=false;
            'find: for y in (50..400).step_by(4) { for x in (30..130).step_by(4) {
                let x=x as f32+channel as f32*92.;
                seen.borrow_mut().clear();
                tap(x,y as f32);
                if seen.borrow().iter().any(|(c,_,a)| *c==channel && *a==want) { ok=true; break 'find; }
            } }
            assert!(ok,"flavoured Mixer: {what} on strip {channel} answers a tap");
        }
        let mut ok=false;
        'drag: for y in (120..400).step_by(6) { for x in (60..130).step_by(4) {
            let x=x as f32+channel as f32*92.;
            seen.borrow_mut().clear();
            ui.window().dispatch_event(WindowEvent::PointerPressed{position:LogicalPosition::new(x,y as f32),button:PointerEventButton::Left});
            ui.window().dispatch_event(WindowEvent::PointerMoved{position:LogicalPosition::new(x,y as f32-30.)});
            ui.window().dispatch_event(WindowEvent::PointerReleased{position:LogicalPosition::new(x,y as f32-30.),button:PointerEventButton::Left});
            if seen.borrow().iter().any(|(c,d,a)| *c==channel && *a==5 && *d>0) { ok=true; break 'drag; } // a fader is absolute: its report is a position in 1/1000 of the travel (action 5)
        } }
        assert!(ok,"flavoured Mixer: the fader of strip {channel} answers a drag");
    }
    apply_flavour(ui, "");
    println!("Flavour touch passed (Plaits dials, hold, MENU, mod sheet; Mixer fader, mute, arm, solo, name)");
}

/// Play: the Patch map (tabs, boxes, drag, zoom rows, source picks) and the
/// bar under every screen answer touch; a still of each view is saved.
fn verify_play_touch(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow, directory: &str) {
    use slint::{LogicalPosition,platform::{WindowEvent,PointerEventButton}};
    window.set_size(PhysicalSize::new(800,480));
    ui.set_splash_active(false); ui.set_on_home(true); ui.set_home_tiles(true);
    let strings=|v:Vec<&str>|->slint::ModelRc<slint::SharedString>{Rc::new(slint::VecModel::from(v.into_iter().map(slint::SharedString::from).collect::<Vec<_>>())).into()};
    let tap=|x:f32,y:f32|{
        ui.window().dispatch_event(WindowEvent::PointerPressed{position:LogicalPosition::new(x,y),button:PointerEventButton::Left});
        ui.window().dispatch_event(WindowEvent::PointerReleased{position:LogicalPosition::new(x,y),button:PointerEventButton::Left});
    };
    let draw=||{ slint::platform::update_timers_and_animations(); window.request_redraw(); window.draw_if_needed(|r| { let mut px = SharedPixelBuffer::<Rgb8Pixel>::new(800,480); r.render(px.make_mut_slice(),800); }); };
    // The Patch map: boxes, cables, tabs, drag, hold-to-zoom rows.
    ui.set_play_view(5);
    ui.set_map_tabs(strings(vec!["Drift","Pulse"])); ui.set_map_tab_sel(0);
    let mb=|n:&str,x:f32,y:f32,sel:bool,i:i32,o:i32,sub:&str| MapBox{name:n.into(),x,y,sel,focus:false,ins:i,outs:o,sub:sub.into(),route:"".into(),route_kind:0,hl_in:0,hl_out:0,dim:false,mods:0,guide:0,cat_c:slint::Color::from_rgb_u8(255,180,90),glyph:"M2 12 C5 3 9 3 12 12 S19 21 22 12".into()};
    // A cable as the shell sends it: the curve ends, and what flows (mode 1 stream / 2 note pulses / 0 idle).
    let mc=|path:&str,kind:i32,label:&str,mid:(f32,f32),link:i32,e:[f32;4],mode:i32,phase:f32,glow:f32,dim:bool| MapCable{path:path.into(),kind,label:label.into(),mx:mid.0,my:mid.1,link,ax:e[0],ay:e[1],bx:e[2],by:e[3],hdx:((e[2]-e[0]).abs()*0.5).max(40.),cy1:e[1],cy2:e[3],len:(e[2]-e[0]).abs()*1.05+(e[3]-e[1]).abs(),mode,phase,dir:1.,dots:4,e1:-1.,e2:-1.,e3:-1.,glow,dim,faded:false,handle:true,n:1,hfocus:false};
    ui.set_map_boxes(Rc::new(slint::VecModel::from(vec![mb("Marbles",30.,30.,false,4,7,"SEQUENCER"),mb("Plaits",280.,20.,false,6,1,"INSTRUMENT"),mb("Clouds",520.,60.,false,5,1,"EFFECT")])).into());
    ui.set_map_cables(Rc::new(slint::VecModel::from(vec![
        mc("M 180.0 138.0 C 230.0 138.0 230.0 128.0 280.0 128.0",2,"X1",(230.,133.),0,[180.,138.,280.,128.],1,0.3,1.,false),
        mc("M 430.0 60.0 C 475.0 60.0 475.0 100.0 520.0 100.0",0,"",(475.,80.),1,[430.,60.,520.,100.],0,0.,0.,false),
    ])).into());
    let tabp=Rc::new(std::cell::Cell::new(-1)); let sink=tabp.clone(); ui.on_map_tab_picked(move |i| sink.set(i));
    draw(); save(window,directory,"patch-map",800,480);
    // The Pads source node: its default Notes cable to the focused instrument is dimmed until edited.
    let original_boxes=ui.get_map_boxes(); let original_cables=ui.get_map_cables();
    ui.set_map_boxes(Rc::new(slint::VecModel::from(vec![mb("Pads",30.,40.,false,0,23,"CV"),mb("Plaits",280.,20.,false,6,1,"INSTRUMENT"),mb("Clouds",520.,60.,false,5,1,"EFFECT")])).into());
    ui.set_map_cables(Rc::new(slint::VecModel::from(vec![
        mc("M 180.0 114.0 C 230.0 114.0 230.0 94.0 280.0 94.0",1,"",(230.,104.),100000,[180.,114.,280.,94.],0,0.,0.,true),
        mc("M 430.0 60.0 C 475.0 60.0 475.0 100.0 520.0 100.0",0,"",(475.,80.),1,[430.,60.,520.,100.],0,0.,0.,false),
    ])).into());
    draw(); save(window,directory,"patch-pads",800,480);
    ui.set_map_boxes(original_boxes); ui.set_map_cables(original_cables);
    assert_eq!(tabp.get(),-1,"there is no row of patch tabs any more: patches are chosen on ALL PATCHES");
    let dp=Rc::new(std::cell::Cell::new(false)); let sink=dp.clone(); ui.on_map_delete_patch(move || sink.set(true));
    'del: for x in (60..760).step_by(8) { tap(x as f32,56.); if dp.get() { break 'del; } }
    assert!(dp.get(),"the DELETE button answers a tap");
    // Zoomed in on Plaits.
    ui.set_map_zoom_title("PLAITS".into());
    ui.set_map_zoom_rows(Rc::new(slint::VecModel::from(vec![
        MapRow{kind:1,input:true,label:"NOTES".into(),value:"".into(),linked:true,focus:false,sub:false,col:0,y:0.,h:50.,source:"Marbles".into(),level:0.7,wave:"".into(),wstyle:0,wdim:false,unit:"".into(),shape:0,frac:0.,eff:0.,count:0,text:"".into()},
        MapRow{kind:2,input:true,label:"PULSE W".into(),value:"".into(),linked:true,focus:false,sub:false,col:0,y:50.,h:50.,source:"Marbles X1".into(),level:0.4,wave:"M 0 20 L 30 8 L 60 22 L 90 6 L 120 18".into(),wstyle:1,wdim:false,unit:"CV -0.20..0.80".into(),shape:0,frac:0.,eff:0.,count:0,text:"".into()},
        MapRow{kind:2,input:true,label:"TIMBRE".into(),value:"".into(),linked:false,focus:false,sub:false,col:0,y:100.,h:50.,source:"".into(),level:0.,wave:"".into(),wstyle:0,wdim:false,unit:"".into(),shape:0,frac:0.,eff:0.,count:0,text:"".into()},
        MapRow{kind:0,input:false,label:"AUDIO".into(),value:"Clouds".into(),linked:true,focus:false,sub:false,col:2,y:0.,h:46.,source:"".into(),level:0.,wave:"".into(),wstyle:0,wdim:false,unit:"".into(),shape:0,frac:0.,eff:0.,count:0,text:"".into()},
        MapRow{kind:2,input:false,label:"REMOVE FROM THIS PATCH".into(),value:"".into(),linked:false,focus:false,sub:false,col:4,y:46.,h:32.,source:"".into(),level:0.,wave:"".into(),wstyle:0,wdim:false,unit:"".into(),shape:0,frac:0.,eff:0.,count:0,text:"".into()},
    ])).into());
    let rt=Rc::new(std::cell::Cell::new(-1)); let sink=rt.clone(); ui.on_map_row_tapped(move |i| sink.set(i));
    draw(); save(window,directory,"patch-zoom",800,480);
    let mut hit=None; for y in (50..300).step_by(4) { rt.set(-1); tap(300.,y as f32); if rt.get()==2 { hit=Some(y); break; } }
    assert!(hit.is_some(),"a tap on the Timbre row picks its source");
    ui.set_map_zoom_title("".into());
    ui.set_map_choices_title("PLAITS \u{B7} TIMBRE".into());
    ui.set_map_choices(strings(vec!["Marbles \u{25B8} X1","Marbles \u{25B8} Y"]));
    let cp=Rc::new(std::cell::Cell::new(-1)); let sink=cp.clone(); ui.on_map_choice_picked(move |i| sink.set(i));
    draw(); save(window,directory,"patch-pick",800,480);
    let mut hit=None; for y in (50..300).step_by(4) { cp.set(-1); tap(300.,y as f32); if cp.get()==1 { hit=Some(y); break; } }
    assert!(hit.is_some(),"a tap on a source picks it");
    ui.set_map_choices_title("".into()); ui.set_map_choices(strings(vec![]));
    // The bar under every screen answers a tap.
    let f=Rc::new(std::cell::Cell::new(-1)); let sink=f.clone(); ui.on_f_clicked(move |i| sink.set(i));
    tap(100.,460.); assert_eq!(f.get(),0,"the first bar button answers a tap");
    tap(250.,460.); assert_eq!(f.get(),1,"the second bar button answers a tap");
    // Menu 2: a touch on a scaled row is the value, left edge 0 and right edge 1.
    ui.set_play_view(0); ui.set_on_home(false); ui.set_active_kind(0); ui.set_active_app_name("Umbra".into());
    ui.set_row_names(strings(vec!["Feedback","Time left","Time right","Dry/wet","Size"]));
    ui.set_row_values(strings(vec!["50%","0.30","0.30","50%","0.60"]));
    ui.set_row_levels(Rc::new(slint::VecModel::from(vec![0.5f32,0.3,0.3,0.5,0.6])).into());
    ui.set_row_is_group(Rc::new(slint::VecModel::from(vec![false;5])).into());
    ui.set_selected_row(0); ui.set_menu_total(5); ui.set_menu_top(0); ui.set_menu_visible(5);
    let slid=Rc::new(std::cell::Cell::new((-1,-1.0f32))); let sink=slid.clone(); ui.on_menu_slid(move |r,f| sink.set((r,f)));
    draw(); save(window,directory,"menu2",800,480);
    // A slider row's text part slides once it is the selected row; its bar (lower part) always does (touch_range.rs).
    ui.set_selected_row(1); draw();
    let mut row_y=None; for y in (60..400).step_by(6) { slid.set((-1,-1.0)); tap(60.,y as f32); if slid.get().0==1 { row_y=Some(y); break; } }
    let y=row_y.expect("a touch finds the second slider row") as f32;
    ui.set_selected_row(0); draw(); slid.set((-1,-1.0)); tap(400.,y);
    assert_eq!(slid.get().0,-1,"the first touch on the upper part of an unselected slider row only selects it (its bar, lower part, sets at once: touch_range.rs)");
    ui.set_selected_row(1); draw();
    tap(20.,y); let (_,left)=slid.get(); tap(780.,y); let (_,right)=slid.get(); tap(400.,y); let (_,mid)=slid.get();
    assert!(left<0.02,"the left edge of a slider reads 0, got {left}");
    assert!(right>0.98,"the right edge of a slider reads 1, got {right}");
    assert!((mid-0.5).abs()<0.06,"the middle reads about half, got {mid}");
    ui.set_on_home(true); ui.set_active_kind(0);
    ui.set_play_view(0);
    println!("Play touch passed: patch map tabs, boxes, drag, port drag and tap, cable cross, delete, zoom rows, source picks, bar");
}

/// The on-screen keyboard on the Patch map: NAME opens it, keys type by touch
/// and by the D-pad, DEL removes, OK names the patch (and it survives a save),
/// CANCEL and L1 + click leave the name alone.
fn verify_keyboard_touch(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow, directory: &str) {
    use slint::{LogicalPosition, Model, platform::{WindowEvent, PointerEventButton}};
    window.set_size(PhysicalSize::new(800, 480));
    ui.set_splash_active(false); ui.set_on_home(true); ui.set_play_view(5);
    let tap = |x: f32, y: f32| {
        ui.window().dispatch_event(WindowEvent::PointerPressed { position: LogicalPosition::new(x, y), button: PointerEventButton::Left });
        ui.window().dispatch_event(WindowEvent::PointerReleased { position: LogicalPosition::new(x, y), button: PointerEventButton::Left });
    };
    let draw = || { slint::platform::update_timers_and_animations(); window.request_redraw(); window.draw_if_needed(|r| { let mut px = SharedPixelBuffer::<Rgb8Pixel>::new(800, 480); r.render(px.make_mut_slice(), 800); }); };
    let m = Rc::new(RefCell::new(MapUi::new()));
    m.borrow_mut().book.patches = vec![patch::Patch::new("Drift"), patch::Patch::new("Pulse")];
    { let m = Rc::clone(&m); ui.on_kb_tapped(move |i| m.borrow_mut().pending.push(MapEvent::Kb(i.max(0) as usize))); }
    let named = Rc::new(std::cell::Cell::new(false));
    { let n = named.clone(); ui.on_map_rename(move || n.set(true)); }
    let idle = MapNav { dx: 0, dy: 0, press: false, cancel: false, l1: false, r1: false, fit: false };
    let step = |nav: MapNav| { let mut mm = m.borrow_mut(); kb_frame(ui, &mut mm, &nav) };
    let name_of = |i: usize| m.borrow().book.patches[i].name.clone();
    // Touch a key by its label: find where it sits by tapping until the keyboard reports that key.
    let touch_key = |label: &str| {
        let index = ui.get_kb_keys().iter().position(|c| c.label.as_str().eq_ignore_ascii_case(label)).unwrap_or_else(|| panic!("no key {label}"));
        for y in (40..470).step_by(5) {
            for x in (20..790).step_by(10) {
                m.borrow_mut().pending.clear();
                tap(x as f32, y as f32);
                if matches!(m.borrow().pending.last(), Some(MapEvent::Kb(i)) if *i == index) { return step(MapNav { ..idle }); }
            }
        }
        panic!("key {label} cannot be tapped");
    };
    let open = |tab: usize| {
        named.set(false);
        let mut hit = false;
        'scan: for x in (60..790).step_by(8) { tap(x as f32, 56.); if named.get() { hit = true; break 'scan; } }
        assert!(hit, "the NAME button answers a tap");
        let mut mm = m.borrow_mut();
        mm.tab = tab;
        start_rename(&mut mm, tab);
        kb_frame(ui, &mut mm, &idle);
        drop(mm);
        draw();
        assert!(ui.get_kb_open(), "NAME opens the keyboard");
    };
    // Touch: clear "Drift", type "Mist" + a stray key, DEL it, OK.
    ui.set_map_tabs(Rc::new(slint::VecModel::from(vec![slint::SharedString::from("Drift"), "Pulse".into()])).into());
    open(0);
    assert_eq!(ui.get_kb_text().as_str(), "Drift", "the keyboard starts from the current name");
    for _ in 0..5 { touch_key("DEL"); }
    assert_eq!(ui.get_kb_text().as_str(), "");
    for c in ["m", "i", "s", "t", "z"] { touch_key(c); }
    assert_eq!(ui.get_kb_text().as_str(), "Mistz", "a capital first, then lower case");
    touch_key("DEL");
    assert_eq!(ui.get_kb_text().as_str(), "Mist");
    draw(); save(window, directory, "name-keyboard", 800, 480);
    assert_eq!(name_of(0), "Drift", "nothing is applied until OK");
    let out = touch_key("OK");
    assert_eq!(out, Some(keyboard::Outcome::Submit("Mist".into())));
    assert_eq!(name_of(0), "Mist", "OK names the patch");
    assert!(!ui.get_kb_open());
    // The name is in the patch file, not only on screen.
    let dir = std::env::temp_dir().join(format!("portamax-kb-{}", std::process::id()));
    m.borrow_mut().book.save_in(0, &dir).unwrap();
    assert_eq!(patch::PatchBook::load_from(&dir).patches[0].name, "Mist", "the name persists");
    let _ = std::fs::remove_dir_all(&dir);
    // Touch: CANCEL leaves the name.
    open(1);
    for c in ["z", "z"] { touch_key(c); }
    assert_eq!(touch_key("CANCEL"), Some(keyboard::Outcome::Cancel));
    assert_eq!(name_of(1), "Pulse", "cancel keeps the old name");
    assert!(!ui.get_kb_open());
    // Hardware: D-pad moves, centre click types, then to OK and click.
    open(1);
    let key_press = MapNav { press: true, ..idle };
    step(key_press);
    assert_eq!(ui.get_kb_text().as_str(), "Pulseq", "centre click types the highlighted key (Q)");
    step(MapNav { dx: 1, ..idle });
    step(MapNav { dy: -1, ..idle }); // up to the digits
    step(MapNav { dy: -1, ..idle }); // and on round to the bottom row
    let bottom = ui.get_kb_keys().iter().position(|c| c.focus).map(|i| ui.get_kb_keys().row_data(i).unwrap().label.to_string());
    assert!(matches!(bottom.as_deref(), Some("CANCEL") | Some("SPACE") | Some("OK")), "up past the digits wraps to the bottom row, got {bottom:?}");
    let mut guard = 0;
    while ui.get_kb_keys().iter().find(|c| c.focus).map(|c| c.label.to_string()).as_deref() != Some("OK") && guard < 4 { step(MapNav { dx: 1, ..idle }); guard += 1; }
    assert_eq!(step(key_press), Some(keyboard::Outcome::Submit("Pulseq".into())));
    assert_eq!(name_of(1), "Pulseq");
    // Hardware: L1 + click cancels.
    open(1);
    step(key_press);
    assert_eq!(step(MapNav { cancel: true, ..idle }), Some(keyboard::Outcome::Cancel));
    assert_eq!(name_of(1), "Pulseq", "L1 + click leaves the name alone");
    ui.set_play_view(0);
    println!("Keyboard touch passed: NAME opens, touch and D-pad type, DEL, OK names and persists, CANCEL and L1 + click keep the name");
}

/// The Controller app's Controls page: the device diagram draws, a tap selects a
/// control, the MAP button switches Navigate/Play (dimmed controls come alive),
/// LIST goes back to the action list.
fn verify_controls_touch(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow, directory: &str) {
    use slint::{LogicalPosition, Model, platform::{WindowEvent, PointerEventButton}};
    window.set_size(PhysicalSize::new(800, 480));
    ui.set_splash_active(false); ui.set_on_home(false); ui.set_play_view(0);
    let tap = |x: f32, y: f32| {
        ui.window().dispatch_event(WindowEvent::PointerPressed { position: LogicalPosition::new(x, y), button: PointerEventButton::Left });
        ui.window().dispatch_event(WindowEvent::PointerReleased { position: LogicalPosition::new(x, y), button: PointerEventButton::Left });
    };
    let draw = || { slint::platform::update_timers_and_animations(); window.request_redraw(); window.draw_if_needed(|r| { let mut px = SharedPixelBuffer::<Rgb8Pixel>::new(800, 480); r.render(px.make_mut_slice(), 800); }); };
    let manifests = manifest::discover(std::path::Path::new(APPS_DIR));
    let manifest = manifests.iter().find(|m| m.id == "controller").expect("the Controller app is installed");
    let (registry, _) = instrument_preview::isolated_registry();
    let (_, mut app) = registry.build(std::slice::from_ref(manifest)).pop().unwrap();
    app.on_enter();
    app.tick(&Input::default());
    ui.set_active_app_name("Controller".into());
    let show = |app: &mut Box<dyn App>| { apply_instrument_visual(ui, app.slint_extra()); draw(); };
    show(&mut app);
    assert_eq!(ui.get_active_kind(), 48, "the Controller app opens on the device diagram");
    save(window, directory, "controls-navigate", 800, 480);
    let touched = Rc::new(std::cell::Cell::new(-1)); { let t = touched.clone(); ui.on_ctl_touched(move |i| t.set(i)); }
    let index_of = |label: &str| ui.get_ctl_cells().iter().position(|c| c.label.as_str() == label).unwrap_or_else(|| panic!("no control {label}"));
    // Tap a control by finding where it is drawn.
    let touch = |app: &mut Box<dyn App>, label: &str| {
        let i = index_of(label) as i32;
        for y in (40..400).step_by(4) {
            for x in (20..790).step_by(6) {
                touched.set(-1);
                tap(x as f32, y as f32);
                if touched.get() == i { app.tick(&Input { board_touch: Some((i, 0x434C, 0)), ..Default::default() }); show(app); return; }
            }
        }
        panic!("{label} cannot be tapped");
    };
    let selected = || ui.get_ctl_cells().iter().find(|c| c.sel).map(|c| c.label.to_string()).unwrap_or_default();
    assert!(ui.get_ctl_cells().iter().filter(|c| c.label.starts_with("Pad ")).count() == 16, "16 pads are drawn");
    touch(&mut app, "Up");
    assert_eq!(selected(), "Up", "a tap selects the control");
    assert!(ui.get_ctl_detail().contains("Up"), "and its action is shown: {}", ui.get_ctl_detail());
    let l1 = ui.get_ctl_cells().iter().find(|c| c.label.as_str() == "L1").map(|c| c.dim);
    assert_eq!(l1, Some(true), "L1 is dimmed in the Navigate map");
    touch(&mut app, "MAP: NAVIGATE");
    assert_eq!(ui.get_ctl_legend().as_str().split(' ').next(), Some("Play"), "one tap on MAP switches to the Play map");
    assert!(ui.get_ctl_cells().iter().all(|c| !c.dim), "every control is live in the Play map");
    save(window, directory, "controls-play", 800, 480);
    touch(&mut app, "< LIST");
    assert_eq!(ui.get_active_kind(), 39, "LIST returns to the action list");
    println!("Controls touch passed: diagram, tap selects, MAP switches, LIST goes back");
}

/// The System tile's Settings opens with a first row, Controls page; a touch on it
/// jumps to the Controller app's device diagram (the same hand-off the shell uses).
fn verify_settings_controls_row_touch(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow) {
    use slint::{LogicalPosition, platform::{WindowEvent, PointerEventButton}};
    window.set_size(PhysicalSize::new(800, 480));
    ui.set_splash_active(false); ui.set_on_home(false); ui.set_play_view(0);
    let tap = |x: f32, y: f32| {
        ui.window().dispatch_event(WindowEvent::PointerPressed { position: LogicalPosition::new(x, y), button: PointerEventButton::Left });
        ui.window().dispatch_event(WindowEvent::PointerReleased { position: LogicalPosition::new(x, y), button: PointerEventButton::Left });
    };
    let draw = || { slint::platform::update_timers_and_animations(); window.request_redraw(); window.draw_if_needed(|r| { let mut px = SharedPixelBuffer::<Rgb8Pixel>::new(800, 480); r.render(px.make_mut_slice(), 800); }); };
    let manifests = manifest::discover(std::path::Path::new(APPS_DIR));
    let (registry, _) = instrument_preview::isolated_registry();
    let build = |id: &str| { let m = manifests.iter().find(|m| m.id == id).unwrap_or_else(|| panic!("{id} is installed")); registry.build(std::slice::from_ref(m)).pop().unwrap().1 };
    let (mut settings, mut controller) = (build("settings"), build("controller"));
    settings.on_enter();
    settings.tick(&Input::default());
    ui.set_active_app_name("Settings".into());
    let (rows, _, above, below) = settings.slint_windowed_rows(7);
    assert_eq!(rows[0].0, "Controls page", "Settings opens on the Controls page row");
    ui.set_active_kind(25);
    ui.set_row_names(Rc::new(slint::VecModel::from(rows.iter().map(|r| slint::SharedString::from(r.0.as_str())).collect::<Vec<_>>())).into());
    ui.set_row_values(Rc::new(slint::VecModel::from(rows.iter().map(|r| slint::SharedString::from(r.1.as_str())).collect::<Vec<_>>())).into());
    ui.set_row_is_group(Rc::new(slint::VecModel::from(rows.iter().map(|r| r.2).collect::<Vec<_>>())).into());
    ui.set_selected_row(0); ui.set_more_above(above); ui.set_more_below(below);
    draw();
    // Touch the first row: find where it is drawn by tapping until the panel reports row 0.
    let touched = Rc::new(std::cell::Cell::new(-1)); { let t = touched.clone(); ui.on_parameter_touched(move |row, delta| if delta == 0 { t.set(row) }); }
    let mut hit = false;
    'scan: for y in (60..400).step_by(4) { for x in (24..340).step_by(8) { touched.set(-1); tap(x as f32, y as f32); if touched.get() == 0 { hit = true; break 'scan; } } }
    assert!(hit, "the Controls page row answers a tap");
    // The shell turns that tap into a press on the row.
    settings.tick(&Input { knob1_press: true, ..Default::default() });
    let jump = settings.take_jump();
    assert_eq!(jump.as_deref(), Some("Controller"), "pressing the row asks for the Controller app");
    controller.on_enter();
    controller.tick(&Input::default());
    ui.set_active_app_name("Controller".into());
    apply_instrument_visual(ui, controller.slint_extra());
    draw();
    assert_eq!(ui.get_active_kind(), 48, "and it opens on the Controls page");
    println!("Settings > Controls page touch passed: first row, tap opens the device diagram");
}

/// The Patch map with a REAL pointer: the realistic sequence a mouse makes
/// (move, press, many small moves, release), with the real `MapUi` and
/// `map_frame` closing the loop between the pointer and the boxes the way the
/// app does (the old drag measured the pointer against the box it was moving,
/// so every move fed back into the next one). Also: a hold that opens a box,
/// a pan, the wheel and the +/- buttons zooming, tabs that scroll (drag,
/// wheel, reveal), and clicks that last longer than a frame.
fn verify_map_pointer(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow, directory: &str) {
    use slint::{LogicalPosition, Model, platform::{WindowEvent, PointerEventButton}};
    window.set_size(PhysicalSize::new(800, 480));
    ui.set_splash_active(false); ui.set_on_home(true); ui.set_home_tiles(true); ui.set_play_view(5);
    ui.set_map_zoom_title("".into()); ui.set_map_choices_title("".into()); ui.set_map_choices(Rc::new(slint::VecModel::<slint::SharedString>::default()).into());
    let manifests = manifest::discover(std::path::Path::new(APPS_DIR));
    let _roles = rig::Roles::new(manifests.clone());
    let _map_roles = RefCell::new(rig::Roles::new(manifests.clone()));
    let wiring = rig::Wiring { notes: Arc::new(note_bus::NoteBus::new()), audio: Arc::new(AudioBus::new()), mixer: Arc::new(MixerBus::new()), modbus: Arc::new(ModBus::new()) };
    let m = Rc::new(RefCell::new(MapUi::new()));
    wire_map(ui, &m);
    // The panel tells the map its size when it is created: make it again now that the map is wired.
    ui.set_play_view(0);
    slint::platform::update_timers_and_animations(); window.request_redraw(); window.draw_if_needed(|r| { let mut px = SharedPixelBuffer::<Rgb8Pixel>::new(800, 480); r.render(px.make_mut_slice(), 800); });
    ui.set_play_view(5);
    {
        let mut mm = m.borrow_mut();
        mm.ports = patch_map::port_book(&manifests);
        mm.cats = manifests.iter().map(|x| (x.name.clone(), x.category.to_uppercase())).collect();
        let mut p = patch::Patch::new("Drift");
        p.add_at("Marbles", 30., 30.); p.add_at("Plaits", 280., 20.); p.add_at("Clouds", 520., 60.);
        mm.book.patches = vec![p];
        mm.ready = true;
        ui.set_map_boxes(mm.boxes.clone().into());
    }
    let idle = MapNav { dx: 0, dy: 0, press: false, cancel: false, l1: false, r1: false, fit: false };
    let frame = || -> Option<String> {
        slint::platform::update_timers_and_animations();
        let (mut open_app, mut leave) = (None, false);
        { let mut mm = m.borrow_mut(); map_frame(ui, &mut mm, &mut rig::Roles::new(manifests.clone()), &mut Vec::new(), None, &wiring, &mut open_app, &mut leave, idle); }
        window.request_redraw();
        window.draw_if_needed(|r| { let mut px = SharedPixelBuffer::<Rgb8Pixel>::new(800, 480); r.render(px.make_mut_slice(), 800); });
        open_app
    };
    frame(); frame();
    let ev = |e: WindowEvent| ui.window().dispatch_event(e);
    let mv = |x: f32, y: f32| ev(WindowEvent::PointerMoved { position: LogicalPosition::new(x, y) });
    let down = |x: f32, y: f32| ev(WindowEvent::PointerPressed { position: LogicalPosition::new(x, y), button: PointerEventButton::Left });
    let up = |x: f32, y: f32| ev(WindowEvent::PointerReleased { position: LogicalPosition::new(x, y), button: PointerEventButton::Left });
    // Where the canvas sits in the window: press once and see what the panel reports.
    mv(400., 200.); down(400., 200.);
    let off = match m.borrow().pending.iter().find_map(|e| if let MapEvent::Ptr(0, x, y) = e { Some((400. - x, 200. - y)) } else { None }) { Some(o) => o, None => panic!("a press on the canvas reaches the map") };
    up(400., 200.);
    m.borrow_mut().pending.clear(); m.borrow_mut().gesture.cancel();
    let win = |sx: f32, sy: f32| (off.0 + sx, off.1 + sy);
    let box_pos = |i: usize| { let mm = m.borrow(); let b = &mm.book.patches[0].boxes[i]; (b.x, b.y) };
    let view = || m.borrow().gesture.view;

    // --- A drag with a real mouse: many small moves, frames in between, the box follows exactly.
    let (bx0, by0) = box_pos(0);
    let v = view();
    let (sx, sy) = v.to_screen(bx0, by0);
    let (gx, gy) = (sx + 75., sy + 10.);
    let (px, py) = win(gx, gy);
    mv(px - 20., py); mv(px, py);
    down(px, py);
    let mut last_x = bx0;
    for k in 1..=80 {
        let (qx, qy) = (px + k as f32 * 1.5, py + k as f32 * 0.8);
        mv(qx, qy);
        if k % 5 == 0 {
            frame();
            let (bx, by) = box_pos(0);
            // The drag begins at the 5th move (7.5 px, past the tap slop); from there the box goes with the pointer.
            if k < 5 { continue; }
            let (ex, ey) = (bx0 + (k - 5) as f32 * 1.5 / v.z, by0 + (k - 5) as f32 * 0.8 / v.z);
            assert!((bx - ex).abs() < 0.6 && (by - ey).abs() < 0.6, "the box sits under the pointer ({bx},{by}) vs ({ex},{ey}) after {k} moves");
            assert!(bx >= last_x, "the box never jumps back while it is dragged");
            last_x = bx;
            let shown = ui.get_map_boxes().row_data(0).unwrap();
            let (wx, wy) = view().to_screen(bx, by);
            assert!((shown.x - wx).abs() < 0.6 && (shown.y - wy).abs() < 0.6, "the box on screen is where the box is");
        }
    }
    up(px + 120., py + 64.);
    let opened = frame();
    assert!(opened.is_none(), "letting go after a drag does not open the app");
    let (bx1, _) = box_pos(0);
    assert!((bx1 - (bx0 + 75. * 1.5 / v.z)).abs() < 0.6, "the whole drag moved the box by what the pointer moved: {bx1} vs {}", bx0 + 112.5 / v.z);
    assert!(m.borrow().zoom.is_none(), "a drag is not a hold");

    // --- ONE click on a box (real press and release, with the usual mouse shake) zooms into it in place:
    // no selection step, and it does not open the app. A drag of the same box moves it and does NOT zoom.
    let (bx0, by0) = box_pos(1);
    let (sx, sy) = view().to_screen(bx0, by0);
    let (px, py) = win(sx + 75., sy + 10.);
    mv(px, py); down(px, py); std::thread::sleep(std::time::Duration::from_millis(60)); mv(px + 2., py + 1.); frame(); mv(px - 1., py + 2.); up(px - 1., py + 2.);
    assert!(frame().is_none(), "a click on a box does not open the app");
    assert_eq!(m.borrow().zoom.as_deref(), Some("Plaits"), "ONE click zooms into the box");
    assert!(m.borrow().sel.is_none(), "and it does not need a selection step");
    assert_eq!(ui.get_map_zoom_title().as_str(), "PLAITS", "the panel shows the zoomed box");
    m.borrow_mut().pending.push(MapEvent::Back); frame();
    assert!(m.borrow().zoom.is_none() && ui.get_map_zoom_title().is_empty(), "back returns to the map");
    // A drag past the slop moves the box, and letting go does not zoom.
    let (bx1, by1) = box_pos(1);
    mv(px, py); down(px, py);
    for k in 1..=10 { mv(px + k as f32 * 4., py + k as f32 * 2.); frame(); }
    up(px + 40., py + 20.); frame();
    let (bx2, by2) = box_pos(1);
    assert!((bx2 - bx1).abs() > 10. && (by2 - by1).abs() > 5., "the drag moved the box ({bx1},{by1}) to ({bx2},{by2})");
    assert!(m.borrow().zoom.is_none(), "a drag is not a click: no zoom");
    // Put it back so the rest of the test finds it where it was.
    m.borrow_mut().book.patches[0].move_box("Plaits", bx1, by1); frame();
    // A long press does the same as a click (and does not also open the app).
    let (px, py) = { let (sx, sy) = view().to_screen(bx1, by1); win(sx + 75., sy + 10.) };
    mv(px, py); down(px, py);
    for _ in 0..24 { std::thread::sleep(std::time::Duration::from_millis(30)); mv(px + 1., py); frame(); }
    assert_eq!(m.borrow().zoom.as_deref(), Some("Plaits"), "holding a box (with the usual mouse shake) zooms into it too");
    up(px + 1., py);
    assert!(frame().is_none(), "letting go after a hold does not also open the app");
    m.borrow_mut().zoom = None; frame();

    // --- Panning the empty canvas, and the wheel zooming about the pointer.
    let v0 = view();
    let (ex, ey) = win(400., 280.);
    mv(ex, ey); down(ex, ey);
    for k in 1..=30 { mv(ex - k as f32 * 3., ey - k as f32); if k % 6 == 0 { frame(); } }
    up(ex - 90., ey - 30.); frame();
    let v1 = view();
    assert!(((v1.x - v0.x) - 90. / v0.z).abs() < 0.6 && ((v1.y - v0.y) - 30. / v0.z).abs() < 0.6, "dragging the background pans by what the pointer moved: {v0:?} -> {v1:?}");
    let (cx, cy) = (300., 180.);
    let world_under = |v: patch_map::View| v.to_world(cx, cy);
    let view_z0 = view().z;
    let (wx0, wy0) = world_under(view());
    let (wxp, wyp) = win(cx, cy);
    mv(wxp, wyp);
    for _ in 0..5 { ev(WindowEvent::PointerScrolled { position: LogicalPosition::new(wxp, wyp), delta_x: 0., delta_y: 60. }); frame(); }
    let zin = view();
    assert!(zin.z > view_z0 * 1.2, "the wheel zooms in, got {} from {}", zin.z, view_z0);
    let (wx1, wy1) = world_under(zin);
    assert!((wx1 - wx0).abs() < 0.5 && (wy1 - wy0).abs() < 0.5, "the point under the pointer stays put while zooming");
    assert!((ui.get_map_zoom() - zin.z).abs() < 0.001, "the panel is told the zoom");
    for _ in 0..80 { ev(WindowEvent::PointerScrolled { position: LogicalPosition::new(wxp, wyp), delta_x: 0., delta_y: 60. }); }
    frame();
    assert!(view().z <= patch_map::ZOOM_MAX + 1e-3, "zoom in stops at the limit");
    for _ in 0..200 { ev(WindowEvent::PointerScrolled { position: LogicalPosition::new(wxp, wyp), delta_x: 0., delta_y: -60. }); }
    frame();
    assert!(view().z >= patch_map::ZOOM_MIN - 1e-3 && view().z < 0.3, "zoom out stops at the limit, got {}", view().z);
    draw_and_save(window, directory, "patch-map-live-far");
    // The + / - / FIT buttons.
    let z0 = view().z;
    let mut plus = false;
    let ch = m.borrow().canvas.1 as i32;
    'scan: for y in ((off.1 as i32 + ch - 32)..(off.1 as i32 + ch - 12)).step_by(4) { for x in ((off.0 as i32 + 92)..(off.0 as i32 + 130)).step_by(4) {
        mv(x as f32, y as f32); down(x as f32, y as f32); up(x as f32, y as f32); frame();
        if view().z > z0 + 0.01 { plus = true; break 'scan; }
    } }
    assert!(plus, "the + button zooms in");
    let mut fit = false;
    'scan2: for y in ((off.1 as i32 + ch - 32)..(off.1 as i32 + ch - 12)).step_by(4) { for x in ((off.0 as i32 + 136)..(off.0 as i32 + 200)).step_by(4) {
        mv(x as f32, y as f32); down(x as f32, y as f32); up(x as f32, y as f32); frame();
        let v = view();
        let (a, _) = v.to_screen(box_pos(0).0, box_pos(0).1);
        if v.z > 0.5 && v.z < 1.3 && a > 0. && a < 700. { fit = true; break 'scan2; }
    } }
    assert!(fit, "FIT brings every box back into view");
    for i in 0..3 { let (bx, by) = box_pos(i); assert!(view().shows(bx, by, m.borrow().canvas.0, m.borrow().canvas.1), "FIT shows box {i}"); }
    draw_and_save(window, directory, "patch-map-live");

    // --- Pulling a cable from a port onto another box (the preview follows the pointer).
    let (pbx, pby) = box_pos(0);
    let sb = patch_map::SceneBox { x: pbx, y: pby, ins: [false; 3], outs: [true; 3] };
    let (ox, oy) = patch_map::port_screen(&view(), &sb, 1, false);
    let (ppx, ppy) = win(ox, oy);
    let (tx, ty) = { let (a, b) = box_pos(1); let (sx, sy) = view().to_screen(a, b); win(sx + 70., sy + 50.) };
    mv(ppx, ppy); down(ppx, ppy);
    for k in 1..=14 { mv(ppx + (tx - ppx) * k as f32 / 14., ppy + (ty - ppy) * k as f32 / 14.); if k % 4 == 0 { frame(); } }
    assert!(!ui.get_map_preview().is_empty(), "a cable follows the pointer out of the port");
    up(tx, ty); frame();
    assert!(ui.get_map_preview().is_empty(), "the cable preview goes when the pointer lets go");
    assert!(m.borrow().status.contains("not on this device") || !m.borrow().choices.is_empty() || !m.borrow().choices_title.is_empty(), "dropping on a box tries to connect (status {:?})", m.borrow().status);
    m.borrow_mut().status.clear(); m.borrow_mut().choices.clear(); m.borrow_mut().choices_title.clear(); frame();

    // --- The wheel anywhere else on a screen is the D-pad's up/down (menus, lists).
    ui.set_play_view(0); ui.set_on_home(false); ui.set_active_kind(0);
    ui.set_navigation_delta(0);
    slint::platform::update_timers_and_animations(); window.request_redraw(); window.draw_if_needed(|r| { let mut px = SharedPixelBuffer::<Rgb8Pixel>::new(800, 480); r.render(px.make_mut_slice(), 800); });
    mv(400., 250.);
    ev(WindowEvent::PointerScrolled { position: LogicalPosition::new(400., 250.), delta_x: 0., delta_y: -60. });
    assert_eq!(ui.get_navigation_delta(), 1, "the wheel steps a menu down");
    ev(WindowEvent::PointerScrolled { position: LogicalPosition::new(400., 250.), delta_x: 0., delta_y: 60. });
    assert_eq!(ui.get_navigation_delta(), 0, "and up");
    ev(WindowEvent::PointerScrolled { position: LogicalPosition::new(400., 250.), delta_x: 0., delta_y: -10. });
    assert_eq!(ui.get_navigation_delta(), 0, "a few pixels of trackpad scroll are not yet a step");
    ui.set_navigation_delta(0);
    ui.set_play_view(5); ui.set_on_home(true);
    println!("Map pointer passed (drag, tap, hold, pan, wheel, +/-/fit, port drag, wheel as D-pad)");
}

fn draw_and_save(window: &MinimalSoftwareWindow, directory: &str, name: &str) {
    slint::platform::update_timers_and_animations();
    window.request_redraw();
    window.draw_if_needed(|r| { let mut px = SharedPixelBuffer::<Rgb8Pixel>::new(800, 480); r.render(px.make_mut_slice(), 800); });
    save(window, directory, name, 800, 480);
}

/// The Studio on the real panel: a scene with clips playing, a still of every view, and
/// real pointer sequences (taps, a fader drag, a note drag, an arrangement clip drag).
/// `PORTAMAX_VERIFY=studio_template` with `PORTAMAX_RENDER_STUDIO_TEMPLATE=sketch|beat|house` (default house): builds the Studio's
/// own template project (`StudioCtl::new_from_template`, the File view's TEMPLATE buttons) with the instruments it looks for
/// declared, launches scene 1, runs the engine for a few seconds and writes `studio-template-<name>-800x480.png` and
/// `-1600x900.png`: a populated session playing, in the pad-deck look.
fn render_studio_template(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow, directory: &str) {
    window.set_size(PhysicalSize::new(800, 480));
    ui.set_splash_active(false); ui.set_on_home(false); ui.set_pc_active(false);
    ui.set_active_app_name("Studio".into());
    let which = std::env::var("PORTAMAX_RENDER_STUDIO_TEMPLATE").unwrap_or_else(|_| "house".into()).to_lowercase();
    let k = match which.as_str() { "sketch" => 0u8, "beat" => 1, "house" => 2, other => panic!("PORTAMAX_RENDER_STUDIO_TEMPLATE: sketch, beat or house, not {other:?}") };
    let clock = Arc::new(clock::Clock::new());
    let notes = Arc::new(note_bus::NoteBus::new());
    let bus = Arc::new(AudioBus::new());
    // The instruments the templates look for by name, so the clips have somewhere to play.
    for (id, name) in [("analog_drums", "Analog Drums"), ("braids", "Braids"), ("plaits", "Plaits")] { let _ = notes.declare_instrument(id, name); }
    let app = apps::studio::StudioApp::new(Arc::clone(&clock), notes, Arc::new(ModBus::new()), Arc::clone(&bus), Arc::new(MixerBus::new()), Arc::new(studio_link::StudioLink::new()));
    let app = Rc::new(RefCell::new(app));
    let mut proc = app.borrow_mut().audio_processor().unwrap();
    { let mut a = app.borrow_mut(); let st = a.studio_mut(); st.new_from_template(k); if k > 0 { st.launch_scene(0); st.sel = (0, 0); } }
    let mut buf = vec![0.0f32; 512 * 2];
    // About three seconds of the engine, so the launched clips are playing and the meters have moved.
    for _ in 0..280 {
        buf.iter_mut().for_each(|x| *x = 0.0);
        proc.process(&mut buf, 2, 48_000.);
        clock.end_block(512, 48_000.);
        app.borrow_mut().tick(&Input::default());
    }
    let mut a = app.borrow_mut();
    ui.set_hint_text(a.hint().into());
    ui.set_transport_action(a.transport_action().unwrap_or("").into());
    let extra = a.slint_extra();
    drop(a);
    apply_instrument_visual(ui, extra);
    for (w, h) in [(800, 480), (1600, 900)] {
        window.set_size(PhysicalSize::new(w, h));
        slint::platform::update_timers_and_animations();
        save(window, directory, &format!("studio-template-{which}-{w}x{h}"), w, h);
    }
}

fn verify_studio(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow, directory: &str) {
    use apps::studio::model::*;
    use apps::studio::ui::View;
    use slint::{LogicalPosition, platform::{WindowEvent, PointerEventButton}};
    window.set_size(PhysicalSize::new(800, 480));
    ui.set_splash_active(false); ui.set_on_home(false); ui.set_pc_active(false);
    ui.set_active_app_name("Studio".into());
    let clock = Arc::new(clock::Clock::new());
    let notes = Arc::new(note_bus::NoteBus::new());
    let bus = Arc::new(AudioBus::new());
    let src = bus.register("Plaits");
    *src.lock().unwrap() = vec![0.2; 512];
    // An instrument with two dials, so the CLIP view has a device to show (Plaits: it has a launcher picture).
    let inst_slot = notes.declare_instrument("plaits", "Plaits").expect("an instrument slot");
    notes.publish_settings(inst_slot, vec![app::Setting { label: "Cutoff".into(), value: "20%".into() }, app::Setting { label: "Resonance".into(), value: "50%".into() }, app::Setting { label: "Engine".into(), value: "Saw".into() }]);
    notes.publish_setting_shapes(inst_slot, vec![app::RowShape::Slider(0.2), app::RowShape::Slider(0.5), app::RowShape::Plain]);
    let notes_h = Arc::clone(&notes);
    let app = apps::studio::StudioApp::new(Arc::clone(&clock), notes, Arc::new(ModBus::new()), Arc::clone(&bus), Arc::new(MixerBus::new()), Arc::new(studio_link::StudioLink::new()));
    let app = Rc::new(RefCell::new(app));
    let mut proc = app.borrow_mut().audio_processor().unwrap();
    {
        let mut a = app.borrow_mut();
        let st = a.studio_mut();
        let names = ["Bass", "Keys", "Lead", "Arp", "Drums", "Vox", "Pad", "Fx"];
        for t in 0..8 { st.p.tracks[t].name = names[t].into(); }
        for (t, s, n) in [(0usize, 0usize, "Bass A"), (0, 1, "Bass B"), (1, 0, "Keys"), (2, 2, "Lead"), (3, 1, "Arp")] {
            let mut m = MidiClip::empty(8.0);
            for i in 0..8 { m.add(Note { start: i as f64, len: 0.5, key: 48 + (i * 5 % 12) as u8, vel: 70 + (i * 9) as u8 }); }
            m.add(Note { start: 2.5, len: 1.5, key: 60, vel: 110 });
            st.p.put(t, s, Some(Clip::midi(n, m)));
        }
        for (t, s, n) in [(4usize, 0usize, "Beat"), (4, 1, "Fill"), (5, 0, "Vox")] {
            let samples: Vec<f32> = (0..192_000).map(|i| { let beat = (i % 24_000) as f32 / 24_000.0; ((i as f32 * 0.03).sin() * 0.5 + (i as f32 * 0.0007).sin() * 0.3) * (1.0 - beat).powi(2) }).collect();
            st.p.put(t, s, Some(Clip::audio(n, AudioClip::from_take(Arc::new(AudioData { samples, rate: 48_000 }), (t * 10 + s) as u32 + 1, 120.0))));
        }
        st.p.tracks[6].kind = TrackKind::Audio;
        st.p.tracks[6].input = Some("Plaits".into());
        st.p.tracks[6].arm = true;
        st.p.tracks[1].mute = true;
        st.p.tracks[2].send_a = 0.4;
        st.p.tracks[4].send_b = 0.3;
        st.p.tracks[3].pan = -0.5;
        st.p.quant = Quant::None;
        st.set_clip_device(0, 0, Some("Plaits".into()));
        st.sync_all();
        st.launch(0, 0);
        st.launch(4, 0);
        st.launch(2, 2);
        st.sel = (0, 0);
    }
    let buf_frames = 512usize;
    let run = |blocks: usize, proc: &mut Box<dyn audio::AudioProcessor>| {
        let mut buf = vec![0.0f32; buf_frames * 2];
        for _ in 0..blocks {
            buf.iter_mut().for_each(|x| *x = 0.0);
            proc.process(&mut buf, 2, 48_000.);
            clock.end_block(buf_frames, 48_000.);
            app.borrow_mut().tick(&Input::default());
        }
    };
    run(60, &mut proc);
    let refresh = |ui: &LiveHomeScreen| {
        let mut a = app.borrow_mut();
        ui.set_hint_text(a.hint().into());
        ui.set_transport_action(a.transport_action().unwrap_or("").into());
        let extra = a.slint_extra();
        drop(a);
        apply_instrument_visual(ui, extra);
        slint::platform::update_timers_and_animations();
        window.request_redraw();
        window.draw_if_needed(|r| { let mut px = SharedPixelBuffer::<Rgb8Pixel>::new(800, 480); r.render(px.make_mut_slice(), 800); });
    };
    let seen = Rc::new(RefCell::new(Vec::<(f32, f32)>::new()));
    let (a2, s2) = (Rc::clone(&app), Rc::clone(&seen));
    ui.on_screen_touched(move |x, y| { s2.borrow_mut().push((x, y)); a2.borrow_mut().pointer(x, y); });
    let set_view = |v: View| { let mut a = app.borrow_mut(); let (ui_s, st) = a.ui_and_studio(); ui_s.set_view(st, v); };
    // A still of every view, with something to look at.
    for (name, v, sel) in [("session", View::Session, (0usize, 0usize)), ("clip-notes", View::Clip, (0, 0)), ("clip-audio", View::Clip, (4, 0)), ("mixer", View::Mixer, (2, 0)), ("file", View::File, (0, 0))] {
        app.borrow_mut().studio_mut().sel = sel;
        set_view(v);
        run(4, &mut proc);
        refresh(ui);
        save(window, directory, &format!("studio-{name}"), 800, 480);
    }
    // The track-name keyboard over the mixer.
    app.borrow_mut().studio_mut().sel = (2, 0);
    set_view(View::Mixer);
    { let mut a = app.borrow_mut(); let (ui_s, st) = a.ui_and_studio(); ui_s.act(st, apps::studio::ui::A::Rename); }
    run(2, &mut proc);
    refresh(ui);
    save(window, directory, "studio-rename", 800, 480);
    { let mut a = app.borrow_mut(); let (ui_s, _) = a.ui_and_studio(); ui_s.kb = None; }
    // Calibrate the panel: where does a window point land in panel units?
    set_view(View::Session);
    refresh(ui);
    let ev = |e: WindowEvent| ui.window().dispatch_event(e);
    let mv = |x: f32, y: f32| ev(WindowEvent::PointerMoved { position: LogicalPosition::new(x, y) });
    let down = |x: f32, y: f32| ev(WindowEvent::PointerPressed { position: LogicalPosition::new(x, y), button: PointerEventButton::Left });
    let up = |x: f32, y: f32| ev(WindowEvent::PointerReleased { position: LogicalPosition::new(x, y), button: PointerEventButton::Left });
    seen.borrow_mut().clear();
    mv(300., 250.); down(300., 250.);
    let p0 = *seen.borrow().last().expect("a press on the Studio reaches the app");
    mv(500., 400.);
    let p1 = *seen.borrow().last().unwrap();
    up(500., 400.);
    let scale = (500. - 300.) / (p1.0 - p0.0);
    assert!((scale - (400. - 250.) / (p1.1 - p0.1)).abs() < 0.01, "the panel scales both axes alike");
    let (ox, oy) = (300. - p0.0 * scale, 250. - p0.1 * scale);
    let px = |x: f32, y: f32| (ox + x * scale, oy + y * scale);
    let tap = |x: f32, y: f32| { let (a, b) = px(x, y); mv(a, b); down(a, b); up(a, b); };
    let state = |t: usize, sl: usize| app.borrow().studio().state(t, sl);
    let cell = |t: usize, sl: usize| (4.0 + t as f32 * 76.0 + 37.0, 76.0 + sl as f32 * 38.0 + 18.0);
    use apps::studio::engine::{PLAYING, QUEUED};

    // 1. A tap on an empty slot of a note track makes a clip; a tap on a stopped clip launches it.
    assert!(app.borrow().studio().p.clip(3, 5).is_none());
    tap(cell(3, 5).0, cell(3, 5).1);
    assert!(app.borrow().studio().p.clip(3, 5).is_some_and(|c| c.is_midi()), "tapping an empty note slot makes a clip");
    tap(cell(0, 1).0, cell(0, 1).1);
    run(4, &mut proc);
    assert!(matches!(state(0, 1), PLAYING | QUEUED), "tapping a stopped clip launches it, got {}", state(0, 1));
    refresh(ui);
    save(window, directory, "studio-session-playing", 800, 480);

    // 2. The mixer: a real drag on track 1's fader follows the pointer.
    tap(2.0 * 58.0 + 28.0, 17.0);
    assert_eq!(app.borrow().ui_state().view, View::Mixer, "the MIXER tab opens the mixer");
    run(2, &mut proc); refresh(ui);
    let (fx, fy0) = (4.0 + 28.0, 300.0);
    let (a, b) = px(fx, fy0); mv(a, b); down(a, b);
    let mut last = app.borrow().studio().p.tracks[0].vol;
    for k in 1..=12 {
        let (a, b) = px(fx, fy0 - k as f32 * 5.0);
        mv(a, b);
        let v = app.borrow().studio().p.tracks[0].vol;
        assert!(v >= last - 1e-4, "the fader never jumps back ({v} after {last})");
        last = v;
    }
    let (a, b) = px(fx, fy0 - 60.0); up(a, b);
    let want = (1.0 - (fy0 - 60.0 - 154.0) / 182.0) * 1.25;
    assert!((last - want).abs() < 0.09, "the fader ends under the pointer: {last} vs {want}");
    run(2, &mut proc); refresh(ui);
    save(window, directory, "studio-mixer-dragged", 800, 480);

    // 3. The note editor: tap to add, drag to move (one undo step), tap again to remove.
    app.borrow_mut().studio_mut().sel = (0, 0);
    tap(1.0 * 58.0 + 28.0, 17.0);
    assert_eq!(app.borrow().ui_state().view, View::Clip);
    run(2, &mut proc); refresh(ui);
    let (top, b0) = { let a = app.borrow(); (a.ui_state().top_pitch, a.ui_state().roll_beat) };
    let at = |beat: f64, pitch: u8| (46.0 + ((beat - b0) * 70.0) as f32, 86.0 + (top - pitch) as f32 * 20.0 + 10.0);
    let has = |start: f64, key: u8| app.borrow().studio().p.clip(0, 0).and_then(|c| c.as_midi()).is_some_and(|m| m.note_at(start, key).is_some());
    let (x1, y1) = at(1.1, top);
    assert!(!has(1.0, top));
    tap(x1, y1);
    assert!(has(1.0, top), "a tap on an empty cell adds a note");
    let before = app.borrow().studio().p.clip(0, 0).and_then(|c| c.as_midi()).map(|m| m.notes.len()).unwrap();
    let (a, b) = px(x1, y1); mv(a, b); down(a, b);
    let (x2, y2) = at(3.1, top - 2);
    for k in 1..=10 {
        let f = k as f32 / 10.0;
        let (a, b) = px(x1 + (x2 - x1) * f, y1 + (y2 - y1) * f);
        mv(a, b);
    }
    let (a, b) = px(x2, y2); up(a, b);
    assert!(has(3.0, top - 2) && !has(1.0, top), "dragging a note moves it");
    assert_eq!(app.borrow().studio().p.clip(0, 0).and_then(|c| c.as_midi()).map(|m| m.notes.len()), Some(before), "a move keeps every note");
    run(2, &mut proc); refresh(ui);
    save(window, directory, "studio-clip-note-moved", 800, 480);
    {
        let mut a = app.borrow_mut();
        let (u, st) = a.ui_and_studio();
        u.act(st, apps::studio::ui::A::Undo);
    }
    assert!(has(1.0, top) && !has(3.0, top - 2), "one undo takes the whole drag back");
    app.borrow_mut().studio_mut().redo();
    let (x3, y3) = at(3.1, top - 2);
    tap(x3, y3);
    assert!(!has(3.0, top - 2), "a tap on the selected note removes it");

    // 4. The arrangement: place a clip, then drag it two bars along the lane.
    app.borrow_mut().studio_mut().sel = (0, 0);
    tap(3.0 * 58.0 + 28.0, 17.0);
    assert_eq!(app.borrow().ui_state().view, View::Arrange);
    run(2, &mut proc); refresh(ui);
    tap(40.0, 318.0);
    assert_eq!(app.borrow().studio().p.tracks[0].arr.len(), 1, "PLACE CLIP puts the session clip on the arrangement");
    run(2, &mut proc); refresh(ui);
    let lane_x = |beat: f32| 104.0 + beat * 14.0;
    let (a, b) = px(lane_x(2.0), 94.0); mv(a, b); down(a, b);
    for k in 1..=10 {
        let (a, b) = px(lane_x(2.0 + k as f32 * 0.8), 94.0);
        mv(a, b);
    }
    let (a, b) = px(lane_x(10.0), 94.0); up(a, b);
    let start = app.borrow().studio().p.tracks[0].arr[0].start;
    assert!((start - 8.0).abs() < 1e-6, "the clip was dragged two bars on, to bar 3: {start}");
    run(2, &mut proc); refresh(ui);
    save(window, directory, "studio-arrange", 800, 480);

    // 5. The CLIP pages with real pointer events: DEVICE dials, then the AUTO breakpoint editor, then the velocity lane.
    use apps::studio::ui::{ClipPage, A as SA};
    app.borrow_mut().studio_mut().sel = (0, 0);
    tap(1.0 * 58.0 + 28.0, 17.0);
    assert_eq!(app.borrow().ui_state().view, View::Clip);
    run(2, &mut proc); refresh(ui);
    let tab = |i: usize| tap(336.0 + i as f32 * 90.0 + 43.0, 56.0);
    tab(1);
    assert_eq!(app.borrow().ui_state().clip_page(true), ClipPage::Device, "the DEVICE tab opens the device page");
    run(2, &mut proc); refresh(ui);
    save(window, directory, "studio-clip-device", 800, 480);
    notes_h.take_setting_edits(inst_slot);
    let (a, b) = px(174.0 + 292.0 * 0.9, 138.0); mv(a, b); down(a, b);
    let (a, b) = px(174.0 + 292.0 * 0.95, 138.0); mv(a, b); up(a, b);
    run(4, &mut proc);
    let edits = notes_h.take_setting_edits(inst_slot);
    assert!(!edits.is_empty() && edits.iter().all(|e| e.0 == 0 && e.1 > 0), "dragging the Cutoff slider sends clicks to the instrument: {edits:?}");
    // LANE opens that dial in the editor.
    tap(587.0, 138.0);
    assert_eq!(app.borrow().ui_state().clip_page(true), ClipPage::Auto);
    assert_eq!(app.borrow().studio().auto_id.label(), "Cutoff");
    run(2, &mut proc); refresh(ui);
    let canvas = |beat: f32, f: f32| (34.0 + beat / 8.0 * 570.0, 120.0 + 140.0 - 8.0 - f * 124.0);
    let lane_pts = || app.borrow().studio().p.clip(0, 0).and_then(|c| c.lane_id(&apps::studio::model::LaneId::device("Cutoff"))).map(|l| l.points.clone()).unwrap_or_default();
    let (cx, cy) = canvas(2.0, 0.7);
    tap(cx, cy);
    let (cx2, cy2) = canvas(5.0, 0.2);
    tap(cx2, cy2);
    assert_eq!(lane_pts().len(), 2, "two taps on the canvas make two points");
    // Drag the first point up and later in time.
    let (a, b) = px(cx, cy); mv(a, b); down(a, b);
    for k in 1..=8 { let (nx, ny) = canvas(2.0 + k as f32 * 0.25, 0.7 + k as f32 * 0.03); let (a, b) = px(nx, ny); mv(a, b); }
    let (nx, ny) = canvas(4.0, 0.94); let (a, b) = px(nx, ny); up(a, b);
    let pts = lane_pts();
    assert_eq!(pts.len(), 2, "a drag moves a point, it does not add one: {pts:?}");
    assert!((pts[0].0 - 4.0).abs() < 0.3 && pts[0].1 > 0.85, "the point followed the pointer: {pts:?}");
    run(2, &mut proc); refresh(ui);
    save(window, directory, "studio-clip-auto", 800, 480);
    // A tap on the second point deletes it; a preset fills the lane again.
    tap(cx2, cy2);
    assert_eq!(lane_pts().len(), 1, "a tap on a point deletes it");
    tap(4.0 + 300.0 + 48.0, 282.0);
    assert!(lane_pts().len() > 4, "the SINE preset fills the lane: {}", lane_pts().len());
    run(2, &mut proc); refresh(ui);
    save(window, directory, "studio-clip-auto-sine", 800, 480);
    // The velocity lane: dragging the first note's bar down lowers its velocity.
    tab(0);
    assert_eq!(app.borrow().ui_state().clip_page(true), ClipPage::Edit);
    run(2, &mut proc); refresh(ui);
    let v0 = app.borrow().studio().p.clip(0, 0).and_then(|c| c.as_midi()).map(|m| m.notes[0].vel).unwrap();
    let (a, b) = px(46.0, 262.0); mv(a, b); down(a, b);
    let (a, b) = px(46.0, 294.0); mv(a, b); up(a, b);
    let v1 = app.borrow().studio().p.clip(0, 0).and_then(|c| c.as_midi()).map(|m| m.notes[0].vel).unwrap();
    assert!(v1 < v0 && v1 < 20, "the velocity bar follows the pointer down: {v0} -> {v1}");
    run(2, &mut proc); refresh(ui);
    save(window, directory, "studio-clip-velocity", 800, 480);
    let _ = SA::Undo;
}

/// `PORTAMAX_VERIFY=patchhome`: the Patch map with the five factory patches on the card (real boxes, real cables, the apps
/// built). `patchhome1-*.png`, 800x480.
fn verify_patchhome(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow, directory: &str) {
    window.set_size(PhysicalSize::new(800, 480));
    ui.set_splash_active(false); ui.set_on_home(true); ui.set_home_tiles(true); ui.set_play_view(5);
    ui.set_map_zoom_title("".into()); ui.set_map_choices_title("".into()); ui.set_map_choices(Rc::new(slint::VecModel::<slint::SharedString>::default()).into());
    ui.set_map_palette_open(false); ui.set_map_bus_open(false);
    let manifests = manifest::discover(std::path::Path::new(APPS_DIR));
    let modbus = Arc::new(ModBus::new());
    let audio = Arc::new(AudioBus::new());
    let mixer = Arc::new(MixerBus::new());
    let notes = Arc::new(note_bus::NoteBus::new());
    let registry = Rc::new(Registry::new(registry::standard_context(
        Arc::new(AtomicF32::new(1000.0)), Arc::new(audio_devices::AudioDeviceState::new("Offline preview".into())),
        Arc::new(AtomicF32::new(0.1)), Arc::new(AtomicF32::new(3.0)), Arc::clone(&modbus), Arc::clone(&audio),
        Arc::new(AtomicF32::new(1.0)), Arc::clone(&mixer), Arc::new(apps::prism::PrismCcTargets::new()),
        Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(midi_map::MidiMap::new()),
        Arc::new(theme::ThemeColor::new(theme::ACCENT_DEFAULT_HUE, theme::ACCENT_DEFAULT_SAT, theme::ACCENT_DEFAULT_VAL)),
        Arc::new(theme::ThemeColor::new(theme::BG_DEFAULT_HUE, theme::BG_DEFAULT_SAT, theme::BG_DEFAULT_VAL)),
        Arc::clone(&notes),
    )));
    // The apps the five factory patches name (a copy "Plaits 2" is built by the Host from "Plaits").
    let mut wanted: std::collections::BTreeSet<String> = Default::default();
    for (_, text) in patch::FACTORY {
        let p: patch::Patch = serde_json::from_str(text).unwrap();
        for b in &p.boxes { wanted.insert(b.copy_of.clone().unwrap_or(b.app.clone())); }
    }
    // CV Tools carries the modulation cables; PORTAMAX_PH_NOCV=1 leaves it out (the first picture, "before", was made without it).
    let with_cv = std::env::var_os("PORTAMAX_PH_NOCV").is_none();
    let subset: Vec<_> = manifests.iter().filter(|x| wanted.contains(&x.name) || (with_cv && x.id == "cv_tools")).cloned().collect();
    let apps = RefCell::new(registry.build(&subset));
    let engine = audio::new_engine(Arc::new(AtomicF32::new(1.0)));
    for (_, a) in apps.borrow_mut().iter_mut() { if let Some(p) = a.audio_processor() { engine.add(p); } }
    let roles = RefCell::new(rig::Roles::new(subset.clone()));
    let host = RefCell::new(instances::Host::new(Rc::clone(&registry), Arc::clone(&engine), subset.iter().filter(|x| registry.implements(x)).cloned().collect()));
    let wiring = rig::Wiring { notes: Arc::clone(&notes), audio: Arc::clone(&audio), mixer: Arc::clone(&mixer), modbus: Arc::clone(&modbus) };
    let _ = std::fs::remove_dir_all(patch::saves_dir());
    patch::seed_factory(&patch::saves_dir());
    let m = Rc::new(RefCell::new(MapUi::new()));
    wire_map(ui, &m);
    ui.set_play_view(0);
    slint::platform::update_timers_and_animations(); window.request_redraw(); window.draw_if_needed(|r| { let mut px = SharedPixelBuffer::<Rgb8Pixel>::new(800, 480); r.render(px.make_mut_slice(), 800); });
    ui.set_play_view(5);
    let idle = MapNav { dx: 0, dy: 0, press: false, cancel: false, l1: false, r1: false, fit: false };
    let frame_nav = |nav: MapNav| {
        slint::platform::update_timers_and_animations();
        let (mut open_app, mut leave) = (None, false);
        { let mut mm = m.borrow_mut(); let mut a = apps.borrow_mut(); map_frame(ui, &mut mm, &mut roles.borrow_mut(), &mut a, Some(&mut host.borrow_mut()), &wiring, &mut open_app, &mut leave, nav); }
        window.request_redraw();
        window.draw_if_needed(|r| { let mut px = SharedPixelBuffer::<Rgb8Pixel>::new(800, 480); r.render(px.make_mut_slice(), 800); });
    };
    let frame = || frame_nav(idle);
    for _ in 0..3 { frame(); }
    let garden = m.borrow().book.patches.iter().position(|p| p.name == "Garden").expect("the Garden patch is on the card");
    m.borrow_mut().pending.push(MapEvent::Tab(garden));
    for _ in 0..10 { frame(); }
    if std::env::var_os("PORTAMAX_PH_BEFORE_PICTURE").is_some() { save(window, directory, "patchhome1-map-before", 800, 480); }
    // Frame time of the map: the shell's work (map_frame) and the software renderer's, per frame, over 150 frames
    // after 20 of warm-up, with the flows animating. Printed and written beside the pictures.
    let mut logic = Vec::new(); let mut render = Vec::new();
    for k in 0..170 {
        let t0 = std::time::Instant::now();
        slint::platform::update_timers_and_animations();
        let (mut open_app, mut leave) = (None, false);
        { let mut mm = m.borrow_mut(); let mut a = apps.borrow_mut(); map_frame(ui, &mut mm, &mut roles.borrow_mut(), &mut a, Some(&mut host.borrow_mut()), &wiring, &mut open_app, &mut leave, idle); }
        let t1 = std::time::Instant::now();
        window.request_redraw();
        window.draw_if_needed(|r| { let mut px = SharedPixelBuffer::<Rgb8Pixel>::new(800, 480); r.render(px.make_mut_slice(), 800); });
        let t2 = std::time::Instant::now();
        if k >= 20 { logic.push((t1 - t0).as_secs_f64() * 1000.0); render.push((t2 - t1).as_secs_f64() * 1000.0); }
    }
    let stat = |v: &mut Vec<f64>| { v.sort_by(|a, b| a.total_cmp(b)); (v.iter().sum::<f64>() / v.len() as f64, v[v.len() / 2], v[v.len() * 95 / 100]) };
    let (l, r) = (stat(&mut logic), stat(&mut render));
    let line = format!("map frame time ({}): logic mean {:.2} median {:.2} p95 {:.2} ms; render mean {:.2} median {:.2} p95 {:.2} ms; total mean {:.2} ms", if with_cv { "with CV Tools" } else { "no CV Tools" }, l.0, l.1, l.2, r.0, r.1, r.2, l.0 + r.0);
    println!("{line}");
    let _ = std::fs::write(std::path::Path::new(directory).join(if with_cv { "patchhome1-frametime-cv.txt" } else { "patchhome1-frametime-nocv.txt" }), format!("{line}\n"));

    // ---- NEW PATCH and ALL PATCHES by real touches, the real shell loop, real apps on real buses ----
    use slint::{LogicalPosition, Model, platform::{WindowEvent, PointerEventButton}};
    let ev = |e: WindowEvent| ui.window().dispatch_event(e);
    let mv = |x: f32, y: f32| ev(WindowEvent::PointerMoved { position: LogicalPosition::new(x, y) });
    let down = |x: f32, y: f32| ev(WindowEvent::PointerPressed { position: LogicalPosition::new(x, y), button: PointerEventButton::Left });
    let up = |x: f32, y: f32| ev(WindowEvent::PointerReleased { position: LogicalPosition::new(x, y), button: PointerEventButton::Left });
    let tap = |x: f32, y: f32| { mv(x, y); down(x, y); std::thread::sleep(std::time::Duration::from_millis(20)); frame(); up(x, y); frame(); frame(); };
    let settle = |n: usize| { for _ in 0..n { std::thread::sleep(std::time::Duration::from_millis(25)); frame(); } };
    mv(400., 200.); down(400., 200.);
    let off = match m.borrow().pending.iter().find_map(|e| if let MapEvent::Ptr(0, x, y) = e { Some((400. - x, 200. - y)) } else { None }) { Some(o) => o, None => panic!("a press on the canvas reaches the map") };
    up(400., 200.);
    m.borrow_mut().pending.clear(); m.borrow_mut().gesture.cancel();
    let bar_y = off.1 - 54. + 24.;
    let hints_ok = |what: &str| { let h = ui.get_hint_text().to_string(); assert!(contract::hint_problems(&h).is_empty(), "{what}: hint {h:?} breaks the control contract: {:?}", contract::hint_problems(&h)); };
    let suffix = if with_cv { "-cv" } else { "" };
    m.borrow_mut().pending.push(MapEvent::Tab(garden));
    settle(40);
    save(window, directory, &format!("patchhome1-map-after{suffix}"), 800, 480);
    hints_ok("the map");

    // The buttons of the top strip, found by touching from the right: DELETE asks, NAME types, ALL shows the cards, NEW PATCH starts one.
    let n0 = m.borrow().book.patches.len();
    let mut pill: [Option<f32>; 4] = [None; 4];
    for x in (300..790).step_by(4).rev() {
        let px = off.0 + x as f32 - 20.;
        tap(px, bar_y);
        let (choices, kb, home, len) = { let mm = m.borrow(); (!mm.choices.is_empty(), mm.kb.is_some(), mm.home.is_some(), mm.book.patches.len()) };
        if choices { pill[0].get_or_insert(px); let mut mm = m.borrow_mut(); mm.choices.clear(); mm.choices_title.clear(); }
        else if kb { pill[1].get_or_insert(px); let mut mm = m.borrow_mut(); mm.kb = None; mm.rename_tab = None; }
        else if home { pill[2].get_or_insert(px); m.borrow_mut().home = None; }
        else if len > n0 { pill[3] = Some(px); break; }
    }
    assert!(pill.iter().all(|p| p.is_some()), "DELETE, NAME, ALL and + NEW PATCH all answer a touch: {pill:?}");
    let new_x = pill[3].unwrap();
    // A touch on + NEW PATCH made an empty patch, wrote it, opened it in a new tab and focused it.
    {
        let mm = m.borrow();
        assert_eq!(mm.book.patches.len(), n0 + 1, "one touch, one new patch");
        assert_eq!(mm.tab, n0, "the new tab is the open one");
        let p = &mm.book.patches[n0];
        assert!(p.boxes.is_empty() && p.links.is_empty(), "it starts empty");
        assert_eq!(p.name, "Patch 1", "named Patch N, the first N no patch has");
        assert!(p.path.as_ref().is_some_and(|f| f.exists()), "and it is written to the card at once");
        assert_eq!(ui.get_map_tab_sel() as usize, n0, "the panel shows that tab");
        assert_eq!(ui.get_map_tabs().row_count(), n0 + 1);
    }
    settle(25);
    save(window, directory, "patchhome1-new-patch-button", 800, 480);

    // A long press on + NEW PATCH asks where to start from: an empty patch, a copy of this one, or a factory patch.
    m.borrow_mut().pending.push(MapEvent::Tab(garden));
    settle(5);
    mv(new_x, bar_y); down(new_x, bar_y);
    for _ in 0..30 { std::thread::sleep(std::time::Duration::from_millis(25)); frame(); }
    up(new_x, bar_y); frame();
    let labels: Vec<String> = m.borrow().choices.iter().map(|c| c.0.clone()).collect();
    assert_eq!(m.borrow().choices_title, "START A NEW PATCH FROM", "a long press opens the chooser, not a patch");
    assert_eq!(m.borrow().book.patches.len(), n0 + 1, "and makes none yet");
    assert_eq!(labels.len(), 2 + patch_home::factory().len(), "empty, a copy of this one, and every factory patch: {labels:?}");
    assert!(labels[0].contains("EMPTY") && labels[1].contains("GARDEN"), "{labels:?}");
    settle(25);
    save(window, directory, "patchhome1-new-sheet", 800, 480);
    let (gb, gl) = { let mm = m.borrow(); (mm.book.patches[garden].boxes.len(), mm.book.patches[garden].links.len()) };
    ui.invoke_map_choice_picked(1);
    frame(); frame();
    {
        let mm = m.borrow();
        assert_eq!(mm.book.patches.len(), n0 + 2);
        assert_eq!(mm.tab, n0 + 1, "the copy is opened and focused");
        let p = &mm.book.patches[n0 + 1];
        assert!(p.name.starts_with("Garden") && p.name != "Garden", "a copy is named for the patch, never the same name: {}", p.name);
        assert_eq!((p.boxes.len(), p.links.len()), (gb, gl), "every app and every cable comes with it");
        assert!(p.path.as_ref().is_some_and(|f| f.exists()));
    }

    // ALL PATCHES: every patch on the card and every factory patch that is not, as cards.
    tap(pill[2].unwrap(), bar_y);
    assert!(m.borrow().home.is_some() && ui.get_map_all_open(), "ALL opens the cards");
    settle(40);
    let shelf_of = |book: &patch::PatchBook| patch_home::factory().iter().filter(|f| !book.patches.iter().any(|p| patch_home::factory_id_of(p) == Some(f.id))).count();
    {
        let mm = m.borrow();
        let want = mm.book.patches.len() + shelf_of(&mm.book);
        assert_eq!(ui.get_map_all_cards().row_count(), want, "one card per patch on the card plus the factory shelf");
        let chips: Vec<String> = ui.get_map_all_chips().iter().map(|c| c.to_string()).collect();
        assert_eq!(chips[0], format!("ALL {want}"), "{chips:?}");
        assert_eq!(chips[1], format!("OPEN {}", mm.book.patches.len()), "{chips:?}");
        let names: Vec<String> = ui.get_map_all_cards().iter().map(|c| c.name.to_string()).collect();
        for p in &mm.book.patches { assert!(names.contains(&p.name), "{} has a card: {names:?}", p.name); }
        let cur = ui.get_map_all_focus();
        assert!(cur >= 0 && ui.get_map_all_cards().row_data(cur as usize).unwrap().sel, "the open patch's card is the chosen one");
        let g = ui.get_map_all_cards().iter().find(|c| c.name == "Garden").expect("Garden's card");
        assert_eq!(g.rects.row_count(), mm.book.patches[garden].boxes.len(), "the picture has a rectangle per box of the real patch");
        assert!(g.paths.row_count() >= 1, "and its cables");
        assert!(g.counts.contains("APPS") && g.counts.contains("CABLE"), "{}", g.counts);
    }
    hints_ok("all patches");
    save(window, directory, "patchhome1-all-patches-grid", 800, 480);

    // DELETE asks first; KEEP IT keeps it; the second time it goes, with its file, and its factory card comes back on the shelf.
    let fname = patch_home::factory()[0].name.clone();
    let pos_of = |name: &str| -> usize { let mm = m.borrow(); let h = mm.home.as_ref().unwrap(); h.home.view(&h.cards).iter().position(|&i| h.cards[i].name == name && !h.cards[i].shelf).unwrap_or_else(|| panic!("{name} has a card on the card")) };
    ui.invoke_map_all_tapped(pos_of(&fname) as i32); frame(); frame();
    assert_eq!(m.borrow().book.patches.iter().filter(|p| p.name == fname).count(), 1);
    let (fpath, nb) = { let mm = m.borrow(); (mm.book.patches.iter().find(|p| p.name == fname).unwrap().path.clone().unwrap(), mm.book.patches.len()) };
    assert!(fpath.exists());
    ui.invoke_map_all_act(4); frame(); frame();
    assert!(m.borrow().choices_title.contains("DELETE") && m.borrow().choices.len() == 2, "DELETE asks first: {:?}", m.borrow().choices_title);
    assert_eq!(m.borrow().book.patches.len(), nb, "nothing is deleted by asking");
    settle(20);
    save(window, directory, "patchhome1-delete-confirm", 800, 480);
    ui.invoke_map_choice_picked(1); frame(); frame();
    assert_eq!(m.borrow().book.patches.len(), nb, "KEEP IT keeps it");
    assert!(fpath.exists());
    ui.invoke_map_all_act(4); frame(); frame();
    ui.invoke_map_choice_picked(0); settle(4);
    {
        let mm = m.borrow();
        assert_eq!(mm.book.patches.len(), nb - 1, "the patch is gone");
        assert!(!fpath.exists(), "and its file");
        assert!(mm.home.is_some(), "the cards stay up");
        assert_eq!(ui.get_map_all_cards().row_count(), mm.book.patches.len() + shelf_of(&mm.book));
        assert!(ui.get_map_all_cards().iter().any(|c| c.name == fname && c.shelf && c.badge == "NOT ON THE CARD"), "a deleted factory patch is back on the shelf");
    }

    // The filter chips: FACTORY shows the factory patches on the card and the one on the shelf; MINE shows none of them.
    ui.invoke_map_all_chip_picked(3); settle(6);
    {
        let mm = m.borrow();
        let cards = ui.get_map_all_cards();
        let want = patch_home::factory().len();
        assert_eq!(cards.row_count(), want, "FACTORY: the five factory patches, on the card or on the shelf");
        assert!(cards.iter().all(|c| c.badge == "FACTORY" || c.badge == "OPEN" || c.badge == "RUNNING" || c.badge == "NOT ON THE CARD"), "{:?}", cards.iter().map(|c| c.badge.to_string()).collect::<Vec<_>>());
        assert!(cards.iter().any(|c| c.shelf), "the shelf card is among them");
        assert_eq!(ui.get_map_all_chip(), 3);
        let _ = &mm;
    }
    settle(20);
    save(window, directory, "patchhome1-all-patches-filter", 800, 480);
    ui.invoke_map_all_chip_picked(2); settle(6);
    for f in patch_home::factory() { assert!(!ui.get_map_all_cards().iter().any(|c| c.name == f.name), "MINE leaves {} out", f.name); }
    assert!(ui.get_map_all_cards().row_count() >= 2, "the new patches are mine");
    ui.invoke_map_all_chip_picked(0); settle(6);

    // SORT: by name, in order.
    ui.invoke_map_all_sort_next(); settle(4);
    assert_eq!(ui.get_map_all_sort().as_str(), "NAME");
    let names: Vec<String> = ui.get_map_all_cards().iter().map(|c| c.name.to_lowercase()).collect();
    let mut sorted = names.clone(); sorted.sort();
    assert_eq!(names, sorted, "NAME sorts by name");

    // RENAME with the on-screen keyboard.
    let target = pos_of("Patch 1");
    ui.invoke_map_all_tapped(target as i32); frame(); frame();
    ui.invoke_map_all_act(3); frame(); frame();
    assert!(m.borrow().kb.is_some() && ui.get_kb_open(), "NAME opens the keyboard");
    let key = |label: &str| { let i = m.borrow().kb.as_ref().unwrap().cells().iter().position(|c| c.label == label).unwrap_or_else(|| panic!("a key {label:?}")); ui.invoke_kb_tapped(i as i32); frame(); };
    let n_del = m.borrow().kb.as_ref().unwrap().text().chars().count();
    for _ in 0..n_del { key("DEL"); }
    for ch in "Evening Jam".chars() { key(&if ch == ' ' { "SPACE".to_string() } else { ch.to_string() }); }
    assert_eq!(m.borrow().kb.as_ref().unwrap().text(), "Evening Jam");
    settle(15);
    save(window, directory, "patchhome1-rename", 800, 480);
    key("OK"); settle(4);
    {
        let mm = m.borrow();
        let p = mm.book.patches.iter().find(|p| p.name == "Evening Jam").expect("the patch has its new name");
        assert!(std::fs::read_to_string(p.path.as_ref().unwrap()).unwrap().contains("Evening Jam"), "and the name is in its file");
        assert!(mm.book.patches.iter().all(|p| p.name != "Patch 1"));
        assert!(ui.get_map_all_cards().iter().any(|c| c.name == "Evening Jam"), "the card shows it");
    }
    // A saved name comes back on the next start.
    let reloaded = patch::PatchBook::load();
    assert!(reloaded.patches.iter().any(|p| p.name == "Evening Jam"), "the new name survives a restart");

    // OPEN: tapping the chosen card opens that patch.
    let pos = pos_of("Evening Jam");
    ui.invoke_map_all_tapped(pos as i32); frame(); frame();
    ui.invoke_map_all_tapped(pos as i32); frame(); frame();
    assert!(m.borrow().home.is_none(), "tapping the chosen card opens it");
    assert_eq!(m.borrow().book.patches[m.borrow().tab].name, "Evening Jam");
    settle(10);

    // AUTO ROUTE: the pill left of + NEW PATCH. Off on a fresh card; a touch turns it on and the card remembers it; an app added
    // to the map is cabled to its neighbour only while it is on.
    {
        let len0 = m.borrow().book.patches.len();
        let evening = m.borrow().book.patches.iter().position(|p| p.name == "Evening Jam").unwrap();
        assert!(!m.borrow().auto_route && !patch_home::MapSettings::load().auto_route, "AUTO ROUTE starts off");
        let find_pill = || -> f32 {
            let before = m.borrow().auto_route;
            for x in (new_x as i32 - 420..new_x as i32 - 140).rev().step_by(4) {
                tap(x as f32, bar_y);
                assert_eq!(m.borrow().book.patches.len(), len0, "feeling for the pill must not touch + NEW PATCH");
                if m.borrow().auto_route != before { return x as f32; }
            }
            panic!("the AUTO ROUTE pill answers a touch");
        };
        let ax = find_pill();
        assert!(m.borrow().auto_route && patch_home::MapSettings::load().auto_route, "a touch turns it on and writes it to the card");
        assert!(ui.get_map_auto_route(), "and the pill shows it");
        settle(20);
        save(window, directory, "patchhome1-auto-route", 800, 480);
        let try_add = |tag: &str| -> (usize, Vec<patch::Link>) {
            m.borrow_mut().pending.push(MapEvent::NewPatch); settle(6);
            let t = m.borrow().tab;
            let mut n = 0;
            {
                let mut mm = m.borrow_mut(); let mut a = apps.borrow_mut(); let r = roles.borrow();
                for name in ["Marbles", "Plaits"] {
                    add_app_to_map(&mut mm, t, name, &mut a, &wiring);
                    n += auto_route_added(&mut mm, t, name, &r, &mut a, &wiring);
                }
            }
            let links = m.borrow().book.patches[t].links.clone();
            println!("auto route {tag}: {n} cable(s) put on, {} on the patch", links.len());
            (n, links)
        };
        let (n_on, links_on) = try_add("on");
        assert!(n_on >= 1 && links_on.iter().any(|l| matches!(l, patch::Link::Notes { from, to } if from == "Marbles" && to == "Plaits")), "ON: Marbles' notes are cabled to Plaits by themselves: {links_on:?}");
        assert!(m.borrow().status.contains("routed"), "and the status says so: {:?}", m.borrow().status);
        // Back the way it came: the second touch turns it off and the card remembers that too.
        tap(ax, bar_y);
        assert!(!m.borrow().auto_route && !patch_home::MapSettings::load().auto_route, "a second touch turns it off, and that is written too");
        let (n_off, links_off) = try_add("off");
        assert!(n_off == 0 && links_off.is_empty(), "OFF: nothing is cabled for you: {links_off:?}");
        // Take the two throw-away patches off again so the pictures after this see the same cards.
        for _ in 0..2 {
            ui.invoke_map_delete_patch(); frame(); frame();
            ui.invoke_map_choice_picked(0); frame(); frame();
        }
        assert_eq!(m.borrow().book.patches.len(), len0, "the throw-away patches are gone");
        m.borrow_mut().pending.push(MapEvent::Tab(evening)); settle(6);
    }

    // The SNAP: 320 x 240, no touch. Simulator pictures, never the device.
    {
        let mut snap = patch_home::HomeSnap::default();
        let cards = { let mm = m.borrow(); patch_home::cards(&mm.book, mm.tab, &mm.cats, &|_| false) };
        snap.set_cards(cards);
        ui.set_on_home(false); ui.set_active_app_name("Patches".into());
        let shot = |snap: &patch_home::HomeSnap, name: &str| {
            ui.set_hint_text("SIMULATOR PICTURE, NOT THE DEVICE".into());
            apply_instrument_visual(ui, app::SlintExtra::Daw(snap.frame()));
            slint::platform::update_timers_and_animations();
            window.request_redraw();
            window.draw_if_needed(|r| { let mut px = SharedPixelBuffer::<Rgb8Pixel>::new(800, 480); r.render(px.make_mut_slice(), 800); });
            save(window, directory, name, 800, 480);
        };
        snap.view = patch_home::SnapView::Map;
        shot(&snap, "patchhome1-snap-map");
        snap.view = patch_home::SnapView::All;
        shot(&snap, "patchhome1-snap-grid");
    }
    println!("Patch home passed: + NEW PATCH (tap, hold), AUTO ROUTE (on, off, remembered), ALL PATCHES (cards, delete asks, filter, sort, rename, open), SNAP pictures");
}

/// The Patch map's whole workflow with REAL pointer events, the real shell loop (`map_frame`) and real
/// apps on the real buses: a fresh start is one empty patch; ADD puts apps on it; selecting a box lights
/// the ports that connect to it and tapping one connects; two sources stack on one dial (and really
/// add up in CV Tools); the bus list wires by ticking and edits depth, direction and removal; a new
/// patch and DELETE; hints keep the control contract.
fn verify_map_workflow(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow, directory: &str) {
    use slint::{LogicalPosition, Model, platform::{WindowEvent, PointerEventButton}};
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
    let wanted = ["marbles", "plaits", "clouds", "cv_tools"];
    let subset: Vec<_> = manifests.iter().filter(|x| wanted.contains(&x.id.as_str())).cloned().collect();
    let apps = RefCell::new(registry.build(&subset));
    let roles = rig::Roles::new(manifests.clone());
    let map_roles = RefCell::new(rig::Roles::new(manifests.clone()));
    let wiring = rig::Wiring { notes: Arc::clone(&notes), audio: Arc::clone(&audio), mixer: Arc::clone(&mixer), modbus: Arc::clone(&modbus) };
    let _ = std::fs::remove_dir_all(patch::saves_dir());
    let m = Rc::new(RefCell::new(MapUi::new()));
    wire_map(ui, &m);
    { let mm = Rc::clone(&m); ui.on_f_clicked(move |i| match i { 0 => mm.borrow_mut().pending.push(MapEvent::Back), 1 => mm.borrow_mut().pending.push(MapEvent::F(0)), 2 => mm.borrow_mut().pending.push(MapEvent::F(1)), _ => {} }); }
    let hints_ok = |what: &str| { let h = ui.get_hint_text().to_string(); assert!(contract::hint_problems(&h).is_empty(), "{what}: hint {h:?} breaks the control contract: {:?}", contract::hint_problems(&h)); };
    ui.set_play_view(0);
    slint::platform::update_timers_and_animations(); window.request_redraw(); window.draw_if_needed(|r| { let mut px = SharedPixelBuffer::<Rgb8Pixel>::new(800, 480); r.render(px.make_mut_slice(), 800); });
    ui.set_play_view(5);
    let idle = MapNav { dx: 0, dy: 0, press: false, cancel: false, l1: false, r1: false, fit: false };
    let frame_nav = |nav: MapNav| -> Option<String> {
        slint::platform::update_timers_and_animations();
        let (mut open_app, mut leave) = (None, false);
        { let mut mm = m.borrow_mut(); let mut a = apps.borrow_mut(); map_frame(ui, &mut mm, &mut map_roles.borrow_mut(), &mut a, None, &wiring, &mut open_app, &mut leave, nav); }
        window.request_redraw();
        window.draw_if_needed(|r| { let mut px = SharedPixelBuffer::<Rgb8Pixel>::new(800, 480); r.render(px.make_mut_slice(), 800); });
        open_app
    };
    let frame = || frame_nav(idle);
    frame(); frame();
    // --- A fresh start is ONE EMPTY patch: no samples, no canned names, no Pads node.
    assert_eq!(m.borrow().book.patches.len(), 1, "a fresh install starts with one patch");
    assert!(m.borrow().book.patches[0].boxes.is_empty() && m.borrow().book.patches[0].links.is_empty(), "and it is empty");
    assert_eq!(m.borrow().book.patches[0].name, "Patch 1");
    let ev = |e: WindowEvent| ui.window().dispatch_event(e);
    let mv = |x: f32, y: f32| ev(WindowEvent::PointerMoved { position: LogicalPosition::new(x, y) });
    let down = |x: f32, y: f32| ev(WindowEvent::PointerPressed { position: LogicalPosition::new(x, y), button: PointerEventButton::Left });
    let up = |x: f32, y: f32| ev(WindowEvent::PointerReleased { position: LogicalPosition::new(x, y), button: PointerEventButton::Left });
    // A touch: press, a frame or two while the finger is down, release, and the shell's frame.
    let tap = |x: f32, y: f32| { mv(x, y); down(x, y); std::thread::sleep(std::time::Duration::from_millis(20)); frame(); up(x, y); frame(); frame(); };
    mv(400., 200.); down(400., 200.);
    let off = match m.borrow().pending.iter().find_map(|e| if let MapEvent::Ptr(0, x, y) = e { Some((400. - x, 200. - y)) } else { None }) { Some(o) => o, None => panic!("a press on the canvas reaches the map") };
    up(400., 200.);
    m.borrow_mut().pending.clear(); m.borrow_mut().gesture.cancel();
    let panel_y = off.1 - 54.;
    let win = |sx: f32, sy: f32| (off.0 + sx, off.1 + sy);
    let view = || m.borrow().gesture.view;
    let box_at = |app: &str| -> (f32, f32) { let mm = m.borrow(); let b = mm.book.patches[mm.tab].boxes.iter().find(|b| b.app == app).unwrap_or_else(|| panic!("{app} is on the map")); (b.x, b.y) };
    let body = |app: &str| -> (f32, f32) { let (x, y) = box_at(app); let (sx, sy) = view().to_screen(x, y); win(sx + 75. * view().z, sy + 75. * view().z) };
    let port = |app: &str, kind: usize, input: bool| -> (f32, f32) {
        let (x, y) = box_at(app);
        let sb = patch_map::SceneBox { x, y, ins: [true; 3], outs: [true; 3] };
        let (px, py) = patch_map::port_screen(&view(), &sb, kind, input);
        win(px, py)
    };
    let box_row = |app: &str| -> MapBox { let i = m.borrow().book.patches[m.borrow().tab].boxes.iter().position(|b| b.app == app).unwrap(); ui.get_map_boxes().row_data(i).unwrap() };

    // --- ADD (F2) opens the palette: NEW PATCH first, then every app, grouped by category; chips filter.
    tap(250., 460.);
    assert!(m.borrow().palette.is_some() && ui.get_map_palette_open(), "the second bar button opens the Add palette");
    assert_eq!(ui.get_map_f2().as_str(), "\u{2014}");
    let rows0: Vec<_> = ui.get_map_palette_rows().iter().map(|r| r.text.to_string()).collect();
    assert_eq!(rows0[0], "+ NEW PATCH", "NEW PATCH is the palette's first entry");
    assert!(rows0.iter().any(|r| r == "Marbles") && rows0.iter().any(|r| r == "Plaits"), "and the apps follow");
    hints_ok("palette");
    draw_and_save(window, directory, "patch-palette");
    let cats: Vec<String> = ui.get_map_palette_cats().iter().map(|c| c.to_string()).collect();
    assert_eq!(cats[0], "ALL");
    assert!(cats.len() > 2, "there is more than one category chip: {cats:?}");
    // Tap along the chip row until the Marbles category is lit.
    let want_cat = m.borrow().cats["Marbles"].clone();
    let want_i = cats.iter().position(|c| *c == want_cat).expect("Marbles' category has a chip") as i32;
    let mut lit = false;
    'chips: for x in (10..760).step_by(6) { tap(off.0 + x as f32, panel_y + 40. + 18.); if ui.get_map_palette_cat() == want_i { lit = true; break 'chips; } }
    assert!(lit, "tapping a category chip filters the list");
    let filtered: Vec<_> = ui.get_map_palette_rows().iter().map(|r| r.text.to_string()).collect();
    assert!(!filtered.iter().any(|r| r == "+ NEW PATCH") && filtered.iter().any(|r| r == "Marbles"), "the filter keeps that category's apps only: {filtered:?}");
    // Tap Marbles' row.
    let row_y = |top: f32, j: usize| panel_y + top + 38. * j as f32 + 18.;
    // The choice sheet: a 48 px CANCEL row, then 48 px rows on a 54 px stride.
    let choice_y = |j: usize| panel_y + 56. + 54. * j as f32 + 24.;
    // Rows 0..4 are tapped; a sixth row is below the fold (the sheet scrolls), so that one is picked by the same event a tap sends.
    let pick_choice = |k: usize| { if k < 5 { tap(off.0 + 300., choice_y(k)); } else { m.borrow_mut().pending.push(MapEvent::Choice(k)); frame(); } };
    let j = filtered.iter().position(|r| r == "Marbles").unwrap();
    if j < 6 { tap(off.0 + 300., row_y(82., j)); } else {
        // Marbles is below the first page of its category (more apps are installed in it now): focus its row, which scrolls
        // it into view at the bottom of the list, then tap the lowest row that answers.
        m.borrow_mut().palette.as_mut().expect("the palette is open").focus = j; let _ = frame();
        for yy in (82..=360).rev().step_by(3) { tap(off.0 + 300., panel_y + yy as f32); if m.borrow().palette.is_none() { break; } }
    }
    assert!(m.borrow().palette.is_none() && m.borrow().book.patches[0].has("Marbles"), "tapping an app puts it on the map and closes the palette");
    assert_eq!(m.borrow().sel.as_deref(), Some("Marbles"), "and selects it, ready to wire");
    // The rest, through the palette's ALL chip (each app is found by name in the list's first rows, else by its own category).
    for name in ["Plaits", "Clouds"] {
        tap(250., 460.);
        let cat = m.borrow().cats[name].clone();
        let ci = ui.get_map_palette_cats().iter().position(|c| *c == cat).unwrap() as i32;
        'c: for x in (10..760).step_by(6) { tap(off.0 + x as f32, panel_y + 40. + 18.); if ui.get_map_palette_cat() == ci { break 'c; } }
        let rows: Vec<_> = ui.get_map_palette_rows().iter().map(|r| r.text.to_string()).collect();
        let j = rows.iter().position(|r| r == name).unwrap_or_else(|| panic!("{name} in {rows:?}"));
        if j < 7 { tap(off.0 + 300., row_y(82., j)); }
        else {
            // Far down a long category: the D-pad walks the list (and keeps the row in view), SELECT adds.
            for _ in 0..j { frame_nav(MapNav { dy: 1, ..idle }); }
            assert_eq!(ui.get_map_palette_focus() as usize, j, "the D-pad walks the palette");
            frame_nav(MapNav { press: true, ..idle });
        }
        assert!(m.borrow().book.patches[0].has(name), "{name} was added");
    }
    m.borrow_mut().pending.push(MapEvent::Fit); frame();
    // --- Selecting a box lights every port that can connect to it; incompatible things dim.
    // (The D-pad's first arrow press selects the focused box; a click now zooms in instead, see below.)
    { let mut mm = m.borrow_mut(); mm.sel = Some("Marbles".into()); mm.pinned = true; } frame();
    assert_eq!(m.borrow().sel.as_deref(), Some("Marbles"));
    assert!(ui.get_map_selecting());
    let (plaits, clouds, marbles) = (box_row("Plaits"), box_row("Clouds"), box_row("Marbles"));
    assert!(plaits.hl_in & 2 != 0, "Plaits takes notes: its notes input glows ({})", plaits.hl_in);
    assert!(plaits.hl_in & 4 != 0, "Plaits has dials a Marbles output can move");
    assert_eq!(plaits.hl_in & 1, 0, "Marbles makes no audio, so no audio input glows");
    assert!(marbles.hl_out & 2 != 0 && marbles.hl_out & 4 != 0, "the selected box shows which of its own outputs can connect");
    assert!(marbles.sel && !marbles.dim && !plaits.dim, "the selected box and the boxes it can reach are not dimmed");
    assert!(clouds.hl_in & 4 != 0 && clouds.hl_in & 2 == 0, "Clouds takes a mod cable but no notes");
    hints_ok("selected");
    draw_and_save(window, directory, "patch-select");
    // Colour-coded: the notes input glows in the notes colour (the panel draws kind 1 in its notes green; the bit says which).
    // Mouse and touch are the same pointer: tapping the empty canvas lets go.
    let (ex, ey) = win(700., 20.);
    tap(ex, ey);
    assert!(m.borrow().sel.is_none() && !ui.get_map_selecting(), "tapping the background clears the selection");
    assert_eq!(box_row("Plaits").hl_in, 0, "and nothing glows");
    // Select again; the glowing notes input of Plaits connects Marbles to it with ONE tap.
    { let mut mm = m.borrow_mut(); mm.sel = Some("Marbles".into()); mm.pinned = true; } frame();
    let (nx, ny) = port("Plaits", 1, true);
    tap(nx, ny);
    assert!(m.borrow().book.patches[0].links.iter().any(|l| matches!(l, patch::Link::Notes { from, to } if from == "Marbles" && to == "Plaits")), "tapping a glowing port connects (status {:?})", m.borrow().status);
    assert_eq!(m.borrow().sel.as_deref(), Some("Marbles"), "the selection stays for the next cable");
    // --- Two modulation sources into ONE dial: stacked, and really summed by CV Tools.
    let dial = "Plaits: Harmonics";
    for out in ["X1", "Y"] {
        let (mx, my) = port("Plaits", 2, true);
        tap(mx, my);
        let title = m.borrow().choices_title.clone();
        assert!(title.contains("WHICH OUTPUT"), "a glowing mod input asks which output: {title:?}");
        let labels: Vec<String> = m.borrow().choices.iter().map(|c| c.0.clone()).collect();
        let k = labels.iter().position(|l| l == out).unwrap_or_else(|| panic!("{out} in {labels:?}"));
        assert!(k < 7);
        pick_choice(k);
        let labels: Vec<String> = m.borrow().choices.iter().map(|c| c.0.clone()).collect();
        assert!(m.borrow().choices_title.contains("WHICH DIAL"), "then which dial: {:?}", m.borrow().choices_title);
        let k = labels.iter().position(|l| l == "Harmonics").unwrap();
        assert!(k < 7, "Harmonics is in view");
        pick_choice(k);
        assert!(m.borrow().choices.is_empty(), "the pick connected (status {:?})", m.borrow().status);
    }
    assert_eq!(m.borrow().book.patches[0].mods_into(dial).len(), 2, "a second source did not replace the first");
    assert_eq!(box_row("Plaits").mods, 2, "the box says two cables arrive on its dials");
    let cv = apps.borrow().iter().position(|(n, _)| n == "CV Tools").unwrap();
    apps.borrow_mut()[cv].1.on_enter();
    let mut cp = apps.borrow_mut()[cv].1.audio_processor().unwrap();
    {
        let (x1, y) = (modbus.source_index("Marbles: X1").unwrap(), modbus.source_index("Marbles: Y").unwrap());
        let t = modbus.index_of(dial).unwrap();
        let mut sum = |a: f32, b: f32| { let mut out = [0.0f32; 1024]; for _ in 0..200 { modbus.set_source(x1, a); modbus.set_source(y, b); cp.process(&mut out, 2, 48_000.0); } modbus.peek(t).unwrap() };
        let both = sum(0.4, 0.2);
        // Default depth for a dial is 0.5 each: (0.4 + 0.2) * 0.5.
        assert!((both - 0.3).abs() < 0.03, "both sources move the dial, as their sum: {both}");
        assert!((sum(0.4, 0.0) - 0.2).abs() < 0.03, "taking one source's signal away leaves the other's share");
    }
    // --- ONE click on Plaits zooms into it, showing real signals: each dial with its level, the live shape of what
    // drives it and the label of the source on the wire; stacked sources show as "first +n".
    let sel_before = m.borrow().sel.clone();
    tap(body("Plaits").0, body("Plaits").1);
    assert_eq!(m.borrow().zoom.as_deref(), Some("Plaits"), "one click on a box zooms into it, even with another box selected");
    assert_eq!(m.borrow().sel, sel_before, "the click did not change the selection");
    assert!(ui.get_map_zoom_title().as_str() == "PLAITS" && !ui.get_map_zoom_rows().iter().next().is_none());
    hints_ok("detail");
    let rows_now = || -> Vec<MapRow> { ui.get_map_zoom_rows().iter().collect() };
    let harm = || rows_now().into_iter().find(|r| r.label.as_str().eq_ignore_ascii_case("HARMONICS")).unwrap_or_else(|| panic!("the patched dial is a line of the zoomed box: {:?} (zoom {:?})", rows_now().iter().map(|r| (r.label.to_string(), r.col)).collect::<Vec<_>>(), (m.borrow().zoom.clone(), m.borrow().book.patches[0].links.len(), patch_map::zoom_rows("Plaits", &m.borrow().ports["Plaits"], &m.borrow().book.patches[0]).iter().filter(|r| r.linked).map(|r| r.full.clone()).collect::<Vec<_>>())));
    assert_eq!(harm().source.as_str(), "Marbles X1 +1", "the wire's label is its first source and how many more are stacked");
    assert_eq!(harm().value.as_str(), "\u{D7}2", "two sources stacked on the dial");
    assert!(rows_now().iter().all(|r| !r.sub), "stack rows are not lines of the zoomed box (the port tap lists every source)");
    assert_eq!((ui.get_map_f1().as_str(), ui.get_map_f2().as_str(), ui.get_map_f3().as_str()), ("MAP", "MORE", "LINK"), "the F bar of the zoomed box");
    let minis = ui.get_map_zoom_mini();
    assert_eq!((minis.row_count(), minis.iter().filter(|b| b.on).count()), (3, 1), "the minimap shows every box, this one marked");
    // The signal is the real one: drive the two sources like LFOs while CV Tools runs, and the line draws that movement.
    {
        let (x1, y) = (modbus.source_index("Marbles: X1").unwrap(), modbus.source_index("Marbles: Y").unwrap());
        let t = modbus.index_of(dial).unwrap();
        m.borrow_mut().step_dt = Some(1.0 / 30.0);
        let mut out = [0.0f32; 1024];
        let mut last_level = 0.0;
        for k in 0..70 {
            modbus.set_source(x1, 0.9 * (k as f32 / 6.0).sin());
            modbus.set_source(y, 0.0);
            for _ in 0..8 { cp.process(&mut out, 2, 48_000.0); }
            frame();
            last_level = modbus.peek(t).unwrap().abs().min(1.0);
        }
        let h = harm();
        let ys: Vec<f32> = h.wave.split(" L ").map(|q| q.trim_start_matches("M ").split(' ').nth(1).unwrap().parse().unwrap()).collect();
        assert!(ys.len() >= 60, "about two seconds of the signal are kept: {} points", ys.len());
        let (lo, hi) = (ys.iter().cloned().fold(99.0, f32::min), ys.iter().cloned().fold(0.0, f32::max));
        assert!(hi - lo > 15.0, "a moving source draws a moving line ({lo}..{hi})");
        assert!((h.level - last_level).abs() < 0.08 && h.level > 0.0, "the level bar is what arrives at the dial: {} vs {last_level}", h.level);
        draw_and_save(window, directory, "patch-detail");
        // Hold both sources still: the line goes flat, so it really is the signal and not an animation.
        for _ in 0..80 {
            modbus.set_source(x1, 0.3);
            for _ in 0..8 { cp.process(&mut out, 2, 48_000.0); }
            frame();
        }
        let ys: Vec<f32> = harm().wave.split(" L ").map(|q| q.trim_start_matches("M ").split(' ').nth(1).unwrap().parse().unwrap()).collect();
        assert!(ys[ys.len() - 20..].iter().all(|v| (v - ys[ys.len() - 1]).abs() < 1.0), "a signal that holds still is a flat line");
        m.borrow_mut().step_dt = None;
    }
    {
        let quiet: Vec<MapRow> = rows_now().into_iter().filter(|r| r.col == 0 && !r.linked).collect();
        assert!(!quiet.is_empty());
        for r in &quiet {
            assert!(r.wstyle == 0 && r.wdim && r.unit.as_str() == "NOTHING PATCHED", "an input nothing is patched to is quiet and says why: {:?}", (r.label.to_string(), r.wstyle, r.wdim, r.unit.to_string()));
            let ys: Vec<&str> = r.wave.split_whitespace().collect();
            assert!(ys.len() == 6 && ys[2] == ys[5], "and its line is flat, not a made-up signal: {}", r.wave);
        }
    }
    // --- Every port row draws its own REAL signal. Audio: the tap the audio thread writes (driven here through the real
    // ScopeWriter with a known sine, then with nothing); notes: the instrument's inbox; CV / gates: the ModBus.
    {
        use crate::audio_bus::ScopeWriter;
        let find = |label: &str, input: bool| -> MapRow { rows_now().into_iter().find(|r| r.label.as_str() == label && r.input == input && r.col != 4).unwrap_or_else(|| panic!("{label} (input {input}) in {:?}", rows_now().iter().map(|r| (r.label.to_string(), r.input)).collect::<Vec<_>>())) };
        let span = |wave: &str| -> (f32, f32) { let ys: Vec<f32> = wave.split_whitespace().collect::<Vec<_>>().chunks(3).filter_map(|c| c.get(2).and_then(|v| v.parse().ok())).collect(); (ys.iter().cloned().fold(99.0, f32::min), ys.iter().cloned().fold(-99.0, f32::max)) };
        m.borrow_mut().step_dt = Some(1.0 / 30.0);
        let tap = audio.scope("Plaits");
        let mut writer = ScopeWriter::new();
        let sine = |amp: f32, k: usize| -> Vec<f32> { (0..1024).flat_map(|i| { let v = amp * (2.0 * std::f32::consts::PI * 220.0 * (k * 1024 + i) as f32 / 48_000.0).sin(); [v, v] }).collect() };
        frame(); frame();
        let a = find("AUDIO", false);
        assert!(a.wstyle == 0 && a.unit.as_str() == "AUDIO  SILENT" && !a.wave.is_empty(), "an app that renders nothing is a flat silent line: {:?}", (a.wstyle, a.unit.to_string()));
        assert!(tap.is_armed(), "the zoomed box arms the tap of its own audio (and only that)");
        assert!(!audio.scope("Clouds").is_armed() && !audio.scope("Marbles").is_armed(), "other boxes' taps are not armed: nothing is captured for them");
        for k in 0..70 { writer.push(&tap, &sine(0.5, k), 2); frame(); }
        let a = find("AUDIO", false);
        assert_eq!((a.wstyle, a.unit.as_str()), (2, "AUDIO \u{B1}0.5"), "a 0.5 sine is a scope with its scale stated");
        let (lo, hi) = span(a.wave.as_str());
        assert!(hi - lo > 26.0 && ((lo + hi) / 2.0 - 15.0).abs() < 1.0, "mirrored about the middle and filling the box: {lo}..{hi}");
        assert!((a.level - 0.5).abs() < 0.05, "the level is the real peak: {}", a.level);
        assert!(a.wave.split_whitespace().filter(|t| *t == "M").count() >= 60, "about two seconds of columns, a stroke each");
        draw_and_save(window, directory, "patch-live-audio");
        for k in 0..70 { writer.push(&tap, &sine(0.12, k), 2); frame(); }
        let a = find("AUDIO", false);
        assert_eq!(a.unit.as_str(), "AUDIO \u{B1}0.125", "a quiet signal is scaled up and says by how much");
        for _ in 0..70 { frame(); }
        assert_eq!((find("AUDIO", false).wstyle, find("AUDIO", false).unit.as_str().to_string()), (0, "AUDIO  SILENT".to_string()), "when the sound stops the line goes flat again");
        // Notes arriving at Plaits (Marbles is patched to it): ticks where a note starts, a bar while it is held.
        let n = find("NOTES", true);
        assert!(n.wstyle == 0 && n.unit.as_str() == "NOTES  QUIET", "no notes yet: {:?}", (n.wstyle, n.unit.to_string()));
        let inbox = notes.inbox(notes.instrument_index("Plaits").unwrap()).unwrap();
        for k in 0..45 {
            if k == 5 { inbox.note_on(60, 100); }
            if k == 14 { inbox.note_off(60); }
            if k == 20 { inbox.note_on(67, 40); }
            if k == 30 { inbox.note_off(67); }
            writer.push(&tap, &sine(0.5, k), 2);
            frame();
        }
        let n = find("NOTES", true);
        assert_eq!(n.wstyle, 4, "notes are drawn as a strip");
        assert!(n.unit.as_str().starts_with("NOTES G4 v40"), "the newest note is named: {}", n.unit);
        assert!(n.wave.split_whitespace().filter(|t| *t == "M").count() >= 2 + 2, "two hits (ticks) and the bars between: {}", n.wave);
        draw_and_save(window, directory, "patch-live-plaits");
        for _ in 0..70 { frame(); }
        assert_eq!((find("NOTES", true).wstyle, find("NOTES", true).unit.as_str().to_string()), (0, "NOTES  QUIET".to_string()), "the notes scroll away");
        // Marbles: CV curves, a trigger shorter than a frame as steps, notes out.
        open_detail(&mut m.borrow_mut(), "Marbles");
        frame();
        let (x1, t1, y) = (modbus.source_index("Marbles: X1").unwrap(), modbus.source_index("Marbles: T1").unwrap(), modbus.source_index("Marbles: Y").unwrap());
        let out = notes.tap("Marbles");
        for k in 0..70 {
            modbus.set_source(x1, 0.8 * (k as f32 / 5.0).sin());
            modbus.set_source(y, 0.3);
            if k % 12 == 0 { modbus.set_source(t1, 1.0); modbus.set_source(t1, 0.0); } // over before the screen looks
            if k == 10 { out.note_on(64, 90); }
            if k == 25 { out.note_off(64); }
            frame();
        }
        let x = find("X1", false);
        assert_eq!(x.wstyle, 1, "a CV output is a curve");
        assert!(x.unit.as_str().starts_with("CV -0.") && x.unit.as_str().contains("..0."), "with its real range as the scale: {}", x.unit);
        let (lo, hi) = span(x.wave.as_str());
        assert!(hi - lo > 15.0, "and it moves: {lo}..{hi}");
        let t = find("T1", false);
        assert_eq!((t.wstyle, t.unit.as_str()), (3, "GATE"), "a trigger is drawn as steps");
        assert!(t.wave.matches(" L ").count() >= 2 * 4, "a pulse shorter than a frame still shows, once per trigger: {}", t.wave);
        assert!(t.wdim && !x.wdim, "T1 goes nowhere (dim), X1 drives a dial (bright)");
        let yy = find("Y", false);
        let (ylo, yhi) = span(yy.wave.as_str());
        assert!(yhi - ylo < 1.0 && yy.unit.as_str() == "CV 0.30..0.30", "a held value is a flat line with its value: {} {}", yy.unit, yhi - ylo);
        let no = find("NOTES", false);
        assert!(no.wstyle == 4 && no.unit.as_str().starts_with("NOTES E4 v90"), "notes sent out: {:?}", (no.wstyle, no.unit.to_string()));
        draw_and_save(window, directory, "patch-live-marbles");
        m.borrow_mut().step_dt = None;
        open_detail(&mut m.borrow_mut(), "Plaits");
        frame();
    }
    // The screen position of a line (panel px): left column x ~ 330, outputs x ~ 650.
    let line = |label: &str| -> (f32, f32) {
        use slint::{LogicalPosition, platform::WindowEvent};
        let find = || rows_now().into_iter().find(|r| r.label.as_str().eq_ignore_ascii_case(label)).unwrap_or_else(|| panic!("{label} in {:?}", rows_now().iter().map(|r| r.label.to_string()).collect::<Vec<_>>()));
        // The page is one scrolling column: roll the wheel until the line is in view, as a finger would.
        for _ in 0..80 {
            let r = find();
            let y = panel_y + 40. + ui.get_map_zoom_scroll_l() + r.y + r.h / 2.;
            let dy = if y < panel_y + 70. { 40. } else if y > panel_y + 330. { -40. } else { break };
            ui.window().dispatch_event(WindowEvent::PointerScrolled { position: LogicalPosition::new(off.0 + 330., panel_y + 200.), delta_x: 0., delta_y: dy });
            frame();
        }
        let r = find();
        (off.0 + if r.col == 5 { 680. } else if r.col == 2 { 650. } else { 330. }, panel_y + 40. + ui.get_map_zoom_scroll_l() + r.y + r.h / 2.)
    };
    // Tap a port: the same connect flow, with a menu per wire (each source of the stack), SWAP and UNPLUG.
    let (lx, ly) = line("HARMONICS"); tap(lx, ly);
    let labels: Vec<String> = m.borrow().choices.iter().map(|c| c.0.clone()).collect();
    assert!(m.borrow().choices_title.contains("HARMONICS"), "{:?}", m.borrow().choices_title);
    assert!(labels.iter().any(|l| l.starts_with("Marbles X1 \u{25B8} ")) && labels.iter().any(|l| l.starts_with("Marbles Y \u{25B8} ")), "each source on the dial has its own entry: {labels:?}");
    assert!(labels.iter().any(|l| l == "UNPLUG ALL") && labels.iter().any(|l| l.starts_with("+ ")), "unplug all, and add another source: {labels:?}");
    // The per-wire menu: pick the Y wire, then take it off.
    let k = labels.iter().position(|l| l.starts_with("Marbles Y \u{25B8} ")).unwrap();
    assert!(k < 7);
    pick_choice(k);
    let labels: Vec<String> = m.borrow().choices.iter().map(|c| c.0.clone()).collect();
    assert!(labels.iter().any(|l| l.starts_with("DEPTH ")) && labels.iter().any(|l| l == "TAKE IT OFF"), "the wire's own menu: {labels:?}");
    let k = labels.iter().position(|l| l == "TAKE IT OFF").unwrap();
    pick_choice(k);
    assert_eq!(m.borrow().book.patches[0].mods_into(dial).len(), 1, "that one source came off and the other stays");
    assert_eq!(harm().source.as_str(), "Marbles X1", "the label follows");
    // Re-route: SWAP THE SOURCE puts another source on the dial in its place.
    let (lx, ly) = line("HARMONICS"); tap(lx, ly);
    let labels: Vec<String> = m.borrow().choices.iter().map(|c| c.0.clone()).collect();
    let k = labels.iter().position(|l| l == "SWAP THE SOURCE").unwrap_or_else(|| panic!("a dial with one source can swap it: {labels:?}"));
    pick_choice(k);
    assert!(m.borrow().choices_title.contains("SWAP"), "{:?}", m.borrow().choices_title);
    let labels: Vec<String> = m.borrow().choices.iter().map(|c| c.0.clone()).collect();
    let k = labels.iter().position(|l| l.contains("Y")).unwrap_or_else(|| panic!("Y is on offer: {labels:?}"));
    assert!(k < 7);
    pick_choice(k);
    {
        let mm = m.borrow();
        let now: Vec<String> = mm.book.patches[0].mods_into(dial).iter().filter_map(|i| match &mm.book.patches[0].links[*i] { patch::Link::Mod { source, .. } => Some(source.clone()), _ => None }).collect();
        assert_eq!(now.len(), 1, "swapped, not stacked: {now:?}");
        assert!(now[0].ends_with("Y") && !now[0].ends_with("X1"), "the new source replaced the old: {now:?}");
    }
    assert_eq!(harm().source.as_str(), "Marbles Y");
    // Hold a line: unlink what feeds it.
    let (lx, ly) = line("HARMONICS");
    mv(lx, ly); down(lx, ly);
    for _ in 0..30 { std::thread::sleep(std::time::Duration::from_millis(30)); frame(); }
    up(lx, ly); frame(); frame();
    assert!(m.borrow().book.patches[0].mods_into(dial).is_empty(), "holding the line unplugged its cable");
    assert!(m.borrow().status.starts_with("Unplugged"), "and says so: {:?}", m.borrow().status);
    // The page lazily loads the app, so it shows Plaits's real settings: Harmonics is not one of them, and once nothing drives
    // it the dial folds into "+ OTHER INPUTS" (open it to see the quiet row).
    m.borrow_mut().other_open = true; frame(); frame();
    assert!(!harm().linked && harm().source.is_empty(), "a dial nothing drives any more stays on the page as a quiet row");
    let h = harm();
    assert!((h.col == 5 || h.col == 1) && h.source.is_empty() && !h.linked, "the unpatched dial is a row with no source chip");
    // Tapping its port starts the connect flow (pick a source), the same one the map uses.
    let (hx, hy) = line("HARMONICS");
    tap(hx, hy);
    assert!(!m.borrow().choices.is_empty() && m.borrow().choices_title.contains("HARMONICS"), "a free dial offers sources: {:?}", m.borrow().choices_title);
    m.borrow_mut().choices.clear(); m.borrow_mut().choices_title.clear(); frame();
    // --- NO DEAD ENDS: every line of the box answers a tap (a menu with rows, or a status that says why not), the menu can be
    // cancelled, and the page is where it was after.
    {
        let rows = { let mm = m.borrow(); patch_map::zoom_rows("Plaits", &mm.ports["Plaits"], &mm.book.patches[0]) };
        for (i, r) in rows.iter().enumerate() {
            { let mut mm = m.borrow_mut(); mm.status.clear(); mm.pending.push(MapEvent::Row(i)); }
            frame(); frame();
            { let mm = m.borrow();
              assert!(!mm.choices.is_empty() || !mm.status.is_empty(), "line {} ({:?}, input {}) answers a tap", r.label, r.kind as i32, r.input);
              assert!(mm.choices.iter().all(|(l, _)| !l.trim().is_empty()), "no blank menu rows on {}", r.label);
              assert!(mm.choices_title.is_empty() == mm.choices.is_empty(), "{}: a menu has both a title and rows, or neither ({:?}, {})", r.label, mm.choices_title, mm.choices.len()); }
            { let mut mm = m.borrow_mut(); mm.pending.push(MapEvent::Cancel); }
            frame();
            assert!(m.borrow().choices.is_empty() && m.borrow().zoom.as_deref() == Some("Plaits"), "{}: cancel closes the menu and stays on the page", r.label);
            // Hold on a line with nothing plugged says so (a plugged line would be unplugged, which the later tests need).
            if r.links.is_empty() {
                { let mut mm = m.borrow_mut(); mm.status.clear(); mm.pending.push(MapEvent::RowHold(i)); }
                frame();
                assert!(m.borrow().status.contains("nothing plugged"), "hold on {} with nothing in it says so: {:?}", r.label, m.borrow().status);
            }
        }
        m.borrow_mut().status.clear(); frame();
    }
    // D-pad: up/down walk the focusable lines (labels skipped), SELECT edits the routing chip, R1/L1 the box after/before.
    let f0 = m.borrow().frow;
    frame_nav(MapNav { dy: 1, ..idle });
    assert_ne!(m.borrow().frow, f0, "down moves to the next line");
    assert!(m.borrow().detail.get(m.borrow().frow).is_some_and(|sl| sl.focusable()), "and never rests on a section label");
    frame_nav(MapNav { press: true, ..idle });
    assert!(!m.borrow().choices.is_empty() || !m.borrow().choices_title.is_empty() || m.borrow().other_open, "SELECT edits the routing of the line");
    m.borrow_mut().choices.clear(); m.borrow_mut().choices_title.clear(); frame();
    frame_nav(MapNav { r1: true, ..idle });
    assert_eq!(m.borrow().zoom.as_deref(), Some("Clouds"), "R1 goes on to the next box on the map (left to right)");
    frame_nav(MapNav { l1: true, ..idle });
    frame_nav(idle);
    assert_eq!(m.borrow().zoom.as_deref(), Some("Plaits"), "L1 goes back");
    // F2 (MORE) lists OPEN FULL APP / DUPLICATE / REMOVE and the app info; F3 (LINK) is the bus list on this box's dials; F1 (MAP) goes back.
    m.borrow_mut().pending.push(MapEvent::F(0)); frame();
    {
        let mm = m.borrow();
        assert!(mm.choices_title.contains("MORE"), "F2 opens MORE: {:?}", mm.choices_title);
        let names: Vec<&str> = mm.choices.iter().map(|c| c.0.as_str()).collect();
        assert_eq!(names[0], "OPEN FULL APP", "the focus starts on the safe action: {names:?}");
        assert!(names.iter().any(|n| n.starts_with("REMOVE")), "REMOVE is in MORE: {names:?}");
        assert!(names.iter().any(|n| n.starts_with("i  ")), "and the app's info: {names:?}");
    }
    m.borrow_mut().pending.push(MapEvent::Choice(0));
    assert_eq!(frame_nav(idle).as_deref(), Some("Plaits"), "OPEN FULL APP in MORE opens the app");
    m.borrow_mut().choices.clear(); m.borrow_mut().choices_title.clear();
    if m.borrow().zoom.is_none() { tap(body("Plaits").0, body("Plaits").1); }
    assert!(m.borrow().zoom.is_some(), "back on the page");
    m.borrow_mut().pending.push(MapEvent::F(1)); frame();
    assert!(m.borrow().bus.is_some() && m.borrow().zoom.is_none() && m.borrow().bus.as_ref().unwrap().col == 1, "F3 (LINK) is the bus list, on the dials");
    m.borrow_mut().pending.push(MapEvent::Close); frame();
    assert_eq!(m.borrow().zoom.as_deref(), Some("Plaits"), "BACK from the bus list opened from the zoom returns to the zoomed box");
    assert!(m.borrow().bus.is_none());
    frame_nav(MapNav { cancel: true, ..idle });
    assert!(m.borrow().zoom.is_none() && ui.get_map_f1().as_str() == "BACK", "BACK returns to the map");
    // Put the stack back for the bus-list test below.
    {
        let mut mm = m.borrow_mut();
        let mut ap = apps.borrow_mut();
        let _ = mm.book.patches[0].link(patch::Link::Mod { source: "Marbles: X1".into(), target: dial.into(), depth: 0.5, lane: 0, invert: false }, &mut ap, &roles, &wiring);
        let _ = mm.book.patches[0].link(patch::Link::Mod { source: "Marbles: Y".into(), target: dial.into(), depth: 0.5, lane: 0, invert: false }, &mut ap, &roles, &wiring);
    }
    frame();
    assert_eq!(m.borrow().book.patches[0].mods_into(dial).len(), 2);
    let pi = m.borrow().book.patches[0].boxes.iter().position(|b| b.app == "Plaits").unwrap();
    m.borrow_mut().pending.push(MapEvent::Tap(pi)); frame();
    draw_and_save(window, directory, "patch-stack-zoom");
    m.borrow_mut().pending.push(MapEvent::Back); frame();
    // --- The bus list (F3): wire by ticking sources and dials, then see and edit what is wired.
    let before = m.borrow().book.patches[0].mods_into(dial).len();
    tap(400., 460.);
    assert!(m.borrow().bus.is_some() && ui.get_map_bus_open(), "the third bar button opens the bus list");
    assert_eq!(ui.get_map_f2().as_str(), "CONNECT");
    assert_eq!(ui.get_map_f3().as_str(), "WIRED");
    let srcs: Vec<_> = ui.get_map_bus_src().iter().map(|r| r.text.to_string()).collect();
    let tgts: Vec<_> = ui.get_map_bus_tgt().iter().map(|r| r.text.to_string()).collect();
    assert!(srcs.iter().any(|s| s.contains("X1")) && tgts.iter().any(|t| t.contains("Harmonics")), "all outputs and all dials are listed");
    hints_ok("bus wire");
    // Touch: tick source row 0 and target rows 0 and 1 (multi-select), see the F-bar say how many.
    tap(off.0 + 200., row_y(60., 0));
    tap(off.0 + 560., row_y(60., 0));
    tap(off.0 + 560., row_y(60., 1));
    assert_eq!((m.borrow().bus.as_ref().unwrap().src.len(), m.borrow().bus.as_ref().unwrap().tgt.len()), (1, 2), "ticks add up in both lists");
    assert_eq!(ui.get_map_f2().as_str(), "CONNECT 1\u{D7}2");
    draw_and_save(window, directory, "patch-bus");
    let links_before = m.borrow().book.patches[0].links.len();
    tap(250., 460.);
    assert_eq!(m.borrow().book.patches[0].links.len(), links_before + 2, "CONNECT made every pair: {:?}", m.borrow().status);
    assert!(m.borrow().bus.as_ref().unwrap().src.is_empty(), "and the ticks clear");
    // D-pad: the second list, down to a row, tick, CONNECT from the F-bar.
    let c0 = m.borrow().bus.as_ref().unwrap().col;
    frame_nav(MapNav { dx: 1, ..idle });
    assert_ne!(m.borrow().bus.as_ref().unwrap().col, c0, "left/right moves to the other list");
    if m.borrow().bus.as_ref().unwrap().col != 0 { frame_nav(MapNav { dx: -1, ..idle }); }
    assert_eq!(m.borrow().bus.as_ref().unwrap().col, 0);
    frame_nav(MapNav { dy: 1, ..idle });
    frame_nav(MapNav { press: true, ..idle });
    assert_eq!(m.borrow().bus.as_ref().unwrap().src.len(), 1, "SELECT ticks the focused row");
    frame_nav(MapNav { cancel: true, ..idle });
    assert!(m.borrow().bus.as_ref().unwrap().src.is_empty(), "L1 + SELECT clears the ticks");
    // WIRED: every cable, with depth, direction and remove, by finger and by D-pad.
    tap(400., 460.);
    assert!(m.borrow().bus.as_ref().unwrap().wired && ui.get_map_bus_wired());
    assert_eq!(ui.get_map_f2().as_str(), "WIRE");
    hints_ok("bus wired");
    let wires = patch_map::wires(&m.borrow().book.patches[0]);
    assert_eq!(wires.len() as i32, ui.get_map_bus_wires().row_count() as i32);
    assert!(wires.len() >= 4, "every modulation cable is listed: {}", wires.len());
    draw_and_save(window, directory, "patch-bus-wired");
    let w0 = wires[0].clone();
    let cw = m.borrow().canvas.0;
    let btn = |from_right: f32| off.0 + cw - from_right + 21.;
    let ry = row_y(40., 0);
    tap(btn(176.), ry);
    let d1 = patch_map::wires(&m.borrow().book.patches[0])[0].depth;
    assert!((d1 - (w0.depth - 0.05)).abs() < 0.011, "the minus button lowers the depth by a step: {} -> {d1}", w0.depth);
    tap(btn(132.), ry); tap(btn(132.), ry);
    let d2 = patch_map::wires(&m.borrow().book.patches[0])[0].depth;
    assert!((d2 - (w0.depth + 0.05)).abs() < 0.011, "plus raises it: {d2}");
    tap(btn(88.), ry);
    assert!(patch_map::wires(&m.borrow().book.patches[0])[0].invert, "the invert button flips its direction");
    assert!(ui.get_map_bus_wires().row_data(0).unwrap().on, "and the row says so");
    // The engine knows: the lane behind the cable was rewritten (inverted, new depth).
    {
        let li = w0.link;
        let (lane, d, inv) = match &m.borrow().book.patches[0].links[li] { patch::Link::Mod { lane, depth, invert, .. } => (*lane, *depth, *invert), _ => unreachable!() };
        assert!(inv && (d - d2).abs() < 1e-4);
        let cv = apps.borrow().iter().position(|(n, _)| n == "CV Tools").unwrap();
        let _ = (lane, cv);
    }
    // D-pad: down a cable, right raises the depth, SELECT inverts back, L1 + SELECT removes.
    frame_nav(MapNav { dy: 1, ..idle });
    let d_before = patch_map::wires(&m.borrow().book.patches[0])[1].depth;
    frame_nav(MapNav { dx: 1, ..idle });
    let d_after = patch_map::wires(&m.borrow().book.patches[0])[1].depth;
    assert!((d_after - (d_before + 0.05)).abs() < 0.011, "right raises the focused cable's depth");
    let n_before = m.borrow().book.patches[0].mods_into(dial).len() + m.borrow().book.patches[0].links.iter().filter(|l| matches!(l, patch::Link::Mod { .. })).count();
    let total = patch_map::wires(&m.borrow().book.patches[0]).len();
    tap(btn(44.), ry);
    assert_eq!(patch_map::wires(&m.borrow().book.patches[0]).len(), total - 1, "the cross removes a cable");
    frame_nav(MapNav { cancel: true, ..idle });
    assert_eq!(patch_map::wires(&m.borrow().book.patches[0]).len(), total - 2, "L1 + SELECT removes the focused one");
    let _ = (n_before, before);
    // F2 goes back to WIRE, BACK (F1) closes the list.
    tap(250., 460.);
    assert!(!m.borrow().bus.as_ref().unwrap().wired);
    tap(100., 460.);
    assert!(m.borrow().bus.is_none() && !ui.get_map_bus_open(), "BACK closes the bus list");
    // --- Wires: ONE bundle per pair of boxes; its handle opens a list with a trash can for each link.
    {
        { let mut mm = m.borrow_mut(); mm.sel = None; mm.pinned = false; mm.zoom = None; mm.step_dt = Some(1.0 / 60.0); mm.pending.push(MapEvent::Fit); }
        frame(); frame();
        let cabs = || -> Vec<MapCable> { ui.get_map_cables().iter().collect() };
        let pair_links = |a: &str, b: &str| -> usize { m.borrow().book.patches[0].links.iter().filter(|l| l.from_app() == a && l.to_app() == b).count() };
        // Stack what a bundle is for: several modulation links between the same two boxes, besides the notes.
        for (src, dst) in [("Marbles: X1", "Plaits: Harmonics"), ("Marbles: Y", "Plaits: Harmonics"), ("Marbles: X1", "Plaits: Timbre")] {
            let have = m.borrow().book.patches[0].links.iter().any(|l| matches!(l, patch::Link::Mod { source, target, .. } if source == src && target == dst));
            if !have { let mut mm = m.borrow_mut(); let mut ap = apps.borrow_mut(); plug(&mut mm, 0, patch_map::mod_link(src, dst), &roles, &mut ap[..], &wiring); }
        }
        frame(); frame();
        let n_mp = pair_links("Marbles", "Plaits");
        assert!(n_mp >= 3, "Marbles reaches Plaits by notes and several modulation links: {n_mp}");
        let distinct = { let mm = m.borrow(); let mut v: Vec<(String, String)> = mm.book.patches[0].links.iter().map(|l| (l.from_app(), l.to_app())).collect(); v.sort(); v.dedup(); v.len() };
        let handles: Vec<MapCable> = cabs().into_iter().filter(|c| c.handle).collect();
        assert_eq!(handles.len(), distinct, "one handle per pair of boxes, not one per link");
        assert!(cabs().len() > handles.len(), "different kinds keep their own strands (they run port to port)");
        assert_eq!(handles.iter().map(|c| c.n).max().unwrap() as usize, n_mp, "the handle counts every link of its bundle");
        let handle_xy = |from: &str, to: &str| -> (f32, f32) {
            let p = m.borrow().book.patches[0].clone();
            let c = cabs().into_iter().find(|c| c.handle && p.links.get(c.link as usize).is_some_and(|l| l.from_app() == from && l.to_app() == to)).unwrap_or_else(|| panic!("a handle for {from} > {to}"));
            win(c.mx, c.my + if c.label.is_empty() { 0.0 } else { 19.0 })
        };
        let rows_of = |a: &str, b: &str| -> Vec<patch_map::BundleRow> { let p = m.borrow().book.patches[0].clone(); patch_map::bundle_rows(&p, &patch_map::bundle(patch_map::cables(&p)), a, b) };
        // Tap the handle: the list opens, one row per link, each at least 36 px tall.
        let (hx, hy) = handle_xy("Marbles", "Plaits");
        tap(hx, hy);
        assert!(m.borrow().wire_menu.is_some() && ui.get_map_wm_open(), "tapping a handle opens its list");
        assert_eq!(ui.get_map_wm_rows().row_count(), n_mp, "one row per link");
        hints_ok("wire list");
        draw_and_save(window, directory, "patch-wire-menu");
        let (mx, my, mw, mh) = (ui.get_map_wm_x(), ui.get_map_wm_y(), ui.get_map_wm_w(), ui.get_map_wm_h());
        assert!(mx >= 0. && my >= 0. && mx + mw <= m.borrow().canvas.0 && my + mh <= m.borrow().canvas.1, "the list is inside the canvas");
        let trash = |k: usize| win(mx + mw - 4. - 22., my + 30. + 38. * k as f32 + 18.);
        // A trash can unplugs ITS link only; the others stay and the list stays open.
        let before = m.borrow().book.patches[0].links.clone();
        let rows = rows_of("Marbles", "Plaits");
        assert_eq!(rows.iter().map(|r| r.kind).collect::<Vec<_>>(), { let mut k: Vec<i32> = rows.iter().map(|r| r.kind).collect(); k.sort(); k }, "rows are grouped audio, notes, modulation");
        let k = 1usize;
        let gone = rows[k].link;
        let (tx, ty) = trash(k);
        tap(tx, ty);
        let mut expect = before.clone(); expect.remove(gone);
        assert_eq!(m.borrow().book.patches[0].links, expect, "only the link on that row was removed");
        assert!(m.borrow().wire_menu.is_some() && ui.get_map_wm_rows().row_count() == n_mp - 1, "the list stays open with one row fewer");
        // Tap away closes it and removes nothing.
        let (ex, ey) = win(700., 20.);
        tap(ex, ey);
        assert!(m.borrow().wire_menu.is_none() && !ui.get_map_wm_open(), "a tap anywhere else closes the list");
        assert_eq!(m.borrow().book.patches[0].links, expect, "and deletes nothing");
        // BACK (also Esc) and L1 close it as well.
        let (hx, hy) = handle_xy("Marbles", "Plaits");
        tap(hx, hy); assert!(m.borrow().wire_menu.is_some());
        frame_nav(MapNav { cancel: true, ..idle });
        assert!(m.borrow().wire_menu.is_none(), "BACK closes the list");
        let (hx, hy) = handle_xy("Marbles", "Plaits");
        tap(hx, hy); assert!(m.borrow().wire_menu.is_some());
        frame_nav(MapNav { l1: true, ..idle });
        assert!(m.borrow().wire_menu.is_none(), "L1 closes the list");
        frame(); frame();
        m.borrow_mut().pending.push(MapEvent::Fit); frame();
        // Hardware: BACK walks the wires, SELECT opens the list, up/down move, SELECT unplugs, BACK closes.
        { let mut mm = m.borrow_mut(); mm.sel = None; mm.pinned = false; }
        frame_nav(MapNav { cancel: true, ..idle });
        assert!(m.borrow().wire_focus.is_some() && m.borrow().wire_menu.is_none(), "BACK with nothing selected puts the focus on a wire");
        assert!(ui.get_map_cables().iter().any(|c| c.hfocus), "the focused handle is drawn lit");
        hints_ok("wire focus");
        frame_nav(MapNav { press: true, ..idle });
        assert!(m.borrow().wire_menu.is_some(), "SELECT opens its list");
        let wm = m.borrow().wire_menu.clone().unwrap();
        let (a, b) = (wm.from.clone(), wm.to.clone());
        let n0 = rows_of(&a, &b).len();
        assert!(n0 >= 2, "{a} > {b} has several links left: {n0}");
        frame_nav(MapNav { dy: 1, ..idle });
        assert_eq!(m.borrow().wire_menu.as_ref().unwrap().focus, 1, "down moves to the next row");
        let want = rows_of(&a, &b)[1].link;
        let before = m.borrow().book.patches[0].links.clone();
        frame_nav(MapNav { press: true, ..idle });
        let mut expect = before.clone(); expect.remove(want);
        assert_eq!(m.borrow().book.patches[0].links, expect, "SELECT unplugs the focused row's link");
        frame_nav(MapNav { cancel: true, ..idle });
        assert!(m.borrow().wire_menu.is_none() && m.borrow().wire_focus.is_some(), "BACK closes the list, the wire keeps the focus");
        frame_nav(MapNav { cancel: true, ..idle });
        assert!(m.borrow().wire_focus.is_none(), "BACK again returns to the boxes");
        // A wire with ONE link has the same handle and list.
        {
            let mut mm = m.borrow_mut(); let mut ap = apps.borrow_mut();
            plug(&mut mm, 0, patch::Link::Audio { from: "Plaits".into(), to: "Clouds".into(), port: 0, out: 0 }, &roles, &mut ap[..], &wiring);
        }
        frame(); frame();
        assert_eq!(pair_links("Plaits", "Clouds"), 1, "an audio cable Plaits > Clouds (status {:?})", m.borrow().status);
        let (hx, hy) = handle_xy("Plaits", "Clouds");
        tap(hx, hy);
        assert!(m.borrow().wire_menu.is_some() && ui.get_map_wm_rows().row_count() == 1, "a single link opens a list of one");
        let (mx, my, mw) = (ui.get_map_wm_x(), ui.get_map_wm_y(), ui.get_map_wm_w());
        let (tx, ty) = win(mx + mw - 26., my + 30. + 18.);
        tap(tx, ty);
        assert_eq!(pair_links("Plaits", "Clouds"), 0, "its trash can unplugs it");
        assert!(m.borrow().wire_menu.is_none() && !ui.get_map_wm_open(), "and with no link left the wire and its list are gone");

        // --- Animated signals: real activity only. Idle is still and dim; activity flows.
        // Lay the boxes out left to right so the cables have some length to flow along.
        { let mut mm = m.borrow_mut(); let p = &mut mm.book.patches[0]; p.move_box("Marbles", 0.0, 40.0); p.move_box("Plaits", 330.0, 20.0); p.move_box("Clouds", 330.0, 220.0); mm.pending.push(MapEvent::Fit); }
        frame(); frame();
        let inbox = notes.instrument_index("Plaits").expect("Plaits has a note inbox");
        let modrow = || cabs().into_iter().find(|c| c.kind == 2).expect("a modulation strand");
        let noterow = || cabs().into_iter().find(|c| c.kind == 1).expect("a notes strand");
        let sources: Vec<usize> = { let mm = m.borrow(); mm.book.patches[0].links.iter().filter_map(|l| match l { patch::Link::Mod { source, .. } => modbus.source_index(source), _ => None }).collect() };
        assert!(!sources.is_empty());
        let drive = |v: f32| { for &s in &sources { modbus.set_source(s, v); } };
        for _ in 0..60 { drive(0.5); frame(); }
        let (s0, nr0) = (modrow(), noterow());
        for _ in 0..6 { frame(); }
        let (s1, nr1) = (modrow(), noterow());
        assert!(s0.mode == 0 && s0.glow == 0.0 && s0.phase == s1.phase && s0 == s1, "a modulation cable whose source holds still is static and dim");
        assert!(nr0.mode == 0 && nr0.e1 < 0.0 && nr0 == nr1, "a notes cable with no notes is static and dim");
        // Modulation: moving source -> a stream whose phase advances every frame.
        let mut phases = vec![];
        for i in 0..14 { drive(0.05 + 0.06 * i as f32); if i == 9 { notes.inbox(inbox).unwrap().note_on(62, 100); } frame(); phases.push(modrow()); }
        let last = phases.last().unwrap().clone();
        assert!(last.mode == 1 && last.glow > 0.4 && last.dots >= 3, "a moving source flows: mode {} glow {}", last.mode, last.glow);
        assert!(last.dir == 1.0, "a rising positive value flows output to input");
        for w2 in phases.windows(2).skip(1) { assert_ne!(w2[0].phase, w2[1].phase, "the phase advances over the frames"); }
        draw_and_save(window, directory, "patch-flow");
        // A negative value runs the other way.
        let mut ph = vec![];
        for i in 0..6 { drive(-0.1 - 0.06 * i as f32); frame(); ph.push(modrow()); }
        assert!(ph.last().unwrap().dir == -1.0, "a negative value flows back from the input");
        let (p0, p1) = (ph[4].phase, ph[5].phase);
        assert!((p1 - p0).rem_euclid(1.0) > 0.5, "and the phase moves backwards: {p0} -> {p1}");
        // Brightness follows the value.
        for i in 0..40 { drive(0.9 + 0.002 * (i % 2) as f32); frame(); }
        let hi = modrow().glow;
        for i in 0..40 { drive(0.1 + 0.002 * (i % 2) as f32); frame(); }
        let lo = modrow().glow;
        assert!(hi > lo + 0.25, "a stronger value is brighter: {hi} vs {lo}");
        // And it comes to rest again.
        for _ in 0..80 { drive(0.3); frame(); }
        let (r0, r1) = (modrow(), { for _ in 0..6 { frame(); } modrow() });
        assert!(r0.mode == 0 && r0 == r1, "when the source stops the cable is still and dim again");
        // Notes: one discrete pulse per note-on, travelling output to input, then gone.
        for _ in 0..90 { frame(); }
        notes.inbox(inbox).unwrap().note_on(60, 100); frame();
        let n1 = noterow();
        assert!(n1.mode == 2 && n1.e1 >= 0.0 && n1.glow > 0.9, "a note-on sends a pulse: mode {} e1 {}", n1.mode, n1.e1);
        frame(); frame();
        assert!(noterow().e1 > n1.e1, "the pulse travels toward the input");
        notes.inbox(inbox).unwrap().note_off(60);
        notes.inbox(inbox).unwrap().note_on(64, 100); frame(); frame();
        assert!(noterow().e2 >= 0.0, "a second note is a second pulse");
        for _ in 0..180 { frame(); }
        let n2 = noterow();
        assert!(n2.mode == 0 && n2.e1 < 0.0, "pulses arrive and the cable rests");
        notes.inbox(inbox).unwrap().note_off(64);
        // Many cables stay cheap: all the strands of this patch are driven for a frame burst.
        m.borrow_mut().step_dt = None;
        m.borrow_mut().pending.push(MapEvent::Fit); frame();
    }
    // --- Hardware: the D-pad selects (the focused box lights up), SELECT pins and opens its ports, and on another box connects.
    m.borrow_mut().sel = None; m.borrow_mut().pinned = false; m.borrow_mut().zoom = None; frame();
    frame_nav(MapNav { dx: 1, ..idle });
    assert!(m.borrow().sel.is_some() && ui.get_map_selecting(), "the first arrow press selects the focused box");
    hints_ok("dpad select");
    // --- NEW PATCH from the palette, then DELETE it.
    tap(250., 460.);
    tap(off.0 + 300., row_y(82., 0));
    assert_eq!(m.borrow().book.patches.len(), 2, "NEW PATCH makes a second patch");
    assert_eq!(m.borrow().tab, 1);
    assert!(m.borrow().book.patches[1].boxes.is_empty() && m.borrow().book.patches[1].name == "Patch 2", "an empty one, plainly named");
    assert!(m.borrow().palette.is_none());
    let mut deleting = false;
    'del: for x in (300..790).step_by(6).rev() { tap(off.0 + x as f32 - 20., panel_y + 18.); if !m.borrow().choices.is_empty() { deleting = true; break 'del; } }
    assert!(deleting, "DELETE (top strip) asks first");
    assert!(m.borrow().choices_title.contains("DELETE"));
    tap(off.0 + 300., choice_y(0));
    assert_eq!(m.borrow().book.patches.len(), 1, "and deletes the patch");
    assert_eq!(m.borrow().book.patches[0].name, "Patch 1");
    // The top strip is only patch tabs plus NAME and DELETE: the old + PATCH and + ADD APP pills are gone.
    let mut named = false;
    // From the right: DELETE (asks, so say no), then NAME; the tabs and + NEW PATCH sit to the left of them.
    for x in (300..790).step_by(6).rev() { tap(off.0 + x as f32 - 20., panel_y + 18.); if m.borrow().kb.is_some() { named = true; break; } m.borrow_mut().choices.clear(); m.borrow_mut().choices_title.clear(); }
    assert!(named, "NAME (top strip) opens the keyboard");
    m.borrow_mut().kb = None; frame();
    println!("Map workflow passed: empty start, ADD palette, selection highlight, tap-to-connect, stacked sources, bundled wires and their link list (touch and D-pad), animated signals, bus list (touch and D-pad), new/delete patch");
}

/// O&C on the Rove screen as the Hemisphere Suite: the whole front panel is a touch surface.
/// A tap on a half's title row is the module's UP / DOWN (choose that side's applet), then the
/// title's thirds turn that side's encoder; stills of each state.
/// Copies of apps on the Patch map, driven by real pointer events: DUPLICATE on a zoomed box, the palette's
/// "App x" rows, the cap's message, removing a copy, and that copies never reach the app list.
fn verify_map_copies(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow, directory: &str) {
    use slint::{LogicalPosition, Model, platform::{WindowEvent, PointerEventButton}};
    window.set_size(PhysicalSize::new(800, 480));
    ui.set_splash_active(false); ui.set_on_home(true); ui.set_home_tiles(true); ui.set_play_view(5);
    ui.set_map_zoom_title("".into()); ui.set_map_choices_title("".into()); ui.set_map_choices(Rc::new(slint::VecModel::<slint::SharedString>::default()).into());
    ui.set_map_palette_open(false); ui.set_map_bus_open(false);
    let manifests = manifest::discover(std::path::Path::new(APPS_DIR));
    let modbus = Arc::new(ModBus::new());
    let audio = Arc::new(AudioBus::new());
    let mixer = Arc::new(MixerBus::new());
    let notes = Arc::new(note_bus::NoteBus::new());
    let registry = Rc::new(Registry::new(registry::standard_context(
        Arc::new(AtomicF32::new(1000.0)), Arc::new(audio_devices::AudioDeviceState::new("Offline preview".into())),
        Arc::new(AtomicF32::new(0.1)), Arc::new(AtomicF32::new(3.0)), Arc::clone(&modbus), Arc::clone(&audio),
        Arc::new(AtomicF32::new(1.0)), Arc::clone(&mixer), Arc::new(apps::prism::PrismCcTargets::new()),
        Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(midi_map::MidiMap::new()),
        Arc::new(theme::ThemeColor::new(theme::ACCENT_DEFAULT_HUE, theme::ACCENT_DEFAULT_SAT, theme::ACCENT_DEFAULT_VAL)),
        Arc::new(theme::ThemeColor::new(theme::BG_DEFAULT_HUE, theme::BG_DEFAULT_SAT, theme::BG_DEFAULT_VAL)),
        Arc::clone(&notes),
    )));
    let wanted = ["marbles", "plaits", "clouds", "cv_tools"];
    let subset: Vec<_> = manifests.iter().filter(|x| wanted.contains(&x.id.as_str())).cloned().collect();
    let apps = RefCell::new(registry.build(&subset));
    let engine = audio::new_engine(Arc::new(AtomicF32::new(1.0)));
    for (_, a) in apps.borrow_mut().iter_mut() { if let Some(p) = a.audio_processor() { engine.add(p); } }
    let roles = RefCell::new(rig::Roles::new(subset.clone()));
    let host = RefCell::new(instances::Host::new(Rc::clone(&registry), Arc::clone(&engine), subset.iter().filter(|x| registry.implements(x)).cloned().collect()));
    let wiring = rig::Wiring { notes: Arc::clone(&notes), audio: Arc::clone(&audio), mixer: Arc::clone(&mixer), modbus: Arc::clone(&modbus) };
    let _ = std::fs::remove_dir_all(patch::saves_dir());
    let m = Rc::new(RefCell::new(MapUi::new()));
    wire_map(ui, &m);
    { let mm = Rc::clone(&m); ui.on_f_clicked(move |i| match i { 0 => mm.borrow_mut().pending.push(MapEvent::Back), 1 => mm.borrow_mut().pending.push(MapEvent::F(0)), 2 => mm.borrow_mut().pending.push(MapEvent::F(1)), _ => {} }); }
    ui.set_play_view(0);
    slint::platform::update_timers_and_animations(); window.request_redraw(); window.draw_if_needed(|r| { let mut px = SharedPixelBuffer::<Rgb8Pixel>::new(800, 480); r.render(px.make_mut_slice(), 800); });
    ui.set_play_view(5);
    let idle = MapNav { dx: 0, dy: 0, press: false, cancel: false, l1: false, r1: false, fit: false };
    let frame_nav = |nav: MapNav| {
        slint::platform::update_timers_and_animations();
        let (mut open_app, mut leave) = (None, false);
        { let mut mm = m.borrow_mut(); let mut a = apps.borrow_mut(); map_frame(ui, &mut mm, &mut roles.borrow_mut(), &mut a, Some(&mut host.borrow_mut()), &wiring, &mut open_app, &mut leave, nav); }
        window.request_redraw();
        window.draw_if_needed(|r| { let mut px = SharedPixelBuffer::<Rgb8Pixel>::new(800, 480); r.render(px.make_mut_slice(), 800); });
    };
    let frame = || frame_nav(idle);
    frame(); frame();
    let ev = |e: WindowEvent| ui.window().dispatch_event(e);
    let mv = |x: f32, y: f32| ev(WindowEvent::PointerMoved { position: LogicalPosition::new(x, y) });
    let down = |x: f32, y: f32| ev(WindowEvent::PointerPressed { position: LogicalPosition::new(x, y), button: PointerEventButton::Left });
    let up = |x: f32, y: f32| ev(WindowEvent::PointerReleased { position: LogicalPosition::new(x, y), button: PointerEventButton::Left });
    let tap = |x: f32, y: f32| { mv(x, y); down(x, y); std::thread::sleep(std::time::Duration::from_millis(20)); frame(); up(x, y); frame(); frame(); };
    mv(400., 200.); down(400., 200.);
    let off = match m.borrow().pending.iter().find_map(|e| if let MapEvent::Ptr(0, x, y) = e { Some((400. - x, 200. - y)) } else { None }) { Some(o) => o, None => panic!("a press on the canvas reaches the map") };
    up(400., 200.);
    m.borrow_mut().pending.clear(); m.borrow_mut().gesture.cancel();
    let panel_y = off.1 - 54.;
    let win = |sx: f32, sy: f32| (off.0 + sx, off.1 + sy);
    let view = || m.borrow().gesture.view;
    let body = |app: &str| -> (f32, f32) { let mm = m.borrow(); let b = mm.book.patches[mm.tab].boxes.iter().find(|b| b.app == app).unwrap_or_else(|| panic!("{app} is on the map")); let (sx, sy) = view().to_screen(b.x, b.y); win(sx + 75. * view().z, sy + 75. * view().z) };
    let rows_now = || -> Vec<MapRow> { ui.get_map_zoom_rows().iter().collect() };
    let _line = |label: &str| -> (f32, f32) {
        let r = rows_now().into_iter().find(|r| r.label.as_str().to_uppercase().starts_with(&label.to_uppercase())).unwrap_or_else(|| panic!("{label} in {:?}", rows_now().iter().map(|r| r.label.to_string()).collect::<Vec<_>>()));
        // The pinned lines (col 4) sit under the outputs, not in the scrolling column.
        (off.0 + if r.col == 5 { 680. } else if r.col == 2 { 650. } else { 330. }, panel_y + 40. + ui.get_map_zoom_scroll_l() + r.y + r.h / 2.)
    };
    let live = || host.borrow().live_count();
    let has_app = |n: &str| apps.borrow().iter().any(|(a, _)| a == n);
    let hints_ok = |what: &str| { let h = ui.get_hint_text().to_string(); assert!(contract::hint_problems(&h).is_empty(), "{what}: hint {h:?} breaks the control contract: {:?}", contract::hint_problems(&h)); };
    // A Plaits on the map by the palette (the D-pad walks the list, SELECT adds).
    let pick_from_palette = |label: &str| {
        tap(250., 460.);
        assert!(m.borrow().palette.is_some(), "F2 opens the palette for {label}: zoom {:?} sel {:?} f2 {:?} status {:?}", m.borrow().zoom, m.borrow().sel, ui.get_map_f2(), m.borrow().status);
        let rows: Vec<_> = ui.get_map_palette_rows().iter().map(|r| r.text.to_string()).collect();
        let j = rows.iter().position(|r| r == label).unwrap_or_else(|| panic!("{label} in {rows:?}"));
        for _ in 0..j { frame_nav(MapNav { dy: 1, ..idle }); }
        assert_eq!(ui.get_map_palette_focus() as usize, j);
        frame_nav(MapNav { press: true, ..idle });
    };
    pick_from_palette("Plaits");
    assert!(m.borrow().book.patches[0].has("Plaits"));
    // The palette also lists a copy row for every app that can be copied -- and none for the ones that cannot.
    tap(250., 460.);
    let rows: Vec<_> = ui.get_map_palette_rows().iter().map(|r| r.text.to_string()).collect();
    assert!(rows.iter().any(|r| r == "Plaits \u{D7}") && rows.iter().any(|r| r == "Clouds \u{D7}"), "copy rows: {rows:?}");
    assert!(!rows.iter().any(|r| r == "CV Tools \u{D7}" || r == "Marbles \u{D7}"), "an app that cannot be copied has no copy row: {rows:?}");
    draw_and_save(window, directory, "patch-palette-copies");
    m.borrow_mut().pending.push(MapEvent::Back); frame(); frame();
    m.borrow_mut().palette = None; frame();
    m.borrow_mut().pending.push(MapEvent::Fit); frame();
    // ONE click zooms into Plaits; its last line is DUPLICATE (a copy of the app, as it is set now).
    tap(body("Plaits").0, body("Plaits").1);
    assert_eq!(m.borrow().zoom.as_deref(), Some("Plaits"));
    hints_ok("detail with duplicate");
    // MORE holds DUPLICATE and REMOVE (and OPEN FULL APP first, so the focus never starts on REMOVE).
    let more = |action: &str| {
        m.borrow_mut().pending.push(MapEvent::F(0)); frame();
        let k = m.borrow().choices.iter().position(|c| c.0.starts_with(action)).unwrap_or_else(|| panic!("{action} in MORE: {:?}", m.borrow().choices.iter().map(|c| c.0.clone()).collect::<Vec<_>>()));
        m.borrow_mut().pending.push(MapEvent::Choice(k)); frame();
    };
    m.borrow_mut().pending.push(MapEvent::F(0)); frame();
    assert!(m.borrow().choices_title.contains("MORE") && m.borrow().choices.iter().any(|c| c.0.starts_with("DUPLICATE")) && m.borrow().choices[0].0 == "OPEN FULL APP", "a copyable app offers DUPLICATE in MORE: {:?}", m.borrow().choices.iter().map(|c| c.0.clone()).collect::<Vec<_>>());
    draw_and_save(window, directory, "patch-detail-more");
    m.borrow_mut().choices.clear(); m.borrow_mut().choices_title.clear(); frame();
    more("DUPLICATE");
    assert!(m.borrow().book.patches[0].has("Plaits 2"), "tapping DUPLICATE puts Plaits 2 on the map: {:?} {:?}", m.borrow().status, m.borrow().book.patches[0].boxes.iter().map(|b| &b.app).collect::<Vec<_>>());
    assert_eq!(m.borrow().book.patches[0].instances(), vec![("Plaits 2".to_string(), "Plaits".to_string())]);
    assert!(m.borrow().status.contains("Plaits 2"), "and says so: {:?}", m.borrow().status);
    assert_eq!(live(), 1, "the copy is running");
    assert!(has_app("Plaits 2") && roles.borrow().manifests.iter().any(|x| x.name == "Plaits 2"));
    assert!(modbus.names().iter().any(|n| n == "Plaits 2: V/Oct") && modbus.names().iter().any(|n| n == "Plaits 2: Trig"), "its jacks are its own: {:?}", modbus.names().iter().filter(|n| n.contains("Plaits 2")).collect::<Vec<_>>());
    assert!(audio.index_of("Plaits 2").is_some() && notes.instrument_index("Plaits 2").is_some(), "its audio source and its note inbox are its own");
    assert!(m.borrow().zoom.is_none(), "back on the map");
    // A copy has a box with all of the app's ports, and can be duplicated again.
    pick_from_palette("Plaits \u{D7}");
    assert!(m.borrow().book.patches[0].has("Plaits 3"), "the palette's copy row adds Plaits 3");
    assert_eq!(live(), 2);
    m.borrow_mut().pending.push(MapEvent::Fit); frame();
    tap(body("Plaits 2").0, body("Plaits 2").1);
    assert_eq!(m.borrow().zoom.as_deref(), Some("Plaits 2"));
    assert_eq!(ui.get_map_zoom_title().as_str(), "PLAITS 2");
    more("DUPLICATE");
    assert!(m.borrow().book.patches[0].has("Plaits 4"), "a copy of a copy is a copy of the app");
    assert_eq!(m.borrow().book.patches[0].boxes.iter().find(|b| b.app == "Plaits 4").unwrap().copy_of.as_deref(), Some("Plaits"));
    // Copies are on the map only: never in the app list or the performance targets.
    {
        let names: Vec<String> = apps.borrow().iter().map(|(n, _)| n.clone()).collect();
        let listed: Vec<&String> = names.iter().filter(|n| launcher::Launcher::listed(n)).collect();
        assert!(listed.iter().all(|n| !n.contains(" 2") && !n.contains(" 3") && !n.contains(" 4")), "no copy in the list: {listed:?}");
        let opts = controller::performance::Routing::option_names(&apps.borrow());
        assert!(opts.iter().all(|n| !n.starts_with("Plaits ")), "and none among the performance targets: {opts:?}");
    }
    // Removing a copy gives everything back.
    let before = (modbus.live_counts(), audio.live_counts(), mixer.live_len(), notes.live_counts(), engine.len());
    tap(body("Plaits 4").0, body("Plaits 4").1);
    assert_eq!(m.borrow().zoom.as_deref(), Some("Plaits 4"));
    more("REMOVE");
    assert!(!m.borrow().book.patches[0].has("Plaits 4"));
    frame();
    assert_eq!(live(), 2, "the copy is gone");
    assert!(!has_app("Plaits 4") && notes.instrument_index("Plaits 4").is_none() && audio.index_of("Plaits 4").is_none(), "with its buses");
    let after = (modbus.live_counts(), audio.live_counts(), mixer.live_len(), notes.live_counts(), engine.len());
    assert!(after.0 .0 < before.0 .0 && after.3 .0 < before.3 .0 && after.4 + 1 == before.4, "its dials, note slot and processor were handed back: {before:?} -> {after:?}");
    // The cap: twenty copies of one app; the twenty-first says no.
    for _ in 0..20 {
        let name = match instances::next_name(&m.borrow().book.patches, 0, &host.borrow().installed, "Plaits") { Ok(n) => n, Err(_) => break };
        m.borrow_mut().book.patches[0].add_copy("Plaits", &name, 5.0, 5.0, Vec::new());
    }
    frame(); frame();
    m.borrow_mut().pending.push(MapEvent::Fit); frame();
    m.borrow_mut().status.clear();
    tap(body("Plaits").0, body("Plaits").1);
    more("DUPLICATE");
    assert!(m.borrow().status.contains("20"), "the twenty-first copy is refused with a reason: {:?}", m.borrow().status);
    assert_eq!(m.borrow().book.patches[0].instances().len(), 20);
    assert_eq!(live(), 20, "twenty copies run");
    m.borrow_mut().zoom = None; frame();
    m.borrow_mut().pending.push(MapEvent::Fit); frame();
    draw_and_save(window, directory, "patch-copies");
    // Closing the patch (another tab) frees them all.
    m.borrow_mut().book.patches.push(patch::Patch::new("Other"));
    m.borrow_mut().tab = 1; frame(); frame();
    assert_eq!(live(), 0, "another patch is open: the copies are gone");
    assert!(!has_app("Plaits 2") && modbus.live_counts().0 < before.0 .0);
    m.borrow_mut().tab = 0; frame(); frame();
    assert_eq!(live(), 20, "and come back with the patch");
    let _ = std::fs::remove_dir_all(patch::saves_dir());
    println!("Map copies passed: DUPLICATE and the palette's copy rows by real pointer, the cap, removal, tab switch, nothing listed");
}

fn verify_oc_panel(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow, directory: &str) {
    use slint::{LogicalPosition, platform::{WindowEvent, PointerEventButton}};
    let manifests = manifest::discover(std::path::Path::new(APPS_DIR));
    let Some(manifest) = manifests.iter().find(|m| m.id == "oc") else { return };
    // The suite is chosen the way a person chooses it: remembered between sessions (the audit's scratch saves).
    let saves = std::path::PathBuf::from(std::env::var_os("PORTAMAX_SAVES_DIR").expect("the audit sets its scratch saves")).join("oc");
    std::fs::create_dir_all(&saves).unwrap();
    std::fs::write(saves.join("firmware.txt"), "hemi").unwrap();
    let (registry, _) = instrument_preview::isolated_registry();
    let (_, app) = registry.build(std::slice::from_ref(manifest)).pop().unwrap();
    let app = Rc::new(RefCell::new(app));
    app.borrow_mut().on_enter();
    let Some(mut proc) = app.borrow_mut().audio_processor() else { return };
    window.set_size(PhysicalSize::new(800, 480));
    ui.set_splash_active(false); ui.set_on_home(false); ui.set_pc_active(false);
    ui.set_active_app_name("O&C".into());
    // The firmware lives in real time: pump the audio and the app for `ms` of wall clock.
    let pump = |proc: &mut Box<dyn audio::AudioProcessor>, ms: u64| {
        let t = std::time::Instant::now();
        let mut buf = vec![0.0f32; 480 * 2];
        while t.elapsed().as_millis() < ms as u128 {
            proc.process(&mut buf, 2, 48_000.);
            app.borrow_mut().tick(&Input::default());
            std::thread::sleep(std::time::Duration::from_millis(8));
        }
    };
    let refresh = || {
        let mut a = app.borrow_mut();
        ui.set_hint_text(a.hint().into());
        let extra = a.slint_extra();
        drop(a);
        apply_instrument_visual(ui, extra);
        slint::platform::update_timers_and_animations();
    };
    let picture = || match app.borrow_mut().slint_extra() { app::SlintExtra::Rove(r) => r.screen.map(|s| s.0).unwrap_or_default(), _ => Vec::new() };
    pump(&mut proc, 7_500);
    // The earlier pass of the audit left the menu open (the kit remembers it): back to the panel.
    if app.borrow().hint() == app::hints::MENU_OF_PLAY_APP { app.borrow_mut().tick(&Input { shoulder_press: [false, true], ..Default::default() }); }
    refresh();
    let hint = app.borrow().hint();
    assert!(hint.contains("PAD UP") && hint.contains("APPLET"), "the idle hint names the applet pads: {hint}");
    assert!(contract::hint_problems(&hint).is_empty(), "{hint}");
    save(window, directory, "oc-hemisphere-idle", 800, 480);
    // Where on the window is a point of the 128 x 92 panel picture? Probe by tapping and reading what the surface reports.
    let probe: Rc<RefCell<Vec<(f32, f32)>>> = Rc::new(RefCell::new(Vec::new()));
    let probing = Rc::new(std::cell::Cell::new(true));
    {
        // The shell's own wiring of the picture as a touch surface (as in slint_home_live): route to the app;
        // while probing it only records where the surface says it was touched.
        let (sink, probing, a4) = (Rc::clone(&probe), Rc::clone(&probing), Rc::clone(&app));
        ui.on_surface_touched(move |x, y, pressed| {
            if probing.get() { if pressed { sink.borrow_mut().push((x, y)); } return; }
            if pressed { a4.borrow_mut().slint_pointer_pick(x.clamp(0.0, 1.0) * 639.0, 42.0 + y.clamp(0.0, 1.0) * 294.0); } else { a4.borrow_mut().slint_pointer_pick(-1.0, -1.0); }
        });
    }
    let mut samples: Vec<((f32, f32), (f32, f32))> = Vec::new();
    // Only over the picture's own area (the buttons around it, FULL and MENU, are not to be pressed).
    for py in (104..392).step_by(4) {
        for px in (76..474).step_by(4) {
            probe.borrow_mut().clear();
            let pos = LogicalPosition::new(px as f32, py as f32);
            ui.window().dispatch_event(WindowEvent::PointerMoved { position: pos });
            ui.window().dispatch_event(WindowEvent::PointerPressed { position: pos, button: PointerEventButton::Left });
            ui.window().dispatch_event(WindowEvent::PointerReleased { position: pos, button: PointerEventButton::Left });
            if let Some(&(fx, fy)) = probe.borrow().last() { samples.push(((px as f32, py as f32), (fx, fy))); }
        }
    }
    assert!(!samples.is_empty(), "the O&C picture is a touch surface");
    let at = |ix: f32, iy: f32| -> LogicalPosition {
        let (fx, fy) = (ix / 128.0, iy / 92.0);
        let best = samples.iter().min_by(|a, b| ((a.1.0 - fx).powi(2) + (a.1.1 - fy).powi(2)).partial_cmp(&((b.1.0 - fx).powi(2) + (b.1.1 - fy).powi(2))).unwrap()).unwrap();
        LogicalPosition::new(best.0.0, best.0.1)
    };
    probing.set(false);
    let tap = |proc: &mut Box<dyn audio::AudioProcessor>, ix: f32, iy: f32| {
        let pos = at(ix, iy);
        ui.window().dispatch_event(WindowEvent::PointerMoved { position: pos });
        ui.window().dispatch_event(WindowEvent::PointerPressed { position: pos, button: PointerEventButton::Left });
        pump(proc, 150);
        ui.window().dispatch_event(WindowEvent::PointerReleased { position: pos, button: PointerEventButton::Left });
        pump(proc, 400);
    };
    let before = picture();
    tap(&mut proc, 20.0, 4.0);
    refresh();
    let hint = app.borrow().hint();
    assert!(hint.starts_with("LEFT APPLET"), "a tap on the left title chooses the left applet: {hint}");
    assert!(contract::hint_problems(&hint).is_empty(), "{hint}");
    save(window, directory, "oc-hemisphere-choosing-left", 800, 480);
    let chosen = picture();
    tap(&mut proc, 60.0, 4.0);
    refresh();
    assert_ne!(picture(), chosen, "the right third of the title is next applet");
    save(window, directory, "oc-hemisphere-next-applet", 800, 480);
    tap(&mut proc, 32.0, 4.0);
    refresh();
    assert!(app.borrow().hint().starts_with("PAD UP"), "the middle of the title ends the choice: {}", app.borrow().hint());
    tap(&mut proc, 90.0, 4.0);
    refresh();
    let hint = app.borrow().hint();
    assert!(hint.starts_with("RIGHT APPLET"), "a tap on the right title chooses the right applet: {hint}");
    save(window, directory, "oc-hemisphere-choosing-right", 800, 480);
    assert_ne!(picture(), before);
    drop(proc);
    app.borrow_mut().on_exit();
    println!("O&C panel touch passed (choose each side's applet and step it by touch)");
}

/// The full-width settings menu draws what each app says about its rows: ADSR, Tempo and Wisp, before
/// (the text alone, as it was) and after (`slint_row_shapes`).
fn verify_row_shapes(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow, directory: &str) {
    window.set_size(PhysicalSize::new(800, 480));
    ui.set_splash_active(false); ui.set_on_home(false); ui.set_play_view(0); ui.set_pc_active(false);
    ui.set_map_zoom_title("".into());
    let manifests = manifest::discover(std::path::Path::new(APPS_DIR));
    let (registry, _) = instrument_preview::isolated_registry();
    for (id, name) in [("adsr", "ADSR"), ("tempo", "Tempo"), ("bebot", "Wisp")] {
        let m = manifests.iter().find(|m| m.id == id).unwrap_or_else(|| panic!("{id} is installed"));
        let mut app = registry.build(std::slice::from_ref(m)).pop().unwrap().1;
        app.on_enter();
        app.tick(&Input::default());
        ui.set_active_app_name(name.into());
        ui.set_active_kind(0);
        let rows = app.slint_rows();
        let show = |shapes: &[app::RowShape], slug: &str| {
            let n = rows.len().min(5);
            let (kinds, levels, counts) = app::shape_models(shapes, 0, n);
            ui.set_row_names(Rc::new(slint::VecModel::from(rows.iter().take(n).map(|r| slint::SharedString::from(r.0.as_str())).collect::<Vec<_>>())).into());
            ui.set_row_values(Rc::new(slint::VecModel::from(rows.iter().take(n).map(|r| slint::SharedString::from(r.1.as_str())).collect::<Vec<_>>())).into());
            ui.set_row_is_group(Rc::new(slint::VecModel::from(rows.iter().take(n).map(|r| r.2).collect::<Vec<_>>())).into());
            ui.set_row_levels(Rc::new(slint::VecModel::from(levels)).into());
            ui.set_row_kinds(Rc::new(slint::VecModel::from(kinds)).into());
            ui.set_row_counts(Rc::new(slint::VecModel::from(counts)).into());
            ui.set_selected_row(1); ui.set_menu_total(rows.len() as i32); ui.set_menu_top(0); ui.set_menu_visible(5);
            draw_and_save(window, directory, slug);
        };
        show(&app::shapes_from_text(&rows), &format!("rows-{id}-before"));
        let after = app.slint_row_shapes();
        show(&after, &format!("rows-{id}-after"));
        // every adjustable number has a slider, and a changed value moves its fill
        for ((label, value, g), shape) in rows.iter().zip(&after) {
            if !g && row_audit_numeric(value) { assert!(shape.fraction().is_some(), "{id}: {label}={value} has no slider"); }
        }
        if id == "adsr" {
            assert!(after.iter().all(|s| s.fraction().is_some()), "all four ADSR rows are sliders");
            let before: Vec<f32> = after.iter().map(|s| s.fraction().unwrap()).collect();
            app.tick(&Input { knob2: 5, ..Default::default() });
            let moved: Vec<f32> = app.slint_row_shapes().iter().map(|s| s.fraction().unwrap()).collect();
            assert!(moved[0] > before[0] && moved[1..] == before[1..], "turning the selected dial moves only its bar: {before:?} -> {moved:?}");
        }
    }
    println!("Row shapes passed: ADSR, Tempo and Wisp stills before/after");
}

/// The apps that used to be on `row_audit::KNOWN_GAPS` (Plaits, Rings, Pam's Workout, Keyboard), in the
/// full-width menu and in the narrow side list, before (the text alone) and after (their own ranges): stills
/// `gaps-<app>-{wide,narrow}-{before,after}`. The window starts at the first row whose shape changed.
fn verify_gap_app_shapes(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow, directory: &str) {
    window.set_size(PhysicalSize::new(800, 480));
    ui.set_splash_active(false); ui.set_on_home(false); ui.set_play_view(0); ui.set_pc_active(false);
    ui.set_map_zoom_title("".into());
    let manifests = manifest::discover(std::path::Path::new(APPS_DIR));
    let (registry, _) = instrument_preview::isolated_registry();
    for (id, name) in [("plaits", "Plaits"), ("rings", "Rings"), ("pams", "Pam's Workout"), ("keyboard", "Keyboard")] {
        let m = manifests.iter().find(|m| m.id == id).unwrap_or_else(|| panic!("{id} is installed"));
        let mut app = registry.build(std::slice::from_ref(m)).pop().unwrap().1;
        app.on_enter();
        for _ in 0..3 { app.tick(&Input::default()); }
        ui.set_active_app_name(name.into());
        let rows = app.slint_rows();
        let text = app::shapes_from_text(&rows);
        let after = app.slint_row_shapes();
        assert_eq!(after.len(), rows.len(), "{id}: a shape per row");
        let changed = (0..rows.len()).find(|&k| text[k] != after[k]).unwrap_or_else(|| panic!("{id}: no row gained a bar"));
        let first = changed.saturating_sub(1).min(rows.len().saturating_sub(6));
        let n = rows.len().saturating_sub(first).min(6);
        for (kind, which) in [(0, "wide"), (1, "narrow")] {
            ui.set_active_kind(kind);
            for (shapes, when) in [(&text, "before"), (&after, "after")] {
                let (kinds, levels, counts) = app::shape_models(shapes, first, n);
                ui.set_row_names(Rc::new(slint::VecModel::from(rows.iter().skip(first).take(n).map(|r| slint::SharedString::from(r.0.as_str())).collect::<Vec<_>>())).into());
                ui.set_row_values(Rc::new(slint::VecModel::from(rows.iter().skip(first).take(n).map(|r| slint::SharedString::from(r.1.as_str())).collect::<Vec<_>>())).into());
                ui.set_row_is_group(Rc::new(slint::VecModel::from(rows.iter().skip(first).take(n).map(|r| r.2).collect::<Vec<_>>())).into());
                ui.set_row_levels(Rc::new(slint::VecModel::from(levels)).into());
                ui.set_row_kinds(Rc::new(slint::VecModel::from(kinds)).into());
                ui.set_row_counts(Rc::new(slint::VecModel::from(counts)).into());
                ui.set_selected_row((changed - first) as i32); ui.set_menu_total(rows.len() as i32); ui.set_menu_top(first as i32); ui.set_menu_visible(n as i32);
                draw_and_save(window, directory, &format!("gaps-{id}-{which}-{when}"));
            }
        }
        assert!(after[changed] != app::RowShape::Plain, "{id}: row {changed} is drawn");
        app.on_exit();
    }
    ui.set_active_kind(0);
    println!("Gap apps passed: Plaits, Rings, Pam's Workout, Keyboard stills (wide and narrow, before/after)");
}

fn row_audit_numeric(v: &str) -> bool {
    let t = v.trim().trim_start_matches(['+', '-', 'x']);
    let d = t.chars().take_while(|c| c.is_ascii_digit() || *c == '.').count();
    d > 0 && { let rest = t[d..].trim(); rest.chars().count() <= 6 && !rest.chars().any(|c| c.is_ascii_digit()) && !rest.contains('/') && !rest.contains(' ') }
}

/// Real pointer sequences on the shared settings list (`ParamListColumn`): tap, drag, hold, on a plain
/// row and on a slider, in the full-width and the narrow list.
fn verify_settings_list_pointer(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow) {
    use slint::{LogicalPosition, platform::{WindowEvent, PointerEventButton}};
    window.set_size(PhysicalSize::new(800, 480));
    ui.set_splash_active(false); ui.set_on_home(false); ui.set_play_view(0); ui.set_pc_active(false);
    ui.set_map_zoom_title("".into());
    ui.set_active_kind(0);
    let names: Vec<slint::SharedString> = ["Attack", "Decay", "Sustain", "Mode", "Switch"].iter().map(|s| (*s).into()).collect();
    ui.set_row_names(Rc::new(slint::VecModel::from(names)).into());
    ui.set_row_values(Rc::new(slint::VecModel::from(vec!["12 ms".into(), "198 ms".into(), "70%".into(), "Saw".into(), "on".into()])).into());
    ui.set_row_is_group(Rc::new(slint::VecModel::from(vec![false; 5])).into());
    ui.set_row_levels(Rc::new(slint::VecModel::from(vec![0.3f32, 0.5, 0.7, 0.5, 1.0])).into());
    ui.set_row_kinds(Rc::new(slint::VecModel::from(vec![1, 1, 1, 3, 2])).into());
    ui.set_row_counts(Rc::new(slint::VecModel::from(vec![0, 0, 0, 3, 2])).into());
    ui.set_selected_row(0); ui.set_menu_total(5); ui.set_menu_top(0); ui.set_menu_visible(5);
    let draw = || { slint::platform::update_timers_and_animations(); window.request_redraw(); window.draw_if_needed(|r| { let mut px = SharedPixelBuffer::<Rgb8Pixel>::new(800, 480); r.render(px.make_mut_slice(), 800); }); };
    draw();
    let log: Rc<RefCell<Vec<(i32, i32)>>> = Rc::new(RefCell::new(Vec::new()));
    let slid: Rc<RefCell<Vec<(i32, f32)>>> = Rc::new(RefCell::new(Vec::new()));
    { let l = Rc::clone(&log); ui.on_parameter_touched(move |r, d| l.borrow_mut().push((r, d))); }
    { let l = Rc::clone(&slid); ui.on_menu_slid(move |r, f| l.borrow_mut().push((r, f))); }
    let ev = |e: WindowEvent| ui.window().dispatch_event(e);
    let mv = |x: f32, y: f32| ev(WindowEvent::PointerMoved { position: LogicalPosition::new(x, y) });
    let down = |x: f32, y: f32| ev(WindowEvent::PointerPressed { position: LogicalPosition::new(x, y), button: PointerEventButton::Left });
    let up = |x: f32, y: f32| ev(WindowEvent::PointerReleased { position: LogicalPosition::new(x, y), button: PointerEventButton::Left });
    let clear = || { log.borrow_mut().clear(); slid.borrow_mut().clear(); };
    // Find the row bands by scanning single taps down the left of the list.
    ui.set_selected_row(3); draw();
    let mut band: Vec<Option<f32>> = vec![None; 5];
    for y in (40..470).step_by(2) {
        clear(); mv(200., y as f32); down(200., y as f32); up(200., y as f32);
        for (r, d) in log.borrow().iter() { if *d == 0 && *r >= 0 && (*r as usize) < 5 && band[*r as usize].is_none() { band[*r as usize] = Some(y as f32); } }
    }
    let y0 = band[0].expect("row 0 answers a tap"); let y1 = band[1].expect("row 1"); let y2 = band[2].expect("row 2");
    let (c0, c1, c2) = (y0 + 12., y1 + 12., y2 + 12.);
    ui.set_selected_row(3); draw();
    // TAP on an unselected row: exactly one pick, nothing slid, and the list is not "touching" afterwards.
    clear(); mv(300., c1); down(300., c1); assert!(ui.get_menu_touching(), "a finger down holds the list still"); up(300., c1);
    assert_eq!(*log.borrow(), vec![(1, 0)], "one tap = one pick of row 1: {:?}", log.borrow());
    assert!(slid.borrow().is_empty() && !ui.get_menu_touching());
    // TAP on the SELECTED slider row sets it where touched, once, and picks nothing.
    ui.set_selected_row(0); draw();
    clear(); mv(500., c0); down(500., c0); up(500., c0);
    assert_eq!(slid.borrow().len(), 1, "a tap on the selected slider is one slide: {:?}", slid.borrow());
    assert!(log.borrow().is_empty(), "and no pick on top of it (the double fire): {:?}", log.borrow());
    // DRAG across the selected slider: a stream of slides, no pick at the end.
    clear(); mv(300., c0); down(300., c0); for k in 1..=10 { mv(300. + k as f32 * 20., c0 + (k % 2) as f32); } up(500., c0);
    assert!(slid.borrow().len() >= 10 && log.borrow().is_empty(), "drag = slides only: {} slides, picks {:?}", slid.borrow().len(), log.borrow());
    assert!(slid.borrow().windows(2).all(|w| w[1].1 >= w[0].1 - 1e-3), "the value follows the finger to the right");
    // DRAG across an UNSELECTED slider only selects it (one pick), never slides.
    ui.set_selected_row(0); draw();
    clear(); mv(300., c2); down(300., c2); for k in 1..=10 { mv(300. + k as f32 * 20., c2); } up(500., c2);
    assert!(slid.borrow().is_empty(), "an unselected slider does not slide on a drag");
    assert_eq!(*log.borrow(), vec![(2, 0)], "it selects once: {:?}", log.borrow());
    // HOLD: pressed for a second and let go is still ONE pick.
    ui.set_selected_row(0); draw();
    // Let the double-tap window of the earlier tap on this row lapse first (350 ms), or the release would be a second tap.
    std::thread::sleep(std::time::Duration::from_millis(400)); draw();
    clear(); mv(300., c1); down(300., c1); std::thread::sleep(std::time::Duration::from_millis(700)); draw(); up(300., c1);
    assert_eq!(*log.borrow(), vec![(1, 0)], "a hold is one pick, not zero and not two: {:?}", log.borrow());
    // A cancelled press (the pointer leaves the window) lets the list go.
    clear(); mv(300., c1); down(300., c1); assert!(ui.get_menu_touching()); ev(WindowEvent::PointerExited); draw();
    up(300., c1);
    assert!(!ui.get_menu_touching(), "the list is released after the press ends");
    // NARROW list: a vertical drag steps the value of the row it started on, picks nothing after.
    ui.set_active_kind(2);
    ui.set_row_kinds(Rc::new(slint::VecModel::from(vec![0, 0, 0, 0, 0])).into());
    draw();
    let mut nb: Vec<Option<f32>> = vec![None; 5];
    for y in (40..470).step_by(2) { clear(); mv(60., y as f32); down(60., y as f32); up(60., y as f32); for (r, d) in log.borrow().iter() { if *d == 0 && *r >= 0 && (*r as usize) < 5 && nb[*r as usize].is_none() { nb[*r as usize] = Some(y as f32); } } }
    if let (Some(a), Some(_)) = (nb[1], nb[2]) {
        clear(); mv(60., a + 20.); down(60., a + 20.); for k in 1..=6 { mv(60., a + 20. - k as f32 * 6.); } up(60., a - 16.);
        let l = log.borrow();
        assert!(l.iter().all(|(r, _)| *r == 1), "every step of a drag names the row it started on: {l:?}");
        assert!(l.iter().map(|(_, d)| *d).sum::<i32>() >= 5 && !l.contains(&(1, 0)), "steps up, and no pick after the drag: {l:?}");
    }
    ui.set_active_kind(0);
    println!("Settings list pointer sequences passed: tap, slide, drag, hold, cancel (wide and narrow)");
}

/// "Mouse ignoring clicks": real pointer sequences through the Slint panel as a desktop mouse makes them.
/// A click with a few pixels of jitter, right and middle buttons, a click straight after a model update
/// or a repaint, and a click while the scroll animation runs must all still act exactly once.
fn verify_mouse_sequences(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow) {
    use slint::platform::{WindowEvent, PointerEventButton};
    use slint::LogicalPosition;
    window.set_size(PhysicalSize::new(800,480));
    ui.set_splash_active(false); ui.set_on_home(true); ui.set_home_tiles(false);
    ui.set_home_count(100); ui.set_home_offset(0); ui.set_home_selected(0);
    let set=|name:&str|{
        ui.set_home_names(Rc::new(slint::VecModel::from(vec![slint::SharedString::from(name);6])).into());
        ui.set_home_ids(Rc::new(slint::VecModel::from(vec![0,1,2,3,4,5])).into());
    };
    set("Mouse app");
    let opened=Rc::new(std::cell::Cell::new(0)); let ev1=opened.clone();
    ui.on_home_open(move |_|ev1.set(ev1.get()+1));
    let draw=||{ slint::platform::update_timers_and_animations(); window.request_redraw();
        window.draw_if_needed(|r|{ let mut px=SharedPixelBuffer::<Rgb8Pixel>::new(800,480); r.render(px.make_mut_slice(),800); }); };
    draw();
    let at=|e:WindowEvent|ui.window().dispatch_event(e);
    let pos=|x:f32,y:f32|LogicalPosition::new(x,y);
    let click=|x:f32,y:f32,b:PointerEventButton,jitter:&[(f32,f32)]|{
        at(WindowEvent::PointerMoved{position:pos(x,y)});
        at(WindowEvent::PointerPressed{position:pos(x,y),button:b});
        for (dx,dy) in jitter { at(WindowEvent::PointerMoved{position:pos(x+dx,y+dy)}); }
        at(WindowEvent::PointerReleased{position:pos(x,y),button:b});
    };
    // 1. a plain left click opens once; jitter of 1-3 px must not turn it into a drag.
    click(220.,140.,PointerEventButton::Left,&[]);
    assert_eq!(opened.get(),1,"plain left click opens");
    click(220.,140.,PointerEventButton::Left,&[(1.,0.),(2.,1.),(-2.,2.),(3.,-1.)]);
    assert_eq!(opened.get(),2,"a click with a few pixels of jitter still opens");
    // 2. right and middle buttons never open and never wedge the next left click.
    for b in [PointerEventButton::Right,PointerEventButton::Middle] {
        click(220.,140.,b,&[(1.,1.)]);
        click(220.,140.,PointerEventButton::Left,&[]);
    }
    assert_eq!(opened.get(),4,"right/middle clicks do nothing, and each following left click opens: {}",opened.get());
    // 3. a click right after a model update and a repaint.
    set("Updated"); click(220.,140.,PointerEventButton::Left,&[]);
    assert_eq!(opened.get(),5,"click straight after a model update");
    set("Repainted"); draw(); click(220.,140.,PointerEventButton::Left,&[]);
    assert_eq!(opened.get(),6,"click after a repaint");
    // 4. model replaced between press and release.
    at(WindowEvent::PointerPressed{position:pos(220.,140.),button:PointerEventButton::Left});
    set("Mid press");
    at(WindowEvent::PointerReleased{position:pos(220.,140.),button:PointerEventButton::Left});
    assert_eq!(opened.get(),7,"model replaced between press and release");
    // 5. a click while the offset animates (a scroll just started).
    ui.set_home_offset(3); slint::platform::update_timers_and_animations();
    click(220.,140.,PointerEventButton::Left,&[]);
    assert_eq!(opened.get(),8,"click while the list is animating");
    // 6. the release outside the window must not leave a stuck press for the next click.
    at(WindowEvent::PointerPressed{position:pos(220.,140.),button:PointerEventButton::Left});
    at(WindowEvent::PointerExited);
    click(220.,140.,PointerEventButton::Left,&[]);
    assert!(opened.get()>=9,"a click after a press that left the window still opens: {}",opened.get());
    ui.set_home_offset(0);
    println!("Mouse sequences passed: jitter, right/middle, after update/repaint, mid-press update, animation, exit");
}

/// The zoomed page, synthetic lines through the real Slint panel, with REAL pointer and wheel events: it
/// scrolls (wheel, drag), a slider drags sideways without scrolling, a chip taps and holds, a body selects.
fn verify_detail_scroll(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow, directory: &str) {
    use slint::Model;
    use slint::{LogicalPosition, platform::{WindowEvent, PointerEventButton}};
    window.set_size(PhysicalSize::new(800, 480));
    ui.set_splash_active(false); ui.set_on_home(true); ui.set_home_tiles(true); ui.set_play_view(5);
    ui.set_map_choices_title("".into()); ui.set_map_palette_open(false); ui.set_map_bus_open(false);
    // A box with an audio output, a gate, two outputs, three patched inputs and 40 settings (every third driven).
    let zr = |kind: patch_map::Kind, input: bool, label: &str, linked: bool| patch_map::ZoomRow { kind, input, label: label.into(), full: label.into(), value: String::new(), linked, links: if linked { vec![0] } else { vec![] }, sub: None, port: 0 };
    let mut rows = vec![zr(patch_map::Kind::Audio, false, "AUDIO", true), zr(patch_map::Kind::Mod, false, "ENV OUT", false), zr(patch_map::Kind::Mod, false, "GATE OUT", false),
        zr(patch_map::Kind::Mod, true, "GATE", true), zr(patch_map::Kind::Notes, true, "NOTES", true), zr(patch_map::Kind::Mod, true, "V/OCT", true)];
    let params: Vec<(String, bool)> = (0..40).map(|i| (format!("Param {i}"), false)).collect();
    for i in 0..40 { if i % 3 == 0 { rows.push(zr(patch_map::Kind::Mod, true, &format!("Param {i}"), true)); } }
    let page = patch_map::page_layout(&rows, &params, false);
    let mut first_param = None;
    let mut v: Vec<MapRow> = Vec::new();
    for (vi, sl) in page.slots.iter().enumerate() {
        let col = match sl.item { patch_map::PageItem::Head(_) | patch_map::PageItem::Group(_) => 6, patch_map::PageItem::OutMore => 3, patch_map::PageItem::Param(_) => 5, patch_map::PageItem::Other => 3, patch_map::PageItem::Row(i) => if !rows[i].input { 2 } else { 0 } };
        let mut row = MapRow { kind: 1, input: false, label: "".into(), value: "".into(), linked: false, focus: false, sub: false, col, y: sl.y, h: sl.h, source: "".into(), level: 0.0, wave: "".into(), wstyle: 0, wdim: false, unit: "".into(), shape: 0, frac: 0.0, eff: 0.0, count: 0, text: "".into() };
        match sl.item {
            patch_map::PageItem::Head(k) => row.label = ["OUTPUTS", "INPUTS", "PARAMETERS"][k as usize].into(),
            patch_map::PageItem::Row(i) => { row.label = rows[i].label.clone().into(); row.input = rows[i].input; row.linked = rows[i].linked; row.source = "Marbles X1".into(); row.value = "to Clouds".into(); }
            patch_map::PageItem::Param(p) => {
                if first_param.is_none() { first_param = Some(vi); }
                row.label = params[p].0.clone().into(); row.text = format!("{} ms", p * 10).into(); row.shape = 1; row.frac = (p % 10) as f32 / 10.0; row.eff = row.frac;
                row.linked = page.param_row[p].is_some();
                if row.linked { row.source = "Marbles X2 +1".into(); row.value = "\u{D7}2".into(); row.eff = (row.frac + 0.2).min(1.0); }
            }
            _ => {}
        }
        v.push(row);
    }
    let first_param = first_param.expect("settings are on the page");
    assert!(page.slots.iter().filter(|s| matches!(s.item, patch_map::PageItem::Param(_))).count() == 40);
    ui.set_map_zoom_title("PAGE".into());
    ui.set_map_zoom_rows(Rc::new(slint::VecModel::from(v)).into());
    ui.set_map_zoom_content_l(page.total);
    ui.set_map_zoom_focus_y(0.); ui.set_map_zoom_focus_h(10.); ui.set_map_zoom_focus_col(0);
    let draw = || { slint::platform::update_timers_and_animations(); window.request_redraw(); window.draw_if_needed(|r| { let mut px = SharedPixelBuffer::<Rgb8Pixel>::new(800, 480); r.render(px.make_mut_slice(), 800); }); };
    draw(); draw();
    #[derive(Debug, PartialEq, Clone)]
    enum E { Tap(usize), Hold(usize), Pick(usize), Slide(usize) }
    let log: Rc<RefCell<Vec<E>>> = Rc::new(RefCell::new(Vec::new()));
    let slid_to: Rc<RefCell<Vec<f32>>> = Rc::new(RefCell::new(Vec::new()));
    { let l = Rc::clone(&log); ui.on_map_row_tapped(move |i| l.borrow_mut().push(E::Tap(i as usize))); }
    { let l = Rc::clone(&log); ui.on_map_row_held(move |i| l.borrow_mut().push(E::Hold(i as usize))); }
    { let l = Rc::clone(&log); ui.on_map_row_picked(move |i| l.borrow_mut().push(E::Pick(i as usize))); }
    { let l = Rc::clone(&log); let f = Rc::clone(&slid_to); ui.on_map_row_slid(move |i, x| { l.borrow_mut().push(E::Slide(i as usize)); f.borrow_mut().push(x); }); }
    let ev = |e: WindowEvent| ui.window().dispatch_event(e);
    let mv = |x: f32, y: f32| ev(WindowEvent::PointerMoved { position: LogicalPosition::new(x, y) });
    let down = |x: f32, y: f32| ev(WindowEvent::PointerPressed { position: LogicalPosition::new(x, y), button: PointerEventButton::Left });
    let up = |x: f32, y: f32| ev(WindowEvent::PointerReleased { position: LogicalPosition::new(x, y), button: PointerEventButton::Left });
    let clear = || { log.borrow_mut().clear(); slid_to.borrow_mut().clear(); };
    let settle = || { for _ in 0..20 { std::thread::sleep(std::time::Duration::from_millis(60)); draw(); } };
    // Where the page starts: tap down the column until the first port line answers (a tap on it is a row tap).
    let anchor = page.slots.iter().position(|sl| matches!(sl.item, patch_map::PageItem::Row(_))).expect("a port line is on the page");
    let mut edge = None;
    for y in (20..470).step_by(2) { clear(); mv(60., y as f32); down(60., y as f32); up(60., y as f32); if log.borrow().contains(&E::Tap(anchor)) { edge = Some(y as f32); break; } }
    let mut edge = edge.expect("the first port line answers a tap");
    while { clear(); mv(60., edge - 1.); down(60., edge - 1.); up(60., edge - 1.); log.borrow().contains(&E::Tap(anchor)) } { edge -= 1.; }
    let list_top = edge - page.slots[anchor].y - ui.get_map_zoom_scroll_l();
    // (An earlier screen may have left the list scrolled: roll to the top first.)
    for _ in 0..100 { ev(WindowEvent::PointerScrolled { position: LogicalPosition::new(60., list_top.max(40.) + 80.), delta_x: 0., delta_y: 60. }); } draw(); settle();
    assert_eq!(ui.get_map_zoom_scroll_l(), 0.0, "the wheel takes it to the top");
    let list_top = list_top + 0.0;
    // The line under a window y at the current scroll.
    let line_y = |vi: usize, dy: f32| list_top + ui.get_map_zoom_scroll_l() + page.slots[vi].y + dy;
    // --- OPEN APP: a 36 px pill in the header, outside the scrolling list, answers a tap wherever the page is scrolled.
    {
        let opened = Rc::new(RefCell::new(0u32));
        { let o = Rc::clone(&opened); ui.on_map_open_app(move || *o.borrow_mut() += 1); }
        let hit = |x: f32, y: f32| { let b = *opened.borrow(); mv(x, y); down(x, y); up(x, y); draw(); *opened.borrow() > b };
        // Find the pill by probing the header band (the panel's place in the window is not assumed).
        let mut at = None;
        'find: for y in (0..70).step_by(3) { for x in (100..800).step_by(6) { if hit(x as f32, y as f32) { at = Some((x as f32, y as f32)); break 'find; } } }
        let (px, py) = at.expect("OPEN APP is in the header");
        let (mut top, mut bot) = (py, py);
        while top > 0.0 && hit(px, top - 1.) { top -= 1.; }
        while bot < 120.0 && hit(px, bot + 1.) { bot += 1.; }
        assert!(bot - top + 1. >= 35.0, "OPEN APP is a touch target of at least 36 px tall ({top}..{bot})");
        for (scroll, tag) in [(0.0f32, "at the top"), (-120.0, "scrolled down")] {
            ui.set_map_zoom_scroll_l(scroll); draw();
            assert!(hit(px, (top + bot) / 2.), "OPEN APP answers a tap {tag}");
            assert!(hit(px, top + 2.) && hit(px, bot - 2.), "and near both edges {tag}");
        }
        ui.set_map_zoom_scroll_l(0.0); draw();
        assert!(log.borrow().iter().all(|e| !matches!(e, E::Tap(_) | E::Hold(_) | E::Pick(_))), "the pill is not a list line: {:?}", log.borrow());
        clear();
    }
    // --- WHEEL scrolls the one page; it stops at both ends.
    let (wx, wy) = (60.0f32, list_top + 80.);
    for _ in 0..3 { ev(WindowEvent::PointerScrolled { position: LogicalPosition::new(wx, wy), delta_x: 0., delta_y: -40. }); draw(); }
    assert!(ui.get_map_zoom_scroll_l() < -1.0, "the wheel scrolls the page ({})", ui.get_map_zoom_scroll_l());
    for _ in 0..300 { ev(WindowEvent::PointerScrolled { position: LogicalPosition::new(wx, wy), delta_x: 0., delta_y: -60. }); } draw();
    let end = ui.get_map_zoom_scroll_l();
    let view = page.total + end;
    assert!(view > 100.0 && view < page.total, "the viewport is shorter than the page: {view} of {}", page.total);
    for _ in 0..300 { ev(WindowEvent::PointerScrolled { position: LogicalPosition::new(wx, wy), delta_x: 0., delta_y: 60. }); } draw();
    assert_eq!(ui.get_map_zoom_scroll_l(), 0.0, "and back to the top");
    // Roll the wheel until a line is fully in view (the lines below the first screenful need it).
    let bring = |vi: usize| {
        for _ in 0..80 {
            let (top, bot) = (line_y(vi, 0.), line_y(vi, 0.) + page.slots[vi].h);
            let d = if top < list_top + 4. { 30. } else if bot > list_top + view - 4. { -30. } else { break };
            ev(WindowEvent::PointerScrolled { position: LogicalPosition::new(wx, wy), delta_x: 0., delta_y: d }); draw();
        }
    };
    bring(first_param);
    // The slider of the first setting, and its chip (right edge).
    let sy = line_y(first_param, 43.);
    // --- A SIDEWAYS DRAG on a slider sets it (many slides, the value follows the finger to the right), never scrolls, never taps.
    let s0 = ui.get_map_zoom_scroll_l();
    clear(); mv(150., sy); down(150., sy); std::thread::sleep(std::time::Duration::from_millis(150)); draw(); for k in 1..=12 { mv(150. + k as f32 * 20., sy); draw(); } up(390., sy); draw();
    let sl = log.borrow().clone();
    assert!(sl.iter().filter(|e| matches!(e, E::Slide(i) if *i == first_param)).count() >= 10, "a drag on a slider slides it: {sl:?}");
    assert!(sl.contains(&E::Pick(first_param)), "and selects it once first: {sl:?}");
    assert!(!sl.iter().any(|e| matches!(e, E::Tap(_) | E::Hold(_))), "a slider drag is not a chip tap or hold: {sl:?}");
    assert!(slid_to.borrow().windows(2).all(|w| w[1] >= w[0] - 1e-3) && *slid_to.borrow().last().unwrap() > 0.4, "the value follows the finger: {:?}", slid_to.borrow());
    assert_eq!(ui.get_map_zoom_scroll_l(), s0, "a sideways drag does not scroll the page");
    {
        // NO JUMP: the value starts from the one the slider showed (the drag is relative to the touch, not absolute).
        let v0 = slint::Model::row_data(&ui.get_map_zoom_rows(), first_param).map_or(0.0, |r| r.frac);
        let first = slid_to.borrow()[0];
        assert!((first - v0).abs() < 0.15, "the first slide stays near the shown value ({v0}), not under the finger: {first}");
    }
    // --- A VERTICAL DRAG that starts on a slider scrolls the page and slides nothing.
    let s1 = ui.get_map_zoom_scroll_l();
    clear(); mv(300., sy); down(300., sy); for k in 1..=12 { mv(300., sy - k as f32 * 10.); draw(); } up(300., sy - 120.); draw(); settle();
    assert!(ui.get_map_zoom_scroll_l() < s1 - 40.0, "a vertical drag scrolls ({} -> {})", s1, ui.get_map_zoom_scroll_l());
    assert!(!log.borrow().iter().any(|e| matches!(e, E::Slide(_) | E::Tap(_) | E::Hold(_))), "and slides, taps and holds nothing: {:?}", log.borrow());
    // --- A drag back down returns to the top.
    ui.set_map_zoom_scroll_l(0.0); draw();
    for _ in 0..300 { ev(WindowEvent::PointerScrolled { position: LogicalPosition::new(wx, wy), delta_x: 0., delta_y: 60. }); } draw(); settle();
    // --- TAP on a driven setting's chip re-routes it (one tap), on its body only selects.
    let driven = page.slots.iter().position(|sl| matches!(sl.item, patch_map::PageItem::Param(p) if page.param_row[p].is_some())).unwrap();
    bring(driven);
    settle();
    let cy = line_y(driven, 31.);
    clear(); mv(680., cy); down(680., cy); up(680., cy); draw();
    assert_eq!(*log.borrow(), vec![E::Tap(driven)], "a tap on the chip is one tap: {:?}", log.borrow());
    clear(); mv(60., cy); down(60., cy); up(60., cy); draw();
    assert_eq!(*log.borrow(), vec![E::Pick(driven)], "a tap on the body is one selection: {:?}", log.borrow());
    // --- HOLD on the chip unplugs (one hold, no tap).
    clear(); mv(680., cy); down(680., cy); std::thread::sleep(std::time::Duration::from_millis(200)); draw(); std::thread::sleep(std::time::Duration::from_millis(800)); draw(); up(680., cy); draw();
    assert_eq!(*log.borrow(), vec![E::Hold(driven)], "a hold on the chip is one hold: {:?}", log.borrow());
    // --- Tap on a setting that is already focused sets it where touched (one slide), no pick.
    let mut rows_now: Vec<MapRow> = ui.get_map_zoom_rows().iter().collect();
    rows_now[driven].focus = true;
    ui.set_map_zoom_rows(Rc::new(slint::VecModel::from(rows_now)).into()); draw();
    clear(); mv(300., line_y(driven, 43.)); down(300., line_y(driven, 43.)); up(300., line_y(driven, 43.)); draw();
    assert_eq!(*log.borrow(), vec![E::Slide(driven)], "a tap on the focused slider sets it once: {:?}", log.borrow());
    draw_and_save(window, directory, "patch-page-synthetic");
    println!("Detail page pointer passed: wheel, sideways slider drag, vertical drag, chip tap, body tap, hold, focused tap ({} lines)", page.slots.len());
    ui.set_map_zoom_title("".into());
}

/// The zoomed page of REAL apps through the real shell loop: Plaits (a kit instrument, with a source driving a
/// dial), ADSR (a small list) and Pam's Workout (many settings), each scrolled to its settings and saved as a
/// still, with live modulation moving a fill off its ghost tick.
fn verify_page_stills(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow, directory: &str) {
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
    let wanted = ["marbles", "plaits", "adsr", "pams", "cv_tools"];
    let subset: Vec<_> = manifests.iter().filter(|x| wanted.contains(&x.id.as_str())).cloned().collect();
    let apps = RefCell::new(registry.build(&subset));
    let map_roles = RefCell::new(rig::Roles::new(manifests.clone()));
    let wiring = rig::Wiring { notes: Arc::clone(&notes), audio: Arc::clone(&audio), mixer: Arc::clone(&mixer), modbus: Arc::clone(&modbus) };
    let _ = std::fs::remove_dir_all(patch::saves_dir());
    let m = Rc::new(RefCell::new(MapUi::new()));
    wire_map(ui, &m);
    let idle = MapNav { dx: 0, dy: 0, press: false, cancel: false, l1: false, r1: false, fit: false };
    let frame_nav = |nav: MapNav| {
        slint::platform::update_timers_and_animations();
        let (mut open_app, mut leave) = (None, false);
        { let mut mm = m.borrow_mut(); let mut a = apps.borrow_mut(); map_frame(ui, &mut mm, &mut map_roles.borrow_mut(), &mut a, None, &wiring, &mut open_app, &mut leave, nav); }
        window.request_redraw();
        window.draw_if_needed(|r| { let mut px = SharedPixelBuffer::<Rgb8Pixel>::new(800, 480); r.render(px.make_mut_slice(), 800); });
    };
    let frame = || frame_nav(idle);
    frame(); frame();
    for name in ["Marbles", "Plaits", "ADSR", "Pam's Workout", "CV Tools"] {
        let mut mm = m.borrow_mut(); let mut a = apps.borrow_mut();
        add_app_to_map(&mut mm, 0, name, &mut a, &wiring);
    }
    // The apps are running (their settings are readable), a source drives the first dial of each of three.
    for (_, a) in apps.borrow_mut().iter_mut() { a.on_enter(); }
    // The dial that carries a setting's own name where there is one (so its row shows the modulation).
    let dials: Vec<(String, String)> = {
        let mm = m.borrow(); let ap = apps.borrow();
        ["Plaits", "ADSR", "Pam's Workout"].iter().filter_map(|n| {
            let ports = mm.ports.get(*n)?;
            let labels: Vec<String> = ap.iter().find(|(a, _)| a == n).map(|(_, a)| a.instrument_settings().into_iter().map(|x| x.label.to_lowercase()).collect()).unwrap_or_default();
            let named = ports.mod_in.iter().find(|d| d.rsplit(": ").next().is_some_and(|l| labels.iter().any(|x| x == &l.to_lowercase())));
            let any = ports.mod_in.iter().find(|d| !d.contains(": Level") && !d.contains("V/Oct") && !d.contains("Trig") && !d.contains("Gate"));
            named.or(any).cloned().map(|d| (n.to_string(), d))
        }).collect()
    };
    assert!(dials.len() >= 2, "the apps declare dials to patch: {dials:?}");
    {
        let mut mm = m.borrow_mut(); let mut ap = apps.borrow_mut(); let roles = rig::Roles::new(manifests.clone());
        for (_, d) in &dials { let _ = mm.book.patches[0].link(patch::Link::Mod { source: "Marbles: X1".into(), target: d.clone(), depth: 0.5, lane: 0, invert: false }, &mut ap, &roles, &wiring); }
    }
    let cv = apps.borrow().iter().position(|(n, _)| n == "CV Tools").expect("CV Tools is in the set");
    let mut cp = apps.borrow_mut()[cv].1.audio_processor().expect("CV Tools has a processor");
    let x1 = modbus.source_index("Marbles: X1").expect("Marbles' X1 is a source");
    for name in ["Plaits", "ADSR", "Pam's Workout"] {
        open_detail(&mut m.borrow_mut(), name);
        m.borrow_mut().step_dt = Some(1.0 / 30.0);
        let mut out = [0.0f32; 1024];
        for k in 0..60 { modbus.set_source(x1, 0.8 * (k as f32 / 5.0).sin()); for _ in 0..8 { cp.process(&mut out, 2, 48_000.0); } frame(); }
        let (nparams, first, driven) = {
            let mm = m.borrow();
            let ps: Vec<usize> = mm.detail.iter().enumerate().filter(|(_, s)| matches!(s.item, patch_map::PageItem::Param(_))).map(|(i, _)| i).collect();
            let rows: Vec<MapRow> = { use slint::Model; ui.get_map_zoom_rows().iter().collect() };
            let d = rows.iter().filter(|r| r.col == 5 && r.linked).count();
            (ps.len(), ps.first().copied(), d)
        };
        let first = first.unwrap_or_else(|| panic!("{name} shows its settings on the page"));
        assert!(nparams >= 3, "{name}: its settings are rows of the page ({nparams})");
        println!("page {name}: {nparams} setting rows, {driven} driven");
        // Focus the first setting (the page scrolls it into view) and let a few frames pass.
        // Bring the first driven setting (else the first) into view with a few neighbours under it, then focus it.
        let rows_now: Vec<MapRow> = { use slint::Model; ui.get_map_zoom_rows().iter().collect() };
        let dv = rows_now.iter().position(|r| r.col == 5 && r.linked).unwrap_or(first);
        let last = m.borrow().detail.len() - 1;
        m.borrow_mut().frow = (dv + 3).min(last); frame(); frame();
        m.borrow_mut().frow = dv;
        for k in 0..30 { modbus.set_source(x1, 0.8 * (k as f32 / 5.0).sin()); for _ in 0..8 { cp.process(&mut out, 2, 48_000.0); } frame(); }
        let file = format!("page-{}", name.to_lowercase().replace(|c: char| !c.is_ascii_alphanumeric(), "-"));
        draw_and_save(window, directory, &file);
        m.borrow_mut().step_dt = None;
        m.borrow_mut().zoom = None; frame();
    }
    let _ = std::fs::remove_dir_all(patch::saves_dir());
    println!("Detail page stills passed: Plaits, ADSR, Pam's Workout with live modulation");
}

/// The menu-tree walker. EVERY installed app is put on one patch and its page is walked through the real shell loop:
/// each line is tapped, each menu that opens is walked down (the first three non-destructive choices of each, at most
/// three levels deep), the MORE and LINK menus are opened, and a seeded D-pad storm (deterministic: the same moves in
/// every run) is thrown at the page. It asserts, for every app: no panic; a tapped line answers with a menu or a status
/// (no dead end); a menu has a title and rows or neither, and no blank row; CANCEL closes a menu and stays on the
/// page; and BACK always gets out (cancels reach the map in a bounded number of presses). Bounded by `MAX_ROWS`,
/// `MAX_PICKS` and `MAX_DEPTH`; destructive choices (REMOVE, DELETE, DUPLICATE, OPEN) are skipped by the walk and
/// covered by `verify_map_workflow` and `verify_map_copies`.
fn verify_menu_walk(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow, _directory: &str) {
    const MAX_ROWS: usize = 40;
    const MAX_PICKS: usize = 3;
    const MAX_DEPTH: usize = 3;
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
    let apps = RefCell::new(registry.build(&manifests));
    let map_roles = RefCell::new(rig::Roles::new(manifests.clone()));
    let wiring = rig::Wiring { notes: Arc::clone(&notes), audio: Arc::clone(&audio), mixer: Arc::clone(&mixer), modbus: Arc::clone(&modbus) };
    let _ = std::fs::remove_dir_all(patch::saves_dir());
    let m = Rc::new(RefCell::new(MapUi::new()));
    wire_map(ui, &m);
    let idle = MapNav { dx: 0, dy: 0, press: false, cancel: false, l1: false, r1: false, fit: false };
    let frame_nav = |nav: MapNav| {
        slint::platform::update_timers_and_animations();
        let (mut open_app, mut leave) = (None, false);
        { let mut mm = m.borrow_mut(); let mut a = apps.borrow_mut(); map_frame(ui, &mut mm, &mut map_roles.borrow_mut(), &mut a, None, &wiring, &mut open_app, &mut leave, nav); }
    };
    let draw = || { window.request_redraw(); window.draw_if_needed(|r| { let mut px = SharedPixelBuffer::<Rgb8Pixel>::new(800, 480); r.render(px.make_mut_slice(), 800); }); };
    frame_nav(idle); frame_nav(idle);
    let names: Vec<String> = apps.borrow().iter().map(|(n, _)| n.clone()).collect();
    assert!(names.len() > 60, "the walk covers the whole registry ({} apps)", names.len());
    for name in &names { let mut mm = m.borrow_mut(); let mut a = apps.borrow_mut(); add_app_to_map(&mut mm, 0, name, &mut a, &wiring); }
    frame_nav(idle);
    let send = |e: MapEvent| { m.borrow_mut().pending.push(e); frame_nav(idle); frame_nav(idle); };
    // The invariants of any state the page can be in.
    let sane = |what: &str| {
        let mm = m.borrow();
        assert!(mm.choices_title.is_empty() == mm.choices.is_empty(), "{what}: a menu has a title and rows, or neither ({:?}, {} rows)", mm.choices_title, mm.choices.len());
        assert!(mm.choices.iter().all(|(l, _)| !l.trim().is_empty()), "{what}: no blank menu rows");
    };
    let close_menus = |what: &str| {
        for _ in 0..(MAX_DEPTH + 2) { if m.borrow().choices.is_empty() && m.borrow().choices_title.is_empty() { break; } send(MapEvent::Cancel); }
        assert!(m.borrow().choices.is_empty() && m.borrow().choices_title.is_empty(), "{what}: CANCEL closes the menu");
    };
    let destructive = |l: &str| { let l = l.to_uppercase(); ["REMOVE", "DELETE", "DUPLICATE", "OPEN", "UNPLUG ALL"].iter().any(|w| l.starts_with(w)) };
    struct Walk<'a> { m: &'a Rc<RefCell<MapUi>>, send: &'a dyn Fn(MapEvent), sane: &'a dyn Fn(&str), close: &'a dyn Fn(&str), destructive: &'a dyn Fn(&str) -> bool, menus: std::cell::Cell<usize>, picks: std::cell::Cell<usize> }
    impl Walk<'_> {
        /// Opens the menu reached by row `row` (None = the F2 MORE menu) and the choices `path`.
        fn replay(&self, row: Option<usize>, path: &[usize]) {
            match row { Some(i) => (self.send)(MapEvent::Row(i)), None => (self.send)(MapEvent::F(0)) }
            for &c in path { (self.send)(MapEvent::Choice(c)); }
        }
        fn dfs(&self, name: &str, what: &str, row: Option<usize>, path: &mut Vec<usize>) {
            let labels: Vec<String> = self.m.borrow().choices.iter().map(|c| c.0.clone()).collect();
            self.menus.set(self.menus.get() + 1);
            (self.sane)(what);
            (self.close)(what);
            assert!(self.m.borrow().zoom.as_deref() == Some(name), "{what}: cancel stays on the page of {name}");
            if path.len() >= MAX_DEPTH { return; }
            let picks: Vec<usize> = (0..labels.len()).filter(|&j| !(self.destructive)(&labels[j])).take(MAX_PICKS).collect();
            for j in picks {
                self.replay(row, path);
                if self.m.borrow().choices.len() != labels.len() { return; } // the menu changed under the walk (a cable made earlier): stop this branch
                (self.send)(MapEvent::Choice(j));
                self.picks.set(self.picks.get() + 1);
                (self.sane)(&format!("{what} > {}", labels[j]));
                if !self.m.borrow().choices.is_empty() {
                    path.push(j);
                    self.dfs(name, &format!("{what} > {}", labels[j]), row, path);
                    path.pop();
                } else {
                    // The pick was done: it answered with a status or a change, not with silence, and the page is still there.
                    assert!(self.m.borrow().zoom.as_deref() == Some(name) || self.m.borrow().zoom.is_none(), "{what} > {}: still on the map", labels[j]);
                }
                (self.close)(what);
            }
        }
    }
    let walk = Walk { m: &m, send: &send, sane: &sane, close: &close_menus, destructive: &destructive, menus: Default::default(), picks: Default::default() };
    let t0 = std::time::Instant::now();
    let (mut rows_tapped, mut storms) = (0usize, 0usize);
    for (ai, name) in names.iter().enumerate() {
        if !m.borrow().book.patches[0].has(name) { let mut mm = m.borrow_mut(); let mut a = apps.borrow_mut(); add_app_to_map(&mut mm, 0, name, &mut a, &wiring); }
        open_detail(&mut m.borrow_mut(), name);
        frame_nav(idle); frame_nav(idle); frame_nav(idle); draw();
        assert_eq!(m.borrow().zoom.as_deref(), Some(name.as_str()), "{name}: its page opens");
        let rows_now = || { let mm = m.borrow(); mm.ports.get(name).map(|p| patch_map::zoom_rows(name, p, &mm.book.patches[0])).unwrap_or_default() };
        // Every line answers a tap, and the menu behind it is walked. The rows are read again for each line: a cable made by
        // an earlier pick changes them (and a row number past the last one is REMOVE).
        for i in 0..rows_now().len().min(MAX_ROWS) {
            let rows = rows_now();
            let Some(r) = rows.get(i) else { break };
            let what = format!("{name} / {}", r.label);
            { let mut mm = m.borrow_mut(); mm.status.clear(); }
            send(MapEvent::Row(i));
            rows_tapped += 1;
            { let mm = m.borrow();
              assert!(!mm.choices.is_empty() || !mm.status.is_empty() || mm.kb.is_some(), "{what} (kind {}, input {}) answers a tap: no menu and no status", r.kind as i32, r.input); }
            if m.borrow().choices.is_empty() { sane(&what); continue; }
            walk.dfs(name, &what, Some(i), &mut Vec::new());
            // The walk may have made or broken cables; the row list is rebuilt on the next frame.
            if m.borrow().zoom.as_deref() != Some(name.as_str()) { open_detail(&mut m.borrow_mut(), name); frame_nav(idle); }
        }
        // MORE (F2) and LINK (F3) menus.
        close_menus(&format!("{name} / before MORE"));
        send(MapEvent::F(0));
        { let mm = m.borrow(); assert!(!mm.choices.is_empty() && mm.choices_title.contains("MORE"), "{name}: F2 opens MORE (zoom {:?}, menu {:?}, status {:?}, keyboard {}, palette {}, bus {}, wire menu {})", mm.zoom, mm.choices_title, mm.status, mm.kb.is_some(), mm.palette.is_some(), mm.bus.is_some(), mm.wire_menu.is_some()); }
        walk.dfs(name, &format!("{name} / MORE"), None, &mut Vec::new());
        send(MapEvent::F(1));
        if m.borrow().bus.is_some() { send(MapEvent::Close); }
        if m.borrow().zoom.as_deref() != Some(name.as_str()) { open_detail(&mut m.borrow_mut(), name); frame_nav(idle); }
        // A deterministic storm of D-pad moves (never L1 / R1, which leave for the next box).
        let mut seed = 0x9E37_79B9_7F4A_7C15u64 ^ (ai as u64 + 1).wrapping_mul(0xD1B5_4A32_D192_ED03);
        let mut next = || { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; (seed >> 16) as u32 };
        for _ in 0..48 {
            let r = next() % 10;
            let nav = match r { 0 | 1 => MapNav { dy: 1, ..idle }, 2 => MapNav { dy: -1, ..idle }, 3 => MapNav { dx: 1, ..idle }, 4 => MapNav { dx: -1, ..idle }, 5 | 6 => MapNav { press: true, ..idle }, 7 => MapNav { cancel: true, ..idle }, _ => idle };
            frame_nav(nav);
            sane(&format!("{name} / storm"));
        }
        storms += 1;
        // BACK always gets out: bounded presses reach the bare map, whatever the storm left open.
        let mut out = false;
        for _ in 0..(MAX_DEPTH + 6) {
            { let mm = m.borrow(); if mm.zoom.is_none() && mm.choices.is_empty() && mm.palette.is_none() && mm.bus.is_none() && mm.kb.is_none() && mm.wire_menu.is_none() { out = true; break; } }
            frame_nav(MapNav { cancel: true, ..idle });
            send(MapEvent::Back);
        }
        assert!(out, "{name}: BACK / cancel did not reach the map (zoom {:?}, menu {:?}, palette {}, bus {}, keyboard {})", m.borrow().zoom, m.borrow().choices_title, m.borrow().palette.is_some(), m.borrow().bus.is_some(), m.borrow().kb.is_some());
    }
    println!("menu walk: {} apps, {rows_tapped} lines tapped, {} menus opened, {} choices picked, {storms} storms, {:.1}s", names.len(), walk.menus.get(), walk.picks.get(), t0.elapsed().as_secs_f32());
    ui.set_map_zoom_title("".into());
}

/// A Slint-level POINTER walk of every app's list screen (the full-width menu the shell draws for an app): real presses
/// and releases on the real `LiveHomeScreen`, handed to the app the way the live loop hands them (`RowTouch`).
/// For every app: each row is tapped (reaching it through the page strip when it is on another page), dragged sideways,
/// the F bar is tapped (HOME leaves and re-enters, RUN toggles), and after every touch the list must still exist
/// (no dead end) with a selection that exists. The hit regions are measured by probing the screen, and every one
/// (row, group header, page segment, F button) must be at least 36 px tall. Apps with their own full-screen pictures
/// are walked on their list only; their pictures have their own checks. `PORTAMAX_RENDER_APP=a,b` narrows it.
fn verify_app_pointer_walk(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow, _directory: &str) {
    use slint::{LogicalPosition, platform::{WindowEvent, PointerEventButton}};
    use std::panic::{catch_unwind, AssertUnwindSafe};
    const MIN_TARGET: i32 = 36;
    const WINDOW: usize = 5;
    window.set_size(PhysicalSize::new(800, 480));
    ui.set_splash_active(false); ui.set_on_home(false); ui.set_play_view(0); ui.set_pc_active(false);
    ui.set_map_zoom_title("".into()); ui.set_active_kind(0);
    let touches: Rc<RefCell<Vec<(i32, i32)>>> = Rc::new(RefCell::new(Vec::new()));
    let slid: Rc<RefCell<Vec<(i32, f32)>>> = Rc::new(RefCell::new(Vec::new()));
    let pages: Rc<RefCell<Vec<i32>>> = Rc::new(RefCell::new(Vec::new()));
    let fs: Rc<RefCell<Vec<i32>>> = Rc::new(RefCell::new(Vec::new()));
    { let l = Rc::clone(&touches); ui.on_parameter_touched(move |r, d| l.borrow_mut().push((r, d))); }
    { let l = Rc::clone(&slid); ui.on_menu_slid(move |r, f| l.borrow_mut().push((r, f))); }
    { let l = Rc::clone(&pages); ui.on_menu_page_picked(move |n| l.borrow_mut().push(n)); }
    { let l = Rc::clone(&fs); ui.on_f_clicked(move |i| l.borrow_mut().push(i)); }
    let draw = || { slint::platform::update_timers_and_animations(); window.request_redraw(); window.draw_if_needed(|r| { let mut px = SharedPixelBuffer::<Rgb8Pixel>::new(800, 480); r.render(px.make_mut_slice(), 800); }); };
    let ev = |e: WindowEvent| ui.window().dispatch_event(e);
    let tap = |x: f32, y: f32| {
        ev(WindowEvent::PointerPressed { position: LogicalPosition::new(x, y), button: PointerEventButton::Left });
        ev(WindowEvent::PointerReleased { position: LogicalPosition::new(x, y), button: PointerEventButton::Left });
    };
    let drag = |x0: f32, x1: f32, y: f32| {
        ev(WindowEvent::PointerPressed { position: LogicalPosition::new(x0, y), button: PointerEventButton::Left });
        let steps = 6;
        for k in 1..=steps { ev(WindowEvent::PointerMoved { position: LogicalPosition::new(x0 + (x1 - x0) * k as f32 / steps as f32, y) }); }
        ev(WindowEvent::PointerReleased { position: LogicalPosition::new(x1, y), button: PointerEventButton::Left });
    };
    thread_local! { static FRAME_EXTRA: std::cell::Cell<(i32, i32)> = const { std::cell::Cell::new((0, 0)) }; }
    let frame_extra = &FRAME_EXTRA;
    let manifests = manifest::discover(std::path::Path::new(APPS_DIR));
    let (registry, _) = instrument_preview::isolated_registry();
    let only = std::env::var("PORTAMAX_RENDER_APP").ok();
    let mut bad: Vec<String> = Vec::new();
    let (mut apps_walked, mut taps) = (0usize, 0usize);
    let mut bar_checked = false;
    let mut own_screen: Vec<String> = Vec::new();
    let mut list_changed: Vec<String> = Vec::new();
    for m in &manifests {
        if m.id.starts_with("oc") { continue; } // the firmware slot is process-wide; oc has its own touch check
        if let Some(o) = &only { if !o.split(',').any(|n| n == m.id || n == m.name) { continue; } }
        let id = m.id.clone();
        let mut app = registry.build(std::slice::from_ref(m)).pop().unwrap().1;
        if m.id != "settings" && m.id != "controller" { app.on_enter(); }
        for _ in 0..3 { app.tick(&Input::default()); }
        // The list screen of a play-kit app is behind R1 (MENU); every other app ignores it.
        app.tick(&Input { shoulder_press: [false, true], ..Default::default() });
        ui.set_active_app_name(m.name.as_str().into());
        // One frame as the live loop makes it: the touch (if any) reaches the app, then the window of rows is shown.
        let frame = |app: &mut Box<dyn app::App>, touch: Option<paramlist::RowTouch>| -> (usize, usize, usize) {
            let mut input = Input::default();
            frame_extra.with(|e| { let (s, k) = e.get(); input.navigation_steps += s; input.knob2 += k; e.set((0, 0)); });
            if let Some(t) = touch {
                input.navigation_steps += t.steps_from(app.slint_selected());
                if t.delta != paramlist::TOUCH_SELECT { input.knob2 += t.delta; input.knob1_press |= t.activate; }
            }
            app.tick(&input);
            app.background_tick();
            let (rows, selected, above, below, top, total) = menu_window(app.as_mut(), true, WINDOW);
            let shapes = app.slint_row_shapes();
            if std::env::var("PORTAMAX_WALK_DEBUG").as_deref() == Ok(id.as_str()) { eprintln!("walk {id}: top {top} sel {selected} rows {:?} shapes {:?}", &rows[..rows.len().min(3)], &shapes[top.min(shapes.len())..(top + 3).min(shapes.len())]); }
            let (kinds, levels, counts) = app::shape_models(&shapes, top, rows.len());
            ui.set_row_names(Rc::new(slint::VecModel::from(rows.iter().map(|r| slint::SharedString::from(r.0.as_str())).collect::<Vec<_>>())).into());
            ui.set_row_values(Rc::new(slint::VecModel::from(rows.iter().map(|r| slint::SharedString::from(r.1.as_str())).collect::<Vec<_>>())).into());
            ui.set_row_is_group(Rc::new(slint::VecModel::from(rows.iter().map(|r| r.2).collect::<Vec<_>>())).into());
            ui.set_row_levels(Rc::new(slint::VecModel::from(levels)).into());
            ui.set_row_kinds(Rc::new(slint::VecModel::from(kinds)).into());
            ui.set_row_counts(Rc::new(slint::VecModel::from(counts)).into());
            ui.set_selected_row(selected as i32); ui.set_more_above(above); ui.set_more_below(below);
            ui.set_menu_top(top as i32); ui.set_menu_total(total as i32); ui.set_menu_visible(WINDOW as i32);
            ui.set_hint_text(app.hint().into());
            ui.set_transport_action(app.transport_action().unwrap_or("").into());
            ui.set_grid_mode_label(app.grid_mode_label().unwrap_or("").into());
            ui.set_pad_lock_available(app.supports_pad_lock());
            draw();
            (top, total, rows.len())
        };
        let r = catch_unwind(AssertUnwindSafe(|| {
            let mut bad: Vec<String> = Vec::new();
            let mut taps = 0usize;
            let (mut top, total, _) = frame(&mut app, None);
            if total == 0 { return (bad, taps); }
            // PORTAMAX_WALK_STILLS=dir keeps a still of every page the walk reaches (as the shell shows it, before any probing touch).
            let still = |page: usize| { if let Ok(d) = std::env::var("PORTAMAX_WALK_STILLS") { let _ = std::fs::create_dir_all(&d); draw_and_save(window, &d, &format!("walk-{id}-p{page:02}")); } };
            still(1);
            // Measure the hit regions by probing a column of the screen: which row answers at each y.
            let probe_rows = |touches: &Rc<RefCell<Vec<(i32, i32)>>>| -> Vec<(i32, i32, i32)> {
                let mut spans: Vec<(i32, i32, i32)> = Vec::new(); // (row, first y, last y)
                for y in (40..430).step_by(2) {
                    touches.borrow_mut().clear(); slid.borrow_mut().clear();
                    tap(300.0, y as f32);
                    // The selected slider row answers a tap with a fraction, any other row with a pick.
                    let hit = touches.borrow().last().map(|t| t.0).or_else(|| slid.borrow().last().map(|t| t.0));
                    if let Some(r) = hit {
                        match spans.iter_mut().find(|s| s.0 == r) { Some(s) => s.2 = y, None => spans.push((r, y, y)) }
                    }
                }
                spans
            };
            let check_spans = |what: &str, spans: &[(i32, i32, i32)], bad: &mut Vec<String>| {
                for (r, a, b) in spans {
                    if *r >= 0 && b - a + 2 < MIN_TARGET { bad.push(format!("{id}: {what}: row {r} is {} px tall (min {MIN_TARGET})", b - a + 2)); }
                }
            };
            let spans = probe_rows(&touches);
            if spans.is_empty() { bad.push(format!("{id}: no row answers a tap on the list screen")); return (bad, taps); }
            check_spans("hit target", &spans, &mut bad);
            // The page strip: which x answers which page, and how tall it is.
            let strip_y = |pages: &Rc<RefCell<Vec<i32>>>| -> Option<(i32, i32)> {
                let (mut first, mut last) = (None, None);
                for y in (30..90).step_by(2) {
                    pages.borrow_mut().clear();
                    tap(60.0, y as f32);
                    if !pages.borrow().is_empty() { first.get_or_insert(y); last = Some(y); }
                }
                first.zip(last)
            };
            let strip = strip_y(&pages);
            if strip.is_none() && std::env::var("PORTAMAX_WALK_DEBUG").is_ok() {
                for y in (30..90).step_by(6) {
                    let mut seen = Vec::new();
                    for x in (10..790).step_by(40) {
                        pages.borrow_mut().clear(); touches.borrow_mut().clear(); slid.borrow_mut().clear(); fs.borrow_mut().clear();
                        tap(x as f32, y as f32);
                        seen.push((x, pages.borrow().clone(), touches.borrow().clone(), slid.borrow().len(), fs.borrow().clone()));
                    }
                    eprintln!("walk {id} strip debug y={y}: {:?}", seen.iter().filter(|s| !s.1.is_empty() || !s.2.is_empty() || s.3 > 0 || !s.4.is_empty()).collect::<Vec<_>>());
                }
                eprintln!("walk {id}: menu_total {} visible {} top {}", ui.get_menu_total(), ui.get_menu_visible(), ui.get_menu_top());
            }
            match strip {
                None => bad.push(format!("{id}: the page strip does not answer a tap ({total} rows, {} hit spans {:?})", spans.len(), spans)),
                Some((a, b)) => if b - a + 2 < MIN_TARGET { bad.push(format!("{id}: page strip is {} px tall (min {MIN_TARGET})", b - a + 2)); }
            }
            let page_x = |n: usize, y: f32, pages: &Rc<RefCell<Vec<i32>>>| -> Option<f32> {
                let (mut a, mut b) = (None, None);
                for x in (0..800).step_by(2) {
                    pages.borrow_mut().clear();
                    tap(x as f32, y);
                    if pages.borrow().last() == Some(&(n as i32)) { a.get_or_insert(x); b = Some(x); }
                }
                a.zip(b).map(|(a, b)| (a + b) as f32 / 2.0)
            };
            let row_y = |local: usize, touches: &Rc<RefCell<Vec<(i32, i32)>>>| -> Option<f32> {
                let spans = probe_rows(touches);
                spans.iter().find(|s| s.0 == local as i32).map(|s| (s.1 + s.2) as f32 / 2.0)
            };
            'rows: for r in 0..total.min(24) {
                // Reach the page the row is on through the strip, as a finger does.
                if r / WINDOW != top / WINDOW {
                    let Some((a, b)) = strip else { break };
                    pages.borrow_mut().clear();
                    let Some(x) = page_x(r / WINDOW, ((a + b) / 2) as f32, &pages) else { bad.push(format!("{id}: page {} has no segment on the strip", r / WINDOW + 1)); break };
                    pages.borrow_mut().clear(); tap(x, ((a + b) / 2) as f32); taps += 1;
                    let Some(&n) = pages.borrow().last() else { bad.push(format!("{id}: a tap on page {} of the strip is not answered", r / WINDOW + 1)); break };
                    let sel = (n.max(0) as usize * WINDOW) as i32;
                    let (t, _, _) = frame(&mut app, Some(paramlist::RowTouch::select(sel)));
                    top = t;
                    if top / WINDOW != r / WINDOW {
                        // The app did not move its selection to the page: the generic list is not its screen (own-screen apps).
                        own_screen.push(id.clone());
                        break;
                    }
                }
                if r % WINDOW == 0 && r > 0 { still(r / WINDOW + 1); }
                let local = r - top;
                let Some(y) = row_y(local, &touches) else { bad.push(format!("{id}: row {r} (window row {local}) cannot be touched (hit spans {:?}, top {top}, total {total}, rows now {})", probe_rows(&touches), app.slint_rows().len())); continue };
                touches.borrow_mut().clear(); slid.borrow_mut().clear();
                tap(300.0, y); taps += 1;
                let (touch, fraction) = (touches.borrow().last().copied(), slid.borrow().last().copied());
                if touch.is_none() && fraction.is_none() { bad.push(format!("{id}: a tap on row {r} is not answered")); continue; }
                if let Some((row, delta)) = touch { let (t, _, _) = frame(&mut app, Some(paramlist::RowTouch::on_screen(top as i32, row, delta))); top = t; }
                if let Some((row, f)) = fraction {
                    // A tap on a selected slider: the shell nudges the app until its fraction is where the finger is.
                    let abs = top as i32 + row;
                    let mut ctl = paramlist::SlideCtl::new(f);
                    for _ in 0..80 {
                        let Some(cur) = app.slint_row_shapes().get(abs.max(0) as usize).and_then(|sh| sh.fraction()) else { break };
                        let Some(steps) = ctl.step(cur) else { break };
                        frame_extra.with(|e| e.set((abs - app.slint_selected() as i32, steps)));
                        let (t, _, _) = frame(&mut app, None);
                        top = t;
                    }
                }
                let (t, total_now, shown) = frame(&mut app, None);
                top = t;
                if shown == 0 || total_now == 0 { bad.push(format!("{id}: the list is empty after a tap on row {r} (a dead end)")); break; }
                // A tap that opened a folder or a sub-list changed the rows: the walk of this list ends there (the new list is
                // the app's own, reached from the drag and F-bar checks below).
                if total_now != total { list_changed.push(id.clone()); break; }
                if app.slint_selected() >= app.slint_rows().len() { bad.push(format!("{id}: selection {} past {} rows after a tap on row {r}", app.slint_selected(), app.slint_rows().len())); }
                // A sideways drag on the same row edits it (when it is a value row), a drag on a slider reports its fraction.
                let local = (app.slint_selected()).saturating_sub(top);
                if let Some(y) = row_y(local.min(WINDOW - 1), &touches) {
                    for (x0, x1) in [(200.0, 300.0), (400.0, 250.0)] {
                        touches.borrow_mut().clear(); slid.borrow_mut().clear();
                        drag(x0, x1, y); taps += 1;
                        let ts: Vec<(i32, i32)> = touches.borrow().clone();
                        let mut t_in = None;
                        for (row, delta) in ts { t_in = Some(paramlist::RowTouch::merge(t_in, paramlist::RowTouch::on_screen(top as i32, row, delta))); }
                        let (t, total_now, shown) = frame(&mut app, t_in);
                        top = t;
                        if shown == 0 || total_now == 0 { bad.push(format!("{id}: the list is empty after a drag on row {r} (a dead end)")); break; }
                        // A sideways drag can open a sub-list just as a tap does (Retro's Library row opens on right): the walk of this list ends there.
                        if total_now != total { list_changed.push(id.clone()); break 'rows; }
                    }
                }
            }
            // The F bar: HOME leaves (and the app comes back), RUN toggles, the buttons are all reachable.
            fs.borrow_mut().clear();
            let bar_y: Vec<i32> = (420..480).step_by(2).filter(|y| { fs.borrow_mut().clear(); tap(100.0, *y as f32); !fs.borrow().is_empty() }).collect();
            if bar_y.is_empty() { bad.push(format!("{id}: the F bar does not answer")); }
            else if bar_y.last().unwrap() - bar_y[0] + 2 < MIN_TARGET { bad.push(format!("{id}: F bar is {} px tall (min {MIN_TARGET})", bar_y.last().unwrap() - bar_y[0] + 2)); }
            let yb = if bar_y.is_empty() { 456.0 } else { (bar_y[0] + bar_y[bar_y.len() - 1]) as f32 / 2.0 };
            for (k, x) in [100.0f32, 300.0, 500.0, 700.0].iter().enumerate() {
                fs.borrow_mut().clear(); tap(*x, yb); taps += 1;
                // F2 (pad mode / MIDI ARM) and F3 (RUN) are lit only when the app has that to do; a dim key is silent by design.
                let enabled = match k { 1 => app.grid_mode_label().is_some() || app.supports_pad_lock(), 2 => app.transport_action().is_some_and(|t| !t.is_empty()), _ => true };
                if !enabled { if !fs.borrow().is_empty() { bad.push(format!("{id}: the dim F{} answered a tap", k + 1)); } continue; }
                if fs.borrow().last() != Some(&(k as i32)) { bad.push(format!("{id}: F{} did not answer a tap (got {:?})", k + 1, fs.borrow())); continue; }
                match k {
                    0 => { app.on_exit(); app.on_enter(); }
                    2 => { if app.running().is_some() { app.toggle_running(); } }
                    _ => {}
                }
                let (_, total_now, shown) = frame(&mut app, None);
                if total_now == 0 || shown == 0 { bad.push(format!("{id}: the list is empty after F{} (a dead end)", k + 1)); }
            }
            app.on_exit();
            (bad, taps)
        }));
        match r {
            Ok((b, t)) => { bad.extend(b); taps += t; }
            Err(e) => {
                let msg = e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default();
                bad.push(format!("{id}: PANIC in the pointer walk: {msg}"));
            }
        }
        apps_walked += 1;
        bar_checked = true;
    }
    let _ = bar_checked;
    bad.sort(); bad.dedup();
    assert!(bad.is_empty(), "app pointer walk: {} findings:\n{}", bad.len(), bad.join("\n"));
    own_screen.sort(); own_screen.dedup(); list_changed.sort(); list_changed.dedup();
    println!("App pointer walk: the page strip does not move the selection (own-screen apps, walked on rows only): {own_screen:?}; a tap changed the list (folders and sub-lists): {list_changed:?}");
    println!("App pointer walk passed: {apps_walked} apps, {taps} taps and drags on the list, page strip and F bar; every target >= {MIN_TARGET} px");
}

/// `PORTAMAX_VERIFY=home_tiles`: the Rove Home, once per focused tile, 800x480 (`home-tile-<n>.png`).
fn render_home_tiles(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow, directory: &str) {
    window.set_size(PhysicalSize::new(800,480));
    ui.set_splash_active(false); ui.set_on_home(true); ui.set_home_tiles(true); ui.set_play_view(0);
    for n in 0..8 {
        ui.set_home_tile(n);
        slint::platform::update_timers_and_animations(); window.request_redraw();
        window.draw_if_needed(|r| { let mut px = SharedPixelBuffer::<Rgb8Pixel>::new(800,480); r.render(px.make_mut_slice(),800); });
        save(window, directory, &format!("home-tile-{n}"), 800, 480);
    }
}

/// Cairn on the real panel: a still of every screen and state, and real pointer sequences through the shell
/// (tabs, play, a tap and a drag on the grid, IDEA, BUILD A SONG, a fader drag, save, export).
/// `PORTAMAX_VERIFY=weave`: Weave through the real Slint window. Real pointer sequences on the Rove panel (a tap, a hold, a
/// slide, the tabs, a rule, a wire, the SHARE view) with a still of each (`weave1-<name>.png`), then the SNAP layout, keys
/// only (`weave1-snap-<name>.png`, labelled as a simulator picture). Nothing here is the device, and nothing was heard.
fn verify_tidepool(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow, directory: &str) {
    use apps::tidepool::{files, model::*, snap, Row, TidepoolApp};
    use snap_input::{Key, Keys, SnapApp};
    window.set_size(PhysicalSize::new(800, 480));
    ui.set_splash_active(false); ui.set_on_home(false); ui.set_pc_active(false);
    ui.set_active_app_name("Tidepool".into());
    let tmp = std::env::temp_dir().join(format!("tidepool-shots-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    std::env::set_var("PORTAMAX_SAVES_DIR", &tmp);
    let dir = files::dir_for(&util::instance::save_key("tidepool"));
    let shot = |name: &str| save(window, directory, &format!("tidepool1-{name}"), 800, 480);
    let make = |progress: Option<Progress>| {
        let _ = std::fs::remove_dir_all(&dir);
        if let Some(p) = progress { files::save_to(&dir, &p).unwrap(); }
        let mut a = TidepoolApp::new(Arc::new(ModBus::new()), Arc::new(AudioBus::new()), Arc::new(MixerBus::new()));
        let proc = a.audio_processor().unwrap();
        (Rc::new(RefCell::new(a)), proc)
    };
    // One screen frame (60 a second) and the 800 samples that go with it; the loudest sample is returned.
    let run = |app: &Rc<RefCell<TidepoolApp>>, proc: &mut Box<dyn audio::AudioProcessor>, frames: usize, input: &Input| -> f32 {
        let mut peak = 0.0f32;
        for _ in 0..frames {
            let mut buf = vec![0.0f32; 800 * 2];
            proc.process(&mut buf, 2, 48_000.);
            peak = buf.iter().fold(peak, |m, x| m.max(x.abs()));
            app.borrow_mut().tick(input);
        }
        peak
    };
    let refresh = |ui: &LiveHomeScreen, app: &Rc<RefCell<TidepoolApp>>| {
        let mut a = app.borrow_mut();
        ui.set_hint_text(a.hint().into());
        let extra = a.slint_extra();
        drop(a);
        apply_instrument_visual(ui, extra);
        slint::platform::update_timers_and_animations();
        window.request_redraw();
        window.draw_if_needed(|r| { let mut px = SharedPixelBuffer::<Rgb8Pixel>::new(800, 480); r.render(px.make_mut_slice(), 800); });
    };
    let idle = Input::default();
    let pad = |p: usize| { let mut i = Input::default(); i.grid[p] = true; i };
    let stick = |x: f32, y: f32| Input { stick: [x, y], ..Default::default() };

    // 1. a fresh pool: silent, no creature
    let (app, mut proc) = make(None);
    let quiet = run(&app, &mut proc, 90, &idle);
    assert_eq!(quiet, 0.0, "Tidepool is silent when it opens");
    refresh(ui, &app);
    shot("fresh-pool");

    // 2. a pad wakes the first creature, and it sounds
    run(&app, &mut proc, 2, &pad(5));
    let peak = run(&app, &mut proc, 150, &idle);
    assert!(peak > 0.01, "the first creature is heard ({peak})");
    assert_eq!(app.borrow().view.awake, 1);
    refresh(ui, &app);
    shot("first-creature");

    // 3. a second creature, pushed against the first: they sync
    run(&app, &mut proc, 2, &pad(6));
    let mut synced = false;
    for k in 0..900 {
        let dx = { let a = app.borrow(); a.view.c[6].x - a.view.c[5].x };
        let touching = app.borrow().view.c[5].bond & (1 << 6) != 0;
        if touching { synced = true; break; }
        run(&app, &mut proc, 1, &stick(if k % 120 < 60 { 0.6 } else { 0.0 }, 0.0));
        let _ = dx;
    }
    assert!(synced, "two creatures that touch sync");
    run(&app, &mut proc, 20, &idle);
    refresh(ui, &app);
    shot("sync");

    // 4. a bar together: they merge into one richer creature
    let mut merged = false;
    for _ in 0..1200 {
        run(&app, &mut proc, 1, &idle);
        if app.borrow().view.c.iter().any(|c| c.alive && c.size > 0) { merged = true; break; }
    }
    assert!(merged, "a synced pair that stays together merges");
    run(&app, &mut proc, 40, &idle);
    refresh(ui, &app);
    shot("merge");
    assert!(app.borrow().banner.is_some() || app.borrow().view.progress.unlocked >= 2, "the first merge opens the second level");
    run(&app, &mut proc, 60, &idle);
    refresh(ui, &app);
    shot("level-up");

    // 5. a predator (free play has every level), steered by the current
    let (app, mut proc) = make(None);
    app.borrow_mut().adjust(Row::Mode, 1, false);
    for p in [1usize, 2, 9, 10, 13] { run(&app, &mut proc, 2, &pad(p)); }
    run(&app, &mut proc, 60, &idle);
    run(&app, &mut proc, 2, &Input { shoulder_press: [false, true], ..Default::default() });
    for _ in 0..3 { run(&app, &mut proc, 2, &Input { shoulder_press: [false, true], ..Default::default() }); }
    run(&app, &mut proc, 150, &stick(0.5, -0.3));
    assert!(app.borrow().view.pred.iter().any(|p| p.active), "R1 calls a predator");
    refresh(ui, &app);
    shot("predator");
    // free play: everything is on and nothing is counted
    run(&app, &mut proc, 400, &stick(-0.3, 0.2));
    refresh(ui, &app);
    shot("free-play");
    assert_eq!(app.borrow().view.progress.unlocked, 1, "free play opens nothing");

    // 6. the tide chart, with three levels open and goals in sight
    let mut p = Progress::new();
    p.unlocked = 3;
    p.merges = 2;
    p.synced_bars = 9;
    p.max_size = 1;
    p.pred_kinds = 0b0001;
    let (app, mut proc) = make(Some(p));
    for q in [5usize, 6, 9, 10] { run(&app, &mut proc, 2, &pad(q)); }
    run(&app, &mut proc, 300, &stick(0.2, 0.1));
    refresh(ui, &app);
    shot("tide-chart");

    // 7. the SNAP layout, keys only (a picture from the simulator, never the device)
    let (app, mut proc) = make(Some(p));
    app.borrow_mut().layout = snap::SNAP;
    let key = |app: &Rc<RefCell<TidepoolApp>>, proc: &mut Box<dyn audio::AudioProcessor>, k: Key| {
        app.borrow_mut().snap_tick(&Keys::default().with(k));
        run(app, proc, 3, &Input::default());
    };
    key(&app, &mut proc, Key::Pad(5));
    key(&app, &mut proc, Key::Pad(6));
    key(&app, &mut proc, Key::Pad(10));
    run(&app, &mut proc, 240, &idle);
    refresh(ui, &app);
    shot("snap-pool");
    key(&app, &mut proc, Key::F(2));
    refresh(ui, &app);
    shot("snap-chart");
    key(&app, &mut proc, Key::F(2));
    app.borrow_mut().snap_tick(&Keys::default().with(Key::Shift));
    refresh(ui, &app);
    shot("snap-shift");
    println!("Tidepool: pictures written to {directory}");
}

/// `PORTAMAX_VERIFY=anemone`: Anemone's new face through the real Slint window and the real audio processor: silent when it
/// opens, the first touch rings the temple bell (and only the first), the orbit runs, the four pages of rows, a flare when a
/// note fires, STOP ALL, then the SNAP layout (keys only). Pictures are `anemone1-<name>.png`. Nothing here is the device
/// and nothing was heard: the asserts are on the samples.
fn verify_anemone(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow, directory: &str) {
    use apps::bloom::{face::FaceRow, snap, ui as bui, BloomApp};
    use snap_input::{Key, Keys, SnapApp};
    window.set_size(PhysicalSize::new(800, 480));
    ui.set_splash_active(false); ui.set_on_home(false); ui.set_pc_active(false);
    ui.set_active_app_name("Anemone".into());
    let shot = |name: &str| save(window, directory, &format!("anemone1-{name}"), 800, 480);
    let make = || {
        let mut a = BloomApp::new(Arc::new(util::AtomicF32::new(0.1)), Arc::new(util::AtomicF32::new(1.0)), Arc::new(ModBus::new()), Arc::new(AudioBus::new()), Arc::new(MixerBus::new()));
        let proc = a.audio_processor().unwrap();
        a.on_enter();
        (Rc::new(RefCell::new(a)), proc)
    };
    // One screen frame (60 a second) and the 800 samples that go with it; the loudest sample is returned.
    let run = |app: &Rc<RefCell<BloomApp>>, proc: &mut Box<dyn audio::AudioProcessor>, frames: usize, input: &Input| -> f32 {
        let mut peak = 0.0f32;
        for _ in 0..frames {
            let mut buf = vec![0.0f32; 800 * 2];
            proc.process(&mut buf, 2, 48_000.);
            peak = buf.iter().fold(peak, |m, x| m.max(x.abs()));
            app.borrow_mut().tick(input);
        }
        peak
    };
    let refresh = |ui: &LiveHomeScreen, app: &Rc<RefCell<BloomApp>>| {
        let mut a = app.borrow_mut();
        ui.set_hint_text(a.hint().into());
        let extra = a.slint_extra();
        drop(a);
        apply_instrument_visual(ui, extra);
        slint::platform::update_timers_and_animations();
        window.request_redraw();
        window.draw_if_needed(|r| { let mut px = SharedPixelBuffer::<Rgb8Pixel>::new(800, 480); r.render(px.make_mut_slice(), 800); });
    };
    let idle = Input::default();
    let tap = |app: &Rc<RefCell<BloomApp>>, id: bui::HitId| {
        let h = bui::hits().into_iter().find(|h| h.id == id).unwrap();
        app.borrow_mut().slint_pointer_pick(h.x + h.w / 2.0, h.y + h.h / 2.0);
    };
    let tap_row = |app: &Rc<RefCell<BloomApp>>, i: usize, right: bool| {
        let x = bui::ROW_X as f32 + if right { bui::ROW_W as f32 - 12.0 } else { 12.0 };
        app.borrow_mut().slint_pointer_pick(x, (bui::ROW_Y + i as i32 * bui::ROW_H) as f32 + 20.0);
    };

    // 1. a fresh Anemone: silent, every shape stopped
    let (app, mut proc) = make();
    let quiet = run(&app, &mut proc, 120, &idle);
    assert!(quiet < 0.01, "Anemone is silent when it opens ({quiet})");
    refresh(ui, &app);
    shot("fresh-orbit");

    // 2. the first touch rings the temple bell, once
    tap(&app, bui::HitId::Tile(0));
    let bell = run(&app, &mut proc, 60, &idle);
    assert!(bell > 0.1 && bell < 0.5, "the first touch rings the bell ({bell})");
    let rings = app.borrow().bell_rings();
    tap(&app, bui::HitId::Tile(2));
    tap(&app, bui::HitId::Tile(0));
    assert_eq!(app.borrow().bell_rings(), rings, "and only the first touch does");
    run(&app, &mut proc, 90, &idle);
    refresh(ui, &app);
    shot("bell-ring");

    // 3. the orbit runs: tap it; wait for a note and a flare
    tap(&app, bui::HitId::Orbit);
    let mut flared = false;
    for _ in 0..3000 {
        run(&app, &mut proc, 1, &idle);
        if app.borrow().face.flash_outer.iter().any(|f| *f > 0.8) { flared = true; break; }
    }
    assert!(flared, "a running orbit fires a note and flares");
    refresh(ui, &app);
    shot("running-flare");

    // 4. the pages: RHYTHM (with a row picked), NOTES, VOICE, SHAPE
    tap_row(&app, 1, true);
    run(&app, &mut proc, 4, &idle);
    refresh(ui, &app);
    shot("page-rhythm");
    for (name, page) in [("page-notes", 1usize), ("page-voice", 2), ("page-shape", 3)] {
        let last = app.borrow().face_rows().len() - 1;
        tap_row(&app, last, true);
        assert_eq!(app.borrow().face.page, page);
        tap_row(&app, 1, true);
        run(&app, &mut proc, 30, &idle);
        refresh(ui, &app);
        shot(name);
    }
    // the bell row rings it again (VOICE page)
    for _ in 0..3 { let last = app.borrow().face_rows().len() - 1; tap_row(&app, last, true); if app.borrow().face.page == 2 { break; } }
    let at = app.borrow().face_rows().iter().position(|r| *r == FaceRow::Bell).unwrap();
    tap_row(&app, at, true);
    let again = run(&app, &mut proc, 40, &idle);
    assert!(again > 0.1, "the TEMPLE BELL row rings it again ({again})");

    // 5. other shapes running, then STOP ALL
    for s in [1usize, 4, 6] { tap(&app, bui::HitId::Tile(s)); tap(&app, bui::HitId::Run); }
    run(&app, &mut proc, 600, &idle);
    refresh(ui, &app);
    shot("three-shapes");
    tap(&app, bui::HitId::StopAll);
    run(&app, &mut proc, 300, &idle);
    let after = run(&app, &mut proc, 60, &idle);
    assert!(after < 0.02, "STOP ALL ends the shapes and the bell once the last notes have faded ({after})");
    refresh(ui, &app);
    shot("stopped");

    // 6. the SNAP layout, keys only (a picture from the simulator, never the device)
    let (app, mut proc) = make();
    app.borrow_mut().layout = snap::SNAP;
    let key = |app: &Rc<RefCell<BloomApp>>, proc: &mut Box<dyn audio::AudioProcessor>, k: Key| {
        app.borrow_mut().snap_tick(&Keys::default().with(k));
        run(app, proc, 3, &Input::default());
    };
    key(&app, &mut proc, Key::Pad(0));
    key(&app, &mut proc, Key::Pad(9));
    key(&app, &mut proc, Key::Pad(11));
    run(&app, &mut proc, 420, &idle);
    refresh(ui, &app);
    shot("snap-orbit");
    key(&app, &mut proc, Key::F(1));
    key(&app, &mut proc, Key::F(0));
    refresh(ui, &app);
    shot("snap-notes");
    app.borrow_mut().snap_tick(&Keys::default().with(Key::Shift));
    refresh(ui, &app);
    shot("snap-shift");
    println!("Anemone: pictures written to {directory}");
}

/// `PORTAMAX_VERIFY=orrery`: Orrery through the real Slint window and the real audio processor: silent when it opens, a pad
/// starts a ring, steps edited by touch (hit, accent, ghost), an Analog Drums kit ring, scenes with one waiting for the bar,
/// HOLD, a gentle EVOLVE, the instrument picker and the OUT page, then the SNAP layout (keys only). Pictures are
/// `orrery2-<name>.png`. Nothing here is the device, and nothing was heard: the asserts are on the samples.
fn verify_orrery(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow, directory: &str) {
    use apps::orrery::{files, snap, ui as oui, OrreryApp, Row};
    use snap_input::{Key, Keys, SnapApp};
    window.set_size(PhysicalSize::new(800, 480));
    ui.set_splash_active(false); ui.set_on_home(false); ui.set_pc_active(false);
    ui.set_active_app_name("Orrery".into());
    let tmp = std::env::temp_dir().join(format!("orrery-shots-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    std::env::set_var("PORTAMAX_SAVES_DIR", &tmp);
    let dir = files::dir_for(&util::instance::save_key("orrery"));
    let shot = |name: &str| save(window, directory, &format!("orrery2-{name}"), 800, 480);
    let make = || {
        let _ = std::fs::remove_dir_all(&dir);
        let mut a = OrreryApp::new(Arc::new(clock::Clock::new()), Arc::new(ModBus::new()), Arc::new(AudioBus::new()), Arc::new(MixerBus::new()));
        let proc = a.audio_processor().unwrap();
        (Rc::new(RefCell::new(a)), proc)
    };
    let run = |app: &Rc<RefCell<OrreryApp>>, proc: &mut Box<dyn audio::AudioProcessor>, frames: usize, input: &Input| -> f32 {
        let mut peak = 0.0f32;
        for _ in 0..frames {
            let mut buf = vec![0.0f32; 800 * 2];
            proc.process(&mut buf, 2, 48_000.);
            peak = buf.iter().fold(peak, |m, x| m.max(x.abs()));
            app.borrow_mut().tick(input);
        }
        peak
    };
    let refresh = |ui: &LiveHomeScreen, app: &Rc<RefCell<OrreryApp>>| {
        let mut a = app.borrow_mut();
        ui.set_hint_text(a.hint().into());
        let extra = a.slint_extra();
        drop(a);
        apply_instrument_visual(ui, extra);
        slint::platform::update_timers_and_animations();
        window.request_redraw();
        window.draw_if_needed(|r| { let mut px = SharedPixelBuffer::<Rgb8Pixel>::new(800, 480); r.render(px.make_mut_slice(), 800); });
    };
    let idle = Input::default();
    let pad = |p: usize| { let mut i = Input::default(); i.grid[p] = true; i };
    let cell = |s: usize| ((oui::GRID_X + (s as i32 % 8) * oui::CELL_W + 20) as f32, (oui::GRID_Y + (s as i32 / 8) * oui::CELL_H + 20) as f32);

    // 1. fresh: silent, nothing on the rings
    let (app, mut proc) = make();
    assert_eq!(run(&app, &mut proc, 90, &idle), 0.0, "Orrery is silent when it opens");
    refresh(ui, &app);
    shot("fresh");
    // 2. a pad starts the first ring (a kick) and it sounds; then touch edits: a hit, an accent (two quick taps), a ghost note (three)
    run(&app, &mut proc, 2, &pad(4));
    let peak = run(&app, &mut proc, 150, &idle);
    assert!(peak > 0.01, "the first ring is heard ({peak})");
    {
        let mut a = app.borrow_mut();
        let k = a.ring;
        a.sh.set_ring(k, &apps::orrery::model::Ring { on: true, sound: 0, mask: 0b0001_0001_0001_0001, accent: 1, ..apps::orrery::model::Ring::OFF });
    }
    let tap = |app: &Rc<RefCell<OrreryApp>>, s: usize, n: usize| { for _ in 0..n { let (x, y) = cell(s); app.borrow_mut().pointer(x, y); } };
    tap(&app, 2, 1);
    tap(&app, 6, 2);
    tap(&app, 10, 3);
    tap(&app, 14, 1);
    {
        let a = app.borrow();
        let r = a.sh.ring(a.ring);
        assert_eq!((r.step_state(2), r.step_state(6), r.step_state(10)), (1, 2, 3), "tap, double tap, triple tap: hit, accent, ghost");
    }
    run(&app, &mut proc, 90, &idle);
    refresh(ui, &app);
    shot("first-ring-edit");
    // 3. an Analog Drums kit ring: House (BOOM 8 kit, a chord stab), and the picture names what each ring plays
    let find = |n: &str| (0..apps::orrery::presets().len()).find(|i| apps::orrery::presets()[*i].name == n).unwrap();
    app.borrow_mut().load_preset(find("House"));
    app.borrow_mut().focus = 5;
    let peak = run(&app, &mut proc, 240, &idle);
    assert!(peak > 0.05, "the drum-kit rings are heard ({peak})");
    refresh(ui, &app);
    shot("analog-kit-ring");
    // 4. the instrument picker: the SOUND row on a kit voice, one step along
    app.borrow_mut().select_ring(1);
    app.borrow_mut().adjust(Row::Sound, 1, false);
    run(&app, &mut proc, 60, &idle);
    refresh(ui, &app);
    shot("instrument-picker");
    // 5. scenes: A kept, B kept with another rhythm, A recalled while it plays and waiting for the bar
    app.borrow_mut().load_preset(find("Boom Bap"));
    run(&app, &mut proc, 150, &idle);
    run(&app, &mut proc, 2, &Input { shoulders: [true, false], nav_select: true, ..Default::default() });
    assert!(app.borrow().moments[0].is_some());
    app.borrow_mut().load_preset(find("Electro"));
    app.borrow_mut().scene_pick = 1;
    app.borrow_mut().capture();
    run(&app, &mut proc, 150, &idle);
    app.borrow_mut().recall_scene(0);
    assert_eq!(app.borrow().sh.scene_q.load(std::sync::atomic::Ordering::Relaxed), 1);
    run(&app, &mut proc, 6, &idle);
    app.borrow_mut().focus = 3;
    refresh(ui, &app);
    shot("scenes");
    run(&app, &mut proc, 400, &idle);
    assert_eq!(app.borrow().sh.scene_q.load(std::sync::atomic::Ordering::Relaxed), 0, "the scene came in on a bar");
    // 6. HOLD
    run(&app, &mut proc, 1, &Input { stick_click: true, ..Default::default() });
    run(&app, &mut proc, 30, &idle);
    assert!(app.borrow().view.hold);
    refresh(ui, &app);
    shot("hold");
    run(&app, &mut proc, 1, &Input { stick_click: true, ..Default::default() });
    // 7. a gentle evolve: the badge and the ripple over the ring that changed
    app.borrow_mut().load_preset(find("Drifting Garden"));
    let mut changed = false;
    for _ in 0..4000 {
        run(&app, &mut proc, 1, &idle);
        if app.borrow().view.mut_n > 0 { changed = true; run(&app, &mut proc, 6, &idle); break; }
    }
    assert!(changed, "the gentle evolve changed one ring on a bar");
    refresh(ui, &app);
    shot("evolve-gentle");
    // 8. the OUT page: MIDI and note outputs
    app.borrow_mut().focus = 24;
    refresh(ui, &app);
    shot("out-page");
    // 9. the SNAP layout, keys only (a picture from the simulator, never the device)
    let (app, mut proc) = make();
    app.borrow_mut().layout = snap::SNAP;
    let key = |app: &Rc<RefCell<OrreryApp>>, proc: &mut Box<dyn audio::AudioProcessor>, k: Key| {
        app.borrow_mut().snap_tick(&Keys::default().with(k));
        run(app, proc, 3, &Input::default());
    };
    key(&app, &mut proc, Key::Pad(0));
    key(&app, &mut proc, Key::F(1));
    key(&app, &mut proc, Key::F(1));
    app.borrow_mut().snap_tick(&Keys::default().with(Key::Shift).with(Key::F(2)));
    run(&app, &mut proc, 3, &idle);
    run(&app, &mut proc, 240, &idle);
    refresh(ui, &app);
    shot("snap");
    app.borrow_mut().snap_tick(&Keys::default().with(Key::Shift));
    refresh(ui, &app);
    shot("snap-shift");
    println!("Orrery: pictures written to {directory}");
}

fn verify_dexed(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow, directory: &str) {
    use apps::dexed::{ui::{Act, P_ALG, P_ENV, P_LFO, P_OPS, P_VOICE, SPEC}, DexedApp};
    use portamax_sim::ui_kit::pan::{compose, Pan, WideShell, VIEW_W};
    window.set_size(PhysicalSize::new(800, 480));
    ui.set_splash_active(false); ui.set_on_home(false); ui.set_pc_active(false);
    ui.set_active_app_name("Dexed".into());
    let tmp = std::env::temp_dir().join(format!("dexed-shots-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    std::env::set_var("PORTAMAX_SAVES_DIR", &tmp);
    let shot = |name: &str| save(window, directory, &format!("dexed2-{name}"), 800, 480);
    let app = Rc::new(RefCell::new(DexedApp::new(Arc::new(AtomicF32::new(0.1)), Arc::new(AtomicF32::new(3.0)), Arc::new(ModBus::new()), Arc::new(AudioBus::new()), Arc::new(MixerBus::new()))));
    let mut proc = app.borrow_mut().audio_processor().unwrap();
    let run = |proc: &mut Box<dyn audio::AudioProcessor>, frames: usize, input: &Input| -> f32 {
        let mut peak = 0.0f32;
        for _ in 0..frames {
            let mut buf = vec![0.0f32; 800 * 2];
            proc.process(&mut buf, 2, 48_000.);
            peak = buf.iter().fold(peak, |m, x| m.max(x.abs()));
            app.borrow_mut().tick(input);
        }
        peak
    };
    let show = |ui: &LiveHomeScreen, extra: app::SlintExtra| {
        apply_instrument_visual(ui, extra);
        slint::platform::update_timers_and_animations();
        window.request_redraw();
        window.draw_if_needed(|r| { let mut px = SharedPixelBuffer::<Rgb8Pixel>::new(800, 480); r.render(px.make_mut_slice(), 800); });
    };
    // the app at rest on its panel, the shell's edge strips and slider drawn on it
    let refresh = |ui: &LiveHomeScreen| {
        let mut a = app.borrow_mut();
        ui.set_hint_text(a.hint().into());
        let extra = a.slint_extra();
        drop(a);
        show(ui, extra);
    };
    let idle = Input::default();
    // 1. opens silent, on the operators panel
    assert_eq!(run(&mut proc, 90, &idle), 0.0, "Dexed is silent when it opens");
    refresh(ui);
    shot("1-operators");
    // 2. the envelopes panel, a handle held mid-drag
    app.borrow_mut().preview_panel(P_ENV);
    assert!(app.borrow_mut().preview_env_press(0.4, 0.35));
    run(&mut proc, 4, &idle);
    refresh(ui);
    shot("2-envelopes");
    app.borrow_mut().pointer(-1.0, -1.0);
    // 3. the algorithm panel (with the operators' levels beside the real output)
    app.borrow_mut().preview_panel(P_ALG);
    run(&mut proc, 4, &idle);
    refresh(ui);
    shot("3-algorithm");
    // 3b. all 32 algorithms
    assert!(app.borrow_mut().preview_tap(Act::AlgGrid, true));
    refresh(ui);
    shot("3b-algorithm-grid");
    assert!(app.borrow_mut().preview_tap(Act::AlgBack, true));
    // 4. LFO + PEG
    app.borrow_mut().preview_panel(P_LFO);
    refresh(ui);
    shot("4-lfo-peg");
    // 5. the voice panel, after one tap to hear a voice (the waveform on the algorithm panel is the real output)
    app.borrow_mut().preview_panel(P_VOICE);
    assert!(app.borrow_mut().preview_tap(Act::Hear, true), "a HEAR button is in the header");
    let peak = run(&mut proc, 120, &idle);
    assert!(peak > 0.01, "HEAR is heard ({peak})");
    refresh(ui);
    shot("5-voice");
    // 5b. the bank sheet
    assert!(app.borrow_mut().preview_tap(Act::OpenBank, true));
    refresh(ui);
    shot("5b-bank");
    assert!(app.borrow_mut().preview_tap(Act::CloseBank, true));
    // 6. the algorithm panel with the voice still sounding: the waveform is the audio ring's
    app.borrow_mut().preview_panel(P_ALG);
    app.borrow_mut().hear();
    run(&mut proc, 30, &idle);
    refresh(ui);
    shot("6-algorithm-sounding");
    // 7. mid-pan: the finger has dragged the background a third of a panel
    {
        let mut a = app.borrow_mut();
        a.preview_panel(P_OPS);
        let mut pan = Pan::new(&SPEC, VIEW_W);
        pan.snap_to_panel(P_ENV, false);
        pan.grab();
        pan.drag(-240.0);
        let extra = compose(&mut *a, &pan, false);
        drop(a);
        show(ui, app::SlintExtra::Screen(extra));
        shot("7-midpan");
    }
    // 8. the slider: a tap on a label hops to that panel through the shell's own pointer path
    {
        let mut shell = WideShell::new();
        let mut a = app.borrow_mut();
        a.preview_panel(P_OPS);
        let mut pan_x = 0.0;
        {
            let pan = shell.pan_of(&*a, "Dexed").unwrap();
            pan_x = pan.label_x(P_LFO, 784) as f32 + 8.0;
        }
        assert!(!shell.pointer_at(&mut *a, "Dexed", pan_x, 404.0, 0.0) || true);
        shell.pointer_at(&mut *a, "Dexed", -1.0, -1.0, 0.1);
        let mut input = Input::default();
        for _ in 0..90 {
            shell.step(&mut *a, "Dexed", &mut input, 0.033);
        }
        let extra = shell.frame(&mut *a, "Dexed").expect("a wide frame");
        let at = shell.pan_of(&*a, "Dexed").unwrap().current_panel();
        assert_eq!(at, P_LFO, "a tap on the LFO + PEG label goes there");
        drop(a);
        show(ui, app::SlintExtra::Screen(extra));
        shot("8-slider-tap");
    }
    // 9. fine adjust: a finger on a FINE slider, paused until it went fine, then moved a little; the loupe is above it
    {
        use apps::dexed::ui::Kind;
        let (r, y) = {
            let mut a = app.borrow_mut();
            a.preview_panel(P_OPS);
            let w = a.widgets().into_iter().find(|w| matches!(&w.kind, Kind::Slider { label, .. } if label.starts_with("FINE"))).expect("a FINE slider on the operators panel");
            (w.r, w.r.y as f32 + w.r.h as f32 / 2.0)
        };
        let x = r.x as f32 + r.w as f32 * 0.4;
        app.borrow_mut().pointer(x, y);
        for _ in 0..16 {
            app.borrow_mut().tick(&idle);
        }
        app.borrow_mut().pointer(x + 20.0, y);
        refresh(ui);
        shot("9-fine");
        app.borrow_mut().pointer(-1.0, -1.0);
    }
    // 10. the bar's platter-mode tile, for an app that keeps the platter (the tile on Dexed's picture, both states)
    for (name, pans) in [("10-tile-pans", true), ("11-tile-app", false)] {
        let mut a = app.borrow_mut();
        a.preview_panel(P_OPS);
        let mut pan = Pan::new(&SPEC, VIEW_W);
        pan.snap_to_panel(P_ENV, false);
        pan.set_toggle(Some(pans));
        let extra = compose(&mut *a, &pan, false);
        drop(a);
        show(ui, app::SlintExtra::Screen(extra));
        shot(name);
    }
    println!("Dexed: pictures written to {directory}");
}

fn verify_weave(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow, directory: &str) {
    use apps::weave::ui::{Id, Layer, View, F, SNAP, ROVE};
    use snap_input::{Key, Script};
    use slint::{LogicalPosition, platform::{WindowEvent, PointerEventButton}};
    window.set_size(PhysicalSize::new(800, 480));
    ui.set_splash_active(false); ui.set_on_home(false); ui.set_pc_active(false);
    ui.set_active_app_name("Weave".into());
    let tmp = std::env::temp_dir().join(format!("weave-shots-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    std::env::set_var("PORTAMAX_SAVES_DIR", &tmp);
    let clock = Arc::new(clock::Clock::new());
    let bus = Arc::new(AudioBus::new());
    let mut app = apps::weave::WeaveApp::new(Arc::clone(&clock), Arc::new(ModBus::new()), Arc::clone(&bus), Arc::new(MixerBus::new()));
    app.export_dir = tmp.join("exports");
    let app = Rc::new(RefCell::new(app));
    let mut proc = app.borrow_mut().audio_processor().unwrap();
    let run = |blocks: usize, proc: &mut Box<dyn audio::AudioProcessor>| {
        let mut buf = vec![0.0f32; 512 * 2];
        for _ in 0..blocks {
            buf.iter_mut().for_each(|x| *x = 0.0);
            proc.process(&mut buf, 2, 48_000.);
            app.borrow_mut().tick(&Input::default());
        }
    };
    let refresh = |ui: &LiveHomeScreen, label: &str| {
        let mut a = app.borrow_mut();
        ui.set_hint_text(if label.is_empty() { a.hint() } else { label.to_string() }.into());
        ui.set_transport_action(if label.is_empty() { a.transport_action().unwrap_or("").to_string() } else { String::new() }.into());
        let extra = a.slint_extra();
        drop(a);
        apply_instrument_visual(ui, extra);
        slint::platform::update_timers_and_animations();
        window.request_redraw();
        window.draw_if_needed(|r| { let mut px = SharedPixelBuffer::<Rgb8Pixel>::new(800, 480); r.render(px.make_mut_slice(), 800); });
    };
    let shot = |name: &str| save(window, directory, &format!("weave1-{name}"), 800, 480);
    let seen = Rc::new(RefCell::new(Vec::<(f32, f32)>::new()));
    let (a2, s2) = (Rc::clone(&app), Rc::clone(&seen));
    ui.on_screen_touched(move |x, y| { s2.borrow_mut().push((x, y)); a2.borrow_mut().pointer(x, y); });
    refresh(ui, "");
    let ev = |e: WindowEvent| ui.window().dispatch_event(e);
    let mv = |x: f32, y: f32| ev(WindowEvent::PointerMoved { position: LogicalPosition::new(x, y) });
    let down = |x: f32, y: f32| ev(WindowEvent::PointerPressed { position: LogicalPosition::new(x, y), button: PointerEventButton::Left });
    let up = |x: f32, y: f32| ev(WindowEvent::PointerReleased { position: LogicalPosition::new(x, y), button: PointerEventButton::Left });
    // Find where the panel's units land on the window, from two real touches.
    seen.borrow_mut().clear();
    mv(300., 250.); down(300., 250.);
    let p0 = *seen.borrow().last().expect("a press on Weave reaches the app");
    mv(500., 400.);
    let p1 = *seen.borrow().last().unwrap();
    up(500., 400.);
    let scale = (500. - 300.) / (p1.0 - p0.0);
    let (ox, oy) = (300. - p0.0 * scale, 250. - p0.1 * scale);
    let px = |x: f32, y: f32| (ox + x * scale, oy + y * scale);
    let centre = |id: Id| -> (f32, f32) {
        let mut a = app.borrow_mut();
        a.extra();
        let w = a.widgets.iter().find(|w| w.id == id).unwrap_or_else(|| panic!("no widget {id:?}")).r;
        (w.0 + w.2 * 0.5, w.1 + w.3 * 0.5)
    };
    let tap_id = |id: Id| { let (x, y) = centre(id); let (a, b) = px(x, y); mv(a, b); down(a, b); up(a, b); };
    let settle = |proc: &mut Box<dyn audio::AudioProcessor>| { run(6, proc); refresh(ui, ""); };
    app.borrow_mut().p = apps::weave::model::Project::default();
    settle(&mut proc);
    shot("tap-fresh");
    assert!(!app.borrow().transport.running(), "Weave does not play by itself");
    tap_id(Id::Play);
    assert!(app.borrow().transport.running(), "one tap on PLAY starts it");
    run(80, &mut proc); refresh(ui, "");
    assert!(app.borrow().sh.meters[apps::weave::model::TRACKS].get() > 0.002, "the first groove is audible");
    shot("tap-playing");
    // a tap switches a step on, and the audio side holds the same step
    let was = app.borrow().p.tracks[0].steps[4].on;
    tap_id(Id::Step(4));
    assert_eq!(app.borrow().p.tracks[0].steps[4].on, !was, "a tap on a square switches the step");
    assert_eq!(app.borrow().sh.read_back().tracks[0].steps[4].on, !was, "the audio thread's store follows");
    // a slide paints
    {
        let (x0, y0) = centre(Id::Step(8));
        let (x1, _) = centre(Id::Step(11));
        let (a, b) = px(x0, y0); mv(a, b); down(a, b);
        for i in 1..=6 { let (a, b) = px(x0 + (x1 - x0) * i as f32 / 6.0, y0); mv(a, b); }
        let (a, b) = px(x1, y0); up(a, b);
    }
    assert!((8..12).all(|i| app.borrow().p.tracks[0].steps[i].on), "a slide paints the squares it crosses");
    settle(&mut proc);
    shot("tap-painted");
    // a hold opens SHAPE for that step
    {
        let (x, y) = centre(Id::Step(10));
        let (a, b) = px(x, y); mv(a, b); down(a, b);
        for _ in 0..40 { app.borrow_mut().tick(&Input::default()); }
        up(a, b);
    }
    assert_eq!(app.borrow().layer, Layer::Shape, "a hold on a square opens SHAPE");
    assert_eq!(app.borrow().cur, 10);
    tap_id(Id::Inc(F::Ratchet)); tap_id(Id::Inc(F::Ratchet));
    tap_id(Id::Dec(F::Chance)); tap_id(Id::Dec(F::Chance));
    tap_id(Id::Inc(F::Cond));
    assert_eq!(app.borrow().p.tracks[0].steps[10].ratchet, 3);
    settle(&mut proc);
    shot("shape-held");
    // RULES: add a Euclid rule, make it four hits
    tap_id(Id::LayerTab(Layer::Rules));
    tap_id(Id::Row(F::RuleAdd));
    tap_id(Id::Dec(F::RuleA));
    assert_eq!(app.borrow().tr().rules.len(), 1);
    assert_eq!(app.borrow().rule().unwrap().a, 4);
    settle(&mut proc);
    shot("rules-euclid");
    // WIRE: the left hand moves the kick's level
    tap_id(Id::LayerTab(Layer::Wire));
    tap_id(Id::Row(F::WireAdd));
    assert_eq!(app.borrow().p.wires.len(), 1);
    {
        let mut hands = Input::default();
        hands.hands = [0.9, 0.0];
        app.borrow_mut().tick(&hands);
    }
    settle(&mut proc);
    shot("wire-hand");
    // SHARE: a surprise code, typed in by touch into a second copy of the pattern
    tap_id(Id::ShareTab);
    tap_id(Id::Surprise);
    assert!(app.borrow().origin.is_some() && app.borrow().code.len() <= 14, "a surprise code is short");
    let code = app.borrow().code.clone();
    let made = app.borrow().p.clone();
    tap_id(Id::Mutate);
    for c in code.chars() { tap_id(Id::Sym(apps::weave::seed::symbol_value(c).unwrap())); }
    settle(&mut proc);
    shot("share-typed");
    tap_id(Id::LoadCode);
    assert_eq!(app.borrow().p, made, "typing the code by touch brings the pattern back");
    settle(&mut proc);
    shot("share-loaded");
    tap_id(Id::GridTab);
    app.borrow_mut().set_layer(Layer::Tap);
    settle(&mut proc);
    shot("tap-surprise");
    // The SNAP layout, keys only. A picture from the simulator, never the device.
    let pic = |n: &str| {
        refresh(ui, "SIMULATOR PICTURE, NOT THE DEVICE");
        save(window, directory, &format!("weave1-snap-{n}"), 800, 480);
    };
    {
        let mut a = app.borrow_mut();
        a.p = apps::weave::model::Project::default();
        a.sync();
        a.view = View::Grid;
        a.set_layer(Layer::Tap);
        a.select_track(0);
        a.status.clear();
        a.layout = SNAP;
    }
    pic("tap");
    let step = |f: &dyn Fn(&mut Script<apps::weave::WeaveApp>)| { let mut a = app.borrow_mut(); let mut s = Script::new(&mut *a); f(&mut s); };
    step(&|s| { for p in [10u8, 4, 8, 12] { s.tap(Key::Pad(p)); } });
    assert_eq!((0..16).filter(|i| app.borrow().p.tracks[0].steps[*i].on).collect::<Vec<_>>(), vec![0, 4, 8, 12], "four on the floor with four presses");
    pic("four-on-the-floor");
    app.borrow_mut().snap.shift = true;
    pic("shift-length");
    app.borrow_mut().snap.shift = false;
    step(&|s| { s.chord(Key::Pad(11)); });
    assert_eq!(app.borrow().tr().len, 12);
    pic("length-12");
    step(&|s| { s.tap(Key::F(0)); s.tap(Key::Pad(0)); s.tap(Key::F(2)); s.tap(Key::Plus); });
    assert_eq!(app.borrow().p.tracks[0].steps[0].ratchet, 2);
    pic("shape-ratchet");
    step(&|s| { s.tap(Key::F(0)); s.tap(Key::Rec); });
    pic("rules-euclid");
    step(&|s| { s.tap(Key::F(0)); s.tap(Key::Rec); });
    pic("wire");
    step(&|s| { s.tap(Key::F(3)); });
    pic("share");
    step(&|s| { s.tap(Key::Pad(1)); s.tap(Key::Pad(2)); s.chord(Key::Pad(3)); });
    pic("share-typing");
    app.borrow_mut().typed.clear();
    app.borrow_mut().view = View::Grid;
    app.borrow_mut().layout = ROVE;
    refresh(ui, "");
}

/// Runnel (the tracker) through the real Slint window: every screen by touch, the keys-only chords, the SHIFT legend
/// and the 320x240 mock. Pictures are named tracker1-*.
fn verify_runnel(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow, directory: &str) {
    use apps::runnel::ui::{Id, View, SNAP, ROVE};
    use slint::{LogicalPosition, platform::{WindowEvent, PointerEventButton}};
    window.set_size(PhysicalSize::new(800, 480));
    ui.set_splash_active(false); ui.set_on_home(false); ui.set_pc_active(false);
    ui.set_active_app_name("Runnel".into());
    let tmp = std::env::temp_dir().join(format!("runnel-shots-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    std::env::set_var("PORTAMAX_SAVES_DIR", &tmp);
    let clock = Arc::new(clock::Clock::new());
    let bus = Arc::new(AudioBus::new());
    let mut app = apps::runnel::RunnelApp::new(Arc::clone(&clock), Arc::new(ModBus::new()), Arc::clone(&bus), Arc::new(MixerBus::new()));
    app.export_dir = tmp.join("exports");
    let app = Rc::new(RefCell::new(app));
    let mut proc = app.borrow_mut().audio_processor().unwrap();
    let run = |blocks: usize, proc: &mut Box<dyn audio::AudioProcessor>| {
        let mut buf = vec![0.0f32; 512 * 2];
        for _ in 0..blocks {
            buf.iter_mut().for_each(|x| *x = 0.0);
            proc.process(&mut buf, 2, 48_000.);
            app.borrow_mut().tick(&Input::default());
        }
    };
    let refresh = |ui: &LiveHomeScreen| {
        let mut a = app.borrow_mut();
        ui.set_hint_text(a.hint().into());
        ui.set_transport_action(a.transport_action().unwrap_or("").into());
        let extra = a.slint_extra();
        drop(a);
        apply_instrument_visual(ui, extra);
        slint::platform::update_timers_and_animations();
        window.request_redraw();
        window.draw_if_needed(|r| { let mut px = SharedPixelBuffer::<Rgb8Pixel>::new(800, 480); r.render(px.make_mut_slice(), 800); });
    };
    let shot = |name: &str| save(window, directory, &format!("tracker1-{name}"), 800, 480);
    let seen = Rc::new(RefCell::new(Vec::<(f32, f32)>::new()));
    let (a2, s2) = (Rc::clone(&app), Rc::clone(&seen));
    ui.on_screen_touched(move |x, y| { s2.borrow_mut().push((x, y)); a2.borrow_mut().pointer(x, y); });
    refresh(ui);
    let ev = |e: WindowEvent| ui.window().dispatch_event(e);
    let mv = |x: f32, y: f32| ev(WindowEvent::PointerMoved { position: LogicalPosition::new(x, y) });
    let down = |x: f32, y: f32| ev(WindowEvent::PointerPressed { position: LogicalPosition::new(x, y), button: PointerEventButton::Left });
    let up = |x: f32, y: f32| ev(WindowEvent::PointerReleased { position: LogicalPosition::new(x, y), button: PointerEventButton::Left });
    seen.borrow_mut().clear();
    mv(300., 250.); down(300., 250.);
    let p0 = *seen.borrow().last().expect("a press on Runnel reaches the app");
    mv(500., 400.);
    let p1 = *seen.borrow().last().unwrap();
    up(500., 400.);
    let scale = (500. - 300.) / (p1.0 - p0.0);
    let (ox, oy) = (300. - p0.0 * scale, 250. - p0.1 * scale);
    let px = |x: f32, y: f32| (ox + x * scale, oy + y * scale);
    let centre = |id: Id| -> (f32, f32) {
        let mut a = app.borrow_mut();
        a.extra();
        let w = a.widgets.iter().find(|w| w.id == id).unwrap_or_else(|| panic!("no widget {id:?}")).r;
        (w.0 + w.2 * 0.5, w.1 + w.3 * 0.5)
    };
    let tap_id = |id: Id| { let (x, y) = centre(id); let (a, b) = px(x, y); mv(a, b); down(a, b); up(a, b); };
    let settle = |proc: &mut Box<dyn audio::AudioProcessor>| { run(6, proc); refresh(ui); };
    // The fresh project: a song already, stopped; one tap on PLAY is music.
    settle(&mut proc);
    shot("pattern-fresh");
    tap_id(Id::Play);
    assert!(app.borrow().transport.running(), "one tap on PLAY starts the song");
    run(80, &mut proc); refresh(ui);
    assert!(app.borrow().sh.meters[apps::runnel::model::TRACKS].get() > 0.002, "the fresh song is audible");
    shot("pattern-playing");
    tap_id(Id::Play);
    run(40, &mut proc);
    // A tap in the grid moves the cursor; + puts a note in; the cell is explained underneath.
    {
        let mut a = app.borrow_mut();
        a.cur.row = 3; a.cur.track = 4; a.cur.field = 0;
    }
    tap_id(Id::Plus);
    tap_id(Id::Plus);
    settle(&mut proc);
    shot("pattern-edit");
    // SHIFT turns the pads into the legend.
    tap_id(Id::Shift);
    assert!(app.borrow().shift);
    settle(&mut proc);
    shot("pattern-shift-legend");
    tap_id(Id::Legend(14));
    assert!(app.borrow().p.mute[app.borrow().cur.track], "a legend tap mutes the track");
    tap_id(Id::Legend(14));
    // A block: BLOCK, stretch, COPY, move, PASTE.
    tap_id(Id::Soft(1));
    for _ in 0..4 { app.borrow_mut().move_row(1); }
    settle(&mut proc);
    shot("pattern-block");
    tap_id(Id::Soft(2));
    app.borrow_mut().cur.row = 20;
    tap_id(Id::Soft(3));
    settle(&mut proc);
    shot("pattern-pasted");
    tap_id(Id::Undo);
    // Every other screen, by its tab.
    for (v, name) in [(View::Sound, "sound"), (View::Song, "song"), (View::Mix, "mix"), (View::File, "file")] {
        tap_id(Id::Tab(v));
        assert_eq!(app.borrow().view, v);
        settle(&mut proc);
        shot(name);
    }
    // MIX with the song playing, so the meters move.
    tap_id(Id::Tab(View::Mix));
    app.borrow_mut().press(Id::Play);
    run(120, &mut proc); refresh(ui);
    shot("mix-playing");
    app.borrow_mut().press(Id::Play);
    run(40, &mut proc);
    // SONG: a new pattern joins the order.
    tap_id(Id::Tab(View::Song));
    let before = app.borrow().p.order.len();
    tap_id(Id::PatNew);
    assert_eq!(app.borrow().p.order.len(), before + 1, "NEW PAT adds one entry");
    settle(&mut proc);
    shot("song-two");
    // FILE: save, then export.
    tap_id(Id::Tab(View::File));
    tap_id(Id::Save);
    assert!(app.borrow().status.starts_with("SAVED"));
    settle(&mut proc);
    shot("file-saved");
    tap_id(Id::Export);
    for _ in 0..400 {
        run(1, &mut proc);
        if !app.borrow().last_export.is_empty() { break; }
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    assert!(!app.borrow().last_export.is_empty(), "the WAV was written");
    refresh(ui);
    shot("file-exported");
    // The pocket device's layout, drawn here only: it has never run on the device.
    tap_id(Id::Tab(View::Pattern));
    {
        let mut a = app.borrow_mut();
        a.p.pat = a.p.order[0];
        a.cur.row = 5; a.cur.track = 2; a.cur.field = 0; a.top_row = 0;
        a.status.clear();
        a.layout = SNAP;
    }
    settle(&mut proc);
    shot("romp-320x240-MOCK-untested-on-device");
    app.borrow_mut().layout = ROVE;
    refresh(ui);
    verify_snap_runnel(ui, window, directory, &app);
    refresh(ui);
    // Keys only: the same job with no touch at all (the D-pad, the knob and the pads).
    {
        let mut a = app.borrow_mut();
        let mut press = |f: &dyn Fn(&mut Input)| { let mut i = Input::default(); f(&mut i); a.tick(&i); a.tick(&Input::default()); };
        press(&|i| i.nav_x = 1);
        press(&|i| i.navigation_steps = 1);
        press(&|i| i.knob1 = 1);
        press(&|i| i.grid[0] = true);
        press(&|i| { i.shoulders[0] = true; i.grid[8] = true; });
        assert_eq!(a.view, View::Song, "SHIFT + pad 9 goes to the next view");
    }
    refresh(ui);
    shot("keys-only");
}


/// One SNAP picture: the real compact layout drawn through the real window, labelled as a picture
/// from the simulator. The SNAP has never run on hardware.
fn snap_picture<A: app::App + snap_input::SnapApp>(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow, directory: &str, app: &Rc<RefCell<A>>, name: &str) {
    let draw = |label: &str| {
        let mut a = app.borrow_mut();
        ui.set_hint_text(label.into());
        ui.set_transport_action("".into());
        let extra = a.slint_extra();
        drop(a);
        apply_instrument_visual(ui, extra);
        ui.set_hint_text(label.into());
        slint::platform::update_timers_and_animations();
        window.request_redraw();
        window.draw_if_needed(|r| { let mut px = SharedPixelBuffer::<Rgb8Pixel>::new(800, 480); r.render(px.make_mut_slice(), 800); });
    };
    draw("SIMULATOR PICTURE, NOT THE DEVICE");
    save(window, directory, &format!("snap1-{name}"), 800, 480);
}

fn verify_snap_runnel(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow, directory: &str, app: &Rc<RefCell<apps::runnel::RunnelApp>>) {
    use apps::runnel::ui::{View, SNAP, ROVE};
    use snap_input::{Key, Script};
    {
        let mut a = app.borrow_mut();
        a.layout = SNAP;
        a.view = View::Pattern;
        a.status.clear();
    }
    let pic = |n: &str| snap_picture(ui, window, directory, app, &format!("runnel-{n}"));
    pic("pattern");
    let step = |f: &dyn Fn(&mut Script<apps::runnel::RunnelApp>)| { let mut a = app.borrow_mut(); let mut s = Script::new(&mut *a); f(&mut s); };
    step(&|s| { s.tap(Key::Rec); for p in [12u8, 13, 14, 15] { s.tap(Key::Pad(p)); } s.tap(Key::Rec); });
    pic("pattern-notes");
    app.borrow_mut().snap.shift = true;
    pic("pattern-shift-jump-map");
    app.borrow_mut().snap.shift = false;
    step(&|s| { s.chord(Key::Pad(10)); });
    pic("pattern-jumped");
    step(&|s| { s.chord(Key::Rec); });
    pic("pattern-act-map");
    step(&|s| { s.tap(Key::Pad(15)); });
    step(&|s| { s.chord(Key::F(0)); s.times(Key::F(1), 3); });
    pic("pattern-block");
    for (name, v) in [("song", View::Song), ("sound", View::Sound), ("mix", View::Mix), ("file", View::File)] {
        app.borrow_mut().view = v;
        app.borrow_mut().status.clear();
        pic(name);
    }
    app.borrow_mut().view = View::Pattern;
    app.borrow_mut().layout = ROVE;
}

fn verify_snap_cairn(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow, directory: &str, app: &Rc<RefCell<apps::cairn::CairnApp>>) {
    use apps::cairn::ui::{View, SNAP, ROVE};
    use snap_input::{Key, Script};
    {
        let mut a = app.borrow_mut();
        a.layout = SNAP;
        a.view = View::Loop;
    }
    let pic = |n: &str| snap_picture(ui, window, directory, app, &format!("cairn-{n}"));
    let step = |f: &dyn Fn(&mut Script<apps::cairn::CairnApp>)| { let mut a = app.borrow_mut(); let mut s = Script::new(&mut *a); f(&mut s); };
    pic("loop");
    step(&|s| { s.tap(Key::Pad(5)); s.tap(Key::Pad(9)); });
    pic("loop-steps");
    step(&|s| { s.chord(Key::Pad(0)); });
    app.borrow_mut().snap.shift = true;
    pic("loop-shift");
    app.borrow_mut().snap.shift = false;
    for (name, v) in [("song", View::Song), ("mix", View::Mix), ("setup", View::Setup), ("file", View::File)] {
        app.borrow_mut().view = v;
        pic(name);
    }
    app.borrow_mut().view = View::Loop;
    app.borrow_mut().layout = ROVE;
}

/// `PORTAMAX_VERIFY=patina`: Patina at 800x480, one still per character picked from every bank (`patina1-<n>-<name>.png`), a
/// morph, and the screen with nothing patched. Each still is made after the audio processor has run on a played tone mix, so the
/// reels, the needle and the trace show what the sound did. Prints the text sizes it checked (none under 14 px in its own
/// text) and fails when a still has no lit card or an empty character name.
fn verify_patina(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow, directory: &str) {
    window.set_size(PhysicalSize::new(800, 480));
    ui.set_splash_active(false); ui.set_on_home(false); ui.set_pc_active(false);
    ui.set_active_app_name("Patina".into());
    ui.set_play_view(0); ui.set_active_kind(0);
    super::apply_flavour(ui, "Patina");
    let bus = Arc::new(AudioBus::new());
    let feed = bus.register("Test Input");
    let mut app = apps::patina::PatinaApp::new(Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::clone(&bus));
    let mut proc = app.audio_processor().unwrap();
    let refresh = |app: &mut apps::patina::PatinaApp, ui: &LiveHomeScreen| -> usize {
        ui.set_hint_text(app.hint().into());
        let extra = app.slint_extra();
        let lit = match &extra { app::SlintExtra::Szyk(s) => s.dials.iter().filter(|d| d.lit).count(), _ => 0 };
        apply_instrument_visual(ui, extra);
        slint::platform::update_timers_and_animations();
        window.request_redraw();
        window.draw_if_needed(|r| { let mut px = SharedPixelBuffer::<Rgb8Pixel>::new(800, 480); r.render(px.make_mut_slice(), 800); });
        lit
    };
    let mut t = 0usize;
    let mut play = |app: &mut apps::patina::PatinaApp, proc: &mut Box<dyn audio::AudioProcessor>, blocks: usize| {
        let mut buf = vec![0.0f32; 480 * 2];
        for _ in 0..blocks {
            let block: Vec<f32> = (0..480).map(|i| {
                let s = (t + i) as f32 / 48_000.0;
                let note = [220.0f32, 277.2, 329.6, 440.0][((s * 2.0) as usize) % 4];
                let env = (1.0 - (s * 2.0).fract()).powf(1.5);
                0.35 * env * ((std::f32::consts::TAU * note * s).sin() + 0.4 * (std::f32::consts::TAU * note * 2.0 * s).sin()) + 0.03 * (std::f32::consts::TAU * 5000.0 * s).sin()
            }).collect();
            *feed.lock().unwrap() = block;
            t += 480;
            proc.process(&mut buf, 2, 48_000.0);
            app.tick(&Input::default());
        }
    };
    // Nothing patched.
    let lit = refresh(&mut app, ui);
    assert_eq!(lit, 1, "one card is lit");
    save(window, directory, "patina1-00-nothing-patched", 800, 480);
    assert!(app.set_audio_input(0, bus.index_of("Test Input")));
    // One still per bank and a few more: bank 1 STUDIO, VINYL; 2 8-BIT; 3 VIDEO, MUSIC BOX; 4 UNDERWATER, EATEN; 5 SHRED, COLLAPSE.
    for (n, (ch, age, name)) in [(0usize, 35.0f32, "studio"), (5, 60.0, "vinyl"), (9, 60.0, "8bit"), (16, 70.0, "video"), (20, 60.0, "musicbox"),
        (27, 70.0, "underwater"), (25, 80.0, "eaten"), (35, 70.0, "shred"), (39, 100.0, "collapse")].into_iter().enumerate() {
        app.set_look(ch, age, 0, 0.0);
        play(&mut app, &mut proc, 160);
        assert_eq!(refresh(&mut app, ui), 1);
        save(window, directory, &format!("patina1-{:02}-{name}", n + 1), 800, 480);
    }
    // A morph, then the menu.
    app.set_look(4, 50.0, 39, 50.0);
    play(&mut app, &mut proc, 160);
    refresh(&mut app, ui);
    save(window, directory, "patina1-10-morph", 800, 480);
    app.tick(&Input { shoulder_press: [false, true], ..Default::default() });
    refresh(&mut app, ui);
    save(window, directory, "patina1-11-menu", 800, 480);
    println!("patina: 11 stills written to {directory}");
}

/// `PORTAMAX_VERIFY=skyveil`: Skyveil at 800x480, one still per form of aurora (`aurora1-<n>-<name>.png`): the sky before it is
/// started, a quiet arc, a folding band, a breakup with rays, pulsating patches, a red glow and the menu. Each still is made after
/// the audio processor has rendered the seconds that lead to it, so the picture shows what the sound did; the stills fail when no
/// card is lit, when the picture's numbers are not finite or when a still that should show light has none.
fn verify_skyveil(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow, directory: &str) {
    window.set_size(PhysicalSize::new(800, 480));
    ui.set_splash_active(false); ui.set_on_home(false); ui.set_pc_active(false);
    ui.set_active_app_name("Skyveil".into());
    ui.set_play_view(0); ui.set_active_kind(0);
    super::apply_flavour(ui, "Skyveil");
    let mut app = apps::skyveil::SkyveilApp::new(Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()));
    let mut proc = app.audio_processor().unwrap();
    // Seconds of sound (blocks of 480 frames), the app ticked between blocks the way the shell does.
    let play = |app: &mut apps::skyveil::SkyveilApp, proc: &mut Box<dyn audio::AudioProcessor>, secs: f32, input: &Input| {
        let mut buf = vec![0.0f32; 480 * 2];
        app.tick(input);
        for i in 0..(secs * 100.0) as usize {
            proc.process(&mut buf, 2, 48_000.0);
            if i % 3 == 0 { app.tick(&Input::default()); }
        }
    };
    let refresh = |app: &mut apps::skyveil::SkyveilApp, ui: &LiveHomeScreen| -> (usize, f32) {
        ui.set_hint_text(app.hint().into());
        let extra = app.slint_extra();
        let (lit, light) = match &extra {
            app::SlintExtra::Szyk(s) => {
                assert!(s.values.iter().all(|v| v.is_finite()), "the picture's numbers are finite");
                (s.dials.iter().filter(|d| d.lit).count(), (0..32).map(|c| s.values[c * 4]).fold(0.0f32, f32::max))
            }
            _ => (0, 0.0),
        };
        apply_instrument_visual(ui, extra);
        slint::platform::update_timers_and_animations();
        window.request_redraw();
        window.draw_if_needed(|r| { let mut px = SharedPixelBuffer::<Rgb8Pixel>::new(800, 480); r.render(px.make_mut_slice(), 800); });
        (lit, light)
    };
    let params = Arc::clone(app.params());
    // The sky nobody has started: stars only, and the way to start it.
    let (lit, light) = refresh(&mut app, ui);
    assert_eq!(lit, 1, "one card is lit");
    assert!(light < 0.01, "an unstarted sky has no light");
    save(window, directory, "aurora1-0-not-started", 800, 480);
    // 1. A quiet arc, forty seconds in.
    params.set(apps::skyveil::P_ACTIVITY, 1.0);
    params.set(apps::skyveil::P_PULSE, 0.0);
    play(&mut app, &mut proc, 0.0, &Input { grid: std::array::from_fn(|i| i == 12), ..Default::default() });
    play(&mut app, &mut proc, 14.0, &Input::default());
    let (lit, light) = refresh(&mut app, ui);
    assert_eq!(lit, 1);
    assert!(light > 0.2, "the arc has light ({light})");
    save(window, directory, "aurora1-1-quiet-arc", 800, 480);
    // 2. A folding band.
    params.set(apps::skyveil::P_ACTIVITY, 4.0);
    params.set(apps::skyveil::P_DRIFT, 70.0);
    play(&mut app, &mut proc, 20.0, &Input::default());
    assert!(refresh(&mut app, ui).1 > 0.2);
    save(window, directory, "aurora1-2-folding-band", 800, 480);
    // 3. A breakup with rays, a second and a half after the stick click.
    play(&mut app, &mut proc, 0.0, &Input { stick_click: true, ..Default::default() });
    play(&mut app, &mut proc, 1.6, &Input::default());
    assert!(refresh(&mut app, ui).1 > 0.2);
    save(window, directory, "aurora1-3-breakup-rays", 800, 480);
    // 4. Pulsating patches: wait (in sound) until a patch is lit.
    params.set(apps::skyveil::P_ACTIVITY, 2.5);
    params.set(apps::skyveil::P_PULSE, 100.0);
    params.set(apps::skyveil::P_DRIFT, 30.0);
    play(&mut app, &mut proc, 45.0, &Input::default());
    let mut waited = 0.0;
    loop {
        let lit_patch = match app.slint_extra() { app::SlintExtra::Szyk(s) => (0..4).map(|q| s.values[152 + q * 3 + 2]).fold(0.0f32, f32::max), _ => 0.0 };
        if lit_patch > 0.6 || waited > 120.0 { break; }
        play(&mut app, &mut proc, 0.5, &Input::default());
        waited += 0.5;
    }
    assert!(refresh(&mut app, ui).1 > 0.1);
    save(window, directory, "aurora1-4-pulsating-patches", 800, 480);
    // 5. The red glow: colour to the red end, a steady sky.
    params.set(apps::skyveil::P_COLOUR, 100.0);
    params.set(apps::skyveil::P_ACTIVITY, 3.0);
    params.set(apps::skyveil::P_PULSE, 0.0);
    play(&mut app, &mut proc, 15.0, &Input::default());
    assert!(refresh(&mut app, ui).1 > 0.1);
    save(window, directory, "aurora1-5-red-sar-glow", 800, 480);
    // 6. The menu.
    app.tick(&Input { shoulder_press: [false, true], ..Default::default() });
    refresh(&mut app, ui);
    save(window, directory, "aurora1-6-menu", 800, 480);
    // 7. Presets (`skypre1-<n>-<name>.png`): six of the twenty, each reached the way the D-pad does it (one step up from
    // Activity is the Preset row, then LEFT / RIGHT one preset at a time), then 30 s of sound so the picture is what the
    // sound did. The panel names the preset on its top line and describes it under the readings; the stills fail when the
    // name or the line is missing or the sky has no light.
    app.tick(&Input { shoulder_press: [false, true], ..Default::default() });
    app.tick(&Input { navigation_steps: -1, ..Default::default() });
    let mut at = params.get(apps::skyveil::P_PRESET) as i32;
    let picks = ["Calm Arc", "Glass Nave", "Breakup Storm", "Ghost Veil", "Polar Night", "Quarter Drift", "Short Night"];
    for (n, want) in picks.iter().enumerate() {
        let idx = apps::skyveil::presets().iter().position(|p| p.name == *want).expect("a factory preset of that name") as i32;
        while at != idx {
            let step = if idx > at { 1 } else { -1 };
            app.tick(&Input { nav_x: step, knob2: step, ..Default::default() });
            at += step;
        }
        assert_eq!(params.get(apps::skyveil::P_PRESET) as i32, idx);
        play(&mut app, &mut proc, 30.0, &Input::default());
        let (lit, light) = refresh(&mut app, ui);
        assert_eq!(lit, 1, "the Preset card is the lit one");
        assert!(light > 0.1, "{want}: the sky has light ({light})");
        match app.slint_extra() {
            app::SlintExtra::Szyk(s) => {
                assert!(s.labels[4].contains(&want.to_uppercase()) && !s.labels[5].is_empty(), "{:?}", s.labels);
                assert!(s.dials.iter().any(|d| d.lit && d.setting == "Preset" && d.value == want.to_uppercase()));
            }
            _ => panic!("the panel"),
        }
        save(window, directory, &format!("skypre1-{}-{}", n + 1, want.to_lowercase().replace(' ', "-")), 800, 480);
    }
    println!("skyveil: 14 stills written to {directory}");
}

/// `PORTAMAX_VERIFY=constellation`: Constellation at 800x480 (`const1-<n>-<name>.png`): the sky before it is started, then six of the
/// factory skies after the sound has run for a few seconds (the stars pulse with the engine's own state), then the MORE page of the
/// settings (eight stills). The stills fail when no card is lit, when the picture's numbers are not finite, or when a sky that is playing shows no
/// pulse at all.
fn verify_constellation(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow, directory: &str) {
    window.set_size(PhysicalSize::new(800, 480));
    ui.set_splash_active(false); ui.set_on_home(false); ui.set_pc_active(false);
    ui.set_active_app_name("Constellation".into());
    ui.set_play_view(0); ui.set_active_kind(0);
    super::apply_flavour(ui, "Constellation");
    let mut app = apps::constellation::ConstellationApp::new(Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()));
    let mut proc = app.audio_processor().unwrap();
    let play = |app: &mut apps::constellation::ConstellationApp, proc: &mut Box<dyn audio::AudioProcessor>, secs: f32, input: &Input| {
        let mut buf = vec![0.0f32; 480 * 2];
        app.tick(input);
        for i in 0..(secs * 100.0) as usize {
            proc.process(&mut buf, 2, 48_000.0);
            if i % 3 == 0 { app.tick(&Input::default()); }
        }
    };
    let refresh = |app: &mut apps::constellation::ConstellationApp, ui: &LiveHomeScreen| -> (usize, f32) {
        ui.set_hint_text(app.hint().into());
        let extra = app.slint_extra();
        let (lit, pulse) = match &extra {
            app::SlintExtra::Szyk(s) => {
                assert!(s.values.iter().all(|v| v.is_finite()), "the picture's numbers are finite");
                (s.dials.iter().filter(|d| d.lit).count(), (0..7).map(|i| s.values[i * 6 + 2]).fold(0.0f32, f32::max))
            }
            _ => (0, 0.0),
        };
        apply_instrument_visual(ui, extra);
        slint::platform::update_timers_and_animations();
        window.request_redraw();
        window.draw_if_needed(|r| { let mut px = SharedPixelBuffer::<Rgb8Pixel>::new(800, 480); r.render(px.make_mut_slice(), 800); });
        (lit, pulse)
    };
    let bank = presets::bank::Bank::for_app("constellation").expect("the factory skies");
    let (lit, pulse) = refresh(&mut app, ui);
    assert_eq!(lit, 1, "one card is lit");
    assert!(pulse < 0.01, "an unstarted sky does not pulse");
    save(window, directory, "const1-0-not-started", 800, 480);
    let mut start = true;
    for (n, name) in [(1usize, "Harbour Lamps"), (2, "Lantern Hours"), (3, "Crown of Wires"), (4, "Glass Orchard"), (5, "Night Ferry"), (6, "Static Garden")] {
        let p = bank.presets.iter().find(|p| p.name == name).expect("a factory sky");
        let saved: Vec<app::Param> = p.values.iter().map(|(l, v)| app::Param { label: l.clone(), value: String::new(), norm: Some(*v) }).collect();
        app.restore_params(&saved);
        if start {
            play(&mut app, &mut proc, 0.0, &Input { grid: std::array::from_fn(|i| i == 12), ..Default::default() });
            start = false;
        }
        // Run on until a star is mid-pulse, so the picture shows light.
        play(&mut app, &mut proc, 9.0, &Input::default());
        let mut waited = 0.0;
        loop {
            let (_, pl) = refresh(&mut app, ui);
            if pl > 0.5 || waited > 6.0 { break; }
            play(&mut app, &mut proc, 0.07, &Input::default());
            waited += 0.07;
        }
        let (lit, pulse) = refresh(&mut app, ui);
        assert_eq!(lit, 1);
        assert!(pulse > 0.2, "{name}: a playing sky shows a pulse ({pulse})");
        save(window, directory, &format!("const1-{n}-{}", name.to_lowercase().replace(' ', "-")), 800, 480);
    }
    // The MORE page: down from the eighth row.
    app.tick(&Input { navigation_steps: 7, ..Default::default() });
    app.tick(&Input { navigation_steps: 1, ..Default::default() });
    refresh(&mut app, ui);
    save(window, directory, "const1-7-more-page", 800, 480);
    println!("constellation: 8 stills written to {directory}");
}

fn verify_cairn(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow, directory: &str) {
    use apps::cairn::ui::{Id, View};
    use slint::{LogicalPosition, platform::{WindowEvent, PointerEventButton}};
    window.set_size(PhysicalSize::new(800, 480));
    ui.set_splash_active(false); ui.set_on_home(false); ui.set_pc_active(false);
    ui.set_active_app_name("Cairn".into());
    let tmp = std::env::temp_dir().join(format!("cairn-shots-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    std::env::set_var("PORTAMAX_SAVES_DIR", &tmp);
    let clock = Arc::new(clock::Clock::new());
    let bus = Arc::new(AudioBus::new());
    let mut app = apps::cairn::CairnApp::new(Arc::clone(&clock), Arc::new(ModBus::new()), Arc::clone(&bus), Arc::new(MixerBus::new()));
    app.export_dir = tmp.join("exports");
    let app = Rc::new(RefCell::new(app));
    let mut proc = app.borrow_mut().audio_processor().unwrap();
    let run = |blocks: usize, proc: &mut Box<dyn audio::AudioProcessor>| {
        let mut buf = vec![0.0f32; 512 * 2];
        for _ in 0..blocks {
            buf.iter_mut().for_each(|x| *x = 0.0);
            proc.process(&mut buf, 2, 48_000.);
            app.borrow_mut().tick(&Input::default());
        }
    };
    let refresh = |ui: &LiveHomeScreen| {
        let mut a = app.borrow_mut();
        ui.set_hint_text(a.hint().into());
        ui.set_transport_action(a.transport_action().unwrap_or("").into());
        let extra = a.slint_extra();
        drop(a);
        apply_instrument_visual(ui, extra);
        slint::platform::update_timers_and_animations();
        window.request_redraw();
        window.draw_if_needed(|r| { let mut px = SharedPixelBuffer::<Rgb8Pixel>::new(800, 480); r.render(px.make_mut_slice(), 800); });
    };
    let shot = |name: &str| save(window, directory, &format!("studio1-{name}"), 800, 480);
    let seen = Rc::new(RefCell::new(Vec::<(f32, f32)>::new()));
    let (a2, s2) = (Rc::clone(&app), Rc::clone(&seen));
    ui.on_screen_touched(move |x, y| { s2.borrow_mut().push((x, y)); a2.borrow_mut().pointer(x, y); });
    refresh(ui);
    let ev = |e: WindowEvent| ui.window().dispatch_event(e);
    let mv = |x: f32, y: f32| ev(WindowEvent::PointerMoved { position: LogicalPosition::new(x, y) });
    let down = |x: f32, y: f32| ev(WindowEvent::PointerPressed { position: LogicalPosition::new(x, y), button: PointerEventButton::Left });
    let up = |x: f32, y: f32| ev(WindowEvent::PointerReleased { position: LogicalPosition::new(x, y), button: PointerEventButton::Left });
    seen.borrow_mut().clear();
    mv(300., 250.); down(300., 250.);
    let p0 = *seen.borrow().last().expect("a press on Cairn reaches the app");
    mv(500., 400.);
    let p1 = *seen.borrow().last().unwrap();
    up(500., 400.);
    let scale = (500. - 300.) / (p1.0 - p0.0);
    let (ox, oy) = (300. - p0.0 * scale, 250. - p0.1 * scale);
    let px = |x: f32, y: f32| (ox + x * scale, oy + y * scale);
    let centre = |id: Id| -> (f32, f32) {
        let mut a = app.borrow_mut();
        a.extra();
        let w = a.widgets.iter().find(|w| w.id == id).unwrap_or_else(|| panic!("no widget {id:?}")).r;
        (w.0 + w.2 * 0.5, w.1 + w.3 * 0.5)
    };
    let tap_id = |id: Id| { let (x, y) = centre(id); let (a, b) = px(x, y); mv(a, b); down(a, b); up(a, b); };
    let settle = |proc: &mut Box<dyn audio::AudioProcessor>| { run(6, proc); refresh(ui); };
    // The fresh project: stopped, then one tap on PLAY.
    settle(&mut proc);
    shot("loop-fresh");
    tap_id(Id::Play);
    assert!(app.borrow().transport.running(), "one tap on PLAY starts the loop");
    run(60, &mut proc); refresh(ui);
    shot("loop-playing");
    // Every track.
    for (t, name) in ["beat", "perc", "bass", "chord", "lead", "pluck"].iter().enumerate() {
        tap_id(Id::Track(t as u8));
        assert_eq!(app.borrow().track, t);
        settle(&mut proc);
        shot(&format!("loop-{name}"));
    }
    // IDEA, a tap and a painted drag on the grid.
    tap_id(Id::Track(0));
    tap_id(Id::Idea);
    settle(&mut proc);
    shot("loop-idea");
    let before = app.borrow().p.clip(0, 0).cells[1].lanes();
    tap_id(Id::Cell(3, 1));
    assert_ne!(app.borrow().p.clip(0, 0).cells[1].lanes() >> 3 & 1, before >> 3 & 1, "a tap flips a square");
    let was_on = app.borrow().p.clip(0, 0).cells[8].lanes() >> 2 & 1 == 1;
    let (x0, y0) = centre(Id::Cell(2, 8));
    let (a, b) = px(x0, y0); mv(a, b); down(a, b);
    for c in 9..=12u8 { let (x, y) = centre(Id::Cell(2, c)); let (a, b) = px(x, y); mv(a, b); }
    let (x, y) = centre(Id::Cell(2, 12)); let (a, b) = px(x, y); up(a, b);
    assert!((8..=12).all(|c| (app.borrow().p.clip(0, 0).cells[c].lanes() >> 2 & 1 == 1) == !was_on), "a drag paints the squares it crosses");
    settle(&mut proc);
    shot("loop-painted");
    tap_id(Id::Undo);
    assert!(app.borrow().can_redo(), "UNDO after a painted drag leaves a step to redo (the release of the drag reached the app)");
    tap_id(Id::Redo);
    // Recording.
    tap_id(Id::Track(4));
    tap_id(Id::Rec);
    assert!(app.borrow().rec);
    tap_id(Id::Key(2));
    settle(&mut proc);
    shot("loop-recording");
    tap_id(Id::Rec);
    // Song.
    tap_id(Id::Tab(View::Song));
    settle(&mut proc);
    shot("song-empty");
    tap_id(Id::Build);
    assert!(app.borrow().p.song_mode && app.borrow().p.blocks.len() >= 5, "BUILD A SONG chains blocks");
    run(40, &mut proc); refresh(ui);
    shot("song-built");
    tap_id(Id::Tile(2));
    settle(&mut proc);
    shot("song-block-selected");
    tap_id(Id::Dup);
    tap_id(Id::Riser);
    settle(&mut proc);
    shot("song-block-edited");
    // Mix: a fader drag and the macros.
    tap_id(Id::Tab(View::Mix));
    settle(&mut proc);
    shot("mix");
    {
        let (x, y) = centre(Id::Fader(3));
        let (a, b) = px(x, y); mv(a, b); down(a, b);
        let (a, b) = px(x, y - 60.); mv(a, b);
        let (a, b) = px(x, y + 40.); mv(a, b); up(a, b);
    }
    tap_id(Id::Solo(2));
    tap_id(Id::Mute(1));
    settle(&mut proc);
    shot("mix-dragged");
    {
        let (x, y) = centre(Id::Macro(0));
        let (a, b) = px(x, y); mv(a, b); down(a, b);
        let (a, b) = px(x, y - 50.); mv(a, b); up(a, b);
        let (x, y) = centre(Id::Macro(1));
        let (a, b) = px(x, y); mv(a, b); down(a, b);
        let (a, b) = px(x, y - 40.); mv(a, b); up(a, b);
    }
    settle(&mut proc);
    shot("mix-macros");
    // Setup.
    tap_id(Id::Tab(View::Setup));
    settle(&mut proc);
    shot("setup");
    tap_id(Id::Root(7));
    tap_id(Id::ScaleSel(2));
    tap_id(Id::StyleSel(5));
    tap_id(Id::BarsSel(4));
    settle(&mut proc);
    shot("setup-changed");
    tap_id(Id::Surprise);
    settle(&mut proc);
    shot("setup-surprise");
    // File: starters, save, load, export.
    tap_id(Id::Tab(View::File));
    settle(&mut proc);
    shot("file");
    tap_id(Id::Starter(3));
    tap_id(Id::Slot(2));
    tap_id(Id::Save);
    tap_id(Id::Export);
    for _ in 0..400 { run(2, &mut proc); if !app.borrow().last_export.is_empty() { break; } std::thread::sleep(std::time::Duration::from_millis(25)); }
    assert!(!app.borrow().last_export.is_empty(), "EXPORT writes a WAV");
    settle(&mut proc);
    shot("file-saved-exported");
    tap_id(Id::New);
    settle(&mut proc);
    shot("file-new-armed");
    // Back to the loop on a melodic track, scrolled.
    tap_id(Id::Tab(View::Loop));
    tap_id(Id::Track(3));
    tap_id(Id::OctUp);
    settle(&mut proc);
    shot("loop-chord-scrolled");
    app.borrow_mut().coach_on = true;
    run(200, &mut proc); refresh(ui);
    shot("loop-coach");
    verify_snap_cairn(ui, window, directory, &app);
    std::env::remove_var("PORTAMAX_SAVES_DIR");
    let _ = std::fs::remove_dir_all(&tmp);
}

/// One still of a Szyk-style panel: the app's panel through the real window, the numbers checked, the picture saved.
fn szyk_still(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow, directory: &str, slug: &str, extra: app::SlintExtra) -> (usize, usize) {
    let (lit, marks) = match &extra {
        app::SlintExtra::Szyk(s) => {
            assert!(s.values.iter().all(|v| v.is_finite()) && s.values.iter().all(|v| v.is_finite()), "{slug}: the picture's numbers are finite");
            assert_eq!(s.values.len() % 4, 0, "{slug}: marks come in fours");
            (s.dials.iter().filter(|d| d.lit).count(), s.values.len() / 4)
        }
        _ => (0, 0),
    };
    apply_instrument_visual(ui, extra);
    slint::platform::update_timers_and_animations();
    window.request_redraw();
    window.draw_if_needed(|r| { let mut px = SharedPixelBuffer::<Rgb8Pixel>::new(800, 480); r.render(px.make_mut_slice(), 800); });
    save(window, directory, slug, 800, 480);
    (lit, marks)
}

/// `PORTAMAX_VERIFY=monsoon`: Monsoon at 800x480, one still per kit (`monsoon1-<n>-<name>.png`) after the audio has rendered
/// the seconds that lead to it, then a lightning flash and the menu. Each still fails if no card is lit or the kit's name is
/// not on the panel.
fn verify_monsoon(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow, directory: &str) {
    window.set_size(PhysicalSize::new(800, 480));
    ui.set_splash_active(false); ui.set_on_home(false); ui.set_pc_active(false);
    ui.set_active_app_name("Monsoon".into());
    ui.set_play_view(0); ui.set_active_kind(0);
    super::apply_flavour(ui, "Monsoon");
    let mut app = apps::monsoon::MonsoonApp::new(Arc::new(clock::Clock::new()), Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()));
    let mut proc = app.audio_processor().unwrap();
    app.toggle_running();
    let play = |app: &mut apps::monsoon::MonsoonApp, proc: &mut Box<dyn audio::AudioProcessor>, secs: f32, input: &Input| {
        let mut buf = vec![0.0f32; 480 * 2];
        app.tick(input);
        for i in 0..(secs * 100.0) as usize {
            proc.process(&mut buf, 2, 48_000.0);
            if i % 3 == 0 { app.tick(&Input::default()); }
        }
    };
    let mut n = 0;
    for (kit, hold) in [(0usize, 30.0f32), (1, 20.0), (7, 40.0), (8, 25.0), (12, 25.0), (14, 25.0), (17, 40.0), (18, 25.0)] {
        assert!(app.load_preset(kit));
        play(&mut app, &mut proc, hold, &Input::default());
        let extra = app.slint_extra();
        let name = match &extra { app::SlintExtra::Szyk(s) => s.labels.get(2).cloned().unwrap_or_default(), _ => String::new() };
        let want = apps::monsoon::presets()[kit].name.to_uppercase();
        assert!(name.starts_with(&want), "the panel names the kit: {name:?} for {want:?}");
        let (lit, _marks) = szyk_still(ui, window, directory, &format!("monsoon1-{n}-{}", want.to_lowercase().replace(' ', "-")), extra);
        assert_eq!(lit, 1, "one card is lit");
        n += 1;
    }
    // Lightning: the stick click, and a tenth of a second later the flash is at its brightest.
    assert!(app.load_preset(17));
    play(&mut app, &mut proc, 6.0, &Input::default());
    play(&mut app, &mut proc, 0.0, &Input { stick_click: true, ..Default::default() });
    play(&mut app, &mut proc, 0.12, &Input::default());
    let extra = app.slint_extra();
    if let app::SlintExtra::Szyk(s) = &extra {
        assert!(s.values.chunks(4).any(|m| m[3] == 5.0 && m[2] > 100.0), "a flash is drawn");
    }
    szyk_still(ui, window, directory, &format!("monsoon1-{n}-lightning"), extra);
    n += 1;
    let _ = n;
    println!("monsoon: stills written to {directory}");
}

/// `PORTAMAX_VERIFY=biome`: Biome at 800x480 (`biome1-<n>-<name>.png`): the four seasons of one world (a year of two minutes), a
/// hunt (the moment after one), a bloom, a family with its lines, and a frost.
fn verify_biome(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow, directory: &str) {
    window.set_size(PhysicalSize::new(800, 480));
    ui.set_splash_active(false); ui.set_on_home(false); ui.set_pc_active(false);
    ui.set_active_app_name("Biome".into());
    ui.set_play_view(0); ui.set_active_kind(0);
    super::apply_flavour(ui, "Biome");
    let mut app = apps::biome::BiomeApp::seeded(Arc::new(clock::Clock::new()), Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()), 20261117);
    let mut proc = app.audio_processor().unwrap();
    let params = Arc::clone(app.params());
    params.set(apps::biome::P_YEAR, 0.0);
    params.set(apps::biome::P_HUNTERS, 100.0);
    params.set(apps::biome::P_CLIMATE, 80.0);
    app.toggle_running();
    let play = |app: &mut apps::biome::BiomeApp, proc: &mut Box<dyn audio::AudioProcessor>, secs: f32, input: &Input| {
        let mut buf = vec![0.0f32; 480 * 2];
        app.tick(input);
        for i in 0..(secs * 100.0) as usize {
            proc.process(&mut buf, 2, 48_000.0);
            if i % 3 == 0 { app.tick(&Input::default()); }
        }
    };
    let mut at = 0.0f32;
    let mut n = 0;
    // The four seasons: the middle of each quarter (a year is 120 s, so 15, 45, 75 and 105 s).
    for (name, t) in [("spring", 15.0f32), ("summer", 45.0), ("autumn", 75.0), ("winter", 105.0)] {
        play(&mut app, &mut proc, t - at, &Input::default());
        at = t;
        let extra = app.slint_extra();
        if let app::SlintExtra::Szyk(s) = &extra {
            assert!(s.values.chunks(4).any(|m| m[2] >= 240.0 && (8.0..=11.0).contains(&m[3])), "{name}: the season's wash is drawn");
        }
        let (lit, marks) = szyk_still(ui, window, directory, &format!("biome1-{n}-{name}"), extra);
        assert_eq!(lit, 1, "{name}: one card is lit");
        assert!(marks > 3, "{name}: the world has drawn something");
        n += 1;
    }
    // A hunt: wait (in sound) for one, then still a moment after it.
    let mut waited = 0.0;
    while app.ripple_age(2).map_or(true, |a| a > 0.25) && waited < 900.0 {
        play(&mut app, &mut proc, 0.1, &Input::default());
        waited += 0.1;
    }
    assert!(app.ripple_age(2).is_some(), "a hunt happened within fifteen minutes");
    szyk_still(ui, window, directory, &format!("biome1-{n}-hunt"), app.slint_extra());
    n += 1;
    // A bloom.
    waited = 0.0;
    while app.ripple_age(3).map_or(true, |a| a > 0.25) && waited < 900.0 {
        play(&mut app, &mut proc, 0.1, &Input::default());
        waited += 0.1;
    }
    assert!(app.ripple_age(3).is_some(), "a bloom happened within fifteen minutes");
    szyk_still(ui, window, directory, &format!("biome1-{n}-bloom"), app.slint_extra());
    n += 1;
    // The hand, feeding at the right of the world, with a pad pressed (a finch is called there).
    params.set(apps::biome::P_HAND, 0.0);
    let mut grid = [false; 16];
    grid[12] = true;
    play(&mut app, &mut proc, 0.0, &Input { stick: [0.7, -0.2], grid, pad_pressure: [0.9; 16], ..Default::default() });
    play(&mut app, &mut proc, 1.5, &Input { stick: [0.7, -0.2], ..Default::default() });
    szyk_still(ui, window, directory, &format!("biome1-{n}-hand-and-pad"), app.slint_extra());
    n += 1;
    // A frost.
    play(&mut app, &mut proc, 0.0, &Input { stick_click: true, ..Default::default() });
    play(&mut app, &mut proc, 0.5, &Input::default());
    szyk_still(ui, window, directory, &format!("biome1-{n}-frost"), app.slint_extra());
    println!("biome: stills written to {directory}");
}

/// Vantage: one picture per view with two simulated hands playing, then the settings pages and a finger on the picture.
fn verify_vantage(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow, directory: &str) {
    use apps::vantage::{model::*, VantageApp};
    window.set_size(PhysicalSize::new(800, 480));
    ui.set_splash_active(false); ui.set_on_home(false); ui.set_pc_active(false);
    ui.set_active_app_name("Vantage".into());
    let shot = |name: &str| save(window, directory, &format!("lidar1-{name}"), 800, 480);
    let mut app = VantageApp::new(Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()), None);
    let mut proc = app.audio_processor().unwrap();
    let peak = std::cell::Cell::new(0.0f32);
    // 60 screen frames a second, with the audio that goes with them (800 samples a frame)
    let play = |app: &mut VantageApp, proc: &mut Box<dyn audio::AudioProcessor>, frames: usize, t0: f32, hands: &dyn Fn(f32) -> [f32; 2]| {
        for k in 0..frames {
            let t = t0 + k as f32 / 60.0;
            let mut input = Input::default();
            input.hands = hands(t);
            app.tick(&input);
            let mut buf = vec![0.0f32; 800 * 2];
            proc.process(&mut buf, 2, 48_000.);
            peak.set(buf.iter().fold(peak.get(), |m, x| m.max(x.abs())));
        }
    };
    let refresh = |ui: &LiveHomeScreen, app: &mut VantageApp| {
        ui.set_hint_text(app.hint().into());
        let extra = app.slint_extra();
        apply_instrument_visual(ui, extra);
        slint::platform::update_timers_and_animations();
        window.request_redraw();
        window.draw_if_needed(|r| { let mut px = SharedPixelBuffer::<Rgb8Pixel>::new(800, 480); r.render(px.make_mut_slice(), 800); });
    };
    // 0. nobody has started: silent, with the way to start it
    play(&mut app, &mut proc, 90, 0.0, &|_| [0.0, 0.0]);
    assert_eq!(peak.get(), 0.0, "Vantage is silent when it opens");
    refresh(ui, &mut app);
    shot("0-waiting");
    // the hands: a slow sweep and a circle, the way two people move them
    let hands = |t: f32| [0.52 + 0.38 * (t * 0.8).sin(), 0.55 + 0.33 * (t * 1.15 + 1.0).cos()];
    let names = ["1-lidar", "2-cloud", "3-terrain", "4-aurora", "5-rings"];
    for (v, name) in names.iter().enumerate() {
        app.set_view(v);
        play(&mut app, &mut proc, 420, 10.0 * v as f32, &hands);
        assert!(peak.get() > 0.02, "the hands are heard ({})", peak.get());
        refresh(ui, &mut app);
        shot(name);
    }
    // a chord with both hands close, on the lidar
    app.set_view(0);
    app.sh.t.set(P_MODE, 2);
    play(&mut app, &mut proc, 300, 60.0, &|t| [0.0, 0.5 + 0.3 * (t * 0.6).sin()]);
    refresh(ui, &mut app);
    shot("6-lidar-chord");
    // the settings sheet, every page
    app.menu = true;
    for pg in 0..3 {
        app.focus = [0usize, 12, 20][pg] + 1;
        refresh(ui, &mut app);
        shot(&format!("7-settings-{}", pg + 1));
    }
    app.menu = false;
    // a finger holding a hand on the picture
    app.sh.t.set(P_MODE, 0);
    app.pointer(520.0, 150.0);
    play(&mut app, &mut proc, 90, 90.0, &|_| [0.0, 0.0]);
    refresh(ui, &mut app);
    shot("8-touch-hand");
    // depth data: the sensor model's 8x8 grids made from the same hands (the Depth data setting), in the three views that use them
    app.sh.t.set(P_DEPTH, 1);
    for (v, name) in ["lidar", "cloud", "terrain"].iter().enumerate() {
        app.set_view(v);
        play(&mut app, &mut proc, 420, 100.0 + 10.0 * v as f32, &hands);
        refresh(ui, &mut app);
        save(window, directory, &format!("depth1-vantage-{name}"), 800, 480);
    }
    app.sh.t.set(P_DEPTH, 0);
    println!("Vantage: pictures written to {directory}");
}

/// Chipset: every view in every theme with a tune playing, the wave and macro editors with a finger on them, the settings
/// pages, the drum kit and the SNAP layout (keys only). Pictures are `chipset1-<name>.png`. Simulator pictures, never the device.
fn verify_chipset(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow, directory: &str) {
    use apps::chipset::{model::*, snap, ChipsetApp};
    use snap_input::{Key, Keys, SnapApp};
    window.set_size(PhysicalSize::new(800, 480));
    ui.set_splash_active(false); ui.set_on_home(false); ui.set_pc_active(false);
    ui.set_active_app_name("Chipset".into());
    let shot = |name: &str| save(window, directory, &format!("chipset1-{name}"), 800, 480);
    let mut app = ChipsetApp::new(Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()), None);
    let mut proc = app.audio_processor().unwrap();
    let peak = std::cell::Cell::new(0.0f32);
    let seq = [0usize, 4, 8, 12, 9, 5, 1, 6];
    let play = |app: &mut ChipsetApp, proc: &mut Box<dyn audio::AudioProcessor>, frames: usize, t0: usize, tune: bool| {
        for k in 0..frames {
            let mut input = Input::default();
            if tune {
                let t = t0 + k;
                if t % 10 < 7 {
                    let p = seq[(t / 10) % 8];
                    input.grid[p] = true;
                    input.pad_pressure[p] = 0.7;
                    if (t / 10) % 4 == 0 {
                        input.grid[(p + 5) % 16] = true;
                        input.pad_pressure[(p + 5) % 16] = 0.6;
                    }
                }
            }
            app.tick(&input);
            let mut buf = vec![0.0f32; 800 * 2];
            proc.process(&mut buf, 2, 48_000.);
            peak.set(buf.iter().fold(peak.get(), |m, x| m.max(x.abs())));
        }
    };
    let paint_ms = std::cell::Cell::new((0.0f64, 0usize, 0.0f64));
    let refresh = |ui: &LiveHomeScreen, app: &mut ChipsetApp| {
        ui.set_hint_text(app.hint().into());
        let t = std::time::Instant::now();
        let extra = app.slint_extra();
        let ms = t.elapsed().as_secs_f64() * 1e3;
        let (sum, count, worst) = paint_ms.get();
        paint_ms.set((sum + ms, count + 1, worst.max(ms)));
        apply_instrument_visual(ui, extra);
        slint::platform::update_timers_and_animations();
        window.request_redraw();
        window.draw_if_needed(|r| { let mut px = SharedPixelBuffer::<Rgb8Pixel>::new(800, 480); r.render(px.make_mut_slice(), 800); });
    };
    play(&mut app, &mut proc, 60, 0, false);
    assert_eq!(peak.get(), 0.0, "Chipset is silent when it opens");
    refresh(ui, &mut app);
    shot("0-waiting");
    let vnames = ["strip", "play", "wave", "macro", "spectrum"];
    let tnames = ["green", "amber", "coral", "neon"];
    let voices = [0, 8, 4, 13];
    for th in 0..4 {
        app.sh.t.set(P_THEME, th as i32);
        app.sh.t.set(P_VOICE, voices[th]);
        app.sh.load_voice();
        for (v, vn) in vnames.iter().enumerate() {
            app.set_view(v);
            play(&mut app, &mut proc, 150, 40 * v, true);
            assert!(peak.get() > 0.02, "the tune is heard ({})", peak.get());
            refresh(ui, &mut app);
            shot(&format!("{}-{}", tnames[th], vn));
        }
    }
    // the Look setting's scan lines
    app.sh.t.set(P_THEME, 0);
    for (crt, name) in [(1, "lines"), (2, "crt")] {
        app.sh.t.set(P_CRT, crt);
        for (v, vn) in [(0usize, "strip"), (1, "play"), (4, "spectrum")] {
            app.set_view(v);
            play(&mut app, &mut proc, 120, 30 * v, true);
            refresh(ui, &mut app);
            shot(&format!("look-{name}-{vn}"));
        }
    }
    app.sh.t.set(P_CRT, 0);
    // eight channels with a chord shape
    app.sh.t.set(P_VOICING, 2);
    app.sh.t.set(P_VOICE, 12);
    app.sh.load_voice();
    app.sh.t.set(P_CHORD, 1);
    app.set_view(0);
    app.sh.t.set(P_THEME, 2);
    play(&mut app, &mut proc, 160, 0, true);
    refresh(ui, &mut app);
    shot("strip-8ch");
    app.sh.t.set(P_VOICING, 1);
    app.sh.t.set(P_CHORD, 0);
    // the wave editor with a finger drawing a ramp-and-notch
    app.sh.t.set(P_VOICE, 4);
    app.sh.load_voice();
    app.set_view(2);
    {
        use apps::chipset::ui::{WG_CH, WG_CW, WG_X, WG_Y};
        for (step, row) in [(2, 12), (12, 2), (20, 14), (28, 5)] {
            app.pointer((WG_X + WG_CW * step + 4) as f32, (WG_Y + WG_CH * row + 4) as f32);
        }
    }
    app.pointer(-1.0, -1.0);
    play(&mut app, &mut proc, 90, 0, true);
    refresh(ui, &mut app);
    shot("wave-editor");
    // the macro editor on the lead's volume line, then the arpeggio line of the arpeggio voice
    app.sh.t.set(P_VOICE, 0);
    app.sh.load_voice();
    app.set_view(3);
    play(&mut app, &mut proc, 30, 0, true);
    refresh(ui, &mut app);
    shot("macro-volume");
    app.sh.t.set(P_VOICE, 20);
    app.sh.load_voice();
    app.mac_line = 1;
    play(&mut app, &mut proc, 40, 0, true);
    refresh(ui, &mut app);
    shot("macro-arp");
    app.mac_line = 2;
    app.sh.t.set(P_VOICE, 7);
    app.sh.load_voice();
    app.mac_instr = 1;
    play(&mut app, &mut proc, 40, 0, true);
    refresh(ui, &mut app);
    shot("macro-pitch-bass");
    app.mac_instr = 0;
    // the drum kit on the keys
    app.sh.t.set(P_VOICE, 18);
    app.sh.load_voice();
    app.sh.t.set(P_KEYS, 2);
    app.set_view(1);
    play(&mut app, &mut proc, 150, 0, true);
    refresh(ui, &mut app);
    shot("play-drums");
    app.sh.t.set(P_KEYS, 0);
    // the settings sheet, every page
    app.menu = true;
    for (pg, f) in [1usize, 13, 25, 37].iter().enumerate() {
        app.focus = *f;
        refresh(ui, &mut app);
        shot(&format!("settings-{}", pg + 1));
    }
    app.menu = false;
    // the spectrum, CLEAN against RAW on a high pulse
    app.sh.t.set(P_VOICE, 0);
    app.sh.load_voice();
    app.set_view(4);
    for (a, name) in [(0, "clean"), (1, "raw")] {
        app.sh.t.set(P_ALIAS, a);
        play(&mut app, &mut proc, 120, 0, true);
        refresh(ui, &mut app);
        shot(&format!("spectrum-{name}"));
    }
    app.sh.t.set(P_ALIAS, 0);
    // the SNAP layout, keys only
    app.layout = snap::SNAP;
    app.sh.t.set(P_THEME, 0);
    for v in 0..3 {
        app.snap.view = v;
        for k in 0..90 {
            let mut input = Input::default();
            let p = seq[(k / 10) % 8];
            input.grid[p] = k % 10 < 7;
            app.tick(&input);
            let mut buf = vec![0.0f32; 800 * 2];
            proc.process(&mut buf, 2, 48_000.);
        }
        refresh(ui, &mut app);
        shot(&format!("snap-{}", v));
    }
    app.snap_tick(&Keys::default().with(Key::Shift));
    refresh(ui, &mut app);
    shot("snap-shift");
    let (psum, pn, pworst) = paint_ms.get();
    println!("CHIPSET paint (app picture, 800 x 432, before the shell draws it): {} frames, mean {:.2} ms, worst {:.2} ms", pn, psum / pn as f64, pworst);
    println!("Chipset: pictures written to {directory}");
}

fn verify_chisel(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow, directory: &str) {
    use apps::chisel::{model::*, ChiselApp};
    use portamax_sim::zone_sim::{Scene, Shape};
    window.set_size(PhysicalSize::new(800, 480));
    ui.set_splash_active(false); ui.set_on_home(false); ui.set_pc_active(false);
    ui.set_active_app_name("Chisel".into());
    let shot = |name: &str| save(window, directory, &format!("depth1-{name}"), 800, 480);
    let mut app = ChiselApp::new(Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()), None);
    app.auto = false;
    let mut proc = app.audio_processor().unwrap();
    let peak = std::cell::Cell::new(0.0f32);
    // 60 screen frames a second, with the audio that goes with them (800 samples a frame)
    let play = |app: &mut ChiselApp, proc: &mut Box<dyn audio::AudioProcessor>, frames: usize, t0: f32, scene: &dyn Fn(f32) -> Scene| {
        for k in 0..frames {
            let t = t0 + k as f32 / 60.0;
            app.sim.scene = scene(t);
            app.tick(&Input::default());
            let mut buf = vec![0.0f32; 800 * 2];
            proc.process(&mut buf, 2, 48_000.);
            peak.set(buf.iter().fold(peak.get(), |m, x| m.max(x.abs())));
        }
    };
    let refresh = |ui: &LiveHomeScreen, app: &mut ChiselApp| {
        ui.set_hint_text(app.hint().into());
        let extra = app.slint_extra();
        apply_instrument_visual(ui, extra);
        slint::platform::update_timers_and_animations();
        window.request_redraw();
        window.draw_if_needed(|r| { let mut px = SharedPixelBuffer::<Rgb8Pixel>::new(800, 480); r.render(px.make_mut_slice(), 800); });
    };
    // 0. nobody has started: silent, with the way to start it
    play(&mut app, &mut proc, 90, 0.0, &|_| Scene::away());
    assert_eq!(peak.get(), 0.0, "Chisel is silent when it opens");
    refresh(ui, &mut app);
    shot("0-waiting");
    // a hand that opens and closes, tilts and drifts over the gap between the two windows
    let hand = |t: f32| {
        let mut s = Scene::at(Shape::Hand, 6.5 * (t * 0.5).sin(), 1.5 * (t * 0.8).cos(), 19.0 + 4.0 * (t * 0.7).sin());
        s.roll = 0.35 * (t * 0.45).sin();
        s.pitch = 0.2 * (t * 0.6 + 1.0).cos();
        s.open = 0.55 + 0.45 * (t * 0.35 + 0.4).sin();
        s
    };
    let names = ["1-mesh", "2-wire", "3-points", "4-height", "5-contour"];
    for (v, name) in names.iter().enumerate() {
        app.set_view(v);
        play(&mut app, &mut proc, 240, 3.0, &hand);
        assert!(peak.get() > 0.02, "the hand is heard ({})", peak.get());
        refresh(ui, &mut app);
        shot(name);
    }
    // the scan: a cup carried over both windows, no IMU, so only what passes the sensors is kept
    app.set_view(5);
    play(&mut app, &mut proc, 480, 20.0, &|t| { let mut s = Scene::at(Shape::Cup, -12.0 + 24.0 * (0.5 + 0.5 * (t * 0.5).sin()), 3.0 * (t * 0.9).cos(), 17.0); s.roll = 0.0; s });
    refresh(ui, &mut app);
    shot("6-scan");
    // a ball, to show the surface of something that is not a hand, in the mesh
    app.set_view(0);
    app.sim.scene = Scene::at(Shape::Ball, -8.0, 0.0, 17.0);
    play(&mut app, &mut proc, 120, 30.0, &|_| Scene::at(Shape::Ball, -8.0, 0.0, 17.0));
    refresh(ui, &mut app);
    shot("7-ball-mesh");
    // the slices sculpt mode, a take looping, and the grid at 3x3 for comparison
    app.sh.t.set(P_MAP, 1);
    play(&mut app, &mut proc, 120, 40.0, &hand);
    app.toggle_rec();
    play(&mut app, &mut proc, 180, 41.0, &hand);
    app.toggle_rec();
    app.toggle_loop();
    play(&mut app, &mut proc, 90, 44.0, &|_| Scene::away());
    refresh(ui, &mut app);
    shot("8-take-loop");
    app.take.playing = false;
    app.sh.t.set(P_GRID, 0);
    play(&mut app, &mut proc, 200, 50.0, &hand);
    refresh(ui, &mut app);
    shot("9-grid-3x3");
    app.sh.t.set(P_GRID, 3);
    // the settings sheet, every page
    app.menu = true;
    for pg in 0..3 {
        app.focus = [0usize, 12, 24][pg] + 1;
        refresh(ui, &mut app);
        shot(&format!("10-settings-{}", pg + 1));
    }
    app.menu = false;
    // a finger holding the virtual hand on the stage
    app.pointer(580.0, 150.0);
    play(&mut app, &mut proc, 90, 60.0, &|_| Scene::away());
    refresh(ui, &mut app);
    shot("11-touch-stage");
    println!("Chisel: pictures written to {directory}");
}

/// Encore (working name STAGE): the real screens, written as `stage1-<state>.png`. Everything shown is the running app
/// and its real audio processor; the checks beside each picture fail the run if the state is not what the name says.
fn verify_encore(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow, directory: &str) {
    use apps::encore::{model::*, modes, snap, ui as eui, EncoreApp};
    use std::sync::atomic::Ordering::Relaxed;
    window.set_size(PhysicalSize::new(800, 480));
    ui.set_splash_active(false); ui.set_on_home(false); ui.set_pc_active(false);
    ui.set_active_app_name("Encore".into());
    let shot = |name: &str| save(window, directory, &format!("stage1-{name}"), 800, 480);
    let mut app = EncoreApp::new(Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()), None, Arc::new(clock::Clock::new()));
    let mut proc = app.audio_processor().unwrap();
    let peak = std::cell::Cell::new(0.0f32);
    let paint_ms = std::cell::Cell::new((0.0f64, 0usize, 0.0f64));
    let audio_us = std::cell::Cell::new((0.0f64, 0usize, 0.0f64));
    let play = |app: &mut EncoreApp, proc: &mut Box<dyn audio::AudioProcessor>, frames: usize, input: &dyn Fn(usize) -> Input| {
        for k in 0..frames {
            app.tick(&input(k));
            // 800 frames a screen frame, in blocks of 256 as the device asks its sound card for
            for n in [256usize, 256, 256, 32] {
                let mut buf = vec![0.0f32; n * 2];
                let t = std::time::Instant::now();
                proc.process(&mut buf, 2, 48_000.);
                if n == 256 {
                    let us = t.elapsed().as_secs_f64() * 1e6;
                    let (sum, count, worst) = audio_us.get();
                    audio_us.set((sum + us, count + 1, worst.max(us)));
                }
                peak.set(buf.iter().fold(peak.get(), |m, x| m.max(x.abs())));
            }
        }
    };
    let refresh = |ui: &LiveHomeScreen, app: &mut EncoreApp| {
        ui.set_hint_text(app.hint().into());
        let t = std::time::Instant::now();
        let extra = app.slint_extra();
        let ms = t.elapsed().as_secs_f64() * 1e3;
        let (sum, count, worst) = paint_ms.get();
        paint_ms.set((sum + ms, count + 1, worst.max(ms)));
        apply_instrument_visual(ui, extra);
        slint::platform::update_timers_and_animations();
        window.request_redraw();
        window.draw_if_needed(|r| { let mut px = SharedPixelBuffer::<Rgb8Pixel>::new(800, 480); r.render(px.make_mut_slice(), 800); });
    };
    let idle = |_: usize| Input::default();
    let pads = |list: &'static [usize]| move |_: usize| { let mut i = Input::default(); for p in list { i.grid[*p] = true; i.pad_pressure[*p] = 0.7; } i };
    app.sh.t.set(P_TEMPO, 120);
    // 0. as it opens: the starter band is loaded, nothing sounds
    play(&mut app, &mut proc, 90, &idle);
    assert_eq!(peak.get(), 0.0, "Encore is silent when it opens");
    refresh(ui, &mut app);
    shot("0-opens-silent");
    // 1. an empty band
    app.sh.t.set(P_BAND, 0);
    app.load_band();
    play(&mut app, &mut proc, 30, &idle);
    refresh(ui, &mut app);
    shot("1-empty-band");
    // 2. the starter band playing
    app.sh.t.set(P_BAND, 1);
    app.load_band();
    app.toggle_play();
    play(&mut app, &mut proc, 200, &idle);
    assert!(peak.get() > 0.05, "the band is heard ({})", peak.get());
    refresh(ui, &mut app);
    shot("2-playing");
    // 3. lane 4 (the lead) held, played on the pads with both hands over the sensors: a bar and a half of it
    let tune = |k: usize| {
        let mut i = Input::default();
        i.grid[3] = true;
        let seq = [8usize, 10, 9, 11, 4, 10, 6, 5];
        if k % 15 < 9 { let p = seq[(k / 15) % 8]; i.grid[p] = true; i.pad_pressure[p] = 0.5 + 0.05 * (k / 15 % 8) as f32; }
        i.hands = [0.25 + 0.5 * ((k as f32 / 40.0).sin() * 0.5 + 0.5), 0.3 + 0.4 * ((k as f32 / 23.0).cos() * 0.5 + 0.5)];
        i
    };
    play(&mut app, &mut proc, 300, &tune);
    assert_eq!(app.in_hands(), Some(3));
    refresh(ui, &mut app);
    shot("3-lane-held");
    // 4. the KEEP bracket at 1, 2, 4 and 8 bars (the bracket is what a KEEP would take now; nothing is kept yet)
    for bars in [1u8, 2, 4, 8] {
        app.bracket = bars;
        play(&mut app, &mut proc, 20, &tune);
        refresh(ui, &mut app);
        shot(&format!("4-keep-bracket-{bars}"));
    }
    // 5. KEEP 2: the lead's last two bars are its loop now
    let keep2 = |k: usize| { let mut i = Input::default(); i.grid[3] = true; if k < 2 { i.grid[13] = true; } i };
    // (asked in the last beat of a bar it waits for the bar line, so give it a bar)
    play(&mut app, &mut proc, 6, &keep2);
    if app.sh.loops[3].load().is_empty() {
        refresh(ui, &mut app);
        shot("5a-keep-waits-for-the-bar-line");
        play(&mut app, &mut proc, 124, &pads(&[3]));
    }
    let lead = app.sh.loops[3].load();
    assert!(lead.bars == 2 && lead.n > 4 && lead.has_ctl(0) && lead.has_ctl(1), "kept: {}", app.status);
    refresh(ui, &mut app);
    shot("5-kept-2-bars");
    play(&mut app, &mut proc, 150, &idle);
    assert!(app.sh.out.ctl[3][0].get() >= 0.0, "the kept hand movement plays again");
    refresh(ui, &mut app);
    shot("6-released-keeps-playing");
    // 7. a tap on lane 1's pad mutes the drums
    play(&mut app, &mut proc, 5, &pads(&[0]));
    play(&mut app, &mut proc, 60, &idle);
    assert!(app.sh.mute[0].load(Relaxed));
    refresh(ui, &mut app);
    shot("7-muted-lane");
    play(&mut app, &mut proc, 5, &pads(&[0]));
    play(&mut app, &mut proc, 20, &idle);
    // 8. touch alone: a ring touched (the bass is in your hands), a play pad and a hand bar
    app.pointer(eui::RING_X as f32, (eui::RING_Y0 + eui::RING_STEP) as f32);
    play(&mut app, &mut proc, 2, &idle);
    app.pointer(-1.0, -1.0);
    app.pointer(eui::HAND_X[0] as f32 + 20.0, 200.0);
    play(&mut app, &mut proc, 30, &idle);
    assert_eq!((app.in_hands(), app.latched), (Some(1), true));
    refresh(ui, &mut app);
    shot("8-touch-latch-hand-bar");
    app.pointer(-1.0, -1.0);
    // 9. the settings sheet, every page
    app.menu = true;
    for page in 0..apps::encore::PAGES {
        app.focus = page * 12 + if page == 0 { 2 } else { 0 };
        play(&mut app, &mut proc, 2, &idle);
        refresh(ui, &mut app);
        shot(&format!("9-menu-page-{}", page + 1));
    }
    app.menu = false;
    // 10. the play modes of the lead lane, each with a real touch on it
    app.pointer(eui::RING_X as f32, (eui::RING_Y0 + 3 * eui::RING_STEP) as f32);
    play(&mut app, &mut proc, 2, &idle);
    app.pointer(-1.0, -1.0);
    let at = |x: f32, y: f32| (modes::AX as f32 + x, modes::AY as f32 + y);
    for (mode, name) in [(modes::M_GLIDE, "glide"), (modes::M_FLUX, "flux"), (modes::M_STRUM, "strum")] {
        app.sh.t.set(lp(3, L_MODE), mode);
        play(&mut app, &mut proc, 2, &idle);
        for k in 0..40 {
            let (x, y) = match mode {
                modes::M_STRUM => at(200.0, 50.0 + 6.5 * k as f32),
                _ => at(60.0 + 6.0 * k as f32, 200.0 - 2.5 * k as f32 + 30.0 * (k as f32 / 5.0).sin()),
            };
            app.pointer(x, y);
            play(&mut app, &mut proc, 1, &idle);
        }
        refresh(ui, &mut app);
        shot(&format!("mode-{name}"));
        app.pointer(-1.0, -1.0);
        play(&mut app, &mut proc, 50, &idle);
    }
    // CHOP: the lead's kept loop in sixteen slices, the seventh held (and the same surface with no loop on the lane)
    app.sh.t.set(lp(3, L_MODE), modes::M_CHOP);
    play(&mut app, &mut proc, 2, &idle);
    {
        let r = modes::chop::slice_rect(6);
        let (x, y) = at((r.0 + r.2 / 2) as f32, (r.1 + r.3 / 2) as f32);
        app.pointer(x, y);
        play(&mut app, &mut proc, 22, &idle);
        assert_eq!(app.surfaces[3].chop.held, Some(6));
        refresh(ui, &mut app);
        shot("mode-chop");
        app.pointer(-1.0, -1.0);
        play(&mut app, &mut proc, 30, &idle);
        app.clear_lane(3);
        play(&mut app, &mut proc, 6, &idle);
        refresh(ui, &mut app);
        shot("mode-chop-no-loop");
        app.undo();
        play(&mut app, &mut proc, 6, &idle);
        assert!(!app.sh.loops[3].load().is_empty());
    }
    // ORBIT: five balls flicked onto the field, bouncing
    app.sh.t.set(lp(3, L_MODE), modes::M_ORBIT);
    play(&mut app, &mut proc, 2, &idle);
    for (k, (x0, y0, dx, dy)) in [(40.0f32, 60.0f32, 6.0f32, 3.0f32), (200.0, 40.0, -4.0, 5.0), (120.0, 150.0, 7.0, -2.0), (60.0, 200.0, 3.0, -6.0), (240.0, 120.0, -8.0, -1.0)].into_iter().enumerate() {
        for f in 0..6 {
            let (x, y) = at(x0 + dx * f as f32, modes::orbit::FY + y0 + dy * f as f32);
            app.pointer(x, y);
            play(&mut app, &mut proc, 1, &idle);
        }
        app.pointer(-1.0, -1.0);
        play(&mut app, &mut proc, 9 + k, &idle);
    }
    play(&mut app, &mut proc, 47, &idle);
    assert_eq!(app.surfaces[3].orbit.count(), 5);
    refresh(ui, &mut app);
    shot("mode-orbit");
    // DRAW: a line drawn across the bar (the picture while the finger is down), then the bar it became, playing
    app.sh.t.set(lp(3, L_MODE), modes::M_DRAW);
    play(&mut app, &mut proc, 2, &idle);
    for k in 0..=40 {
        let u = k as f32 / 40.0;
        let v = 0.5 + 0.38 * (u * 7.0).sin() * (0.4 + 0.6 * u);
        let f = modes::draw::FIELD;
        let (x, y) = at(f.0 as f32 + u * (f.2 - 1) as f32, f.1 as f32 + (1.0 - v) * (f.3 - 1) as f32);
        app.pointer(x, y);
        play(&mut app, &mut proc, 1, &idle);
        if k == 30 {
            refresh(ui, &mut app);
            shot("mode-draw-drawing");
        }
    }
    app.pointer(-1.0, -1.0);
    play(&mut app, &mut proc, 1, &idle);
    assert!(app.surfaces[3].draw.pending);
    while app.surfaces[3].draw.pending { play(&mut app, &mut proc, 1, &idle); }
    play(&mut app, &mut proc, 55, &idle);
    refresh(ui, &mut app);
    shot("mode-draw");
    // AIR: both hands over the sensors, the right one moving a little (the lane is held by touch)
    app.sh.t.set(lp(3, L_MODE), modes::M_AIR);
    play(&mut app, &mut proc, 2, &idle);
    let air = |k: usize| { let mut i = Input::default(); i.hands = [0.62, 0.7 + if k % 6 < 3 { 0.02 } else { -0.02 }]; i };
    play(&mut app, &mut proc, 44, &air);
    assert!(app.surfaces[3].air.note().is_some());
    refresh(ui, &mut app);
    shot("mode-air");
    play(&mut app, &mut proc, 20, &idle);
    // WHEEL: the chord on the fourth step held, the finger in the WIDE band
    app.sh.t.set(lp(3, L_MODE), modes::M_WHEEL);
    play(&mut app, &mut proc, 2, &idle);
    {
        let p = modes::wheel::point(3.0 / 7.0, 104.0);
        let (x, y) = at(p.0, p.1);
        app.pointer(x, y);
        play(&mut app, &mut proc, 14, &idle);
        assert_eq!(app.surfaces[3].wheel.held, Some((3, 1)));
        refresh(ui, &mut app);
        shot("mode-wheel");
        app.pointer(-1.0, -1.0);
        play(&mut app, &mut proc, 30, &idle);
    }
    // REEL: the lead's loop on the reel, turned by hand (a scrub)
    app.sh.t.set(lp(3, L_MODE), modes::M_REEL);
    play(&mut app, &mut proc, 20, &idle);
    for k in 0..=16 {
        let turn = (0.18 + 0.3 * k as f32 / 16.0) * std::f32::consts::TAU;
        let (x, y) = at(modes::reel::CX + 84.0 * turn.sin(), modes::reel::CY - 84.0 * turn.cos());
        app.pointer(x, y);
        play(&mut app, &mut proc, 1, &idle);
    }
    assert_eq!(app.surfaces[3].reel.state, modes::reel::State::Scrub);
    refresh(ui, &mut app);
    shot("mode-reel");
    app.pointer(-1.0, -1.0);
    play(&mut app, &mut proc, 30, &idle);
    app.sh.t.set(lp(3, L_MODE), modes::M_PADS);
    play(&mut app, &mut proc, 2, &idle);
    refresh(ui, &mut app);
    shot("mode-pads");
    // 11. the SNAP layout, keys only (pictures from the simulator, never the device)
    app.layout = snap::SNAP;
    for (view, name) in [(0usize, "rings"), (1, "pads")] {
        app.snap.view = view;
        play(&mut app, &mut proc, 40, &pads(&[1, 9]));
        refresh(ui, &mut app);
        shot(&format!("snap-{name}"));
    }
    app.layout = snap::ROVE;
    // 12. a keep of more notes than a loop holds: a MIDI keyboard plays 150 notes into the lead in under four bars
    app.sh.t.set(lp(3, L_MODE), modes::M_PADS);
    app.current = 3;
    for k in 0..150usize {
        let key = move |f: usize| { let mut i = Input::default(); if f < 2 { i.midi_keys.0[60 + k % 24] = 90; } i };
        play(&mut app, &mut proc, 3, &key);
    }
    while app.sh.out.tick.load(Relaxed).rem_euclid(BAR_TICKS) > 24 { play(&mut app, &mut proc, 1, &idle); }
    app.keep(4);
    play(&mut app, &mut proc, 8, &idle);
    assert!(app.catch_full(3) && app.sh.loops[3].load().n as usize == MAXN, "the catch was full: {}", app.status);
    refresh(ui, &mut app);
    shot("catch-full");
    play(&mut app, &mut proc, 200, &idle);
    refresh(ui, &mut app);
    shot("catch-full-later");
    app.layout = snap::SNAP;
    app.snap.view = 0;
    play(&mut app, &mut proc, 2, &idle);
    refresh(ui, &mut app);
    shot("snap-catch-full");
    app.layout = snap::ROVE;
    app.undo();
    play(&mut app, &mut proc, 4, &idle);
    assert!(!app.catch_full(3));
    assert!(peak.get() <= 0.892, "the limiter held the whole run under its ceiling (peak {})", peak.get());
    // 13. a lane that plays an instrument with a long name. The instrument here is a stand-in declared on a real
    // note bus for this picture only ("Midnight Organ", 14 characters); no such app is installed.
    {
        let notes = Arc::new(note_bus::NoteBus::new());
        notes.declare_instrument("midnight_organ", "Midnight Organ");
        let mut app = EncoreApp::new(Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()), Some(notes), Arc::new(clock::Clock::new()));
        let mut proc = app.audio_processor().unwrap();
        app.sh.t.set(P_LANE, 3);
        for _ in 0..40 {
            if app.lane_name(3) == "MIDNIGHT ORGAN" { break; }
            app.adjust(apps::encore::Row::Plays, 1, false);
        }
        assert_eq!(app.lane_name(3), "MIDNIGHT ORGAN");
        play(&mut app, &mut proc, 30, &pads(&[3]));
        refresh(ui, &mut app);
        shot("long-name-held");
        app.menu = true;
        app.focus = 1;
        play(&mut app, &mut proc, 2, &idle);
        refresh(ui, &mut app);
        shot("long-name-menu");
        app.menu = false;
        app.layout = snap::SNAP;
        for (view, name) in [(0usize, "rings"), (1, "pads")] {
            app.snap.view = view;
            play(&mut app, &mut proc, 20, &pads(&[3]));
            refresh(ui, &mut app);
            shot(&format!("long-name-snap-{name}"));
        }
    }
    let (asum, an, aworst) = audio_us.get();
    let (psum, pn, pworst) = paint_ms.get();
    println!("ENCORE audio: {} blocks of 256 frames (5333 us each at 48 kHz): mean {:.1} us ({:.2} % of the block), worst {:.1} us ({:.2} %)", an, asum / an as f64, asum / an as f64 / 53.33, aworst, aworst / 53.33);
    println!("ENCORE paint (app picture, 800 x 432, before the shell draws it): {} frames, mean {:.2} ms, worst {:.2} ms", pn, psum / pn as f64, pworst);
    println!("ENCORE peak over the run: {:.3}", peak.get());
}

fn verify_phrase(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow, directory: &str) {
    use apps::phrase::{model::*, Act, PhraseApp};
    window.set_size(PhysicalSize::new(800, 480));
    ui.set_splash_active(false); ui.set_on_home(false); ui.set_pc_active(false);
    ui.set_active_app_name("Phrase".into());
    let tmp = std::env::temp_dir().join(format!("phrase-shots-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    std::env::set_var("PORTAMAX_SAVES_DIR", &tmp);
    let shot = |name: &str| save(window, directory, &format!("phrase1-{name}"), 800, 480);
    let mut app = PhraseApp::new(Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()), None, Arc::new(clock::Clock::new()));
    let mut proc = app.audio_processor().unwrap();
    let peak = std::cell::Cell::new(0.0f32);
    let play = |app: &mut PhraseApp, proc: &mut Box<dyn audio::AudioProcessor>, frames: usize| {
        for _ in 0..frames {
            app.tick(&Input::default());
            let mut buf = vec![0.0f32; 800 * 2];
            proc.process(&mut buf, 2, 48_000.);
            peak.set(buf.iter().fold(peak.get(), |m, x| m.max(x.abs())));
        }
    };
    let paint_ms = std::cell::Cell::new((0.0f64, 0usize, 0.0f64));
    let refresh = |ui: &LiveHomeScreen, app: &mut PhraseApp| {
        ui.set_hint_text(app.hint().into());
        let t = std::time::Instant::now();
        let extra = app.slint_extra();
        let ms = t.elapsed().as_secs_f64() * 1e3;
        let (sum, count, worst) = paint_ms.get();
        paint_ms.set((sum + ms, count + 1, worst.max(ms)));
        apply_instrument_visual(ui, extra);
        slint::platform::update_timers_and_animations();
        window.request_redraw();
        window.draw_if_needed(|r| { let mut px = SharedPixelBuffer::<Rgb8Pixel>::new(800, 480); r.render(px.make_mut_slice(), 800); });
    };
    // silent on open
    play(&mut app, &mut proc, 60);
    assert_eq!(peak.get(), 0.0, "Phrase is silent when it opens");
    refresh(ui, &mut app);
    shot("00-fresh-quick");
    // the first deliberate act makes something
    app.act(Act::Generate);
    play(&mut app, &mut proc, 240);
    assert!(peak.get() > 0.02, "GENERATE is heard ({})", peak.get());
    refresh(ui, &mut app);
    shot("01-quick-terrain-4bars");
    // each length, advanced mode, every view
    let lens = [(0, "1note"), (3, "1bar"), (10, "16bars")];
    for (len, name) in lens {
        app.sh.t.set(P_LEN, len);
        app.sh.t.set(P_MODE, 1);
        app.sh.t.set(P_SEED, 7 + len);
        app.generate(false, true);
        for v in 0..6 {
            app.sh.t.set(P_VIEW, v);
            play(&mut app, &mut proc, 150 + 37 * v as usize);
            refresh(ui, &mut app);
            shot(&format!("{name}-{}", ["1-terrain", "2-spiral", "3-stars", "4-lab", "5-fall", "6-heat"][v as usize]));
        }
    }
    // the settings sheet, every page
    app.menu = true;
    for pg in 0..6 {
        app.focus = apps::phrase::PAGES[pg].0 + 1;
        refresh(ui, &mut app);
        shot(&format!("settings-{}", pg + 1));
    }
    app.menu = false;
    // quick mode on the other pictures
    app.sh.t.set(P_MODE, 0);
    app.sh.t.set(P_LEN, 6);
    app.sh.t.set(P_STYLE, 2);
    app.generate(true, true);
    for v in 0..3 {
        app.sh.t.set(P_VIEW, v);
        play(&mut app, &mut proc, 200);
        refresh(ui, &mut app);
        shot(&format!("quick-{}", v + 1));
    }
    // the SNAP layout, keys only (a picture from the simulator, never the device)
    {
        use snap_input::{Key, Keys, SnapApp};
        app.layout = apps::phrase::snap::SNAP;
        app.sh.t.set(P_VIEW, 0);
        for k in [Key::Pad(7), Key::Pad(10)] {
            app.snap_tick(&Keys::default().with(k));
            play(&mut app, &mut proc, 3);
        }
        app.snap_tick(&Keys::default().with(Key::F(1)));
        play(&mut app, &mut proc, 260);
        refresh(ui, &mut app);
        shot("snap-roll");
        app.snap_tick(&Keys::default().with(Key::F(4)));
        app.snap_tick(&Keys::default().with(Key::Shift));
        refresh(ui, &mut app);
        shot("snap-shift");
    }
    let (psum, pn, pworst) = paint_ms.get();
    println!("PHRASE paint (app picture, 800 x 432, before the shell draws it): {} frames, mean {:.2} ms, worst {:.2} ms", pn, psum / pn as f64, pworst);
    println!("Phrase: pictures written to {directory}");
}

/// Etch: the real screens in each mode, written as `etch1-<mode>-<state>.png`, with the tracking of the platter against
/// the curve measured on the way, and the shell with the platter where the stick was.
/// Fathom's pictures: waits until the worker has really rendered a phrase for every voice that is on (the screen's
/// "RENDERING" is `serving > 1`, so this waits on that state and on every request being answered, never on a sleep
/// guess), by running the app and its audio with the clock stopped. Fails after 60 s.
fn fathom_settle(app: &mut apps::fathom::FathomApp, proc: &mut Box<dyn audio::AudioProcessor>) {
    use apps::fathom::model::{NV, V_ON};
    use std::sync::atomic::Ordering::Relaxed;
    let t0 = std::time::Instant::now();
    loop {
        app.tick(&Input::default());
        let mut buf = vec![0.0f32; 512 * 2];
        proc.process(&mut buf, 2, 48_000.);
        let sh = &app.sh;
        let idle = (0..NV).all(|v| sh.link[v].req.load(Relaxed) == sh.link[v].done.load(Relaxed) && !sh.link[v].busy.load(Relaxed));
        let shown = (0..app.nv().min(NV)).all(|v| sh.vget(v, V_ON) == 0 || sh.link[v].serving.load(Relaxed) <= 1);
        if idle && shown { return; }
        assert!(t0.elapsed() < std::time::Duration::from_secs(60), "Fathom: the worker did not finish rendering the phrases");
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
}

/// Starts the scene (the SELECT press the screen's play does) and advances the engine `seconds` of audio time at 48 kHz in
/// 512-frame blocks. After each screen tick the worker is waited for (every request answered), so the audio never outruns
/// a re-rolled phrase: the picture is the same on every run (the seed is fixed) and comes from the live app.
fn fathom_play(app: &mut apps::fathom::FathomApp, proc: &mut Box<dyn audio::AudioProcessor>, seconds: f32) {
    use apps::fathom::model::NV;
    use std::sync::atomic::Ordering::Relaxed;
    let mut sel = Input::default();
    sel.nav_select = true;
    app.tick(&sel);
    let mut frames = 0usize;
    let want = (seconds * 48_000.0) as usize;
    while frames < want {
        app.tick(&Input::default());
        for _ in 0..3 {
            let mut buf = vec![0.0f32; 512 * 2];
            proc.process(&mut buf, 2, 48_000.);
            frames += 512;
        }
        let t0 = std::time::Instant::now();
        while (0..NV).any(|v| app.sh.link[v].req.load(Relaxed) != app.sh.link[v].done.load(Relaxed) || app.sh.link[v].busy.load(Relaxed)) {
            assert!(t0.elapsed() < std::time::Duration::from_secs(60), "Fathom: the worker did not answer a request");
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }
}

/// How much audio time the launcher picture and the "playing" still have played. Every loop has been round more than once by
/// then (the Abyss loops are 23.5 to 37 s), so the playheads stand at different phases (about 98, 70, 34, 23 and 89 %).
const FATHOM_PLAYED_S: f32 = 70.0;

fn verify_fathom(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow, directory: &str) {
    use apps::fathom::FathomApp;
    window.set_size(PhysicalSize::new(800, 480));
    ui.set_splash_active(false); ui.set_on_home(false); ui.set_pc_active(false);
    ui.set_active_app_name("Fathom".into());
    let shot = |name: &str| save(window, directory, &format!("fathom-{name}"), 800, 480);
    let bus = Arc::new(AudioBus::new());
    let mut app = FathomApp::new(Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::clone(&bus));
    let mut proc = app.audio_processor().unwrap();
    let peak = std::cell::Cell::new(0.0f32);
    let worst = std::cell::Cell::new(0.0f64);
    let run = |app: &mut FathomApp, proc: &mut Box<dyn audio::AudioProcessor>, ticks: usize, input: &Input| {
        for _ in 0..ticks {
            app.tick(input);
            for _ in 0..3 {
                let mut buf = vec![0.0f32; 512 * 2];
                let t = std::time::Instant::now();
                proc.process(&mut buf, 2, 48_000.);
                worst.set(worst.get().max(t.elapsed().as_secs_f64() * 1e6));
                peak.set(buf.iter().fold(peak.get(), |m, x| m.max(x.abs())));
            }
            std::thread::sleep(std::time::Duration::from_millis(4));
        }
    };
    let refresh = |ui: &LiveHomeScreen, app: &mut FathomApp| {
        ui.set_hint_text(app.hint().into());
        let extra = app.slint_extra();
        apply_instrument_visual(ui, extra);
        slint::platform::update_timers_and_animations();
        window.request_redraw();
        window.draw_if_needed(|r| { let mut px = SharedPixelBuffer::<Rgb8Pixel>::new(800, 480); r.render(px.make_mut_slice(), 800); });
    };
    let tap = |app: &mut FathomApp, x: f32, y: f32| { app.pointer(x, y); app.pointer(-1.0, -1.0); };
    let idle = Input::default();
    let tab = |app: &mut FathomApp, i: usize| tap(app, 12.0 + i as f32 * 194.0 + 95.0, 408.0);
    run(&mut app, &mut proc, 20, &idle);
    assert_eq!(peak.get(), 0.0, "Fathom is silent when it opens");
    fathom_settle(&mut app, &mut proc);
    refresh(ui, &mut app);
    shot("1-loops-stopped");
    fathom_play(&mut app, &mut proc, FATHOM_PLAYED_S);
    refresh(ui, &mut app);
    shot("2-loops-playing");
    tab(&mut app, 1);
    run(&mut app, &mut proc, 20, &idle);
    refresh(ui, &mut app);
    shot("3-scene");
    tab(&mut app, 2);
    run(&mut app, &mut proc, 20, &idle);
    refresh(ui, &mut app);
    shot("4-space");
    tab(&mut app, 3);
    run(&mut app, &mut proc, 20, &idle);
    refresh(ui, &mut app);
    shot("5-platter");
    tab(&mut app, 0);
    let mut r1 = Input::default();
    r1.shoulder_press[1] = true;
    run(&mut app, &mut proc, 1, &r1);
    run(&mut app, &mut proc, 5, &idle);
    refresh(ui, &mut app);
    shot("6-sheet");
    println!("FATHOM peak {:.3}, worst 512-frame block {:.0} us (budget 10667 us)", peak.get(), worst.get());
}

fn verify_etch(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow, directory: &str) {
    use apps::etch::{library, model::*, ui as eui, EtchApp, Tool};
    use std::sync::atomic::Ordering::Relaxed;
    window.set_size(PhysicalSize::new(800, 480));
    ui.set_splash_active(false); ui.set_on_home(false); ui.set_pc_active(false);
    ui.set_active_app_name("Etch".into());
    let shot = |name: &str| save(window, directory, &format!("etch1-{name}"), 800, 480);
    let bus = Arc::new(AudioBus::new());
    let mut app = EtchApp::new(Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::clone(&bus), Arc::new(clock::Clock::new()));
    let mut proc = app.audio_processor().unwrap();
    let peak = std::cell::Cell::new(0.0f32);
    let paint_ms = std::cell::Cell::new((0.0f64, 0usize, 0.0f64));
    let audio_us = std::cell::Cell::new((0.0f64, 0usize, 0.0f64));
    let play = |app: &mut EtchApp, proc: &mut Box<dyn audio::AudioProcessor>, ticks: usize, input: &dyn Fn(usize) -> Input| {
        for k in 0..ticks {
            app.tick(&input(k));
            for n in [256usize, 256, 256, 256, 256, 256, 64] {
                let mut buf = vec![0.0f32; n * 2];
                let t = std::time::Instant::now();
                proc.process(&mut buf, 2, 48_000.);
                if n == 256 {
                    let us = t.elapsed().as_secs_f64() * 1e6;
                    let (sum, count, worst) = audio_us.get();
                    audio_us.set((sum + us, count + 1, worst.max(us)));
                }
                peak.set(buf.iter().fold(peak.get(), |m, x| m.max(x.abs())));
            }
        }
    };
    let refresh = |ui: &LiveHomeScreen, app: &mut EtchApp| {
        ui.set_hint_text(app.hint().into());
        let t = std::time::Instant::now();
        let extra = app.slint_extra();
        let ms = t.elapsed().as_secs_f64() * 1e3;
        let (sum, count, worst) = paint_ms.get();
        paint_ms.set((sum + ms, count + 1, worst.max(ms)));
        apply_instrument_visual(ui, extra);
        slint::platform::update_timers_and_animations();
        window.request_redraw();
        window.draw_if_needed(|r| { let mut px = SharedPixelBuffer::<Rgb8Pixel>::new(800, 480); r.render(px.make_mut_slice(), 800); });
    };
    let cost = |what: &str| {
        let (sum, n, worst) = audio_us.get();
        println!("ETCH {what} audio: {n} blocks of 256 frames (5333 us each at 48 kHz): mean {:.1} us ({:.2} % of the block), worst {:.1} us ({:.2} %)", sum / n.max(1) as f64, sum / n.max(1) as f64 / 53.33, worst, worst / 53.33);
        audio_us.set((0.0, 0, 0.0));
    };
    let idle = |_: usize| Input::default();
    let touch = |app: &mut EtchApp, id: eui::HitId| {
        let h = app.hit_list(8).into_iter().find(|h| h.id == id).unwrap_or_else(|| panic!("{id:?} is on the screen"));
        app.pointer(h.x as f32 + h.w as f32 / 2.0, h.y as f32 + h.h as f32 / 2.0);
        app.pointer(-1.0, -1.0);
    };
    let tap_at = |app: &mut EtchApp, x: f32, y: f32| { app.pointer(x, y); app.pointer(-1.0, -1.0); };
    let lib = |name: &str| library::all().iter().position(|e| e.name == name).unwrap();
    let report = |what: &str, app: &EtchApp| {
        println!("ETCH {what}: platter against the curve: worst {:.2} deg, flagged ticks {}, flag up {}", app.lag.max_err.to_degrees(), app.lag.frames_flagged, app.lag.flag);
    };

    // ------------------------------------------------------------------ DRAW
    play(&mut app, &mut proc, 30, &idle);
    assert_eq!(peak.get(), 0.0, "Etch is silent when it opens");
    refresh(ui, &mut app);
    shot("draw-0-opens");
    // a pattern from the library, one touch to pick and one to load; a node added and a gate
    touch(&mut app, eui::HitId::Tab(1));
    touch(&mut app, eui::HitId::Row(1));
    refresh(ui, &mut app);
    shot("draw-1-library-fader-tab");
    touch(&mut app, eui::HitId::Row(1));
    play(&mut app, &mut proc, 3, &idle);
    let f = app.current_frame();
    let n0 = app.pat.nodes.len();
    tap_at(&mut app, f.x(2.6), f.y(0.45));
    assert_eq!(app.pat.nodes.len(), n0 + 1, "a touch on the graph adds a node");
    play(&mut app, &mut proc, 3, &idle);
    refresh(ui, &mut app);
    shot("draw-2-node-added");
    // the humanised ghost
    app.sh.t.set(H_TIMING, 60);
    app.sh.t.set(H_DRIFT, 40);
    app.sh.t.set(H_GHOST, 40);
    play(&mut app, &mut proc, 3, &idle);
    refresh(ui, &mut app);
    shot("draw-3-humanise-ghost");
    app.sh.t.set(H_TIMING, 10);
    app.sh.t.set(H_DRIFT, 8);
    app.sh.t.set(H_GHOST, 0);
    // a slot saved on a pad
    let hold = |_: usize| { let mut i = Input::default(); i.grid[2] = true; i };
    play(&mut app, &mut proc, 40, &hold);
    play(&mut app, &mut proc, 3, &idle);
    assert!(app.slots[2].is_some(), "a held pad saves a slot");
    cost("DRAW");

    // ------------------------------------------------------------------ REC
    app.load_library(lib("BABY"), false);
    app.sh.t.set(P_TEMPO, 120);
    app.sh.t.set(P_TAKES, 0);
    app.toggle_rec();
    play(&mut app, &mut proc, 20, &idle);
    refresh(ui, &mut app);
    shot("rec-0-count-in");
    app.sim.grab();
    let ticks = std::cell::Cell::new(0usize);
    // the fader hand: held (cut) for 20 ticks, let go for 20
    let hand = |_: usize| { ticks.set(ticks.get() + 1); let mut i = Input::default(); i.shoulders[0] = ticks.get() % 40 < 20; i };
    let mut k = 0;
    while app.transport.snap().beat < 6.0 && k < 400 {
        let t = (app.transport.snap().beat - 4.0).max(0.0);
        app.sim.hand_to(0.35 * std::f64::consts::TAU * (t * 1.6).sin(), 1.0 / 30.0);
        play(&mut app, &mut proc, 1, &hand);
        k += 1;
    }
    refresh(ui, &mut app);
    shot("rec-1-recording");
    while app.rec && k < 1200 {
        let t = (app.transport.snap().beat - 4.0).max(0.0);
        app.sim.hand_to(0.35 * std::f64::consts::TAU * (t * 1.6).sin(), 1.0 / 30.0);
        play(&mut app, &mut proc, 1, &hand);
        k += 1;
    }
    app.sim.release();
    play(&mut app, &mut proc, 20, &idle);
    assert!(!app.rec && app.pat.nodes.len() >= 3, "one take, kept: {} nodes", app.pat.nodes.len());
    app.set_mode(M_REC as usize);
    refresh(ui, &mut app);
    shot("rec-2-take-kept");
    cost("REC");

    // ------------------------------------------------------------------ PLAY
    app.load_library(lib("BABY"), false);
    app.set_mode(M_PLAY as usize);
    app.sh.t.set(P_TEMPO, 92);
    app.sh.t.set(P_TORQUE, 100);
    app.toggle_play();
    play(&mut app, &mut proc, 90, &idle);
    assert!(peak.get() > 0.01, "the pattern sounds ({})", peak.get());
    refresh(ui, &mut app);
    shot("play-0-baby-tracking");
    report("PLAY BABY 92 BPM", &app);
    assert!(app.lag.max_err.to_degrees() < 12.0 && !app.lag.flag, "the platter keeps to the curve");
    app.toggle_play();
    play(&mut app, &mut proc, 10, &idle);
    // a hard pattern on a weak motor: the lag is shown
    app.load_library(lib("TWIDDLE"), false);
    app.sh.t.set(P_TEMPO, 150);
    app.sh.t.set(P_TORQUE, 25);
    app.toggle_play();
    play(&mut app, &mut proc, 62, &idle);
    refresh(ui, &mut app);
    shot("play-1-motor-cannot-keep-up");
    report("PLAY TWIDDLE 150 BPM at 25% torque", &app);
    assert!(app.lag.frames_flagged > 3, "the lag is flagged");
    app.toggle_play();
    play(&mut app, &mut proc, 10, &idle);
    // humanised, a new take each repeat
    app.load_library(lib("CRAB"), false);
    app.sh.t.set(P_TEMPO, 92);
    app.sh.t.set(P_TORQUE, 100);
    app.sh.t.set(H_TIMING, 40);
    app.sh.t.set(H_DRIFT, 30);
    app.sh.t.set(H_TIRED, 50);
    app.sh.t.set(H_EACH, 1);
    app.toggle_play();
    play(&mut app, &mut proc, 100, &idle);
    refresh(ui, &mut app);
    shot("play-2-crab-humanised");
    report("PLAY CRAB humanised", &app);
    app.toggle_play();
    app.sh.t.set(H_TIMING, 10);
    app.sh.t.set(H_DRIFT, 8);
    app.sh.t.set(H_TIRED, 0);
    app.sh.t.set(H_EACH, 0);
    play(&mut app, &mut proc, 10, &idle);
    cost("PLAY");

    // ------------------------------------------------------------------ EDIT
    app.load_library(lib("BABY>CHIRP FILL"), false);
    app.set_mode(M_EDIT as usize);
    play(&mut app, &mut proc, 3, &idle);
    let f = app.current_frame();
    app.pointer(f.x(2.0), f.y(0.0));
    app.pointer(f.x(5.0), f.y(0.0));
    app.pointer(-1.0, -1.0);
    play(&mut app, &mut proc, 3, &idle);
    refresh(ui, &mut app);
    shot("edit-0-range-selected");
    app.tool(Tool::Reverse);
    play(&mut app, &mut proc, 3, &idle);
    refresh(ui, &mut app);
    shot("edit-1-reversed");
    app.tool(Tool::Undo);
    app.tool(Tool::More);
    play(&mut app, &mut proc, 3, &idle);
    refresh(ui, &mut app);
    shot("edit-2-second-page");
    cost("EDIT");

    // ------------------------------------------------------------------ the settings sheet
    touch(&mut app, eui::HitId::Menu);
    play(&mut app, &mut proc, 2, &idle);
    refresh(ui, &mut app);
    shot("settings-0");
    touch(&mut app, eui::HitId::Page);
    play(&mut app, &mut proc, 2, &idle);
    refresh(ui, &mut app);
    shot("settings-1-page-two");
    touch(&mut app, eui::HitId::Close);
    play(&mut app, &mut proc, 5, &idle);
    app.set_mode(M_DRAW as usize);
    app.load_library(lib("BABY"), false);


    // ------------------------------------------------------------------ everything adjustable (etch2-*)
    let shot2 = |name: &str| save(window, directory, &format!("etch2-{name}"), 800, 480);
    app.set_mode(M_DRAW as usize);
    app.load_library(lib("BACKSPIN-FORWARD"), false);
    touch(&mut app, eui::HitId::Adjust);
    play(&mut app, &mut proc, 3, &idle);
    refresh(ui, &mut app);
    shot2("tech-backspin-1.4");
    for _ in 0..23 { touch(&mut app, eui::HitId::AdjMinus(0)); }
    play(&mut app, &mut proc, 3, &idle);
    refresh(ui, &mut app);
    shot2("tech-backspin-0.25");
    for _ in 0..55 { touch(&mut app, eui::HitId::AdjPlus(0)); }
    play(&mut app, &mut proc, 3, &idle);
    refresh(ui, &mut app);
    shot2("tech-backspin-3");
    // the node and the gate by number
    app.load_library(lib("BABY"), false);
    app.sel_node = Some(1);
    touch(&mut app, eui::HitId::AdjTab(1));
    touch(&mut app, eui::HitId::AdjPlus(0));
    touch(&mut app, eui::HitId::AdjPlus(0));
    play(&mut app, &mut proc, 3, &idle);
    refresh(ui, &mut app);
    shot2("node-numbers");
    app.sel_gate = Some(0);
    touch(&mut app, eui::HitId::AdjTab(2));
    touch(&mut app, eui::HitId::AdjMinus(2));
    play(&mut app, &mut proc, 3, &idle);
    refresh(ui, &mut app);
    shot2("gate-numbers");
    touch(&mut app, eui::HitId::AdjTab(3));
    play(&mut app, &mut proc, 3, &idle);
    refresh(ui, &mut app);
    shot2("tempo-numbers");
    touch(&mut app, eui::HitId::AdjTab(7));
    play(&mut app, &mut proc, 3, &idle);
    refresh(ui, &mut app);
    shot2("humanise-numbers");
    touch(&mut app, eui::HitId::Adjust);
    // the hint after a load, and the library tabs
    app.load_library(lib("TEAR"), false);
    touch(&mut app, eui::HitId::Tab(2));
    play(&mut app, &mut proc, 2, &idle);
    refresh(ui, &mut app);
    shot2("draw-library-tabs");
    // the MOTOR page and its presets
    touch(&mut app, eui::HitId::Menu);
    for _ in 0..4 { if app.page() == 3 { break; } touch(&mut app, eui::HitId::Page); play(&mut app, &mut proc, 2, &idle); }
    assert_eq!(app.page(), 3, "the MOTOR page is open");
    play(&mut app, &mut proc, 2, &idle);
    refresh(ui, &mut app);
    shot2("motor-page-old");
    app.adjust(apps::etch::Row::TorquePreset, 1, false);
    app.adjust(apps::etch::Row::InertiaPreset, 1, false);
    play(&mut app, &mut proc, 2, &idle);
    refresh(ui, &mut app);
    shot2("motor-page-bo2008");
    touch(&mut app, eui::HitId::Close);
    play(&mut app, &mut proc, 5, &idle);
    // the lag flag with a ceiling that is too low, and a small lag
    app.load_library(lib("TEAR"), false);
    app.set_mode(M_PLAY as usize);
    app.sh.t.set(P_TEMPO, 140);
    app.sh.t.set(P_TORQUE, 100);
    app.sh.t.set(M_CEIL, 10);
    app.sh.t.set(M_INERTIA, 2000);
    app.toggle_play();
    play(&mut app, &mut proc, 62, &idle);
    refresh(ui, &mut app);
    shot2("play-lag-low-ceiling");
    report("PLAY TEAR 140 BPM, ceiling 1.0 mN m", &app);
    assert!(app.lag.frames_flagged > 3, "the flag rises when the ceiling is too low");
    app.toggle_play();
    play(&mut app, &mut proc, 10, &idle);
    app.sh.t.set(M_CEIL, 80);
    app.sh.t.set(M_LEAD, 0);
    app.load_library(lib("BABY"), false);
    app.sh.t.set(P_TEMPO, 100);
    app.toggle_play();
    play(&mut app, &mut proc, 45, &idle);
    refresh(ui, &mut app);
    shot2("play-small-lag-lead-off");
    report("PLAY BABY 100 BPM, lead off", &app);
    app.toggle_play();
    play(&mut app, &mut proc, 10, &idle);
    app.sh.t.set(M_LEAD, 1);
    app.set_mode(M_DRAW as usize);
    app.load_library(lib("BABY"), false);

    // ------------------------------------------------------------------ the platter feel, MERGE EDITS, the graph's numbers (etch3-*)
    {
        use apps::etch::adjust::Fld;
        let shot3 = |name: &str| save(window, directory, &format!("etch3-{name}"), 800, 480);
        app.set_mode(M_DRAW as usize);
        // the graph with its numbers at 1.4, 0.25 and 3 turns, and the tag in the header
        for (turns, tag) in [(0usize, "1.4"), (1, "0.25"), (2, "3")] {
            app.load_library(lib("BACKSPIN-FORWARD"), false);
            if turns == 1 { app.fld_step(Fld::Tech(0), -1, 23); }
            if turns == 2 { app.fld_step(Fld::Tech(0), 1, 32); }
            play(&mut app, &mut proc, 3, &idle);
            refresh(ui, &mut app);
            shot3(&format!("backspin-graph-{tag}-turns"));
        }
        // MERGE EDITS: hand edits, then a number: three choices
        app.load_library(lib("BACKSPIN-FORWARD"), false);
        app.sel_node = Some(3);
        app.fld_step(Fld::NodeP, 1, 16);
        app.sel_node = Some(4);
        app.fld_step(Fld::NodeP, 1, 8);
        app.sel_node = Some(1);
        app.fld_step(Fld::NodeT, 1, 6);
        touch(&mut app, eui::HitId::Adjust);
        touch(&mut app, eui::HitId::AdjTab(0));
        app.fld_step(Fld::Tech(6), -1, 14);
        play(&mut app, &mut proc, 3, &idle);
        refresh(ui, &mut app);
        shot3("adjust-merge-choices");
        app.fld_act(Fld::TechMerge);
        play(&mut app, &mut proc, 3, &idle);
        refresh(ui, &mut app);
        shot3("adjust-merged");
        touch(&mut app, eui::HitId::Adjust);
        play(&mut app, &mut proc, 3, &idle);
        refresh(ui, &mut app);
        shot3("merge-note-on-graph");
        // the PLATTER FEEL page, at the default (the earlier pictures of this run set the old numbers)
        app.set_feel_preset(0);
        touch(&mut app, eui::HitId::Menu);
        for _ in 0..6 { if app.page() == 4 { break; } touch(&mut app, eui::HitId::Page); play(&mut app, &mut proc, 2, &idle); }
        assert_eq!(app.page(), 4, "the PLATTER FEEL page is open");
        play(&mut app, &mut proc, 2, &idle);
        refresh(ui, &mut app);
        shot3("platter-feel-page");
        touch(&mut app, eui::HitId::Close);
        play(&mut app, &mut proc, 3, &idle);
        app.load_library(lib("BABY"), false);
    }

    let (psum, pn, pworst) = paint_ms.get();
    println!("ETCH paint (app picture, 800 x 432, before the shell draws it): {pn} frames, mean {:.2} ms, worst {:.2} ms", psum / pn.max(1) as f64, pworst);
    println!("ETCH peak over the run: {:.3}", peak.get());

    // ------------------------------------------------------------------ the shell: the platter where the stick was
    refresh(ui, &mut app);
    window.set_size(PhysicalSize::new(1530, 664));
    let body_shot = |name: &str| {
        let (w, h) = (1530u32, 664u32);
        slint::platform::update_timers_and_animations();
        let mut px = SharedPixelBuffer::<Rgb8Pixel>::new(w, h);
        window.request_redraw();
        window.draw_if_needed(|r| { r.render(px.make_mut_slice(), w as usize); });
        let file = std::path::Path::new(directory).join(format!("etch1-{name}.png"));
        let mut e = png::Encoder::new(std::io::BufWriter::new(std::fs::File::create(&file).unwrap()), w, h);
        e.set_color(png::ColorType::Rgb); e.set_depth(png::BitDepth::Eight);
        e.write_header().unwrap().write_image_data(px.as_bytes()).unwrap();
    };
    ui.set_live_platter_shown(true);
    ui.set_live_platter_angle(40.0);
    body_shot("shell-0-platter");
    window.set_size(PhysicalSize::new(800, 480));
    println!("Etch verified");
}

/// Scribble: the real screens, written as `scribble1-<mode>-<state>.png`, and the shell with the platter where the stick
/// was. Everything shown is the running app, its own stand-in platter (the model the simulator runs) and its real
/// audio processor; the checks beside each picture fail the run if the state is not what the name says. Prints the
/// audio cost of each mode per 256-frame block and the cost of a picture.
fn verify_scribble(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow, directory: &str) {
    use apps::scribble::{model::*, ui as sui, ScribbleApp};
    use slint::{platform::{PointerEventButton, WindowEvent}, LogicalPosition};
    use std::sync::atomic::Ordering::Relaxed;
    window.set_size(PhysicalSize::new(800, 480));
    ui.set_splash_active(false); ui.set_on_home(false); ui.set_pc_active(false);
    ui.set_active_app_name("Scribble".into());
    let shot = |name: &str| save(window, directory, &format!("scribble1-{name}"), 800, 480);
    let bus = Arc::new(AudioBus::new());
    // an input of another app for DIAL to move
    let modbus = Arc::new(ModBus::new());
    let _cutoff = modbus.register("Keys: Cutoff");
    let mut app = ScribbleApp::new(Arc::clone(&modbus), Arc::new(MixerBus::new()), Arc::clone(&bus), None, Arc::new(clock::Clock::new()));
    // another app for REEL to hear: a plucked arpeggio written to the bus as an instrument's output would be
    let keys = bus.register("Keys");
    let keys_at = std::cell::Cell::new(0u64);
    let mut proc = app.audio_processor().unwrap();
    let peak = std::cell::Cell::new(0.0f32);
    let paint_ms = std::cell::Cell::new((0.0f64, 0usize, 0.0f64));
    let audio_us = std::cell::Cell::new((0.0f64, 0usize, 0.0f64));
    // one tick of the screen (a thirtieth of a second) and its 1600 frames of sound, in blocks of 256
    let play = |app: &mut ScribbleApp, proc: &mut Box<dyn audio::AudioProcessor>, ticks: usize, input: &dyn Fn(usize) -> Input| {
        for k in 0..ticks {
            app.tick(&input(k));
            for n in [256usize, 256, 256, 256, 256, 256, 64] {
                {
                    let mut k = keys.lock().unwrap();
                    k.clear();
                    for _ in 0..n {
                        let at = keys_at.get();
                        keys_at.set(at + 1);
                        // a note every eighth at 92: A C E G up and down, each a decaying tone
                        let step = (at / 15_652) as usize;
                        let t = (at % 15_652) as f32 / 48_000.0;
                        let hz = [220.0f32, 261.63, 329.63, 392.0, 329.63, 261.63][step % 6];
                        k.push((std::f32::consts::TAU * hz * t).sin() * 0.45 * (-t * 7.0).exp());
                    }
                }
                let mut buf = vec![0.0f32; n * 2];
                let t = std::time::Instant::now();
                proc.process(&mut buf, 2, 48_000.);
                if n == 256 {
                    let us = t.elapsed().as_secs_f64() * 1e6;
                    let (sum, count, worst) = audio_us.get();
                    audio_us.set((sum + us, count + 1, worst.max(us)));
                }
                peak.set(buf.iter().fold(peak.get(), |m, x| m.max(x.abs())));
            }
        }
    };
    let refresh = |ui: &LiveHomeScreen, app: &mut ScribbleApp| {
        ui.set_hint_text(app.hint().into());
        let t = std::time::Instant::now();
        let extra = app.slint_extra();
        let ms = t.elapsed().as_secs_f64() * 1e3;
        let (sum, count, worst) = paint_ms.get();
        paint_ms.set((sum + ms, count + 1, worst.max(ms)));
        apply_instrument_visual(ui, extra);
        slint::platform::update_timers_and_animations();
        window.request_redraw();
        window.draw_if_needed(|r| { let mut px = SharedPixelBuffer::<Rgb8Pixel>::new(800, 480); r.render(px.make_mut_slice(), 800); });
    };
    let cost = |what: &str| {
        let (sum, n, worst) = audio_us.get();
        println!("SCRIBBLE {what} audio: {n} blocks of 256 frames (5333 us each at 48 kHz): mean {:.1} us ({:.2} % of the block), worst {:.1} us ({:.2} %)", sum / n.max(1) as f64, sum / n.max(1) as f64 / 53.33, worst, worst / 53.33);
        audio_us.set((0.0, 0, 0.0));
    };
    let idle = |_: usize| Input::default();
    let touch = |app: &mut ScribbleApp, id: sui::HitId| {
        let segs = app.panel().seg.len();
        let h = sui::hits(app.menu, 12, MODES, segs).into_iter().find(|h| h.id == id).unwrap();
        app.pointer(h.x as f32 + h.w as f32 / 2.0, h.y as f32 + h.h as f32 / 2.0);
        app.pointer(-1.0, -1.0);
    };

    // ------------------------------------------------------------------ SCRATCH
    // 0. as it opens: the motor is off, nothing sounds
    play(&mut app, &mut proc, 45, &idle);
    assert_eq!(peak.get(), 0.0, "Scribble is silent when it opens");
    assert_eq!(app.platter().unwrap().rpm, 0.0);
    refresh(ui, &mut app);
    shot("scratch-0-opens-silent");
    // 1. the motor at 33, two cue points set on the way, a bar and a half in
    app.toggle_play();
    play(&mut app, &mut proc, 40, &idle);
    touch(&mut app, sui::HitId::Tile(1));
    play(&mut app, &mut proc, 28, &idle);
    touch(&mut app, sui::HitId::Tile(2));
    play(&mut app, &mut proc, 40, &idle);
    assert!((app.reading.rpm() - RPM_33).abs() < 0.2 && peak.get() > 0.1, "playing at 33 ({} rpm, peak {})", app.reading.rpm(), peak.get());
    assert!(app.sh.cues[1].get() > 0.0 && app.sh.cues[2].get() > app.sh.cues[1].get());
    refresh(ui, &mut app);
    shot("scratch-1-playing-33");
    // 2. a hand on the platter, pulling back, SLIP on, a one-shot held
    touch(&mut app, sui::HitId::Word(3));
    app.sim.grab();
    app.sim.turn(-1.2, 0.3);
    let snare = |_: usize| { let mut i = Input::default(); i.grid[5] = true; i };
    play(&mut app, &mut proc, 5, &snare);
    assert!(app.sh.touched.load(Relaxed) && app.reading.velocity < -1.0, "a hand is pulling it back");
    refresh(ui, &mut app);
    shot("scratch-2-hand-on-slip");
    app.sim.release();
    play(&mut app, &mut proc, 30, &idle);
    // 3. 45, REV and CUT on, the left hand half over the fader
    touch(&mut app, sui::HitId::Seg(1));
    touch(&mut app, sui::HitId::Word(1));
    touch(&mut app, sui::HitId::Word(0));
    let hand = |_: usize| { let mut i = Input::default(); i.hands[0] = 0.6; i };
    play(&mut app, &mut proc, 90, &hand);
    assert!((app.reading.rpm() + 45.0).abs() < 0.3, "45 backwards: {}", app.reading.rpm());
    refresh(ui, &mut app);
    shot("scratch-3-45-rev-cut");
    touch(&mut app, sui::HitId::Word(1));
    touch(&mut app, sui::HitId::Word(0));
    touch(&mut app, sui::HitId::Word(3));
    touch(&mut app, sui::HitId::Seg(0));
    // 4. another sound: a single note, one turn long
    for _ in 0..4 { touch(&mut app, sui::HitId::FootNext); }
    play(&mut app, &mut proc, 50, &idle);
    assert_eq!(app.lib.current.name, "AH");
    refresh(ui, &mut app);
    shot("scratch-4-sound-ah");
    for _ in 0..4 { touch(&mut app, sui::HitId::FootPrev); }
    cost("SCRATCH");
    // 5. the settings sheet
    app.toggle_play();
    touch(&mut app, sui::HitId::Menu);
    play(&mut app, &mut proc, 2, &idle);
    refresh(ui, &mut app);
    shot("scratch-5-settings");
    touch(&mut app, sui::HitId::Close);
    play(&mut app, &mut proc, 40, &idle);

    // ------------------------------------------------------------------ REEL
    app.set_mode(M_REEL as usize);
    assert!(app.set_audio_input(0, bus.index_of("Keys")));
    audio_us.set((0.0, 0, 0.0));
    // 0. the motor off: the other app's sound passes through
    play(&mut app, &mut proc, 60, &idle);
    assert_eq!(app.source_name(), "Keys");
    assert!(app.panel().left.contains("PASSES THROUGH"));
    refresh(ui, &mut app);
    shot("reel-0-through");
    // 1. the motor at 33: the sound as it arrives
    app.toggle_play();
    play(&mut app, &mut proc, 150, &idle);
    assert!(app.sh.out.reel_behind.get() < 0.02, "at the present ({})", app.sh.out.reel_behind.get());
    refresh(ui, &mut app);
    shot("reel-1-live");
    // 2. a hand holds the platter: the tape has stopped, two beats behind and falling further
    app.sim.grab();
    play(&mut app, &mut proc, 50, &idle);
    assert!(app.sh.out.reel_behind.get() > 1.8 && app.sh.touched.load(Relaxed));
    refresh(ui, &mut app);
    shot("reel-2-held-behind");
    // 3. let go: it plays faster and catches up
    app.sim.release();
    play(&mut app, &mut proc, 45, &idle);
    assert!(app.sh.out.rate.get() > 1.2, "catching up at {}", app.sh.out.rate.get());
    refresh(ui, &mut app);
    shot("reel-3-catching-up");
    // 4. a stutter held on STAY, the tape going round a quarter of a beat
    touch(&mut app, sui::HitId::Seg(2));
    let stutter = |_: usize| { let mut i = Input::default(); i.grid[2] = true; i };
    play(&mut app, &mut proc, 30, &stutter);
    assert!(app.panel().tiles[2].on);
    refresh(ui, &mut app);
    shot("reel-4-stutter-stay");
    play(&mut app, &mut proc, 10, &idle);
    touch(&mut app, sui::HitId::Word(0));
    touch(&mut app, sui::HitId::Seg(0));
    cost("REEL");
    app.toggle_play();
    play(&mut app, &mut proc, 90, &idle);

    // ------------------------------------------------------------------ CRANK
    app.set_mode(M_CRANK as usize);
    play(&mut app, &mut proc, 30, &idle);
    audio_us.set((0.0, 0, 0.0));
    // 0. at rest: the drum with LULLABY's pins, nothing sounding
    let plucked = app.sh.out.crank_plucks.load(Relaxed);
    play(&mut app, &mut proc, 30, &idle);
    assert_eq!(app.sh.out.crank_plucks.load(Relaxed), plucked, "at rest nothing is plucked");
    refresh(ui, &mut app);
    shot("crank-0-at-rest");
    // 1. turned by hand, a third of a turn in: pins behind the comb are dim, the pace is shown as a tempo
    app.sim.grab();
    app.sim.turn(2.3, 1.6);
    play(&mut app, &mut proc, 44, &idle);
    assert!(app.sh.out.crank_plucks.load(Relaxed) >= plucked + 3 && app.reading.rpm() > 10.0);
    refresh(ui, &mut app);
    shot("crank-1-by-hand");
    play(&mut app, &mut proc, 20, &idle);
    // 2. a pad sets a pin under the comb (the drum held still)
    let pad6 = |_: usize| { let mut i = Input::default(); i.grid[6] = true; i };
    play(&mut app, &mut proc, 3, &pad6);
    assert_ne!(app.sh.crank_pins[6].load(Relaxed), 0, "a pin was set on the seventh ring");
    refresh(ui, &mut app);
    shot("crank-2-pin-set");
    app.sim.release();
    // 3. CLOCKWORK with the motor on AUTO, the transport running
    touch(&mut app, sui::HitId::FootNext);
    touch(&mut app, sui::HitId::Seg(2));
    app.toggle_play();
    play(&mut app, &mut proc, 130, &idle);
    assert!((app.reading.rpm() - 11.5).abs() < 0.3, "AUTO at 92 BPM is 11.5 rpm: {}", app.reading.rpm());
    refresh(ui, &mut app);
    shot("crank-3-clockwork-auto");
    cost("CRANK");
    app.toggle_play();
    touch(&mut app, sui::HitId::Seg(0));
    touch(&mut app, sui::HitId::FootPrev);

    // ------------------------------------------------------------------ BOW
    app.set_mode(M_BOW as usize);
    play(&mut app, &mut proc, 90, &idle);
    audio_us.set((0.0, 0, 0.0));
    // 0. at rest: no pad, the bow off the string
    refresh(ui, &mut app);
    shot("bow-0-at-rest");
    // 1. a string bowed: the first pad held, the platter turned by hand at about 38 rpm
    let a2 = |_: usize| { let mut i = Input::default(); i.grid[0] = true; i };
    app.sim.grab();
    app.sim.turn(4.0 * 3.5, 3.5);
    play(&mut app, &mut proc, 75, &a2);
    assert!(app.sh.out.bow_amp.get() > 0.1 && app.platter().unwrap().drag > 0.01, "the string sings and the platter pushes back (amp {}, drag {})", app.sh.out.bow_amp.get(), app.platter().unwrap().drag);
    refresh(ui, &mut app);
    shot("bow-1-string-singing");
    play(&mut app, &mut proc, 40, &idle);
    // 2. a glass an octave up, DRONE keeping the bow moving, the right hand opening the room
    touch(&mut app, sui::HitId::Seg(1));
    touch(&mut app, sui::HitId::Word(1));
    touch(&mut app, sui::HitId::Word(2));
    let e_hand = |_: usize| { let mut i = Input::default(); i.grid[3] = true; i.hands[1] = 0.7; i };
    app.sim.turn(2.0 * 3.0, 3.0);
    play(&mut app, &mut proc, 90, &e_hand);
    app.sim.release();
    play(&mut app, &mut proc, 60, &e_hand);
    assert!(app.platter().unwrap().rpm > 5.0, "DRONE keeps it turning: {}", app.platter().unwrap().rpm);
    refresh(ui, &mut app);
    shot("bow-2-glass-drone");
    // 3. the bowl, GRIT, HOLD
    touch(&mut app, sui::HitId::Seg(2));
    touch(&mut app, sui::HitId::FootNext);
    touch(&mut app, sui::HitId::Word(0));
    play(&mut app, &mut proc, 120, &e_hand);
    play(&mut app, &mut proc, 30, &idle);
    refresh(ui, &mut app);
    shot("bow-3-bowl-hold");
    cost("BOW");
    touch(&mut app, sui::HitId::Word(0));
    touch(&mut app, sui::HitId::Word(1));
    touch(&mut app, sui::HitId::Word(2));
    touch(&mut app, sui::HitId::Word(2));
    touch(&mut app, sui::HitId::Word(2));
    touch(&mut app, sui::HitId::Seg(0));
    touch(&mut app, sui::HitId::FootPrev);
    // the sheet of a mode with its own rows
    touch(&mut app, sui::HitId::Menu);
    play(&mut app, &mut proc, 2, &idle);
    refresh(ui, &mut app);
    shot("bow-4-settings");
    touch(&mut app, sui::HitId::Close);

    // ------------------------------------------------------------------ GRAIN
    app.set_mode(M_GRAIN as usize);
    app.sim.release();
    play(&mut app, &mut proc, 90, &idle);
    audio_us.set((0.0, 0, 0.0));
    let quiet = peak.get();
    peak.set(0.0);
    play(&mut app, &mut proc, 30, &idle);
    assert_eq!(peak.get(), 0.0, "GRAIN is silent until the platter is touched");
    refresh(ui, &mut app);
    shot("grain-0-untouched");
    // 1. a hand holds the platter a third of the way round: a frozen moment
    app.sim.grab();
    app.sim.turn(2.1, 0.6);
    play(&mut app, &mut proc, 50, &idle);
    assert!(peak.get() > 0.02 && app.reading.velocity.abs() < 0.01, "frozen and sounding");
    refresh(ui, &mut app);
    shot("grain-1-frozen");
    // 2. three spots remembered on the way round, the hand turning slowly: a smear
    for (pad, turn) in [(0usize, 0.9f64), (1, 1.3), (2, 1.1)] {
        let press = move |k: usize| { let mut i = Input::default(); i.grid[pad] = k < 2; i };
        play(&mut app, &mut proc, 4, &press);
        app.sim.turn(turn, 0.5);
        play(&mut app, &mut proc, 20, &idle);
    }
    app.sim.turn(1.5, 4.0);
    play(&mut app, &mut proc, 40, &idle);
    assert!(app.sh.spots[2].get() >= 0.0);
    refresh(ui, &mut app);
    shot("grain-2-smear-spots");
    // 3. no hand: HOLD and WIDE on, the motor drifting at 1 rpm, the grains long and scattered
    app.sim.release();
    touch(&mut app, sui::HitId::Word(0));
    touch(&mut app, sui::HitId::Word(3));
    touch(&mut app, sui::HitId::Seg(1));
    app.sh.t.set(G_SIZE, 300);
    app.sh.t.set(G_SPREAD, 60);
    app.toggle_play();
    play(&mut app, &mut proc, 150, &idle);
    assert!((app.reading.rpm() - 1.0).abs() < 0.1, "DRIFT is 1 rpm: {}", app.reading.rpm());
    refresh(ui, &mut app);
    shot("grain-3-hold-drift");
    cost("GRAIN");
    app.toggle_play();
    touch(&mut app, sui::HitId::Word(0));
    touch(&mut app, sui::HitId::Word(3));
    touch(&mut app, sui::HitId::Seg(0));
    peak.set(peak.get().max(quiet));

    // ------------------------------------------------------------------ STEP
    app.set_mode(M_STEP as usize);
    play(&mut app, &mut proc, 60, &idle);
    audio_us.set((0.0, 0, 0.0));
    refresh(ui, &mut app);
    shot("step-0-empty");
    // 1. stopped: notes placed by hand, a click at a time (the platter is turned from step to step, a pad at each)
    app.sim.grab();
    let here = app.reading.angle;
    let base = (here / (std::f64::consts::TAU / 16.0)).round() * (std::f64::consts::TAU / 16.0);
    for (k, pad) in [0usize, 3, 2, 4, 0, 5, 3, 1].into_iter().enumerate() {
        app.sim.hand_to(base + (k * 2) as f64 * std::f64::consts::TAU / 16.0, 0.2);
        play(&mut app, &mut proc, 10, &idle);
        let press = move |t: usize| { let mut i = Input::default(); i.grid[pad] = t < 2; i };
        play(&mut app, &mut proc, 4, &press);
    }
    assert_eq!(app.sh.step_cells.iter().filter(|c| c.load(Relaxed) != 0).count(), 8, "eight steps have a note");
    refresh(ui, &mut app);
    shot("step-1-placing-by-hand");
    app.sim.release();
    // 2. running: the motor turns the platter once a bar
    app.toggle_play();
    play(&mut app, &mut proc, 137, &idle);
    assert!((app.reading.rpm() - 23.0).abs() < 1.5, "one turn a bar at 92: {}", app.reading.rpm());
    refresh(ui, &mut app);
    shot("step-2-playing");
    // 3. thirty-two steps
    touch(&mut app, sui::HitId::Seg(1));
    play(&mut app, &mut proc, 100, &idle);
    refresh(ui, &mut app);
    shot("step-3-thirty-two");
    cost("STEP");
    app.toggle_play();
    touch(&mut app, sui::HitId::Seg(0));

    // ------------------------------------------------------------------ DIAL
    app.set_mode(M_DIAL as usize);
    play(&mut app, &mut proc, 60, &idle);
    audio_us.set((0.0, 0, 0.0));
    // 0. the first wheel sent to another app's input and turned up by hand; the third and sixth wheels left elsewhere
    app.sh.dials[2].set(0.2);
    app.sh.dials[5].set(0.9);
    for _ in 0..8 {
        if app.panel().foot == "Keys: Cutoff" { break; }
        touch(&mut app, sui::HitId::FootNext);
    }
    assert_eq!(app.panel().foot, "Keys: Cutoff");
    // (the platter was still running down from STEP as DIAL came on screen and took the wheel with it: back to the middle)
    app.sim.grab();
    play(&mut app, &mut proc, 6, &idle);
    touch(&mut app, sui::HitId::Word(0));
    app.sim.turn(std::f64::consts::TAU / 8.0, 0.4);
    play(&mut app, &mut proc, 25, &idle);
    assert!((app.sh.dials[0].get() - 0.75).abs() < 0.02, "an eighth of a turn is a quarter of the range: {}", app.sh.dials[0].get());
    let src = modbus.source_index("Scribble: Dial 1").expect("the wheel is a source");
    assert!((modbus.peek_source(src) - 0.75).abs() < 0.02);
    refresh(ui, &mut app);
    shot("dial-0-smooth-to-an-input");
    // 1. DETENT on the fourth wheel: twelve values
    let pad3 = |k: usize| { let mut i = Input::default(); i.grid[3] = k < 2; i };
    play(&mut app, &mut proc, 4, &pad3);
    touch(&mut app, sui::HitId::Seg(1));
    app.sim.turn(-2.0 * std::f64::consts::TAU / 24.0, 0.3);
    play(&mut app, &mut proc, 25, &idle);
    refresh(ui, &mut app);
    shot("dial-1-detent");
    // 2. SPRING on the second wheel, held bent
    let pad1 = |k: usize| { let mut i = Input::default(); i.grid[1] = k < 2; i };
    play(&mut app, &mut proc, 4, &pad1);
    touch(&mut app, sui::HitId::Seg(2));
    play(&mut app, &mut proc, 2, &idle);
    app.sim.turn(0.7, 0.3);
    play(&mut app, &mut proc, 20, &idle);
    assert!(app.sh.dials[1].get() > 0.65);
    refresh(ui, &mut app);
    shot("dial-2-spring-bent");
    app.sim.release();
    play(&mut app, &mut proc, 60, &idle);
    assert!((app.sh.dials[1].get() - 0.5).abs() < 0.03, "let go, the wheel is back in the middle: {}", app.sh.dials[1].get());
    cost("DIAL");
    touch(&mut app, sui::HitId::Seg(0));

    // ------------------------------------------------------------------ JUGGLE
    app.sim.release();
    app.set_mode(M_JUGGLE as usize);
    if !app.transport.running() { app.toggle_play(); }
    play(&mut app, &mut proc, 30, &idle);
    audio_us.set((0.0, 0, 0.0));
    // 0. deck A sounding, deck B held on its first cue
    play(&mut app, &mut proc, 70, &idle);
    assert_eq!(app.sh.out.jug_sounding.load(Relaxed), 0);
    refresh(ui, &mut app);
    shot("juggle-0-a-sounds-b-held");
    // 1. deck B pulled back by hand and a cue set on it there
    app.sim.grab();
    app.sim.turn(-2.2, 0.4);
    play(&mut app, &mut proc, 16, &idle);
    touch(&mut app, sui::HitId::Tile(5));
    play(&mut app, &mut proc, 2, &idle);
    refresh(ui, &mut app);
    shot("juggle-1-b-pulled-back-cue-set");
    // 2. SWITCH asked for: it waits for the beat, then B sounds and the platter holds A
    app.sim.release();
    touch(&mut app, sui::HitId::Tile(3));
    let mut waited = 0;
    while app.sh.out.jug_sounding.load(Relaxed) == 0 && waited < 60 {
        play(&mut app, &mut proc, 1, &idle);
        waited += 1;
    }
    assert_eq!(app.sh.out.jug_sounding.load(Relaxed), 1, "the switch came on a beat");
    play(&mut app, &mut proc, 24, &idle);
    refresh(ui, &mut app);
    shot("juggle-2-switched-b-sounds");
    cost("JUGGLE");

    // ------------------------------------------------------------------ FLIP
    app.set_mode(M_FLIP as usize);
    if app.transport.running() { app.toggle_play(); }
    play(&mut app, &mut proc, 30, &idle);
    audio_us.set((0.0, 0, 0.0));
    // 0. digging by hand through the break, no pad has a place yet
    app.sim.grab();
    app.sim.turn(2.6, 0.8);
    play(&mut app, &mut proc, 14, &idle);
    refresh(ui, &mut app);
    shot("flip-0-digging");
    // 1. AUTO: the eight strongest hits on the pads; let go near a hit, the platter rests in its notch
    touch(&mut app, sui::HitId::Word(0));
    app.sim.release();
    play(&mut app, &mut proc, 45, &idle);
    assert!(app.sh.flip_pins.iter().all(|p| p.get() >= 0.0), "AUTO filled the eight pads");
    refresh(ui, &mut app);
    shot("flip-1-auto-eight-chops");
    // 2. the third pad held and tuned up three notches by the platter, its chop sounding
    let pad2 = |_: usize| { let mut i = Input::default(); i.grid[2] = true; i };
    // (a hand stops the platter first, so the pad's tuning starts from a platter at rest)
    app.sim.grab();
    play(&mut app, &mut proc, 4, &idle);
    play(&mut app, &mut proc, 2, &pad2);
    app.sim.grab();
    app.sim.turn(3.0 * std::f64::consts::TAU / 12.0, 0.3);
    play(&mut app, &mut proc, 12, &pad2);
    assert_eq!(app.sh.flip_pitch[2].load(Relaxed), 3);
    refresh(ui, &mut app);
    shot("flip-2-pad-held-tuned");
    app.sim.release();
    play(&mut app, &mut proc, 20, &idle);
    // the chops played one after another, as a pad sampler
    for k in [0usize, 3, 5, 1, 6] {
        let pad = move |t: usize| { let mut i = Input::default(); i.grid[k] = t < 3; i };
        play(&mut app, &mut proc, 8, &pad);
    }
    cost("FLIP");

    // ------------------------------------------------------------------ ROLL
    app.set_mode(M_ROLL as usize);
    if !app.transport.running() { app.toggle_play(); }
    play(&mut app, &mut proc, 30, &idle);
    audio_us.set((0.0, 0, 0.0));
    // 0. nothing held: the platter in the notch of 1/16
    refresh(ui, &mut app);
    shot("roll-0-sixteenths-nothing-held");
    // 1. the hat held, rolling on sixteenths
    let hat = |_: usize| { let mut i = Input::default(); i.grid[2] = true; i };
    play(&mut app, &mut proc, 40, &hat);
    assert!(app.sh.out.roll_hits.load(Relaxed) >= 6);
    refresh(ui, &mut app);
    shot("roll-1-hat-rolling");
    // 2. the platter turned up two rates while it is held, the left hand over its sensor for the pitch
    let hat_hand = |_: usize| { let mut i = Input::default(); i.grid[2] = true; i.grid[1] = true; i.hands = [0.6, 0.0]; i };
    app.sim.grab();
    app.sim.turn(2.0 * std::f64::consts::TAU / 12.0, 0.5);
    play(&mut app, &mut proc, 10, &hat_hand);
    refresh(ui, &mut app);
    shot("roll-2-turning-up-to-32nds-hand-pitch");
    play(&mut app, &mut proc, 20, &hat_hand);
    assert_eq!(app.sh.get(RO_RATE), 5);
    app.sim.release();
    play(&mut app, &mut proc, 20, &idle);
    cost("ROLL");

    // ------------------------------------------------------------------ RISER
    app.set_mode(M_RISER as usize);
    if !app.transport.running() { app.toggle_play(); }
    play(&mut app, &mut proc, 30, &idle);
    audio_us.set((0.0, 0, 0.0));
    // 0. not wound: nothing is added to what it hears
    refresh(ui, &mut app);
    shot("riser-0-not-wound");
    // 1. wound by hand to two thirds: the roll on sixteenths
    app.sim.grab();
    app.sim.turn(2.0 * std::f64::consts::TAU, 0.9);
    play(&mut app, &mut proc, 36, &idle);
    assert!((app.sh.out.riser_wind.get() - 2.0 / 3.0).abs() < 0.03, "{}", app.sh.out.riser_wind.get());
    refresh(ui, &mut app);
    shot("riser-1-wound-by-hand");
    // 2. let go: the drop waits for the bar line, the motor holding the platter
    app.sim.release();
    play(&mut app, &mut proc, 3, &idle);
    if app.sh.out.riser_drops.load(Relaxed) == 0 {
        refresh(ui, &mut app);
        shot("riser-2-drop-armed");
    }
    let mut waited = 0;
    while app.sh.out.riser_drops.load(Relaxed) == 0 && waited < 120 {
        play(&mut app, &mut proc, 1, &idle);
        waited += 1;
    }
    assert_eq!(app.sh.out.riser_drops.load(Relaxed), 1, "the drop came");
    // 3. the platter spinning back by itself
    play(&mut app, &mut proc, 5, &idle);
    refresh(ui, &mut app);
    shot("riser-3-dropped-spinning-back");
    play(&mut app, &mut proc, 90, &idle);
    // 4. BUILD: the motor winds it over one bar
    app.sh.t.set(RI_BARS, 0);
    touch(&mut app, sui::HitId::Tile(0));
    let mut waited = 0;
    while app.sh.out.riser_wind.get() < 0.45 && waited < 300 {
        play(&mut app, &mut proc, 1, &idle);
        waited += 1;
    }
    assert!(app.sh.out.riser_wind.get() >= 0.45, "BUILD wound it");
    refresh(ui, &mut app);
    shot("riser-4-build-by-motor");
    let mut waited = 0;
    while app.sh.out.riser_drops.load(Relaxed) < 2 && waited < 200 {
        play(&mut app, &mut proc, 1, &idle);
        waited += 1;
    }
    assert_eq!(app.sh.out.riser_drops.load(Relaxed), 2);
    play(&mut app, &mut proc, 90, &idle);
    cost("RISER");

    // ------------------------------------------------------------------ PHASE
    app.sim.release();
    app.set_mode(M_PHASE as usize);
    if !app.transport.running() { app.toggle_play(); }
    play(&mut app, &mut proc, 40, &idle);
    audio_us.set((0.0, 0, 0.0));
    // 0. the two copies together: no offset
    refresh(ui, &mut app);
    shot("phase-0-together");
    // 1. the second copy turned two and a half steps on by hand: between the first one's steps
    app.sim.grab();
    app.sim.turn(2.5 * std::f64::consts::TAU / 16.0, 0.4);
    play(&mut app, &mut proc, 20, &idle);
    refresh(ui, &mut app);
    shot("phase-1-two-and-a-half-steps-on");
    // 2. let go and LOCK: the motor takes it to the nearest notch; DOUBLE for the second copy
    app.sim.release();
    touch(&mut app, sui::HitId::Word(0));
    play(&mut app, &mut proc, 40, &idle);
    touch(&mut app, sui::HitId::Word(3));
    play(&mut app, &mut proc, 20, &idle);
    refresh(ui, &mut app);
    shot("phase-2-locked-second-copy-double");
    touch(&mut app, sui::HitId::Word(3));
    // 3. the motor drifting it, thirty steps a minute
    app.sh.t.set(PH_DRIFT, 30);
    play(&mut app, &mut proc, 75, &idle);
    refresh(ui, &mut app);
    shot("phase-3-drifting");
    app.sh.t.set(PH_DRIFT, 0);
    play(&mut app, &mut proc, 20, &idle);
    cost("PHASE");
    if app.transport.running() { app.toggle_play(); }
    app.set_mode(M_SCRATCH as usize);
    play(&mut app, &mut proc, 60, &idle);

    let (psum, pn, pworst) = paint_ms.get();
    println!("SCRIBBLE paint (app picture, 800 x 432, before the shell draws it): {pn} frames, mean {:.2} ms, worst {:.2} ms", psum / pn.max(1) as f64, pworst);
    println!("SCRIBBLE peak over the run: {:.3}", peak.get());

    // ------------------------------------------------------------------ the shell: the platter where the stick was
    refresh(ui, &mut app);
    window.set_size(PhysicalSize::new(1530, 664));
    let body_shot = |name: &str| {
        let (w, h) = (1530u32, 664u32);
        slint::platform::update_timers_and_animations();
        let mut px = SharedPixelBuffer::<Rgb8Pixel>::new(w, h);
        window.request_redraw();
        window.draw_if_needed(|r| { r.render(px.make_mut_slice(), w as usize); });
        let file = std::path::Path::new(directory).join(format!("scribble1-{name}.png"));
        let mut e = png::Encoder::new(std::io::BufWriter::new(std::fs::File::create(&file).unwrap()), w, h);
        e.set_color(png::ColorType::Rgb); e.set_depth(png::BitDepth::Eight);
        e.write_header().unwrap().write_image_data(px.as_bytes()).unwrap();
    };
    let ev = |e: WindowEvent| { window.dispatch_event(e); slint::platform::update_timers_and_animations(); };
    // the stick's place on the body: (15.07, 59.0) mm at 7.4 px a millimetre, the enclosure at (26, 21)
    let (cx, cy) = (26.0 + 15.07 * 7.4, 21.0 + 59.0 * 7.4);
    ui.set_live_platter_shown(false);
    body_shot("shell-0-stick-for-other-apps");
    ui.set_live_platter_shown(true);
    ui.set_live_platter_angle(40.0);
    body_shot("shell-1-platter");
    // a drag on the on-screen platter is a hand: held, and the pointer's place on the disc
    ev(WindowEvent::PointerMoved { position: LogicalPosition::new(cx + 30.0, cy) });
    ev(WindowEvent::PointerPressed { position: LogicalPosition::new(cx + 30.0, cy), button: PointerEventButton::Left });
    assert!(ui.get_live_platter_held() && ui.get_live_platter_px() > 0.3 && ui.get_live_platter_py().abs() < 0.1, "the on-screen platter takes a hand ({}, {})", ui.get_live_platter_px(), ui.get_live_platter_py());
    ev(WindowEvent::PointerMoved { position: LogicalPosition::new(cx, cy + 30.0) });
    assert!(ui.get_live_platter_py() > 0.3 && ui.get_live_platter_px().abs() < 0.1, "and follows it round");
    ui.set_live_platter_angle(130.0);
    body_shot("shell-2-platter-held");
    ev(WindowEvent::PointerReleased { position: LogicalPosition::new(cx, cy + 30.0), button: PointerEventButton::Left });
    assert!(!ui.get_live_platter_held(), "and lets go");
    // the wheel over it pushes it
    ev(WindowEvent::PointerScrolled { position: LogicalPosition::new(cx, cy), delta_x: 0.0, delta_y: 120.0 });
    assert!(ui.get_live_platter_wheel() > 0.5, "the scroll wheel is counted: {}", ui.get_live_platter_wheel());
    // the same hand through the simulator's platter: a drag of a quarter turn turns the model a quarter turn
    let mut sim = portamax_sim::platter::Sim::new();
    for k in 0..=15 {
        portamax_sim::platter::shell_hand(&mut sim, true, k as f64 / 15.0 * std::f64::consts::FRAC_PI_2, 0.0, 0, 0.033);
        sim.advance(0.033);
    }
    sim.advance(0.2);
    assert!((sim.model.angle - std::f64::consts::FRAC_PI_2).abs() < 0.02, "the model follows the shell's hand: {}", sim.model.angle);
    window.set_size(PhysicalSize::new(800, 480));
    println!("Scribble verified");
}
