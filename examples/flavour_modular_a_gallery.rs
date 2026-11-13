//! Sketchbook for modular family part A (Rings, Clouds, Warps, Tides, Tides 1, Stages, Peaks, Marbles, Streams, Veils, Shades).
//! Renders each module on the real device chrome with representative live data (the same pictures the shell
//! builds in `rove_graph`), once playing and once quiet, at 800x480 and 1600x960.
//!
//!   cargo run --release --example flavour_modular_a_gallery -- /tmp/renders [app name or id ...]

// The simulator's modules come from the library (`src/lib.rs`); re-exported here so `crate::app::...` paths keep working.
pub use portamax_sim::{flavour};

use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Platform, WindowAdapter};
use slint::{ModelRc, PhysicalSize, PlatformError, Rgb8Pixel, SharedPixelBuffer, SharedString, VecModel};
use std::fmt::Write as _;
use std::rc::Rc;

slint::slint! {
    import { DeviceFrame } from "slint_common/device_frame.slint";
    import { ModularABody } from "slint_common/flavour_family_modular_a.slint";
    import { FlavourModSheet } from "slint_common/flavour_kit.slint";
    import { Flavour, RoveState } from "slint_common/flavour.slint";
    export { Flavour }

    export component Gallery inherits DeviceFrame {
        in property <Flavour> fl;
        in property <string> name;
        in property <string> kicker;
        in property <string> ttl;
        in property <string> layer;
        in property <string> trace;
        in property <string> fill;
        in property <string> dim;
        in property <string> acc;
        in property <[color]> leds;
        in property <[color]> pads;
        in property <int> led-active;
        in property <string> tag-left;
        in property <string> tag-right;
        in property <[string]> labels;
        in property <[string]> values;
        in property <[float]> norms;
        in property <[int]> foc;
        in property <[float]> modd;
        in property <[float]> modn;
        in property <string> footer;
        in property <float> level;
        in property <string> level-text;
        in property <int> pic-h: 160;
        in property <int> pic-w: 760;
        in property <bool> surface;
        in property <string> action;
        in property <bool> modsheet: false;
        in property <image> scr;
        flavour: root.fl;
        accent: root.fl.accent;
        screen-bg: root.fl.bg;
        screen-ink: root.fl.ink;
        app-name: root.name;
        breadcrumb: "OFFLINE / SOFTWARE RENDER";
        inline-hint: true;
        hint-line: "PADS PLAY \u{B7} \u{25C0}\u{25B6} DIAL \u{B7} \u{2191}\u{2193} MODEL \u{B7} R1 MENU";
        bar: [{ label: "F1  HOME", active: false }, { label: "F2  MIDI ARM", active: false }, { label: "F3  ARP", active: false }, { label: "F4  MIXER", active: false }];
        function-enabled: [true, true, true, true];
        property <RoveState> st: {
            kicker: root.kicker, title: root.ttl, layer: root.layer,
            trace-path: root.trace, fill-path: root.fill, dim-path: root.dim, accent-path: root.acc, fill-alpha: 0.85,
            leds: root.leds, pads: root.pads, led-active: root.led-active,
            tag-left: root.tag-left, tag-right: root.tag-right,
            dial-labels: root.labels, dial-values: root.values, dial-subs: ["", "", "", ""], dial-norms: root.norms,
            dial-focus: root.foc, dial-mod: root.modd, dial-mod-now: root.modn,
            footer: root.footer, level: root.level, level-text: root.level-text,
            picture-height: root.pic-h, picture-width: root.pic-w, tall: false, split: false,
            screen: root.scr, screen-shown: false, surface: root.surface, hint: root.hint-line, action: root.action,
        };
        ModularABody { x: 0px; y: 0px; width: root.display-width; height: root.body-height; f: root.fl; s: root.st; phase: 0; }
        if root.modsheet : FlavourModSheet {
            x: 0px; y: 0px; width: root.display-width; height: root.body-height; f: root.fl;
            mod-title: "Brightness"; mod-note: "Hold a dial to move it with something."; mod-rows: ["Source", "Depth"]; mod-values: ["Sine LFO", "25%"];
        }
    }
}

include!("slint_common/flavour_glue.rs");

