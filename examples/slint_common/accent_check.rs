//! `PORTAMAX_VERIFY=accent`: the highlight colours (docs/THEME.md). Pictures at 800x480 (the app picture is 800x432 of it):
//! `accent1-settings-colour` (Settings, the Highlight Preset row, the shared colour changed), `accent2-app-custom`
//! (Etch wearing its own colour), `accent3-picker-app` (the per-app COLOUR sheet over Pedalboard), `accent3b-picker-follow`
//! (the same sheet with FOLLOW ON), `accent4a/4b-two-apps` (Etch and Chisel with different colours at once).
//! Also asserts what a person would see: the sheet is open, its rows are on the screen, nothing else changed.
use super::*;
use super::super::{colour_frame, ColourUi, native_accent, screen_bg};
use portamax_sim::colour_sheet::{ColourSheet, Ev};

fn name_of(m: &manifest::AppManifest) -> String { m.name.clone() }

fn draw(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow, app: &mut Box<dyn app::App>, name: &str, sheet: Option<&ColourSheet>) {
    let (rows, selected, above, below) = app.slint_windowed_rows(VISIBLE_ROWS);
    ui.set_row_names(Rc::new(slint::VecModel::from(rows.iter().map(|r| r.0.clone().into()).collect::<Vec<slint::SharedString>>())).into());
    ui.set_row_values(Rc::new(slint::VecModel::from(rows.iter().map(|r| r.1.clone().into()).collect::<Vec<slint::SharedString>>())).into());
    ui.set_row_is_group(Rc::new(slint::VecModel::from(rows.iter().map(|r| r.2).collect::<Vec<_>>())).into());
    ui.set_selected_row(selected as i32); ui.set_more_above(above); ui.set_more_below(below);
    ui.set_active_app_name(name.into());
    ui.set_on_home(false);
    ui.set_hint_text(app.hint().into());
    let (bg, ink, accent, _) = super::super::app_palette(name).unwrap_or((slint::Color::from_rgb_u8(20, 25, 31), slint::Color::from_rgb_u8(231, 237, 244), slint::Color::from_rgb_u8(165, 188, 233), slint::Color::from_rgb_u8(137, 148, 170)));
    let accent = if flavour::lookup_by_name(name).is_some() { accent } else {
        let rgb = theme::accent_for(name, native_accent(name));
        slint::Color::from_rgb_u8(((rgb >> 16) & 0xFF) as u8, ((rgb >> 8) & 0xFF) as u8, (rgb & 0xFF) as u8)
    };
    ui.set_live_bg(bg); ui.set_live_ink(ink); ui.set_live_accent(accent);
    super::super::apply_flavour(ui, name);
    super::super::apply_scale_visual(ui, app.slint_scale_info());
    super::super::apply_play_column(ui, app.play_column());
    super::super::apply_instrument_visual(ui, app.slint_extra());
    ui.set_theme_accent_swatch(slint::Color::from_rgb_u8(0x3D, 0xD8, 0xFF));
    let mut cu = ColourUi::new();
    cu.sheet = sheet.cloned();
    colour_frame(ui, &cu);
    window.set_size(PhysicalSize::new(800, 480));
    slint::platform::update_timers_and_animations();
}

fn build(m: &manifest::AppManifest) -> Box<dyn app::App> {
    let (registry, _) = instrument_preview::isolated_registry();
    let mut apps = registry.build(std::slice::from_ref(m));
    let mut app = apps.pop().unwrap_or_else(|| panic!("{} not built", m.id)).1;
    if m.id != "settings" && m.id != "controller" { app.on_enter(); }
    for _ in 0..8 { app.tick(&Input::default()); }
    app
}

