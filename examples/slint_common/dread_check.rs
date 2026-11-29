//! `PORTAMAX_VERIFY=dread`: the real Dread app in the real wide shell, a chord held and sounding. Every one of the sixteen
//! screens is reached the way a finger reaches it (a tap on its name in the bottom bar), in the light theme and then, after a
//! tap on the header's theme button, in the dark one. Pictures: `dread3-<light|dark>-<NN>-<name>.png` in the directory given.
use super::*;
use portamax_sim::ui_kit::pan::WideShell;
use slint::{PhysicalSize, Rgb8Pixel, SharedPixelBuffer};
use std::{cell::RefCell, rc::Rc};

const NAMES: [&str; 16] = ["home", "presets", "voice", "arp", "osca", "oscb", "texture", "filter", "shape", "env", "lfo", "matrix", "mtx2", "echo", "hall", "out"];

fn write_frame(directory: &str, slug: &str, extra: &app::ScreenExtra) -> Vec<u8> {
    let (w, h, px) = (extra.width, extra.height, extra.frame_rgba.clone());
    let path = std::path::Path::new(directory).join(format!("{slug}.png"));
    let mut e = png::Encoder::new(std::io::BufWriter::new(std::fs::File::create(path).unwrap()), w, h);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    e.write_header().unwrap().write_image_data(&px).unwrap();
    px
}

pub fn verify(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow, directory: &str) {
    use apps::dread::DreadApp;
    window.set_size(PhysicalSize::new(800, 480));
    ui.set_splash_active(false);
    ui.set_on_home(false);
    ui.set_pc_active(false);
    ui.set_active_app_name("Dread".into());
    let tmp = std::env::temp_dir().join(format!("dread-shots-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    std::env::set_var("PORTAMAX_SAVES_DIR", &tmp);
    std::env::set_var("DREAD_THEME", "light");
    let app = Rc::new(RefCell::new(DreadApp::new(Arc::new(ModBus::new()), Arc::new(AudioBus::new()), Arc::new(MixerBus::new()), None, portamax_sim::clock::Clock::shared())));
    app.borrow_mut().set_wide(true);
    let mut proc = app.borrow_mut().audio_processor().unwrap();
    let mut shell = WideShell::new();
    let mut held = Input::default();
    for n in [36usize, 48, 55, 60, 64] {
        held.midi_keys.0[n] = 100;
    }
    let mut now = 0.0f64;
    // a chord, sounding
    let mut run = |shell: &mut WideShell, frames: usize| {
        for _ in 0..frames {
            let mut buf = vec![0.0f32; 800 * 2];
            proc.process(&mut buf, 2, 48_000.0);
            let mut input = held.clone();
            let mut a = app.borrow_mut();
            shell.step(&mut *a, "Dread", &mut input, 0.0167);
            a.tick(&input);
        }
    };
    run(&mut shell, 60);
    let mut bad: Vec<String> = Vec::new();
    let mut seen: Vec<Vec<u8>> = Vec::new();
    for theme in ["light", "dark"] {
        for (i, name) in NAMES.iter().enumerate() {
            // a tap on the name in the bottom bar
            now += 1.0;
            let x = 4.0 + 50.0 * i as f32 + 20.0;
            {
                let mut a = app.borrow_mut();
                shell.pointer_at(&mut *a, "Dread", x, 420.0, now);
                shell.pointer_at(&mut *a, "Dread", -1.0, -1.0, now + 0.05);
            }
            run(&mut shell, 110);
            let extra = {
                let mut a = app.borrow_mut();
                shell.frame(&mut *a, "Dread").expect("a wide frame")
            };
            let px = write_frame(directory, &format!("dread3-{theme}-{:02}-{name}", i + 1), &extra);
            if seen.contains(&px) {
                bad.push(format!("{theme} {name} repeats another screen"));
            }
            seen.push(px);
        }
        if theme == "light" {
            // back to HOME, then the header's theme button
            now += 1.0;
            {
                let mut a = app.borrow_mut();
                shell.pointer_at(&mut *a, "Dread", 24.0, 420.0, now);
                shell.pointer_at(&mut *a, "Dread", -1.0, -1.0, now + 0.05);
            }
            run(&mut shell, 110);
            now += 1.0;
            {
                let mut a = app.borrow_mut();
                shell.pointer_at(&mut *a, "Dread", 620.0, 28.0, now);
                shell.pointer_at(&mut *a, "Dread", -1.0, -1.0, now + 0.05);
            }
            run(&mut shell, 20);
        }
    }
    // the shell's window path draws it too (the picture reaches the Slint window)
    {
        let extra = {
            let mut a = app.borrow_mut();
            shell.frame(&mut *a, "Dread").expect("a wide frame")
        };
        apply_instrument_visual(ui, app::SlintExtra::Screen(extra));
        slint::platform::update_timers_and_animations();
        window.request_redraw();
        window.draw_if_needed(|r| {
            let mut px = SharedPixelBuffer::<Rgb8Pixel>::new(800, 480);
            r.render(px.make_mut_slice(), 800);
        });
        save(window, directory, "dread3-window", 800, 480);
    }
    app.borrow_mut().on_exit();
    assert!(bad.is_empty(), "dread: {bad:?}");
    println!("Dread: 32 pictures written to {directory}");
}