struct Still(Rc<MinimalSoftwareWindow>);
impl Platform for Still {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        Ok(self.0.clone())
    }
}

fn save(window: &MinimalSoftwareWindow, w: u32, h: u32, path: &str) {
    let mut pixels = SharedPixelBuffer::<Rgb8Pixel>::new(w, h);
    slint::platform::update_timers_and_animations();
    window.request_redraw();
    window.draw_if_needed(|r| {
        r.render(pixels.make_mut_slice(), w as usize);
    });
    let mut enc = png::Encoder::new(std::io::BufWriter::new(std::fs::File::create(path).unwrap()), w, h);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(pixels.as_bytes()).unwrap();
}

// ---------------------------------------------------------------- pictures, as rove_graph draws them (760 x 160)

struct Lcg(u32);
impl Lcg {
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(1664525).wrapping_add(1013904223);
        (self.0 >> 8) as f32 / 16777216.0
    }
}

fn rect(s: &mut String, x: f32, y: f32, w: f32, h: f32) {
    let _ = write!(s, "M {:.1} {:.1} L {:.1} {:.1} L {:.1} {:.1} L {:.1} {:.1} Z ", x, y, x + w, y, x + w, y + h, x, y + h);
}
fn dot(s: &mut String, x: f32, y: f32, r: f32) {
    let _ = write!(s, "M {:.1} {:.1} A {r:.1} {r:.1} 0 1 0 {:.1} {:.1} A {r:.1} {r:.1} 0 1 0 {:.1} {:.1} Z ", x - r, y, x + r, y, x - r, y);
}

