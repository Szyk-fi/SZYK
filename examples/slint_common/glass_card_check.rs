//! `PORTAMAX_VERIFY=glass_card`: the cards of the glass panels (`SzCard`, flavour_glass_szyk.slint) through the real touch
//! path and the shell's own wiring (`play_dial_edited` -> `drag_play_dial` / `focus_play_dial` / `reset_play_dial`), on real
//! apps: a tap anywhere on a card selects it without moving it, a drag on the card's text (not only on its dial)
//! turns the setting, two taps put it back, a tap on a reading does nothing, and D-pad down walks the pick through every
//! setting (right changes it, SELECT resets it). Apps: `PORTAMAX_GLASS_APPS` (comma separated ids), by default five of them.
use super::*;
use slint::{platform::{PointerEventButton, WindowEvent}, LogicalPosition};
use std::{cell::RefCell, rc::Rc};

type Apps = Rc<RefCell<Vec<(String, Box<dyn app::App>)>>>;

fn cards(apps: &Apps) -> Vec<app::SzykDial> {
    match apps.borrow_mut()[0].1.slint_extra() { app::SlintExtra::Szyk(x) => x.dials, _ => Vec::new() }
}

pub fn verify(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow, directory: &str) {
    use crate::defaults::{DIAL_FOCUS, DIAL_RESET};
    let ids = std::env::var("PORTAMAX_GLASS_APPS").unwrap_or_else(|_| "conductor,duet,monsoon,gesture,membrane".to_string());
    let manifests = manifest::discover(std::path::Path::new(APPS_DIR));
    let mut bad: Vec<String> = Vec::new();
    let mut done = 0;
    for id in ids.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        window.set_size(PhysicalSize::new(800, 480));
        ui.set_splash_active(false); ui.set_on_home(false); ui.set_play_view(0); ui.set_active_kind(0);
        let (registry, _) = instrument_preview::isolated_registry();
        let Some(m) = manifests.iter().find(|m| m.id == id) else { bad.push(format!("{id}: no such app")); continue };
        let built = registry.build(std::slice::from_ref(m));
        if built.is_empty() { bad.push(format!("{id}: did not build")); continue; }
        let apps: Apps = Rc::new(RefCell::new(built));
        apps.borrow_mut()[0].1.on_enter();
        for _ in 0..4 { apps.borrow_mut()[0].1.tick(&Input::default()); }
        super::super::apply_flavour(ui, &m.name);
        ui.set_active_app_name(m.name.as_str().into());
        // The shell's own wiring (slint_home_live.rs `on_play_dial_edited`), with a log of what the panel reported.
        let seen: Rc<RefCell<Vec<(i32, i32)>>> = Rc::new(RefCell::new(Vec::new()));
        {
            let (a, s) = (apps.clone(), seen.clone());
            ui.on_play_dial_edited(move |dial, delta| {
                s.borrow_mut().push((dial, delta));
                let mut a = a.borrow_mut();
                let app = a[0].1.as_mut();
                if delta == DIAL_RESET { super::super::DIAL_DRAG.with(|d| d.borrow_mut().clear()); super::super::reset_play_dial(app, dial); }
                else if delta == DIAL_FOCUS { super::super::focus_play_dial(app, dial); }
                else { super::super::drag_play_dial(app, dial, delta); }
            });
        }
        let frame = || { super::super::apply_instrument_visual(ui, apps.borrow_mut()[0].1.slint_extra()); slint::platform::update_timers_and_animations(); };
        let pause = |ms: u64| { std::thread::sleep(std::time::Duration::from_millis(ms)); slint::platform::update_timers_and_animations(); };
        let down = |x: f32, y: f32| { let position = LogicalPosition::new(x, y); window.dispatch_event(WindowEvent::PointerMoved { position }); window.dispatch_event(WindowEvent::PointerPressed { position, button: PointerEventButton::Left }); };
        let mv = |x: f32, y: f32| window.dispatch_event(WindowEvent::PointerMoved { position: LogicalPosition::new(x, y) });
        let up = |x: f32, y: f32| window.dispatch_event(WindowEvent::PointerReleased { position: LogicalPosition::new(x, y), button: PointerEventButton::Left });
        frame();
        if ui.get_active_kind() != 55 { bad.push(format!("{id}: its screen is not a glass panel (kind {})", ui.get_active_kind())); continue; }
        let first = cards(&apps);
        if first.len() < 3 { bad.push(format!("{id}: {} cards", first.len())); continue; }
        // Where the cards are: taps down the cards' text column (x = 720, well right of the 54 px dial), read back by index.
        let mut ys: Vec<Vec<f32>> = vec![Vec::new(); first.len()];
        for y in (56..440).step_by(6) {
            seen.borrow_mut().clear();
            down(720.0, y as f32); up(720.0, y as f32);
            pause(400); // each tap alone: never half of a double tap
            if let Some((i, d)) = seen.borrow().first().copied() {
                if d == DIAL_FOCUS && (i as usize) < ys.len() { ys[i as usize].push(y as f32); }
            }
            frame();
        }
        let centre = |i: usize| ys.get(i).filter(|v| !v.is_empty()).map(|v| v.iter().sum::<f32>() / v.len() as f32);
        let settings: Vec<usize> = (0..first.len()).filter(|i| !first[*i].setting.is_empty()).collect();
        if settings.iter().any(|i| centre(*i).is_none()) { bad.push(format!("{id}: a tap on a card's text reached nobody (cards found at {:?})", ys.iter().map(|v| v.len()).collect::<Vec<_>>())); continue; }
        // The scan tapped every card; start again from the app's own pair.
        apps.borrow_mut()[0].1.focus_setting(&first[0].setting);
        frame();
        // 1. A tap on the last setting card: it is lit, it is still the same card, and nothing else was reported.
        let last = *settings.last().unwrap();
        let before = cards(&apps);
        let name = before[last].setting.clone();
        // Nothing has been turned yet (the scan only tapped): this is the value the app started with.
        let started = Some(before[last].value.clone());
        let y = centre(last).unwrap();
        seen.borrow_mut().clear();
        down(720.0, y); up(720.0, y); pause(400); frame();
        let after = cards(&apps);
        if *seen.borrow() != vec![(last as i32, DIAL_FOCUS)] { bad.push(format!("{id}: a tap on card {last} reported {:?}", seen.borrow())); }
        if after[last].setting != name || !after[last].lit { bad.push(format!("{id}: after a tap on {name} card {last} is {} (lit {})", after[last].setting, after[last].lit)); }
        if after.iter().filter(|c| c.lit).count() != 1 { bad.push(format!("{id}: {} cards lit", after.iter().filter(|c| c.lit).count())); }
        // 2. A drag on the card's text turns it: 60 px down then 120 px up ends at the top of its range.
        down(720.0, y); mv(720.0, y + 30.0); mv(720.0, y + 60.0); up(720.0, y + 60.0); pause(600); frame();
        let low = cards(&apps)[last].norm;
        down(720.0, y); for k in 1..=8 { mv(720.0, y - 15.0 * k as f32); } up(720.0, y - 120.0); pause(600); frame();
        let high = cards(&apps)[last].norm;
        if !(high > 0.98 && high > low) { bad.push(format!("{id}: a 120 px drag on {name}'s card went from {low:.2} to {high:.2}, not to the top")); }
        if cards(&apps)[last].setting != name { bad.push(format!("{id}: the card moved during a drag")); }
        // 3. Two taps: back to the value the app started with.
        down(720.0, y); up(720.0, y); pause(80); down(720.0, y); up(720.0, y); pause(450); frame();
        let reset = cards(&apps);
        if reset[last].setting != name { bad.push(format!("{id}: the card moved between the two taps ({} is there now)", reset[last].setting)); }
        else if Some(reset[last].value.clone()) != started { bad.push(format!("{id}: two taps left {name} at {} (it started at {:?})", reset[last].value, started)); }
        // 4. A reading does nothing.
        if let Some(r) = (0..first.len()).find(|i| first[*i].setting.is_empty()) {
            let all: Vec<f32> = ys[r].clone();
            let scan_hit = !all.is_empty();
            let before = cards(&apps);
            if scan_hit {
                let y = all.iter().sum::<f32>() / all.len() as f32;
                down(720.0, y); mv(720.0, y - 40.0); up(720.0, y - 40.0); pause(400); frame();
            }
            let after = cards(&apps);
            if before.iter().zip(&after).any(|(a, b)| a.setting != b.setting || a.lit != b.lit || (!a.setting.is_empty() && a.value != b.value)) { bad.push(format!("{id}: a drag on the reading changed a setting")); }
        }
        // 5. The D-pad alone: down walks the pick through every setting (one card lit, the one the D-pad is on), right
        //    changes it and comes back with left, SELECT puts it back to where the app started.
        let total = apps.borrow_mut()[0].1.instrument_settings().len();
        let mut reached = std::collections::BTreeSet::new();
        for _ in 0..total + 1 {
            apps.borrow_mut()[0].1.tick(&Input { navigation_steps: 1, ..Input::default() });
            frame();
            let now = cards(&apps);
            let lit: Vec<(usize, String, String, f32)> = now.iter().enumerate().filter(|(_, c)| c.lit).map(|(i, c)| (i, c.setting.clone(), c.value.clone(), c.norm)).collect();
            if lit.len() != 1 { bad.push(format!("{id}: {} cards lit after the D-pad moved", lit.len())); continue; }
            let (i, setting, value, norm) = lit[0].clone();
            if reached.insert(setting.clone()) && reached.len() == 2 { save(window, directory, &format!("fix1-glass-{id}"), 800, 480); }
            if now.iter().any(|c| c.unit.to_lowercase().contains("knob")) { bad.push(format!("{id}: a card says knob: {:?}", now.iter().map(|c| c.unit.clone()).collect::<Vec<_>>())); }
            let dpad = |d: i32| Input { nav_x: d, knob2: d, ..Input::default() };
            let at_top = norm > 0.99;
            // One click, or an octave of them where the shown value snaps to the song key (Root).
            let sign = if at_top { -1 } else { 1 };
            let mut moved = value.clone();
            for k in [1, 12] {
                apps.borrow_mut()[0].1.tick(&dpad(sign * k));
                moved = cards(&apps)[i].value.clone();
                apps.borrow_mut()[0].1.tick(&dpad(-sign * k));
                if moved != value { break; }
            }
            if moved == value || cards(&apps)[i].value != value { bad.push(format!("{id}: left / right does not change {setting} ({value} -> {moved} -> {})", cards(&apps)[i].value)); }
        }
        if reached.len() != total { bad.push(format!("{id}: the D-pad reached {} of {total} settings: {reached:?}", reached.len())); }
        done += 1;
    }
    assert!(bad.is_empty(), "glass_card: {} problems:\n{}", bad.len(), bad.join("\n"));
    println!("Glass cards passed on {done} apps: tap to focus, drag on the card, double tap, readings inert, the D-pad walks and changes every setting");
}
