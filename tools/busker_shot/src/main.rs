// Renders Busker's Perform panel to a PNG with the software renderer: busker-shot out.png 1920 1080 [picker]
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType, Rgb565Pixel};
use std::rc::Rc;
slint::include_modules!();
struct P(Rc<MinimalSoftwareWindow>);
impl slint::platform::Platform for P {
    fn create_window_adapter(&self) -> Result<Rc<dyn slint::platform::WindowAdapter>, slint::PlatformError> { Ok(self.0.clone()) }
}
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (w, h) = (a[2].parse::<u32>().unwrap(), a[3].parse::<u32>().unwrap());
    let win = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(P(win.clone()))).unwrap();
    let ui = Wrap::new().unwrap();
    win.set_size(slint::PhysicalSize::new(w, h));
    ui.window().set_size(slint::LogicalSize::new(w as f32, h as f32));
    let apps = [("Guitar In", "INPUT", 0.7), ("Analog Drums", "DRUMS", 0.62), ("Atlas", "SYNTH", 0.55), ("Sampler", "BACKING", 0.8), ("Looper", "LOOPS", 0.66), ("Clouds", "FX", 0.3), ("Sequencer", "SEQ", 0.0)];
    let mut text = Vec::new();
    let mut num = Vec::new();
    for i in 0..8 {
        if let Some((n, r, l)) = apps.get(i) {
            text.extend([n.to_string(), r.to_string(), "from the audio bus".into(), format!("{:.0}%", l * 100.0)]);
            num.extend([*l as f32, 0.0, 0.0, (*l as f32) * 0.7, (i == 1) as u8 as f32, 1.0]);
        } else {
            text.extend([String::new(), String::new(), String::new(), String::new()]);
            num.extend([0.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
        }
    }
    let to = |v: Vec<String>| ModelRc::from(Rc::new(VecModel::from(v.into_iter().map(SharedString::from).collect::<Vec<_>>())));
    ui.set_text(to(text));
    ui.set_num(ModelRc::from(Rc::new(VecModel::from(num))));
    ui.set_picker(to(if a.get(4).is_some() { vec!["Plaits".into(), "Braids".into(), "Warps".into()] } else { vec![] }));
    ui.set_clock("S3 CHORUS 92 \u{b7} 01:12".into());
    ui.set_part(2);
    ui.set_scene(2);
    ui.show().unwrap();
    slint::platform::update_timers_and_animations();
    let mut buf = vec![Rgb565Pixel(0); (w * h) as usize];
    win.draw_if_needed(|r| { r.render(&mut buf, w as usize); });
    let mut rgb = Vec::with_capacity((w * h * 3) as usize);
    for p in &buf { rgb.push(((p.0 >> 11) as u8) * 8); rgb.push((((p.0 >> 5) & 63) as u8) * 4); rgb.push(((p.0 & 31) as u8) * 8); }
    let f = std::fs::File::create(&a[1]).unwrap();
    let mut e = png::Encoder::new(f, w, h); e.set_color(png::ColorType::Rgb); e.set_depth(png::BitDepth::Eight);
    e.write_header().unwrap().write_image_data(&rgb).unwrap();
}