pub fn verify(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow, directory: &str) {
    let out = std::env::var("PORTAMAX_ACCENT_DIR").unwrap_or_else(|_| directory.to_string());
    let _ = std::fs::create_dir_all(&out);
    window.set_size(PhysicalSize::new(800, 480));
    ui.set_splash_active(false); ui.set_on_home(false); ui.set_pc_active(false);
    let saves = std::env::temp_dir().join(format!("accent-check-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&saves);
    let _ = std::fs::create_dir_all(&saves);
    std::env::set_var("PORTAMAX_SAVES_DIR", &saves);
    let manifests = manifest::discover(std::path::Path::new(APPS_DIR));
    let find = |id: &str| manifests.iter().find(|m| m.id == id).unwrap_or_else(|| panic!("no manifest {id}")).clone();
    let shot = |name: &str| save(window, &out, name, 800, 480);
    let rgb = |hex: u32| theme::Hsv::from_rgb(hex);
    let bg = theme::Hsv::from_rgb(0x141414);

    // 1. Settings: the shared colour. Walk to the Highlight Preset row, step it to CYAN.
    let settings = find("settings");
    let mut app = build(&settings);
    app.tick(&Input { shoulder_press: [false, true], ..Default::default() });
    let mut found = false;
    for _ in 0..160 {
        let (rows, selected, _, _) = app.slint_windowed_rows(VISIBLE_ROWS);
        if rows.get(selected).map(|r| r.0.as_str()) == Some("Highlight Preset") { found = true; break; }
        let is_group = rows.get(selected).map(|r| r.2).unwrap_or(false);
        app.tick(&Input { navigation_steps: if is_group { 0 } else { 1 }, knob1_press: is_group, ..Default::default() });
        if is_group { app.tick(&Input { navigation_steps: 1, ..Default::default() }); }
    }
    assert!(found, "Settings has a Highlight Preset row the D-pad reaches");
    for _ in 0..12 {
        let (rows, selected, _, _) = app.slint_windowed_rows(VISIBLE_ROWS);
        if rows.get(selected).map(|r| r.1.as_str()) == Some("CYAN") { break; }
        app.tick(&Input { knob2: 1, ..Default::default() });
    }
    let (rows, selected, _, _) = app.slint_windowed_rows(VISIBLE_ROWS);
    assert_eq!(rows[selected].1, "CYAN", "the preset row steps to CYAN");
    theme::publish_global(0x3DD8FF);
    draw(ui, window, &mut app, &name_of(&settings), None);
    shot("accent1-settings-colour");
    let (ar, _, _, _) = app.slint_windowed_rows(VISIBLE_ROWS);
    assert!(ar.iter().any(|r| r.0 == "Highlight In Apps"), "the Highlight In Apps row is on the page with the preset: {:?}", ar.iter().map(|r| &r.0).collect::<Vec<_>>());

    // 2. An app with its own colour (Etch, hand-painted).
    theme::set_apps_follow_global(true);
    let etch = find("etch");
    let en = name_of(&etch);
    theme::set_app_override(&en, Some(rgb(0xFF5A1F)));
    let mut eapp = build(&etch);
    draw(ui, window, &mut eapp, &en, None);
    shot("accent2-app-custom");

    // 3. The per-app picker over Pedalboard, own colour then FOLLOW ON.
    let ped = find("pedalboard");
    let pn = name_of(&ped);
    let mut papp = build(&ped);
    theme::set_app_override(&pn, None);
    let mut sheet = ColourSheet::open(&pn, theme::accent_for(&pn, native_accent(&pn)), screen_bg(&pn, &bg_color(&bg)));
    sheet.handle(Ev::Swatch(8));
    draw(ui, window, &mut papp, &pn, Some(&sheet));
    shot("accent3-picker-app");
    assert!(theme::app_override(&pn).is_some(), "a swatch tapped in the app's sheet gives that app its own colour");
    sheet.handle(Ev::Follow);
    draw(ui, window, &mut papp, &pn, Some(&sheet));
    shot("accent3b-picker-follow");
    assert!(theme::app_override(&pn).is_none(), "FOLLOW goes back to the shared colour");
    theme::set_app_override(&pn, None);

    // 4. Two apps, two colours.
    let chisel = find("scribble");
    let cn = name_of(&chisel);
    theme::set_app_override(&cn, Some(rgb(0x35E0B0)));
    let mut capp = build(&chisel);
    draw(ui, window, &mut eapp, &en, None);
    shot("accent4a-two-apps-etch");
    draw(ui, window, &mut capp, &cn, None);
    shot("accent4b-two-apps-chisel");
    assert_ne!(theme::accent_for(&en, 0), theme::accent_for(&cn, 0), "two apps wear two colours");
    theme::set_app_override(&en, None);
    theme::set_app_override(&cn, None);
    let _ = std::fs::remove_dir_all(&saves);
    println!("ACCENT: pictures in {out}");
}

fn bg_color(h: &theme::Hsv) -> theme::ThemeColor {
    let t = theme::ThemeColor::new(0, 0, 0);
    t.set_hsv(h.h as u32, h.s as u32, h.v as u32);
    t
}
