//! `PORTAMAX_VERIFY=pedboards`: "I can't access my own boards in Pedalboard". The real Pedalboard app, built the way the
//! shell builds it over a private saves folder, saves three boards through the sheet (SAVE), is dropped and built again
//! over the same folder (the restart), and the sheet is opened and driven by touch. Pictures go to `PORTAMAX_PEDBOARDS_DIR`
//! (default the directory given): `pedboards1-sheet-mine`, `-sheet-empty`, `-sheet-failed-board`, `-strip`.
//! SNAP: Pedalboard has no SNAP layout and SNAP has no preset sheet, so there is no `-sheet-snap` picture to take.
use super::*;
use slint::{platform::{PointerEventButton, WindowEvent}, LogicalPosition};
use std::{cell::RefCell, rc::Rc};

use super::super::{preset_frame, PresetEv, PresetUi};

const MINE: usize = 1;
const SAVE: i32 = 1;
const ROW_Y: f32 = 72.0;
const ROW_H: f32 = 48.0;

fn grab(window: &MinimalSoftwareWindow, w: u32, h: u32) -> Vec<u8> {
    let mut px = SharedPixelBuffer::<Rgb8Pixel>::new(w, h);
    window.request_redraw();
    window.draw_if_needed(|r| { r.render(px.make_mut_slice(), w as usize); });
    px.as_bytes().to_vec()
}

fn write_png(path: &std::path::Path, px: &[u8], w: u32, h: u32) {
    let mut e = png::Encoder::new(std::io::BufWriter::new(std::fs::File::create(path).unwrap()), w, h);
    e.set_color(png::ColorType::Rgb); e.set_depth(png::BitDepth::Eight);
    e.write_header().unwrap().write_image_data(px).unwrap();
}

fn tap(window: &MinimalSoftwareWindow, x: f32, y: f32) {
    let position = LogicalPosition::new(x, y);
    window.dispatch_event(WindowEvent::PointerMoved { position });
    window.dispatch_event(WindowEvent::PointerPressed { position, button: PointerEventButton::Left });
    window.dispatch_event(WindowEvent::PointerReleased { position, button: PointerEventButton::Left });
}

