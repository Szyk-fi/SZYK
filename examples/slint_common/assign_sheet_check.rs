//! `PORTAMAX_VERIFY=assign_sheet`: the ASSIGN sheet in a Plaits, an Orbit (play kit) and two apps that were never routed
//! before (ADSR, Chordsmith), driven through the real touch path.
//!
//! Each app: the title-bar ASSIGN chip is tapped, the sheet is drawn at 800x480, a source row is tapped, a target card is
//! tapped (the picker opens), a parameter is picked, the amount buttons are tapped, and the source meter is dragged while
//! the target's live value is read back. Learn is started from a card and given up from the banner. Pictures
//! (`assign-*.png`) go to `PORTAMAX_ASSIGN_DIR` (default the directory given). The checks are the same list a player would
//! make: the chip opens the sheet, a tap on a row selects it, a pick changes the target, an amount step changes the
//! amount, dragging the meter moves the parameter and letting go brings it back, Learn shows the banner and the banner
//! cancels it, and every other source still has its place on the list.
use super::*;
use slint::{platform::{PointerEventButton, WindowEvent}, LogicalPosition};
use std::{cell::RefCell, rc::Rc};

use super::super::{assign_post, assign_pre, AsgEv, AssignUi};

fn grab(window: &MinimalSoftwareWindow, w: u32, h: u32) -> Vec<u8> {
    let mut px = SharedPixelBuffer::<Rgb8Pixel>::new(w, h);
    window.request_redraw();
    window.draw_if_needed(|r| { r.render(px.make_mut_slice(), w as usize); });
    px.as_bytes().to_vec()
}

fn save(window: &MinimalSoftwareWindow, dir: &str, name: &str) -> Vec<u8> {
    let (w, h) = (800u32, 480u32);
    let px = grab(window, w, h);
    let file = std::path::Path::new(dir).join(format!("{name}.png"));
    let mut e = png::Encoder::new(std::io::BufWriter::new(std::fs::File::create(&file).unwrap()), w, h);
    e.set_color(png::ColorType::Rgb); e.set_depth(png::BitDepth::Eight);
    e.write_header().unwrap().write_image_data(&px).unwrap();
    px
}

fn tap(window: &MinimalSoftwareWindow, x: f32, y: f32) {
    let position = LogicalPosition::new(x, y);
    window.dispatch_event(WindowEvent::PointerMoved { position });
    window.dispatch_event(WindowEvent::PointerPressed { position, button: PointerEventButton::Left });
    window.dispatch_event(WindowEvent::PointerReleased { position, button: PointerEventButton::Left });
}

fn press(window: &MinimalSoftwareWindow, x: f32, y: f32) {
    let position = LogicalPosition::new(x, y);
    window.dispatch_event(WindowEvent::PointerMoved { position });
    window.dispatch_event(WindowEvent::PointerPressed { position, button: PointerEventButton::Left });
}

fn release(window: &MinimalSoftwareWindow, x: f32, y: f32) {
    window.dispatch_event(WindowEvent::PointerReleased { position: LogicalPosition::new(x, y), button: PointerEventButton::Left });
}

struct Rig<'a> {
    ui: &'a LiveHomeScreen,
    window: &'a MinimalSoftwareWindow,
    au: Rc<RefCell<AssignUi>>,
    name: String,
}

impl Rig<'_> {
    /// One shell frame: the sheet's events become a command, the app ticks, the view is read back.
    fn frame(&self, app: &mut Box<dyn app::App>) {
        let mut input = Input::default();
        { let mut a = self.au.borrow_mut(); assign_pre(&mut a, &mut input, 0, false); }
        app.tick(&input);
        { let mut a = self.au.borrow_mut(); assign_post(self.ui, &mut a, app.as_mut(), &self.name); }
        slint::platform::update_timers_and_animations();
    }
    fn frames(&self, app: &mut Box<dyn app::App>, n: usize) { for _ in 0..n { self.frame(app); } }
}

