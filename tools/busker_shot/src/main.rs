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
    ui.set_portrait(h > w);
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
    let focus = a.get(4).map(|x| x == "f").unwrap_or(false);
    text.push("S3 CHORUS 92 \u{b7} 01:12".into());
    let dials = [("Pattern", "B", 0.3), ("Swing", "54%", 0.54), ("Level", "0.62", 0.62), ("Decay", "0.40", 0.4), ("Tune", "0.50", 0.5), ("Snap", "0.70", 0.7), ("Drive", "0.10", 0.1), ("Send", "30%", 0.3)];
    for d in &dials { text.push(d.0.into()); text.push(d.1.into()); }
    let tab = a.get(4).and_then(|x| x.strip_prefix('t')).and_then(|x| x.parse::<u32>().ok()).unwrap_or(0);
    let routes: Vec<(&str, &str)> = match tab {
        1 => vec![("1  Guitar In", "INPUT \u{b7} Main"), ("2  Analog Drums", "DRUMS \u{b7} Main + Out 2"), ("3  Atlas", "SYNTH \u{b7} Main"), ("4  Sampler", "BACKING \u{b7} Out 3"), ("5  Clouds", "FX \u{b7} Main")],
        3 => vec![("MIDI Out: USB Synth", "played by Sequencer"), ("MIDI Out: DIN 1", "not played")],
        4 => vec![("\u{25b6} SONG 1", "96 BPM \u{b7} FOLK \u{b7} bass ROOT"), ("SONG 2", "120 BPM \u{b7} ROCK \u{b7} bass ROOT-5TH"), ("SONG 3", "88 BPM \u{b7} SHUFFLE \u{b7} bass WALKING")],
        _ => vec![("Busker input", "TEST GUITAR"), ("Sequencer notes", "Analog Drums"), ("Phrase notes", "Atlas"), ("Pads notes", "None (signal only)")],
    };
    for i in 0..8 { let r = routes.get(i).copied().unwrap_or(("", "")); text.push(r.0.into()); text.push(r.1.into()); }
    num.extend([2.0, 2.0, focus as u8 as f32, 0.0, 2.0]);
    num.extend(dials.iter().map(|d| d.2));
    num.push(a.get(4).and_then(|x| x.strip_prefix('t')).and_then(|x| x.parse::<f32>().ok()).unwrap_or(0.0));
    let to = |v: Vec<String>| ModelRc::from(Rc::new(VecModel::from(v.into_iter().map(SharedString::from).collect::<Vec<_>>())));
    ui.set_text(to(text));
    ui.set_num(ModelRc::from(Rc::new(VecModel::from(num))));
    ui.set_picker(to(if a.get(4).map(|x| x == "p").unwrap_or(false) { vec!["Plaits".into(), "Braids".into(), "Warps".into()] } else { vec![] }));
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
