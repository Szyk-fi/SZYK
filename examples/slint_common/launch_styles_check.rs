//! `PORTAMAX_VERIFY=launch_styles`: the five launcher styles (DECK, ORBIT, WALL, MARQUEE, SHELF, src/launcher_styles.rs)
//! through the real Slint window and the software renderer: real pointer events, real pictures (`launch1-<style>-<state>.png`
//! in the output directory), the paint time of every style, and a check that every style paints a non-blank screen.
//!
//! The ROVE shots are 800 x 480; the SNAP shots are 320 x 240 (the compact layout drawn over the whole window, the four
//! soft keys named along the bottom); one 1600 x 960 shot per style shows the same screen on a larger window.
use super::*;
use launcher_styles::{Cmd, Launch, LauncherStyle as S};
use slint::{platform::{PointerEventButton, WindowEvent}, LogicalPosition};
use std::time::Instant;

const STYLES: [S; 5] = [S::Deck, S::Orbit, S::Wall, S::Marquee, S::Shelf];

fn render(window: &MinimalSoftwareWindow, px: &mut SharedPixelBuffer<Rgb8Pixel>, w: u32) {
    window.request_redraw();
    window.draw_if_needed(|r| { r.render(px.make_mut_slice(), w as usize); });
}

/// Renders the 800 x 480 window and cuts the top left 320 x 240 (the SNAP's screen, drawn there by the overlay).
fn render_snap(window: &MinimalSoftwareWindow, out: &mut SharedPixelBuffer<Rgb8Pixel>) {
    let mut full = SharedPixelBuffer::<Rgb8Pixel>::new(800, 480);
    render(window, &mut full, 800);
    let (src, dst) = (full.as_slice(), out.make_mut_slice());
    for y in 0..240 { dst[y * 320..(y + 1) * 320].copy_from_slice(&src[(y + 40) * 800..(y + 40) * 800 + 320]); }
}

fn write_png(px: &SharedPixelBuffer<Rgb8Pixel>, dir: &str, slug: &str, w: u32, h: u32) {
    let file = std::path::Path::new(dir).join(format!("{slug}.png"));
    let mut e = png::Encoder::new(std::io::BufWriter::new(std::fs::File::create(&file).unwrap()), w, h);
    e.set_color(png::ColorType::Rgb); e.set_depth(png::BitDepth::Eight);
    e.write_header().unwrap().write_image_data(px.as_bytes()).unwrap();
}

/// How much of the picture is not black.
fn lit(px: &SharedPixelBuffer<Rgb8Pixel>) -> f32 {
    let s = px.as_slice();
    s.iter().filter(|p| p.r as u32 + p.g as u32 + p.b as u32 > 24).count() as f32 / s.len() as f32
}

fn at(host: &style_host::StyleHost, n: &str) -> Option<usize> { host.b.items.iter().position(|i| host.b.entries[*i].name == n) }
fn ev(window: &MinimalSoftwareWindow, e: WindowEvent) { window.dispatch_event(e); slint::platform::update_timers_and_animations(); }
fn down(window: &MinimalSoftwareWindow, p: (f32, f32)) {
    ev(window, WindowEvent::PointerMoved { position: LogicalPosition::new(p.0, p.1) });
    ev(window, WindowEvent::PointerPressed { position: LogicalPosition::new(p.0, p.1), button: PointerEventButton::Left });
}
fn mv(window: &MinimalSoftwareWindow, p: (f32, f32)) { ev(window, WindowEvent::PointerMoved { position: LogicalPosition::new(p.0, p.1) }); }
fn up(window: &MinimalSoftwareWindow, p: (f32, f32)) { ev(window, WindowEvent::PointerReleased { position: LogicalPosition::new(p.0, p.1), button: PointerEventButton::Left }); }

