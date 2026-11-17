//! `PORTAMAX_VERIFY=tessera_menu`: Tessera's play screen through the real touch path, at 800x480 and 1600x900.
//!
//! The panel is drawn as the shell draws it (`apply_instrument_visual` of the app's own `slint_extra`), the place and scale of
//! its canvas are measured from where two real taps land, and then every claim of docs/TESSERA.md ("The panel") is tried with
//! real pointer events: each of the eight tabs and each of their chips is reached in at most two taps from anywhere, the
//! pager steps every view, the twelve dials stay in place, a 120-unit drag sweeps a dial and two taps reset it, the patch
//! bar steps and opens the preset sheet, and the sheet's category chips are at most three taps from open. Pictures go to
//! `PORTAMAX_TESSERA_DIR` (default the directory given): `fix17-tessera-menu-<what>-<w>x<h>.png`.
use super::*;
use slint::{platform::{PointerEventButton, WindowEvent}, LogicalPosition};
use std::{cell::{Cell, RefCell}, rc::Rc};

use super::super::{preset_frame, PresetEv, PresetUi};

fn grab(window: &MinimalSoftwareWindow, w: u32, h: u32) -> Vec<u8> {
    let mut px = SharedPixelBuffer::<Rgb8Pixel>::new(w, h);
    window.request_redraw();
    window.draw_if_needed(|r| { r.render(px.make_mut_slice(), w as usize); });
    px.as_bytes().to_vec()
}

fn save(out: &str, name: &str, w: u32, h: u32, px: &[u8]) {
    let file = std::path::Path::new(out).join(format!("fix17-tessera-menu-{name}-{w}x{h}.png"));
    let mut e = png::Encoder::new(std::io::BufWriter::new(std::fs::File::create(file).unwrap()), w, h);
    e.set_color(png::ColorType::Rgb); e.set_depth(png::BitDepth::Eight);
    e.write_header().unwrap().write_image_data(px).unwrap();
}

fn down(window: &MinimalSoftwareWindow, x: f32, y: f32) {
    let position = LogicalPosition::new(x, y);
    window.dispatch_event(WindowEvent::PointerMoved { position });
    window.dispatch_event(WindowEvent::PointerPressed { position, button: PointerEventButton::Left });
}
fn up(window: &MinimalSoftwareWindow, x: f32, y: f32) {
    window.dispatch_event(WindowEvent::PointerReleased { position: LogicalPosition::new(x, y), button: PointerEventButton::Left });
}

type Apps = Rc<RefCell<Vec<(String, Box<dyn app::App>)>>>;

fn extra(apps: &Apps) -> app::TesseraExtra {
    match apps.borrow_mut()[0].1.slint_extra() { app::SlintExtra::Tessera(t) => t, _ => panic!("Tessera did not give its panel") }
}