pub fn verify(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow, directory: &str) {
    let out = std::env::var("PORTAMAX_ASSIGN_DIR").unwrap_or_else(|_| directory.to_string());
    let _ = std::fs::create_dir_all(&out);
    if std::env::var("PORTAMAX_SAVES_DIR").is_err() {
        let scratch = std::env::temp_dir().join(format!("assign-check-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&scratch);
        std::env::set_var("PORTAMAX_SAVES_DIR", &scratch);
    }
    window.set_size(PhysicalSize::new(800, 480));
    ui.set_splash_active(false); ui.set_on_home(false); ui.set_play_view(0); ui.set_pc_active(false); ui.set_active_kind(0);

    let au = Rc::new(RefCell::new(AssignUi::new()));
    {
        let a = au.clone(); ui.on_assign_src(move |i| a.borrow_mut().pending.push(AsgEv::Src(i as usize)));
        let a = au.clone(); ui.on_assign_slot(move |i| a.borrow_mut().pending.push(AsgEv::Slot(i as usize)));
        let a = au.clone(); ui.on_assign_pick_open(move |i| a.borrow_mut().pending.push(AsgEv::PickOpen(i as usize)));
        let a = au.clone(); ui.on_assign_pick(move |i| a.borrow_mut().pending.push(AsgEv::Pick(i as usize)));
        let a = au.clone(); ui.on_assign_amount(move |i, p| a.borrow_mut().pending.push(AsgEv::Amount(i as usize, p)));
        let a = au.clone(); ui.on_assign_step(move |i, d| a.borrow_mut().pending.push(AsgEv::Step(i as usize, d)));
        let a = au.clone(); ui.on_assign_curve(move |i| a.borrow_mut().pending.push(AsgEv::Curve(i as usize)));
        let a = au.clone(); ui.on_assign_mode(move |i| a.borrow_mut().pending.push(AsgEv::Mode(i as usize)));
        let a = au.clone(); ui.on_assign_learn(move |i| a.borrow_mut().pending.push(AsgEv::Learn(i as usize)));
        let a = au.clone(); ui.on_assign_remove(move |i| a.borrow_mut().pending.push(AsgEv::Remove(i as usize)));
        let a = au.clone(); ui.on_assign_btn(move |i| a.borrow_mut().pending.push(AsgEv::Btn(i)));
        let a = au.clone(); ui.on_assign_meter(move |v, d| a.borrow_mut().pending.push(AsgEv::Meter(v, d)));
        let a = au.clone(); ui.on_assign_cancel(move || a.borrow_mut().pending.push(AsgEv::Cancel));
        let a = au.clone(); ui.on_assign_chip(move || { let mut a = a.borrow_mut(); let open = a.open; a.pending.push(if open { AsgEv::Close } else { AsgEv::Open }); });
    }
    let manifests = manifest::discover(std::path::Path::new(APPS_DIR));
    let (registry, _) = instrument_preview::isolated_registry();
    let mut bad: Vec<String> = Vec::new();

    // id, picture name, the parameter label the meter drag is expected to move (None: take the first one that moves).
    let cases: &[(&str, &str)] = &[("plaits", "assign-plaits"), ("orbit", "assign-orbit"), ("adsr", "assign-adsr"), ("chordsmith", "assign-chordsmith")];
    let only: Option<Vec<String>> = std::env::var("PORTAMAX_ASSIGN_IDS").ok().map(|v| v.split(',').map(|x| x.trim().to_string()).collect());
    for (id, shot) in cases.iter().copied() {
        if only.as_ref().is_some_and(|o| !o.iter().any(|x| x == id)) { continue; }
        let Some(m) = manifests.iter().find(|m| m.id == id) else { bad.push(format!("{id}: no such app")); continue };
        let mut apps = registry.build(std::slice::from_ref(m));
        if apps.is_empty() { bad.push(format!("{id}: not built")); continue }
        let (name, mut app) = apps.remove(0);
        app.on_enter();
        let (bg, ink, accent, _) = super::super::app_palette(&m.name).unwrap_or((slint::Color::from_rgb_u8(20, 25, 31), slint::Color::from_rgb_u8(231, 237, 244), slint::Color::from_rgb_u8(165, 188, 233), slint::Color::from_rgb_u8(40, 50, 60)));
        ui.set_live_bg(bg); ui.set_live_ink(ink); ui.set_live_accent(accent);
        super::super::apply_flavour(ui, &m.name);
        ui.set_active_app_name(m.name.as_str().into());
        *au.borrow_mut() = AssignUi::new();
        let rig = Rig { ui, window, au: au.clone(), name: name.clone() };
        for _ in 0..6 { rig.frame(&mut app); }
        if !ui.get_assign_avail() { bad.push(format!("{id}: the ASSIGN chip is not offered")); continue; }
        let plain = save(window, &out, &format!("{shot}-plain"));

        // The chip: find it along the title bar.
        let mut opened = false;
        for x in (520..=790).step_by(6) {
            tap(window, x as f32, 20.0);
            rig.frame(&mut app);
            if ui.get_assign_open() { opened = true; break; }
        }
        if !opened { bad.push(format!("{id}: tapping the ASSIGN chip did not open the sheet")); continue; }
        let first = save(window, &out, shot);
        if first == plain { bad.push(format!("{id}: the sheet looks the same as the plain screen")); }

        // The sheet sits right under the 40 px title row, 4 px up (see PresetSheet): a tap on source row 3 must select it.
        let off = 36.0f32;
        tap(window, 130.0, off + 44.0 + 3.0 * 36.0 + 18.0);
        rig.frames(&mut app, 2);
        if ui.get_assign_sel_src() != 3 { bad.push(format!("{id}: a tap on a source row did not select it")); continue; }
        let at = |x: f32, y: f32| (x, off + y);
        let tap_at = |app: &mut Box<dyn app::App>, x: f32, y: f32| { let (x, y) = at(x, y); tap(window, x, y); rig.frames(app, 2); };

        // Stick X is source 0; the first card is at panel y 40.
        tap_at(&mut app, 130.0, 44.0 + 18.0);
        let view0 = app.assign_view();
        let Some(view0) = view0 else { bad.push(format!("{id}: no view")); continue };
        if view0.sources.len() != 8 { bad.push(format!("{id}: {} sources listed, not 8", view0.sources.len())); }
        let n_slots = view0.sources[0].slots.len();
        // Give Stick X a target: through the card's picker when it has one, through ADD when it has none.
        let card_y = 44.0 + 40.0 + n_slots.saturating_sub(1) as f32 * 78.0 + 19.0;
        let add_y = 44.0 + 40.0 + n_slots as f32 * 78.0 + 18.0;
        if n_slots == 0 { tap_at(&mut app, 540.0, add_y); } else { tap_at(&mut app, 420.0, card_y); }
        let picker_open = ui.get_assign_picker_open();
        let target_names: Vec<String> = app.assign_view().map(|v| v.targets.iter().map(|t| t.label.clone()).collect()).unwrap_or_default();
        if picker_open {
            save(window, &out, &format!("{shot}-picker"));
            // Pick the second pushable parameter.
            let ok: Vec<bool> = app.assign_view().map(|v| v.targets.iter().map(|t| t.pushable).collect()).unwrap_or_default();
            let want = ok.iter().enumerate().filter(|(_, p)| **p).map(|(i, _)| i).nth(1).unwrap_or(0);
            tap_at(&mut app, 500.0, 44.0 + 40.0 + want as f32 * 36.0 + 18.0);
            let after = app.assign_view().map(|v| v.sources[0].slots.first().map(|s| s.label.clone())).flatten();
            if after.as_deref() != target_names.get(want).map(|s| s.as_str()) { bad.push(format!("{id}: picked {:?} but the slot says {after:?}", target_names.get(want))); }
            if ui.get_assign_picker_open() { bad.push(format!("{id}: the picker stayed open after a pick")); }
        } else if n_slots > 0 {
            bad.push(format!("{id}: tapping the target card did not open the picker"));
        }

        // Amount: the + button on card 0.
        let before = app.assign_view().map(|v| v.sources[0].slots.first().map_or(0, |s| s.pct)).unwrap_or(0);
        tap_at(&mut app, 268.0 + 524.0 - 288.0 + 18.0, 44.0 + 40.0 + 37.0 + 18.0);
        let after = app.assign_view().map(|v| v.sources[0].slots.first().map_or(0, |s| s.pct)).unwrap_or(0);
        if after != (before + 5).min(100) { bad.push(format!("{id}: the + button moved the amount from {before} to {after}")); }

        // Drag the meter to the far right while watching the target's live value.
        let live0 = app.assign_view().and_then(|v| v.sources[0].slots.first().map(|s| s.norm));
        let (mx, my) = at(268.0 + if live0.is_some_and(|v| v > 0.6) { 20.0 } else { 500.0 }, 44.0 + 14.0);
        press(window, mx, my);
        rig.frames(&mut app, 4);
        let live1 = app.assign_view().and_then(|v| v.sources[0].slots.first().map(|s| s.norm));
        let shown = ui.get_assign_src_live().to_string();
        eprintln!("assign_sheet {id}: meter drag at ({mx},{my}): sim {:?} live {shown} target {live0:?} -> {live1:?}", au.borrow().sim[0]);
        release(window, mx, my);
        rig.frames(&mut app, 4);
        let live2 = app.assign_view().and_then(|v| v.sources[0].slots.first().map(|s| s.norm));
        match (live0, live1, live2) {
            (Some(a), Some(b), Some(c)) => {
                if (b - a).abs() < 0.01 { bad.push(format!("{id}: dragging the Stick X meter did not move the target ({a:.3} -> {b:.3}, meter {shown})")); }
                if (c - a).abs() > 0.011 { bad.push(format!("{id}: letting go left the target at {c:.3}, not {a:.3}")); }
            }
            _ => bad.push(format!("{id}: no live value for the first target")),
        }
        save(window, &out, &format!("{shot}-edited"));

        // Learn: start it from the card, see the banner, give up from the banner.
        tap_at(&mut app, 268.0 + 524.0 - 140.0 + 33.0, 44.0 + 40.0 + 19.0);
        if !ui.get_assign_learning() { bad.push(format!("{id}: LEARN did not start")); }
        if ui.get_assign_open() { bad.push(format!("{id}: the sheet did not step aside for Learn")); }
        save(window, &out, &format!("{shot}-learn"));
        tap(window, 734.0, off + 26.0);
        rig.frames(&mut app, 3);
        if ui.get_assign_learning() { bad.push(format!("{id}: the banner's CANCEL did not stop Learn")); }
        if !ui.get_assign_open() { bad.push(format!("{id}: the sheet did not come back after Learn")); }

        // CLEAR ALL empties the list; the empty state is drawn.
        tap_at(&mut app, 400.0, 334.0 + 18.0);
        let any = app.assign_view().map_or(true, |v| v.sources.iter().any(|s| !s.slots.is_empty()));
        if any { bad.push(format!("{id}: CLEAR ALL left an assignment")); }
        save(window, &out, &format!("{shot}-empty"));

        // RESET brings the app's own routing back.
        tap_at(&mut app, 100.0, 334.0 + 18.0);
        let default = app.assign_view().map_or(false, |v| v.is_default);
        if !default { bad.push(format!("{id}: RESET TO APP DEFAULTS did not restore the defaults")); }

        // CLOSE.
        tap(window, 800.0 - 48.0, off + 22.0);
        rig.frames(&mut app, 2);
        if ui.get_assign_open() { bad.push(format!("{id}: CLOSE did not close the sheet")); }
        app.on_exit();
    }
    assert!(bad.is_empty(), "assign_sheet: {} problems:\n{}", bad.len(), bad.join("\n"));
    println!("assign_sheet: apps ok");
}
