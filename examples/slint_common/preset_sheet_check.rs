//! `PORTAMAX_VERIFY=preset_sheet`: the shell's preset sheet over six apps (Rev2, June-60, Wisp, Vocoder, Hydra, Tessera).
//!
//! For each app the sheet is opened the way the shell opens it, drawn at 800x480 and 1600x900 (pictures in
//! `PORTAMAX_PRESET_DIR`, default the directory given), and driven through the real touch path: tapping a row loads that
//! preset, the chip arrows change the category, the page arrows page. The checks: the sheet lists presets, a tap on a row
//! loads exactly that preset, and the category arrow changes the category.
use super::*;
use slint::{platform::{PointerEventButton, WindowEvent}, LogicalPosition};
use std::{cell::RefCell, rc::Rc};

use super::super::{preset_frame, PresetEv, PresetUi};

const IDS: &[&str] = &["prophet", "june60", "bebot", "vocoder", "hydra", "tessera", "braids", "plaits", "dexed", "elements", "rings", "atlas", "trellis", "analog_drums", "pedalboard", "clouds", "beads", "sylph", "emcee"];
const ROW_Y: f32 = 68.0;
const ROW_H: f32 = 36.0;

fn grab(window: &MinimalSoftwareWindow, w: u32, h: u32) -> Vec<u8> {
    let mut px = SharedPixelBuffer::<Rgb8Pixel>::new(w, h);
    window.request_redraw();
    window.draw_if_needed(|r| { r.render(px.make_mut_slice(), w as usize); });
    px.as_bytes().to_vec()
}

fn tap(window: &MinimalSoftwareWindow, x: f32, y: f32) {
    let position = LogicalPosition::new(x, y);
    window.dispatch_event(WindowEvent::PointerMoved { position });
    window.dispatch_event(WindowEvent::PointerPressed { position, button: PointerEventButton::Left });
    window.dispatch_event(WindowEvent::PointerReleased { position, button: PointerEventButton::Left });
}