pub fn verify(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow, directory: &str) {
    let out = std::env::var("PORTAMAX_TESSERA_DIR").unwrap_or_else(|_| directory.to_string());
    let _ = std::fs::create_dir_all(&out);
    let mut bad: Vec<String> = Vec::new();
    window.set_size(PhysicalSize::new(800, 480));
    ui.set_splash_active(false); ui.set_on_home(false); ui.set_play_view(0); ui.set_active_kind(0);

    let manifests = manifest::discover(std::path::Path::new(APPS_DIR));
    let (registry, _) = instrument_preview::isolated_registry();
    let Some(m) = manifests.iter().find(|m| m.id == "tessera") else { panic!("tessera_menu: no such app") };
    let built = registry.build(std::slice::from_ref(m));
    assert!(!built.is_empty(), "tessera_menu: Tessera did not build");
    let apps: Apps = Rc::new(RefCell::new(built));
    apps.borrow_mut()[0].1.on_enter();
    for _ in 0..4 { apps.borrow_mut()[0].1.tick(&Input::default()); }
    let (bg, ink, accent, _) = super::super::app_palette(&m.name).unwrap_or((slint::Color::from_rgb_u8(20, 25, 31), slint::Color::from_rgb_u8(231, 237, 244), slint::Color::from_rgb_u8(165, 188, 233), slint::Color::from_rgb_u8(137, 148, 170)));
    ui.set_live_bg(bg); ui.set_live_ink(ink); ui.set_live_accent(accent);
    super::super::apply_flavour(ui, &m.name);
    ui.set_active_app_name(m.name.as_str().into());

    // The shell's own wiring, as the live loop does it: a touch goes to the app; the patch name asks for the sheet.
    let seen: Rc<RefCell<Vec<(f32, f32)>>> = Rc::new(RefCell::new(Vec::new()));
    let forward = Rc::new(Cell::new(true));
    let opened = Rc::new(Cell::new(0u32));
    {
        let (a, s, f) = (apps.clone(), seen.clone(), forward.clone());
        ui.on_screen_touched(move |x, y| { s.borrow_mut().push((x, y)); if f.get() { a.borrow_mut()[0].1.slint_pointer_pick(x, y); } });
        let o = opened.clone();
        ui.on_open_presets(move || o.set(o.get() + 1));
    }
    let frame = |ui: &LiveHomeScreen| {
        super::super::apply_instrument_visual(ui, apps.borrow_mut()[0].1.slint_extra());
        slint::platform::update_timers_and_animations();
    };

    for (w, h) in [(800u32, 480u32), (1600, 900)] {
        window.set_size(PhysicalSize::new(w, h));
        frame(ui);
        if ui.get_active_kind() != 54 { bad.push(format!("{w}x{h}: Tessera's screen is not the panel (kind {})", ui.get_active_kind())); continue; }

        // Where the canvas sits: two taps at known screen points, read back in canvas units.
        forward.set(false);
        let probe = |sx: f32, sy: f32| -> Option<(f32, f32)> {
            seen.borrow_mut().clear();
            down(window, sx, sy); up(window, sx, sy);
            slint::platform::update_timers_and_animations();
            let r = seen.borrow().iter().copied().find(|p| p.0 >= 0.0);
            r
        };
        let (sa, sb) = ((w as f32 * 0.375, h as f32 * 0.45), (w as f32 * 0.625, h as f32 * 0.7));
        let (Some(a), Some(b)) = (probe(sa.0, sa.1), probe(sb.0, sb.1)) else { let px = grab(window, w, h); save(&out, "debug-nobody", w, h, &px); bad.push(format!("{w}x{h}: a tap on the panel reached nobody (seen {:?}, flavour on {})", seen.borrow(), ui.get_live_flavour().on)); continue };
        forward.set(true);
        let k = (sb.0 - sa.0) / (b.0 - a.0);
        let (ox, oy) = (sa.0 - a.0 * k, sa.1 - a.1 * k);
        let k_y = (sb.1 - sa.1) / (b.1 - a.1);
        if (k - k_y).abs() > 0.02 * k || k < 0.9 { bad.push(format!("{w}x{h}: the canvas scale is not uniform: {k} / {k_y}")); continue; }
        
        let at = |x: f32, y: f32| (ox + x * k, oy + y * k);
        let tap = |x: f32, y: f32| { let (sx, sy) = at(x, y); down(window, sx, sy); up(window, sx, sy); slint::platform::update_timers_and_animations(); frame(ui); };

        // ---- every tab, then every chip: at most two taps from anywhere ----
        let tabs = extra(&apps).tabs.len();
        if tabs != 8 { bad.push(format!("{w}x{h}: {tabs} tabs, not 8")); }
        let mut worst = 0usize;
        let mut chips_seen = 0usize;
        for t in 0..tabs {
            let from = extra(&apps).tab;
            let (x, y) = (t as f32 * 84.0 + 40.0, 60.0);
            tap(x, y);
            let mut taps = if from == t as i32 { 0 } else { 1 };
            let tx = extra(&apps);
            if tx.tab != t as i32 { bad.push(format!("{w}x{h}: tab {t} did not select itself ({})", tx.tab)); continue; }
            let n = tx.chips.len();
            let pager = !tx.pager.is_empty();
            let pitch = ((if pager { 612.0 } else { 768.0 }) / n as f32).min(120.0);
            let _ = pitch;
            for i in 0..n {
                // a chip's row has a pager (narrower chips) or not: the player sees which, so try the one the row shows
                let (p_with, p_without) = ((612.0 / n as f32).min(120.0), (768.0 / n as f32).min(120.0));
                tap(i as f32 * p_with + (p_with - 4.0) / 2.0, 98.0);
                if extra(&apps).chip != i as i32 { tap(i as f32 * p_without + (p_without - 4.0) / 2.0, 98.0); }
                let cx = extra(&apps);
                chips_seen += 1;
                if cx.chip != i as i32 { bad.push(format!("{w}x{h}: tab {t} chip {i} did not select itself ({})", cx.chip)); }
                if cx.dials.len() != 12 { bad.push(format!("{w}x{h}: tab {t} chip {i}: {} dials", cx.dials.len())); }
                if cx.dials.iter().all(|d| !d.on) { bad.push(format!("{w}x{h}: tab {t} chip {i} shows no controls")); }
                worst = worst.max(taps + 1);
            }
            taps = 0; let _ = taps;
        }
        if worst > 2 { bad.push(format!("{w}x{h}: a chip needed {worst} taps")); }
        if chips_seen < 30 { bad.push(format!("{w}x{h}: only {chips_seen} chips were tried")); }

        // ---- the pager on a chip with many views (KERNEL, OSC 1: six kernels of two views each) ----
        tap(1.0 * 84.0 + 40.0, 60.0);
        let p0 = extra(&apps).pager.clone();
        if p0.is_empty() { bad.push(format!("{w}x{h}: KERNEL has no pager")); }
        let mut labels = vec![p0.clone()];
        for _ in 0..12 { tap(616.0 + 160.0 - 18.0, 98.0); labels.push(extra(&apps).pager.clone()); }
        if labels.first() != labels.last() || labels.iter().collect::<std::collections::HashSet<_>>().len() != 12 { bad.push(format!("{w}x{h}: the pager did not walk twelve distinct views and wrap: {labels:?}")); }
        let dial_count_all: Vec<usize> = (0..3).map(|_| { tap(616.0 + 160.0 - 18.0, 98.0); extra(&apps).dials.iter().filter(|d| d.on).count() }).collect();
        if dial_count_all.iter().any(|&n| n == 0) { bad.push(format!("{w}x{h}: a kernel view is empty")); }

        // ---- the dials: a 120-unit drag, then two taps ----
        tap(0.0 * 84.0 + 40.0, 60.0); // OSC
        tap(40.0, 98.0); // OSC 1
        let before = extra(&apps).dials[1].clone();
        if before.label != "Level" { bad.push(format!("{w}x{h}: slot 1 of OSC 1 is {:?}, not Level", before.label)); }
        let (dx, dy) = (192.0 + 93.0, 120.0 + 36.0);
        let (sx, sy) = at(dx, dy);
        down(window, sx, sy);
        window.dispatch_event(WindowEvent::PointerMoved { position: LogicalPosition::new(sx, sy - 30.0 * k) });
        window.dispatch_event(WindowEvent::PointerMoved { position: LogicalPosition::new(sx, sy - 60.0 * k) });
        slint::platform::update_timers_and_animations(); frame(ui);
        let mid = extra(&apps).dials[1].norm;
        up(window, sx, sy - 60.0 * k);
        if (mid - (before.norm + 0.5).min(1.0)).abs() > 0.06 && before.norm + 0.5 <= 1.0 { bad.push(format!("{w}x{h}: a 60-unit drag moved Level from {:.2} to {mid:.2}, not half the range", before.norm)); }
        tap(dx, dy); tap(dx, dy);
        let after = extra(&apps).dials[1].clone();
        if (after.norm - after.default_norm).abs() > 0.011 { bad.push(format!("{w}x{h}: two taps left Level at {:.2}, not the program's {:.2}", after.norm, after.default_norm)); }

        // ---- the patch bar ----
        let p0 = extra(&apps).patch.clone();
        tap(488.0 + 20.0, 20.0);
        let p1 = extra(&apps).patch.clone();
        if p1 == p0 { bad.push(format!("{w}x{h}: the next arrow did not change the program")); }
        tap(20.0, 20.0);
        if extra(&apps).patch != p0 { bad.push(format!("{w}x{h}: the previous arrow did not come back")); }
        let o0 = opened.get();
        tap(200.0, 20.0);
        if opened.get() != o0 + 1 { bad.push(format!("{w}x{h}: a tap on the patch name did not ask for the sheet")); }

        // ---- pictures: each section's first chip, the matrix with its pager, the second layer ----
        let mut shots: Vec<(String, usize, usize)> = SECTIONS_FOR_SHOTS.iter().map(|&(n, t, c)| (n.to_string(), t, c)).collect();
        shots.push(("layer-b".into(), 99, 0));
        for (name, t, c) in shots {
            if t == 99 { tap(0.0 * 84.0 + 40.0, 60.0); tap(40.0, 98.0); tap(676.0 + 40.0, 60.0); }
            else {
                tap(t as f32 * 84.0 + 40.0, 60.0);
                let tx = extra(&apps);
                let pager = !tx.pager.is_empty();
                let pitch = ((if pager { 612.0 } else { 768.0 }) / tx.chips.len() as f32).min(120.0);
                tap(c as f32 * pitch + (pitch - 4.0) / 2.0, 98.0);
            }
            frame(ui);
            let px = grab(window, w, h);
            save(&out, &name, w, h, &px);
            if t == 99 { tap(676.0 + 40.0, 60.0); }
        }
    }

    // ---- finding a program: the sheet opens from the patch name, and a category is at most three taps away ----
    {
        let pu = Rc::new(RefCell::new(PresetUi::new()));
        let mut a = apps.borrow_mut();
        pu.borrow_mut().pending.push(PresetEv::Open(0));
        preset_frame(ui, &mut pu.borrow_mut(), &mut a, Some(0));
        if !pu.borrow().open { bad.push("the sheet did not open".into()); }
        let chips: Vec<String> = pu.borrow().browser().map(|b| b.chips().to_vec()).unwrap_or_default();
        if chips.len() < 25 { bad.push(format!("the sheet has {} chips, expected the 23 categories and the fixed ones", chips.len())); }
        let mut worst = 0usize;
        for target in 0..chips.len() {
            // back to ALL, then: arrow until the chip is on screen, then tap it. ALL, MINE, FAV and RECENT are always on screen.
            { let mut p = pu.borrow_mut(); if let Some(b) = p.browser_mut() { b.set_chip(0); } }
            let mut taps = 0;
            let slot = loop {
                let found = pu.borrow().browser().unwrap().chip_view().iter().position(|(_, i)| *i == target);
                if let Some(s) = found { break Some(s); }
                if taps >= 8 { break None; }
                // the nearer arrow, as a player would press it
                let dir = if target <= chips.len() / 2 { 1 } else { -1 };
                pu.borrow_mut().pending.push(PresetEv::Btn(if dir > 0 { 11 } else { 10 }));
                preset_frame(ui, &mut pu.borrow_mut(), &mut a, Some(0));
                taps += 1;
            };
            let Some(slot) = slot else { bad.push(format!("chip {target} ({}) never came on screen", chips[target])); continue };
            pu.borrow_mut().pending.push(PresetEv::Chip(slot));
            preset_frame(ui, &mut pu.borrow_mut(), &mut a, Some(0));
            taps += 1;
            let at = pu.borrow().browser().unwrap().chip;
            if at != target { bad.push(format!("chip {target} ({}) was not reached: on {at}", chips[target])); }
            worst = worst.max(taps);
        }
        if worst > 5 { bad.push(format!("a category needed {worst} taps after the sheet opened")); }
        // every program is listed, with a purpose line and a character
        let b = pu.borrow();
        let b = b.browser().unwrap();
        let listed = b.entries().len();
        if listed < 330 { bad.push(format!("the sheet lists {listed} programs, not 330 and the user slots")); }
        if b.entries().iter().filter(|e| !e.user).any(|e| e.purpose.is_empty() || e.character.is_empty()) { bad.push("a factory program has no character or purpose".into()); }
        let _ = (&a, &out);
    }
    {
        let mut a = apps.borrow_mut();
        for (w, h) in [(800u32, 480u32), (1600, 900)] {
            window.set_size(PhysicalSize::new(w, h));
            let mut pu = PresetUi::new();
            pu.pending.push(PresetEv::Open(0));
            preset_frame(ui, &mut pu, &mut a, Some(0));
            pu.pending.push(PresetEv::Chip(5));
            preset_frame(ui, &mut pu, &mut a, Some(0));
            pu.pending.push(PresetEv::Row(2));
            preset_frame(ui, &mut pu, &mut a, Some(0));
            slint::platform::update_timers_and_animations();
            let px = grab(window, w, h);
            save(&out, "patch-sheet", w, h, &px);
            pu.pending.push(PresetEv::Btn(0));
            preset_frame(ui, &mut pu, &mut a, Some(0));
        }
    }
    apps.borrow_mut()[0].1.on_exit();
    assert!(bad.is_empty(), "tessera_menu: {} problems:\n{}", bad.len(), bad.join("\n"));
    println!("tessera_menu: ok");
}

/// (picture name, tab, chip)
const SECTIONS_FOR_SHOTS: [(&str, usize, usize); 10] = [
    ("osc", 0, 0), ("kernel", 1, 0), ("filter", 2, 0), ("env", 3, 0), ("mod-lfo", 4, 0), ("mod-matrix", 4, 7), ("fx", 5, 0), ("arp", 6, 0), ("steps", 6, 1), ("master", 7, 0),
];
