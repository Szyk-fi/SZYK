//! Pictures of apps for the anti-aliasing review: `PORTAMAX_PICS=/dir PORTAMAX_PICS_TAG=after cargo test --lib aa_pictures -- --ignored --nocapture`.
//! Every app named in `PORTAMAX_PICS_APPS` (comma separated ids, default a fixed list) is driven with the same
//! deterministic input storm, then its picture is saved as a PNG: the wide canvas windows for a wide app, the shell's
//! screen frame or the 640 x 360 device frame otherwise. Also prints the paint time per frame (`AAPIC`).
#[cfg(test)]
mod tests {
    use crate::app::{Input, SlintExtra};
    use crate::modbus::ModBus;
    use crate::registry::{manifest_contract_tests::test_context, Registry};
    use std::path::PathBuf;
    use std::sync::Arc;

    const DEFAULT: &str = "acidlab,colossus,pomplemouse,podcast,studio,etch,chisel,vantage,encore,norns,voltage,bloom,beads,clouds,pams,cv_tools,tuner,arc,tempo,scope,hydra,sylph,vistas,sampler";

    fn save(dir: &std::path::Path, name: &str, rgba: &[u8], w: u32, h: u32) {
        if rgba.len() != (w * h * 4) as usize { return; }
        let file = std::fs::File::create(dir.join(name)).unwrap();
        let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header().unwrap().write_image_data(rgba).unwrap();
    }

    #[test]
    #[ignore]
    fn aa_pictures() {
        let _t = crate::instances::tests::TURN.lock().unwrap_or_else(|e| e.into_inner());
        let dir = PathBuf::from(std::env::var("PORTAMAX_PICS").expect("PORTAMAX_PICS"));
        let tag = std::env::var("PORTAMAX_PICS_TAG").unwrap_or_else(|_| "after".into());
        std::fs::create_dir_all(&dir).unwrap();
        let want: Vec<String> = std::env::var("PORTAMAX_PICS_APPS").unwrap_or_else(|_| DEFAULT.into()).split(',').map(|s| s.trim().to_string()).collect();
        let manifests = crate::manifest::discover(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/apps")));
        let registry = Registry::new(test_context(Arc::new(ModBus::new())));
        let mut apps = registry.build(&manifests);
        for (m, (_name, app)) in manifests.iter().zip(apps.iter_mut()) {
            if !want.contains(&m.id) { continue; }
            let mut fb = crate::display::FrameBuffer::new();
            let mut proc = app.audio_processor();
            let mut buf = vec![0.0f32; 512 * 2];
            let mut held = [false; 16];
            app.on_enter();
            let mut paint = std::time::Duration::ZERO;
            let mut frames = 0u32;
            for t in 0..320usize {
                let mut i = Input::default();
                match t % 40 {
                    3 => i.navigation_steps = 1,
                    9 => { i.nav_x = 1; i.knob2 = 1; }
                    15 => i.knob1 = 1,
                    21 => { held[(t / 40) % 16] = true; held[(t / 40 * 5 + 3) % 16] = true; }
                    33 => { held = [false; 16]; }
                    _ => {}
                }
                i.grid = held;
                for (p, h) in held.iter().enumerate() { if *h { i.pad_pressure[p] = crate::app::SIM_PAD_PRESSURE; } }
                let a = t as f32 * 0.05;
                i.stick = [a.sin() * 0.8, a.cos() * 0.8];
                i.hands = [0.5 + 0.4 * a.sin(), 0.5 + 0.4 * (a * 0.7).cos()];
                app.tick(&i);
                app.background_tick();
                if let Some(p) = proc.as_mut() { buf.fill(0.0); p.process(&mut buf, 2, 48_000.0); }
                if t % 4 == 0 {
                    let s = std::time::Instant::now();
                    app.draw(&mut fb);
                    if t > 200 { paint += s.elapsed(); frames += 1; }
                }
            }
            let id = &m.id;
            let s = std::time::Instant::now();
            app.draw(&mut fb);
            let mut saved = 0;
            if app.wide().is_some() {
                for (n, vx) in [0, 800, 1600, 2400].iter().enumerate() {
                    let s2 = std::time::Instant::now();
                    let v = app.paint_window(*vx, 800, 432);
                    paint += s2.elapsed(); frames += 1;
                    save(&dir, &format!("{id}-wide{n}-{tag}.png"), &v, 800, 432);
                    saved += 1;
                }
            }
            if let SlintExtra::Screen(sx) = app.slint_extra() {
                save(&dir, &format!("{id}-screen-{tag}.png"), &sx.frame_rgba, sx.width, sx.height);
                saved += 1;
            }
            save(&dir, &format!("{id}-fb-{tag}.png"), &crate::apps::kids_kit::frame_rgba(&fb), 640, 360);
            let _ = s;
            println!("AAPIC {id} saved={saved} paint_ms_per_frame={:.3}", paint.as_secs_f64() * 1000.0 / frames.max(1) as f64);
            app.on_exit();
        }
    }
}