pub fn verify(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow, directory: &str) {
    let out = std::env::var("PORTAMAX_PEDBOARDS_DIR").unwrap_or_else(|_| directory.to_string());
    let _ = std::fs::create_dir_all(&out);
    let out = std::path::PathBuf::from(out);
    window.set_size(PhysicalSize::new(800, 480));
    ui.set_splash_active(false); ui.set_on_home(false); ui.set_play_view(0); ui.set_pc_active(false); ui.set_active_kind(0);

    let root = std::env::temp_dir().join(format!("pedboards-check-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let pu = Rc::new(RefCell::new(PresetUi::new()));
    {
        let p = pu.clone(); ui.on_preset_row(move |i| p.borrow_mut().pending.push(PresetEv::Row(i as usize)));
        let p = pu.clone(); ui.on_preset_star(move |i| p.borrow_mut().pending.push(PresetEv::Star(i as usize)));
        let p = pu.clone(); ui.on_preset_chip(move |i| p.borrow_mut().pending.push(PresetEv::Chip(i as usize)));
        let p = pu.clone(); ui.on_preset_btn(move |i| p.borrow_mut().pending.push(PresetEv::Btn(i)));
    }
    let manifests = manifest::discover(std::path::Path::new(APPS_DIR));
    let m = manifests.iter().find(|m| m.id == "pedalboard").expect("the pedalboard manifest");
    let mut bad: Vec<String> = Vec::new();

    let build = |saves: &std::path::Path| -> Vec<(String, Box<dyn app::App>)> {
        std::env::set_var("PORTAMAX_SAVES_DIR", saves);
        let (registry, _) = instrument_preview::isolated_registry();
        let mut apps = registry.build(std::slice::from_ref(m));
        assert!(!apps.is_empty(), "pedalboard not built");
        apps[0].1.on_enter();
        for _ in 0..4 { apps[0].1.tick(&Input::default()); }
        apps
    };
    let (bg, ink, accent, _) = super::super::app_palette(&m.name).unwrap_or((slint::Color::from_rgb_u8(20, 25, 31), slint::Color::from_rgb_u8(231, 237, 244), slint::Color::from_rgb_u8(165, 188, 233), slint::Color::from_rgb_u8(137, 148, 160)));
    ui.set_live_bg(bg); ui.set_live_ink(ink); ui.set_live_accent(accent);
    super::super::apply_flavour(ui, &m.name);
    let frame = |apps: &mut Vec<(String, Box<dyn app::App>)>| {
        preset_frame(ui, &mut pu.borrow_mut(), apps, Some(0));
        slint::platform::update_timers_and_animations();
    };
    let shot = |name: &str| {
        window.set_size(PhysicalSize::new(800, 480));
        write_png(&out.join(format!("pedboards1-{name}.png")), &grab(window, 800, 480), 800, 480);
    };
    // The y offset at which the sheet sits (a tap on row 1 selects row 1), found the way preset_sheet_check does.
    let find_offset = |apps: &mut Vec<(String, Box<dyn app::App>)>| -> Option<f32> {
        for off in (-60..=80).step_by(12).map(|v| v as f32) {
            tap(window, 200.0, off + ROW_Y + ROW_H * 1.0 + ROW_H / 2.0);
            frame(apps);
            if ui.get_preset_selected() == 1 { return Some(off); }
        }
        None
    };

    // 1. Three boards saved through the sheet in one run.
    let saves = root.join("a");
    {
        let mut apps = build(&saves);
        for row in [3usize, 10, 20] {
            *pu.borrow_mut() = PresetUi::new();
            pu.borrow_mut().pending.push(PresetEv::Open(0));
            frame(&mut apps);
            pu.borrow_mut().pending.push(PresetEv::Row(row));
            frame(&mut apps);
            pu.borrow_mut().pending.push(PresetEv::Btn(SAVE));
            frame(&mut apps);
        }
        apps[0].1.on_exit();
    }
    // The player's boards file, found under the saves folder; one board gets a long name, one a category of its own, and a
    // fourth that does not read back is added (what an older or newer build might have left).
    let file = walk(&saves).into_iter().find(|p| p.file_name().is_some_and(|n| n == "presets_user.json")).expect("the boards file was written");
    let mut list: Vec<serde_json::Value> = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    if list.len() != 3 { bad.push(format!("three SAVEs wrote {} boards", list.len())); }
    if list.len() == 3 {
        list[1]["name"] = "A very long board name that keeps going".into();
        list[2]["name"] = "Night Set".into();
        list[2]["category"] = "Gigs".into();
        list.push(serde_json::json!({ "name": "From a newer pedal", "category": "User" }));
        std::fs::write(&file, serde_json::to_string_pretty(&list).unwrap()).unwrap();
    }

    // 2. The restart: a new app over the same folder. MINE lists them; a tap on a row loads that board.
    {
        let mut apps = build(&saves);
        *pu.borrow_mut() = PresetUi::new();
        pu.borrow_mut().pending.push(PresetEv::Open(0));
        frame(&mut apps);
        pu.borrow_mut().pending.push(PresetEv::Chip(MINE));
        frame(&mut apps);
        let (chip, mine, rows) = { let p = pu.borrow(); let b = p.browser().expect("the sheet is open"); (b.chip, b.mine_count(), b.rows()) };
        if chip != MINE { bad.push(format!("the MINE chip did not select MINE (chip {chip})")); }
        if mine != 4 { bad.push(format!("expected 4 boards of the player's after the restart, found {mine}")); }
        if rows.iter().filter(|r| r.broken.is_some()).count() != 1 { bad.push("the board that does not read back is not listed greyed".into()); }
        if !rows.first().is_some_and(|r| r.name == "From a newer pedal") && !rows.iter().any(|r| r.name == "Night Set") { bad.push(format!("MINE does not list the saved names: {:?}", rows.iter().map(|r| r.name.clone()).collect::<Vec<_>>())); }
        shot("sheet-mine");
        // A tap on the greyed board says why it cannot load, and loads nothing.
        pu.borrow_mut().pending.push(PresetEv::Row(0));
        frame(&mut apps);
        let note = ui.get_preset_note().to_string();
        if note.is_empty() { bad.push("a tap on the board that does not read back gave no reason".into()); }
        shot("sheet-failed-board");
        match find_offset(&mut apps) {
            None => bad.push("a tap on a MINE row did not select it".into()),
            Some(_) => {
                let (want, got) = { let p = pu.borrow(); let b = p.browser().unwrap(); (b.rows().get(1).map(|r| r.idx), b.current()) };
                if want.is_none() || want != got { bad.push(format!("tapping MINE row 2 loaded {got:?}, not {want:?}")); }
            }
        }
        apps[0].1.on_exit();
    }

    // 3. A player with no boards: MINE says so.
    {
        let mut apps = build(&root.join("empty"));
        *pu.borrow_mut() = PresetUi::new();
        pu.borrow_mut().pending.push(PresetEv::Open(0));
        frame(&mut apps);
        pu.borrow_mut().pending.push(PresetEv::Chip(MINE));
        frame(&mut apps);
        let (chip, rows) = { let p = pu.borrow(); let b = p.browser().unwrap(); (b.chip, b.rows().len()) };
        if chip != MINE || rows != 0 { bad.push(format!("an empty MINE: chip {chip}, {rows} rows")); }
        shot("sheet-empty");
        apps[0].1.on_exit();
    }

    // 4. The strip (the hint line under the board) in the board and face views.
    {
        let mut apps = build(&root.join("strip"));
        *pu.borrow_mut() = PresetUi::new();
        frame(&mut apps);
        ui.set_hint_text(apps[0].1.hint().into());
        slint::platform::update_timers_and_animations();
        if apps[0].1.hint().to_lowercase().contains("knob") { bad.push("the strip says knob".into()); }
        shot("strip");
        apps[0].1.on_exit();
    }
    let _ = std::fs::remove_dir_all(&root);
    assert!(bad.is_empty(), "pedboards: {} problems:\n{}", bad.len(), bad.join("\n"));
    println!("pedboards: ok");
}

fn walk(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut v = Vec::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() { v.extend(walk(&p)); } else { v.push(p); }
        }
    }
    v
}