#[derive(Default)]
struct Data {
    kicker: &'static str,
    title: &'static str,
    layer: &'static str,
    trace: String,
    fill: String,
    dim: String,
    acc: String,
    leds: Vec<u32>,
    led_active: i32,
    tag_left: String,
    tag_right: String,
    labels: [&'static str; 4],
    values: [&'static str; 4],
    norms: [f32; 4],
    footer: &'static str,
    level: f32,
    level_text: &'static str,
    surface: bool,
    action: &'static str,
}

fn scope_line(amp: f32, cycles: f32) -> String {
    let mut s = String::new();
    for i in 0..=240 {
        let x = i as f32 * 760.0 / 240.0;
        let t = i as f32 / 240.0 * std::f32::consts::TAU * cycles;
        let env = 1.0 - (i as f32 / 240.0) * 0.4;
        let y = 80.0 - (t.sin() * 0.6 + (t * 3.0).sin() * 0.25 + (t * 5.0).sin() * 0.1) * amp * env;
        let _ = write!(s, "{} {x:.1} {y:.1} ", if i == 0 { "M" } else { "L" });
    }
    s
}

fn data(id: &str, quiet: bool) -> Data {
    let q = if quiet { 0.0 } else { 1.0 };
    let mut d = Data { level: 0.62 * q, level_text: if quiet { "-60.0 dB" } else { "-8.2 dB" }, ..Default::default() };
    match id {
        "rings" => {
            d.kicker = "RESONATOR";
            d.title = "MODAL RESONATOR";
            d.layer = "KEYS";
            d.leds = vec![0x2ee66b, 0xffa21f, 0xff4a3a, 0x2ee66b, 0xffa21f, 0xff4a3a];
            d.led_active = 0;
            d.tag_left = if quiet { "RESONATOR".into() } else { "A3 \u{B7} 220.0 HZ".into() };
            d.tag_right = "4 VOICES \u{B7} STRUCTURE 0.45".into();
            d.labels = ["STRUCTURE", "BRIGHTNESS", "DAMPING", "POSITION"];
            d.values = ["0.45", "0.72", "0.31", "0.58"];
            d.norms = [0.45, 0.72, 0.31, 0.58];
            d.footer = "STRUM A3";
            d.pic_h();
            let e = [0.55 * q, 0.8 * q, 0.35 * q];
            d.dim.push_str("M 0 80 L 760 80 M 380 0 L 380 160 ");
            for (ring, radius) in [30.0f32, 55.0, 78.0].iter().enumerate() {
                let count = 12 + ring * 6;
                for k in 0..count {
                    let a = std::f32::consts::TAU * k as f32 / count as f32;
                    dot(&mut d.fill, 380.0 + radius * a.cos(), 80.0 + radius * a.sin(), 1.2 + e[ring] * 3.3);
                }
            }
            let px = 380.0 + 25.0 + 0.58 * 60.0;
            let _ = write!(d.acc, "M 380 80 L {px:.1} 80 ");
            dot(&mut d.acc, px, 80.0, 5.0);
            d.trace = "M 0 80 L 760 80".into();
        }
        "clouds" => {
            d.kicker = "GRANULAR PROCESSOR";
            d.title = "GRANULAR";
            d.layer = "PLAY";
            d.leds = vec![0x2ee66b, 0xffa21f, 0xff4a3a, 0x2ee66b];
            d.led_active = 0;
            d.tag_left = "POSITION 0.50".into();
            d.tag_right = "TOUCH TO PLAY".into();
            d.labels = ["POSITION", "SIZE", "DENSITY", "TEXTURE"];
            d.values = ["0.50", "0.38", "0.66", "0.27"];
            d.norms = [0.5, 0.38, 0.66, 0.27];
            d.footer = "FREEZE OFF";
            d.surface = true;
            let mut r = Lcg(7);
            let mut line = String::new();
            for i in 0..=240 {
                let x = i as f32 * 760.0 / 240.0;
                let v = ((i as f32 / 20.0).sin() * 0.5 + 0.5) * q;
                let _ = write!(line, "{} {x:.1} {:.1} ", if i == 0 { "M" } else { "L" }, 150.0 - v * 18.0);
            }
            d.trace = line;
            if !quiet {
                for _ in 0..46 {
                    let (p, h, s, e) = (r.next(), r.next(), r.next(), r.next());
                    let w = 6.0 + s * 70.0;
                    let hh = 3.0 + e * 14.0;
                    rect(&mut d.fill, 8.0 + p * (744.0 - w), 8.0 + h * 116.0 - hh / 2.0, w, hh);
                }
            }
        }
        "warps" => {
            d.kicker = "CROSS-MODULATOR";
            d.title = "FOLD";
            d.layer = "PLAY";
            d.leds = vec![0x2ee66b, 0x2ee66b, 0xffa21f, 0xffa21f, 0xff4a3a, 0xff4a3a, 0xff4a3a];
            d.led_active = 1;
            d.tag_left = "ALGORITHM 2 / 8".into();
            d.tag_right = "CARRIER + MODULATOR".into();
            d.labels = ["ALGORITHM", "TIMBRE", "LEVEL 1", "LEVEL 2"];
            d.values = ["FOLD", "0.54", "0.80", "0.65"];
            d.norms = [0.28, 0.54, 0.8, 0.65];
            d.footer = "INT OSC OFF";
            d.surface = true;
            d.trace = scope_line(64.0 * q, 3.0);
            let (mut a, mut b) = (String::new(), String::new());
            for i in 0..=240 {
                let x = i as f32 * 760.0 / 240.0;
                let t = i as f32 / 240.0 * std::f32::consts::TAU;
                let _ = write!(a, "{} {x:.1} {:.1} ", if i == 0 { "M" } else { "L" }, 80.0 - (t * 4.0).sin() * 50.0 * q);
                let _ = write!(b, "{} {x:.1} {:.1} ", if i == 0 { "M" } else { "L" }, 80.0 - (t * 9.0).sin() * 30.0 * q);
            }
            d.dim = format!("{a}{b}");
        }
        "tides" | "tides1" => {
            let one = id == "tides1";
            d.kicker = if one { "MUTABLE INSTRUMENTS" } else { "FUNCTION GENERATOR" };
            d.title = if one { "AD \u{B7} MEDIUM" } else { "AR \u{B7} MEDIUM" };
            d.layer = "TRIG";
            d.leds = vec![0x2ee66b, 0xffa21f, 0xff4a3a];
            d.led_active = 1;
            d.tag_left = "RATE 2.40 HZ".into();
            d.tag_right = "2 CYCLES".into();
            d.labels = ["FREQUENCY", "SHAPE", "SLOPE", "SMOOTHNESS"];
            d.values = ["2.40 Hz", "0.62", "0.35", "0.20"];
            d.norms = [0.5, 0.62, 0.35, 0.2];
            d.footer = "TRIG A3";
            let p: f32 = 0.35;
            let (k1, k2) = (0.35 + 0.62 * 0.6, 2.2 - 0.62 * 0.6);
            let n = 240;
            let mut stroke = String::new();
            let mut fill = String::from("M 0 150 ");
            for i in 0..n {
                let u = i as f32 / (n - 1) as f32 * 2.0;
                let t = if u >= 2.0 { 0.0 } else { u % 1.0 };
                let y = if t < p { (t / p).powf(k1) } else { (1.0 - (t - p) / (1.0 - p)).powf(k2) };
                let y = if quiet { 0.0 } else { y };
                let x = i as f32 * 760.0 / (n - 1) as f32;
                let py = 150.0 - (y.clamp(-1.0, 1.0) * 0.5 + 0.5) * 140.0;
                let _ = write!(fill, "L {x:.1} {py:.1} ");
                let _ = write!(stroke, "{} {x:.1} {py:.1} ", if i == 0 { "M" } else { "L" });
            }
            fill.push_str("L 760 150 Z ");
            stroke.push_str("M 266 6 L 266 154");
            d.fill = fill;
            d.trace = stroke;
        }
        "stages" => {
            d.kicker = "SEGMENT GENERATOR";
            d.title = "ADSR + LOOP";
            d.layer = "GATES";
            d.leds = vec![];
            d.led_active = -1;
            d.tag_left = "4 SEGMENTS".into();
            d.tag_right = "PLAYING 2".into();
            d.labels = ["LEVEL 1", "TIME 1", "LEVEL 2", "TIME 2"];
            d.values = ["0.90", "0.35", "0.55", "0.60"];
            d.norms = [0.9, 0.35, 0.55, 0.6];
            d.footer = "GATE HELD";
            let pts = [(0.0f32, 0.0f32), (0.18, 0.9), (0.18, 0.9), (0.34, 0.9), (0.34, 0.55), (0.62, 0.55), (0.62, 0.55), (1.0, 0.0)];
            let mut s = String::new();
            for (i, (x, y)) in pts.iter().enumerate() {
                let _ = write!(s, "{} {:.1} {:.1} ", if i == 0 { "M" } else { "L" }, x * 760.0, 150.0 - y * 140.0);
            }
            d.trace = s;
            let _ = write!(d.acc, "M {:.1} {:.1} L {:.1} {:.1} L {:.1} {:.1} ", 0.18 * 760.0, 150.0 - 0.9 * 140.0, 0.34 * 760.0, 150.0 - 0.9 * 140.0, 0.34 * 760.0, 150.0 - 0.55 * 140.0);
        }
        "peaks" => {
            d.kicker = "TWO FUNCTION PROCESSORS";
            d.title = "ENVELOPE / LFO";
            d.layer = "GATES";
            d.leds = vec![0x2ee66b, 0xffa21f];
            d.led_active = 0;
            d.tag_left = "A \u{B7} ENVELOPE".into();
            d.tag_right = "B \u{B7} LFO".into();
            d.labels = ["A ATTACK", "A DECAY", "B RATE", "B SHAPE"];
            d.values = ["0.12", "0.55", "0.40", "0.70"];
            d.norms = [0.12, 0.55, 0.4, 0.7];
            d.footer = "TRIG A + B";
            d.dim = "M 0 80 L 760 80 ".into();
            let mut fa = String::from("M 0 80 ");
            let mut fb = String::from("M 0 80 ");
            for i in 0..120 {
                let x = i as f32 * 760.0 / 119.0;
                let t = i as f32 / 119.0;
                let a = if quiet { 0.0 } else { ((1.0 - (t * 3.0 % 1.0)) * (0.2 + 0.8 * (t * 3.0 % 1.0 < 0.9) as u8 as f32)).clamp(0.0, 1.0) * (1.0 - t * 0.3) };
                let b = if quiet { 0.0 } else { ((t * std::f32::consts::TAU * 2.5).sin() * 0.5 + 0.5) * 0.8 };
                let _ = write!(fa, "L {x:.1} {:.1} ", 80.0 - a * 70.0);
                let _ = write!(fb, "L {x:.1} {:.1} ", 80.0 + b * 70.0);
            }
            fa.push_str("L 760 80 Z ");
            fb.push_str("L 760 80 Z ");
            d.fill = fa;
            d.trace = fb;
        }
        "marbles" => {
            d.kicker = "RANDOM SAMPLER";
            d.title = "COMPLEMENTARY BERNOULLI";
            d.layer = "PLAY";
            d.leds = vec![];
            d.led_active = -1;
            d.tag_left = "T \u{B7} BERNOULLI".into();
            d.tag_right = "LAST 2 S".into();
            d.labels = ["RATE", "SPREAD", "DEJA VU", "STEPS"];
            d.values = ["120 BPM", "0.55", "0.40", "0.60"];
            d.norms = [0.5, 0.55, 0.4, 0.6];
            d.footer = "X BIAS 0.50";
            let mut r = Lcg(99);
            let m = 120usize;
            let x_of = |i: usize| i as f32 * 760.0 / (m - 1) as f32;
            for band in 0..3 {
                let top = 6.0 + band as f32 * 40.0;
                let _ = write!(d.dim, "M 0 {:.1} L 760 {:.1} ", top + 36.0, top + 36.0);
                if quiet { continue; }
                let mut v = 0.5f32;
                for i in 0..m {
                    if i % 8 == 0 { v = 0.5 + (r.next() - 0.5) * 0.8 + (band as f32 - 1.0) * 0.05; }
                    if i % 8 == 0 { rect(&mut d.fill, x_of(i) - 2.5, top + 36.0 - v * 32.0 - 2.5, 5.0, 5.0); }
                }
            }
            if !quiet {
                for t in 0..3 {
                    for i in 0..m {
                        if (i + t * 3) % 8 == 0 && (i / 8 + t) % 2 == 0 { rect(&mut d.fill, x_of(i) - 0.5, 130.0 + t as f32 * 8.0, 1.5, 6.0); }
                    }
                }
                d.dim.push_str("M 0 150 ");
                for i in 0..m { let _ = write!(d.dim, "L {:.1} {:.1} ", x_of(i), 154.0 - ((i as f32 / 9.0).sin() * 0.5 + 0.5) * 28.0); }
            }
            d.trace = String::new();
        }
        "streams" => {
            d.kicker = "DYNAMICS GATE";
            d.title = "ENVELOPE / COMPRESSOR";
            d.layer = "PLAY";
            d.leds = vec![];
            d.led_active = -1;
            d.tag_left = "A \u{B7} ENVELOPE".into();
            d.tag_right = "B \u{B7} COMPRESSOR".into();
            d.labels = ["A SHAPE", "A RESPONSE", "B SHAPE", "B RESPONSE"];
            d.values = ["0.48", "0.60", "0.35", "0.52"];
            d.norms = [0.48, 0.6, 0.35, 0.52];
            d.footer = "NOTES GATE A";
            let vals = [0.72 * q, 0.38 * q];
            for (i, v) in vals.iter().enumerate() {
                let rh = 60.0f32;
                let y = 26.0 + i as f32 * (rh + 10.0);
                let _ = write!(d.trace, "M 8 {y:.1} L 752 {y:.1} L 752 {:.1} L 8 {:.1} Z ", y + rh - 10.0, y + rh - 10.0);
                rect(&mut d.fill, 8.0, y, 744.0 * v, rh - 10.0);
            }
        }
        "veils" | "shades" => {
            let veils = id == "veils";
            d.kicker = if veils { "QUAD VCA" } else { "ATTENUVERTER MIXER" };
            d.title = if veils { "VEILS" } else { "SHADES" };
            d.layer = "CONTROLS";
            d.leds = vec![];
            d.led_active = -1;
            d.tag_left = "OUTPUT".into();
            d.tag_right = "SCOPE".into();
            if veils {
                d.labels = ["GAIN 1", "GAIN 2", "GAIN 3", "GAIN 4"];
                d.values = ["0.80", "0.55", "0.30", "0.92"];
                d.norms = [0.8, 0.55, 0.3, 0.92];
            } else {
                d.labels = ["GAIN 1", "GAIN 2", "GAIN 3", "NORMALLED TO"];
                d.values = ["+0.40", "-0.60", "0.00", "+5 V"];
                d.norms = [0.7, 0.2, 0.5, 0.0];
            }
            d.footer = "";
            d.trace = scope_line(50.0 * q, 4.0);
        }
        _ => {}
    }
    d
}

impl Data {
    fn pic_h(&mut self) {}
}

fn strings<const N: usize>(v: [&str; N]) -> ModelRc<SharedString> {
    ModelRc::new(VecModel::from(v.iter().map(|s| SharedString::from(*s)).collect::<Vec<_>>()))
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let dir = args.get(1).expect("usage: flavour_modular_a_gallery OUTPUT_DIR [app ...]").clone();
    std::fs::create_dir_all(&dir).unwrap();
    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(Still(window.clone()))).unwrap();
    let ui = Gallery::new().unwrap();
    ui.show().unwrap();
    let wanted: Vec<String> = args[2..].to_vec();
    let mine = ["rings", "clouds", "warps", "tides", "tides1", "stages", "peaks", "marbles", "streams", "veils", "shades"];
    for table in flavour::tables() {
        for e in table.entries {
            if !mine.contains(&e.id) || (!wanted.is_empty() && !wanted.iter().any(|w| w == e.name || w == e.id)) {
                continue;
            }
            for quiet in [false, true] {
                let d = data(e.id, quiet);
                ui.set_fl(flavour_to_slint(e.def));
                ui.set_name(e.name.into());
                ui.set_kicker(d.kicker.into());
                ui.set_ttl(d.title.into());
                ui.set_layer(d.layer.into());
                ui.set_trace(d.trace.clone().into());
                ui.set_fill(d.fill.clone().into());
                ui.set_dim(d.dim.clone().into());
                ui.set_acc(d.acc.clone().into());
                let c = |h: &u32| flavour_color(*h);
                ui.set_leds(ModelRc::new(VecModel::from(d.leds.iter().map(c).collect::<Vec<_>>())));
                let off = flavour_color(0x232323);
                let lit = flavour_color(e.def.accent);
                ui.set_pads(ModelRc::new(VecModel::from((0..16).map(|i| if !quiet && (i == 1 || i == 6 || i == 11) { lit } else { off }).collect::<Vec<_>>())));
                ui.set_led_active(d.led_active);
                ui.set_tag_left(d.tag_left.clone().into());
                ui.set_tag_right(d.tag_right.clone().into());
                ui.set_labels(strings(d.labels));
                ui.set_values(strings(d.values));
                ui.set_norms(ModelRc::new(VecModel::from(d.norms.to_vec())));
                ui.set_foc(ModelRc::new(VecModel::from(vec![0, 2, 0, 0])));
                ui.set_modd(ModelRc::new(VecModel::from(vec![0.0f32, 0.2, 0.0, 0.0])));
                ui.set_modn(ModelRc::new(VecModel::from(vec![0.0f32, 0.35, 0.0, 0.0])));
                ui.set_footer(d.footer.into());
                ui.set_level(d.level);
                ui.set_level_text(d.level_text.into());
                ui.set_surface(d.surface);
                ui.set_action(d.action.into());
                let tag = if quiet { "-idle" } else { "" };
                for (suffix, w, h, scale) in [("800x480", 800u32, 480u32, 1.0f32), ("1600x960", 1600, 960, 2.0)] {
                    window.dispatch_event(slint::platform::WindowEvent::ScaleFactorChanged { scale_factor: scale });
                    window.set_size(PhysicalSize::new(w, h));
                    save(&window, w, h, &format!("{dir}/{}{tag}-{suffix}.png", e.id));
                }
                if !quiet {
                    ui.set_modsheet(true);
                    window.dispatch_event(slint::platform::WindowEvent::ScaleFactorChanged { scale_factor: 1.0 });
                    window.set_size(PhysicalSize::new(800, 480));
                    save(&window, 800, 480, &format!("{dir}/{}-modsheet.png", e.id));
                    ui.set_modsheet(false);
                }
            }
            println!("rendered {}", e.name);
        }
    }
}