pub fn verify(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow, directory: &str) {
    let out = std::env::var("PORTAMAX_PRESET_DIR").unwrap_or_else(|_| directory.to_string());
    let _ = std::fs::create_dir_all(&out);
    window.set_size(PhysicalSize::new(800, 480));
    ui.set_splash_active(false); ui.set_on_home(false); ui.set_play_view(0); ui.set_pc_active(false); ui.set_active_kind(0);

    let pu = Rc::new(RefCell::new(PresetUi::new()));
    {
        let p = pu.clone(); ui.on_preset_row(move |i| p.borrow_mut().pending.push(PresetEv::Row(i as usize)));
        let p = pu.clone(); ui.on_preset_star(move |i| p.borrow_mut().pending.push(PresetEv::Star(i as usize)));
        let p = pu.clone(); ui.on_preset_chip(move |i| p.borrow_mut().pending.push(PresetEv::Chip(i as usize)));
        let p = pu.clone(); ui.on_preset_btn(move |i| p.borrow_mut().pending.push(PresetEv::Btn(i)));
    }
    let manifests = manifest::discover(std::path::Path::new(APPS_DIR));
    let (registry, _) = instrument_preview::isolated_registry();
    let mut bad: Vec<String> = Vec::new();

    // PORTAMAX_PRESET_IDS or PORTAMAX_PRESET_APPS=a,b limits the run (or names other apps); PORTAMAX_PRESET_PREFIX renames the pictures (default fix16).
    let only: Option<Vec<String>> = std::env::var("PORTAMAX_PRESET_IDS").or_else(|_| std::env::var("PORTAMAX_PRESET_APPS")).ok().map(|v| v.split(',').map(|x| x.trim().to_string()).collect());
    let prefix = std::env::var("PORTAMAX_PRESET_PREFIX").unwrap_or_else(|_| "fix16".into());
    let wanted: Vec<String> = only.unwrap_or_else(|| IDS.iter().map(|x| x.to_string()).collect());
    for id in wanted.iter().map(|x| x.as_str()) {
        let Some(m) = manifests.iter().find(|m| m.id == *id) else { bad.push(format!("{id}: no such app")); continue };
        let mut apps = registry.build(std::slice::from_ref(m));
        if apps.is_empty() { bad.push(format!("{id}: not built")); continue }
        apps[0].1.on_enter();
        for _ in 0..4 { apps[0].1.tick(&Input::default()); }
        let (bg, ink, accent, _) = super::super::app_palette(&m.name).unwrap_or((slint::Color::from_rgb_u8(20, 25, 31), slint::Color::from_rgb_u8(231, 237, 244), slint::Color::from_rgb_u8(165, 188, 233), slint::Color::from_rgb_u8(137, 148, 170)));
        ui.set_live_bg(bg); ui.set_live_ink(ink); ui.set_live_accent(accent);
        super::super::apply_flavour(ui, &m.name);

        let mut frame = |pu: &Rc<RefCell<PresetUi>>, apps: &mut Vec<(String, Box<dyn app::App>)>| {
            preset_frame(ui, &mut pu.borrow_mut(), apps, Some(0));
            slint::platform::update_timers_and_animations();
        };
        *pu.borrow_mut() = PresetUi::new();
        pu.borrow_mut().pending.push(PresetEv::Open(0));
        frame(&pu, &mut apps);
        if !pu.borrow().open { bad.push(format!("{id}: the sheet did not open")); continue; }
        let listed = pu.borrow().browser.as_ref().map_or(0, |b| b.len());
        if listed == 0 { bad.push(format!("{id}: the sheet lists nothing")); }

        window.set_size(PhysicalSize::new(800, 480));
        let first = grab(window, 800, 480);

        // Find where the sheet sits on screen: the y offset at which a tap on row 2 selects row 2.
        let mut offset = None;
        for off in (-60..=80).step_by(12).map(|v| v as f32) {
            *pu.borrow_mut() = PresetUi::new();
            pu.borrow_mut().pending.push(PresetEv::Open(0));
            frame(&pu, &mut apps);
            tap(window, 200.0, off + ROW_Y + ROW_H * 2.0 + ROW_H / 2.0);
            frame(&pu, &mut apps);
            if ui.get_preset_selected() == 2 { offset = Some(off); break; }
        }
        let Some(off) = offset else { bad.push(format!("{id}: a tap on a list row did not select it")); continue };

        // A tap on a row loads that preset: it is the one marked current afterwards.
        let want = pu.borrow().browser.as_ref().and_then(|b| b.rows().get(2).map(|r| r.idx));
        let got = pu.borrow().browser.as_ref().and_then(|b| b.current());
        if want.is_none() || want != got { bad.push(format!("{id}: tapping row 3 loaded {got:?}, not {want:?}")); }

        // The category arrow in the chip row steps to the next category.
        let chip0 = pu.borrow().browser.as_ref().map_or(0, |b| b.chip);
        tap(window, 800.0 - 46.0 + 18.0, off + 30.0 + 18.0);
        frame(&pu, &mut apps);
        let chip1 = pu.borrow().browser.as_ref().map_or(0, |b| b.chip);
        if chip1 == chip0 { bad.push(format!("{id}: the category arrow did not change the category")); }

        // Pictures.
        let slug = m.id.replace(' ', "-");
        for (w, h) in [(800u32, 480u32), (1600, 900)] {
            window.set_size(PhysicalSize::new(w, h));
            *pu.borrow_mut() = PresetUi::new();
            pu.borrow_mut().pending.push(PresetEv::Open(0));
            frame(&pu, &mut apps);
            pu.borrow_mut().pending.push(PresetEv::Row(1));
            frame(&pu, &mut apps);
            let file = std::path::Path::new(&out).join(format!("{prefix}-presets-{slug}-{w}x{h}.png"));
            let px = grab(window, w, h);
            let mut e = png::Encoder::new(std::io::BufWriter::new(std::fs::File::create(&file).unwrap()), w, h);
            e.set_color(png::ColorType::Rgb); e.set_depth(png::BitDepth::Eight);
            e.write_header().unwrap().write_image_data(&px).unwrap();
            if px == first { bad.push(format!("{id}: the {w}x{h} picture is the same as the plain screen")); }
        }
        window.set_size(PhysicalSize::new(800, 480));
        pu.borrow_mut().pending.push(PresetEv::Btn(0));
        frame(&pu, &mut apps);
        if pu.borrow().open { bad.push(format!("{id}: the close button did not close the sheet")); }
        apps[0].1.on_exit();
    }
    assert!(bad.is_empty(), "preset_sheet: {} problems:\n{}", bad.len(), bad.join("\n"));
    println!("preset_sheet: apps ok");
}