pub fn verify(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow, directory: &str) {
    window.set_size(PhysicalSize::new(800, 480));
    // Real manifests, filtered to the apps this build has code for (the same filter the shell uses).
    let manifests = manifest::discover(std::path::Path::new(APPS_DIR));
    let (registry, _) = instrument_preview::isolated_registry();
    let installed: Vec<&manifest::AppManifest> = manifests.iter().filter(|m| registry.implements(m)).collect();
    launcher::install_catalog(installed.iter().map(|m| (m.name.clone(), m.category.clone(), m.launcher_description())));
    launcher::install_icons(installed.iter().map(|m| (m.name.clone(), m.icon_file())));
    launcher::install_previews(installed.iter().map(|m| (m.name.clone(), m.preview_file())));
    let names: Vec<String> = installed.iter().map(|m| m.name.clone()).collect();
    assert!(names.len() >= 100, "installed apps: {}", names.len());
    ui.set_splash_active(false); ui.set_on_home(true); ui.set_home_tiles(false); ui.set_pc_active(false); ui.set_active_kind(0);
    let mut host = style_host::StyleHost::new(ui, &names);
    host.b.favs = launcher_styles::Favs::memory();
    for n in ["Plaits", "Braids", "Clouds", "Rings", "Keyboard", "Tides"] { if names.iter().any(|x| x == n) { host.b.favs.toggle(n); } }
    let mut px = SharedPixelBuffer::<Rgb8Pixel>::new(800, 480);
    let mut report = String::from("style,build_and_write_ms_mean,build_and_write_ms_max,software_render_ms_mean,software_render_ms_max,frames\n");
    ui.set_snap_launcher(false);
    // The panel is built the first time a style is on; render once so it reports its real size.
    host.tick(ui, S::Deck, false);
    slint::platform::update_timers_and_animations();
    render(window, &mut px, 800);
    slint::platform::update_timers_and_animations();

    for style in STYLES {
        window.set_size(PhysicalSize::new(800, 480));
        ui.set_snap_launcher(false);
        host.b.set_category(0);
        host.b.query.clear();
        host.b.find = None;
        let slug = style.label().to_lowercase();
        host.tick(ui, style, false);
        slint::platform::update_timers_and_animations();
        host.tick(ui, style, false); // the panel has reported its size by now
        let (pw, ph) = (host.b.w, host.b.h);
        eprintln!("LAUNCH {slug}: panel {pw} x {ph}");
        let settle = |host: &mut style_host::StyleHost| { for _ in 0..80 { host.b.tick(0.033); } host.paint(ui); slint::platform::update_timers_and_animations(); };
        let shot = |host: &mut style_host::StyleHost, px: &mut SharedPixelBuffer<Rgb8Pixel>, state: &str| -> f32 {
            host.paint(ui);
            slint::platform::update_timers_and_animations();
            render(window, px, 800);
            write_png(px, directory, &format!("launch1-{slug}-{state}"), 800, 480);
            lit(px)
        };

        // 1. A focused app in the middle of the list.
        let mid = at(&host, "Plaits").unwrap_or(6);
        host.b.focus_item(mid); settle(&mut host);
        let l = shot(&mut host, &mut px, "focus");
        assert!(l > 0.06, "{slug}: the screen is not blank ({l})");
        // 2. Scrolled far down the list.
        let far = host.b.items.len() * 7 / 10;
        host.b.focus_item(far); settle(&mut host);
        shot(&mut host, &mut px, "far");
        // 3. In the middle of a swipe (half way between two apps).
        host.b.focus_item(mid); settle(&mut host);
        host.b.focus = mid + 1; host.b.pos = mid as f32 + 0.5;
        shot(&mut host, &mut px, "swipe");
        host.b.pos = host.b.focus as f32;
        // 4. A section.
        host.b.set_category(2); settle(&mut host);
        let l = shot(&mut host, &mut px, "effects");
        assert!(l > 0.04, "{slug}: a section is not blank ({l})");
        // 5. Search.
        host.b.set_category(0);
        for k in ["B", "R", "A"] { host.b.find = Some(launcher_styles::FIND_KEYS.iter().position(|x| *x == k).unwrap()); host.b.command(Cmd::Ok); }
        host.b.find = Some(launcher_styles::FIND_KEYS.iter().position(|x| *x == "I").unwrap());
        settle(&mut host);
        shot(&mut host, &mut px, "search");
        host.b.find = None; host.b.edit_query("CLEAR");
        // 6. Favourites.
        host.b.set_category(launcher_styles::FAVS); settle(&mut host);
        let l = shot(&mut host, &mut px, "favourites");
        assert!(l > 0.03, "{slug}: favourites are not blank ({l})");
        // 7. The open animation half way (the shelf slides a cartridge into the console; the others show their open state).
        host.b.set_category(0);
        host.b.focus_item(mid); settle(&mut host);
        if style == S::Shelf {
            let app = host.b.focused().unwrap();
            host.b.launching = Some(Launch { app, at: mid, t: 0.5 });
            shot(&mut host, &mut px, "opening");
            host.b.launching = Some(Launch { app, at: mid, t: 0.8 });
            shot(&mut host, &mut px, "opening2");
            host.b.launching = None;
        } else if style == S::Marquee {
            host.b.command(Cmd::Down);
            for _ in 0..4 { host.b.tick(0.033); }
            shot(&mut host, &mut px, "opening");
            settle(&mut host);
        } else {
            host.b.focus = mid + 1; host.b.pos = mid as f32 + 0.5;
            shot(&mut host, &mut px, "opening");
            settle(&mut host);
        }
        host.b.focus_item(mid); settle(&mut host);
        // 8. The same screen on a bigger window.
        window.set_size(PhysicalSize::new(1600, 960));
        slint::platform::update_timers_and_animations();
        host.tick(ui, style, false);
        host.paint(ui);
        let mut big = SharedPixelBuffer::<Rgb8Pixel>::new(1600, 960);
        render(window, &mut big, 1600);
        write_png(&big, directory, &format!("launch1-{slug}-focus-1600x960"), 1600, 960);
        window.set_size(PhysicalSize::new(800, 480));
        slint::platform::update_timers_and_animations();
        host.tick(ui, style, false);

        // Pointer through the real window: a tap on a neighbour focuses it; a tap on the focused app opens it; a swipe moves on and opens nothing.
        host.b.focus_item(mid); settle(&mut host);
        let (ox, oy) = (18.0f32, 44.0f32);
        let f = host.b.frame();
        let hot_of = |t: &launcher_styles::Target| f.hots.iter().find(|h| &h.target == t).cloned();
        let other = f.hots.iter().filter(|h| matches!(h.target, launcher_styles::Target::Item(i) if i != host.b.focus)).min_by_key(|h| match h.target { launcher_styles::Target::Item(i) => (i as i64 - host.b.focus as i64).abs(), _ => 0 }).cloned().expect("a neighbour");
        let launcher_styles::Target::Item(oi) = other.target else { unreachable!() };
        let p = (ox + other.x + other.w / 2.0, oy + other.y + other.h / 2.0);
        down(window, p); up(window, p);
        host.tick(ui, style, false);
        assert_eq!(host.b.focus, oi, "{slug}: a real tap on a neighbour focuses it");
        settle(&mut host);
        let f = host.b.frame();
        let me = f.hots.iter().find(|h| h.target == launcher_styles::Target::Item(host.b.focus)).cloned().unwrap();
        let want = host.b.focused().unwrap();
        let p = (ox + me.x + me.w / 2.0, oy + me.y + me.h / 2.0);
        down(window, p); up(window, p);
        let mut opened = host.tick(ui, style, false);
        for _ in 0..40 { if opened.is_some() { break; } std::thread::sleep(std::time::Duration::from_millis(16)); opened = host.tick(ui, style, false); }
        assert_eq!(opened, Some(want), "{slug}: a real tap on the focused app opens it");
        if let Some(play) = hot_of(&launcher_styles::Target::Open) {
            settle(&mut host);
            let p = (ox + play.x + play.w / 2.0, oy + play.y + play.h / 2.0);
            down(window, p); up(window, p);
            let mut opened = host.tick(ui, style, false);
            for _ in 0..40 { if opened.is_some() { break; } std::thread::sleep(std::time::Duration::from_millis(16)); opened = host.tick(ui, style, false); }
            assert!(opened.is_some(), "{slug}: a real tap on PLAY opens");
        }
        // Swipe.
        settle(&mut host);
        host.b.focus_item(mid); settle(&mut host);
        let horizontal = !matches!(style, S::Wall | S::Marquee);
        let (a, b2) = if horizontal { ((ox + 380.0, oy + 190.0), (ox + 180.0, oy + 190.0)) } else { ((ox + 380.0, oy + 300.0), (ox + 380.0, oy + 130.0)) };
        down(window, a);
        for k in 1..=10 { let t = k as f32 / 10.0; mv(window, (a.0 + (b2.0 - a.0) * t, a.1 + (b2.1 - a.1) * t)); host.tick(ui, style, false); }
        up(window, b2);
        let o = host.tick(ui, style, false);
        settle(&mut host);
        assert!(o.is_none() && host.b.focus != mid, "{slug}: a swipe moves on and opens nothing (focus {} from {mid})", host.b.focus);

        // Paint time: 90 frames of a stepping launcher, each one tick + build + write rows + a full software render.
        host.b.focus_item(mid); settle(&mut host);
        host.spent = Default::default(); host.frames = 0;
        let (mut bw, mut bw_max, mut rd, mut rd_max) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
        let frames = 90;
        for k in 0..frames {
            if k % 12 == 0 { host.b.command(if style == S::Marquee { Cmd::Down } else { Cmd::Right }); }
            let t = Instant::now();
            host.b.tick(0.033);
            host.paint(ui);
            slint::platform::update_timers_and_animations();
            let a = t.elapsed().as_secs_f64() * 1000.0;
            let t = Instant::now();
            render(window, &mut px, 800);
            let r = t.elapsed().as_secs_f64() * 1000.0;
            bw += a; rd += r; bw_max = bw_max.max(a); rd_max = rd_max.max(r);
        }
        report += &format!("{slug},{:.2},{:.2},{:.2},{:.2},{frames}\n", bw / frames as f64, bw_max, rd / frames as f64, rd_max);
        eprintln!("LAUNCH {slug}: build+write {:.2} ms (max {:.2}), software render {:.2} ms (max {:.2})", bw / frames as f64, bw_max, rd / frames as f64, rd_max);
    }
    std::fs::write(std::path::Path::new(directory).join("launch1-timing.csv"), report).unwrap();

    // The SNAP size: 320 x 240, the compact layout over the whole window, keys only.
    window.set_size(PhysicalSize::new(800, 480));
    ui.set_snap_launcher(true);
    slint::platform::update_timers_and_animations();
    let mut spx = SharedPixelBuffer::<Rgb8Pixel>::new(320, 240);
    render_snap(window, &mut spx);
    slint::platform::update_timers_and_animations();
    for style in STYLES {
        let slug = style.label().to_lowercase();
        host.b.set_category(0); host.b.query.clear(); host.b.find = None; host.b.launching = None;
        host.tick(ui, style, true);
        slint::platform::update_timers_and_animations();
        render_snap(window, &mut spx);
        host.tick(ui, style, true);
        assert!(host.b.compact && (host.b.w, host.b.h) == (320.0, 240.0), "{slug}: the SNAP panel is {} x {}", host.b.w, host.b.h);
        let mid = at(&host, "Plaits").unwrap_or(6);
        let settle = |host: &mut style_host::StyleHost| { for _ in 0..80 { host.b.tick(0.033); } host.paint(ui); slint::platform::update_timers_and_animations(); };
        let shot = |host: &mut style_host::StyleHost, spx: &mut SharedPixelBuffer<Rgb8Pixel>, state: &str| -> f32 {
            host.paint(ui); slint::platform::update_timers_and_animations();
            render_snap(window, spx);
            write_png(spx, directory, &format!("launch1-{slug}-snap-{state}"), 320, 240);
            lit(spx)
        };
        host.b.focus_item(mid); settle(&mut host);
        let l = shot(&mut host, &mut spx, "focus");
        assert!(l > 0.05, "{slug}: SNAP is not blank ({l})");
        host.b.set_category(2); settle(&mut host);
        shot(&mut host, &mut spx, "effects");
        host.b.set_category(0);
        host.b.find = Some(launcher_styles::FIND_KEYS.iter().position(|x| *x == "B").unwrap()); host.b.command(Cmd::Ok);
        host.b.find = Some(launcher_styles::FIND_KEYS.iter().position(|x| *x == "R").unwrap());
        settle(&mut host);
        shot(&mut host, &mut spx, "search");
        host.b.find = None; host.b.edit_query("CLEAR");
        host.b.focus_item(mid); settle(&mut host);
    }
    ui.set_snap_launcher(false);
    window.set_size(PhysicalSize::new(800, 480));
    slint::platform::update_timers_and_animations();
}
